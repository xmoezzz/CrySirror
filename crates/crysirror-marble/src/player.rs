// SPDX-License-Identifier: MPL-2.0
mod anim;
mod catalogue;
mod dialogue;
mod gallery;
mod interface;
mod map;
mod menu;
mod modal;
mod motion;
mod records;
mod roll;
mod scene;
mod sidecar;
mod skin;
mod sound;
mod special;
mod timeline;
mod viewer;
mod wipes;
use super::{
    Config,
    expression::Variables,
    objects::{Change, Image, Objects, Part, Prepared, portraits},
    script::{self, Script},
};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{
        AudioAsset, AudioParameters, AudioRequest, HostServices, InputFrame, PcmBus,
        PreparedAudioChannels, buttons,
    },
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_tasks::{Task, TaskPool};
use menu::{Menu, Receipt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;

#[derive(Default, Serialize, Deserialize)]
struct Cursor {
    path: String,
    line: usize,
    label: Option<String>,
}
// 0043e643 moves the window. Shift the client layers on the host canvas
// instead. A late frame consumes the elapsed intervals, as at 00425388.
#[derive(Serialize, Deserialize)]
struct Shake {
    mode: u8,
    amplitude: i32,
    fixed: bool,
    ms: u32,
    offset: [i32; 2],
}
impl Shake {
    fn parse(arg: &str) -> Result<Self> {
        let mut args = arg.split(',').map(str::trim);
        let mode = args
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or("0")
            .parse::<u8>()?;
        let amplitude = args.next().unwrap_or("20").parse::<i32>()?;
        let ms = args.next().unwrap_or("50").parse::<u32>()?;
        ensure!(
            args.next().is_none() && mode <= 2 && ms > 0,
            "invalid Marble shake"
        );
        Ok(Self {
            mode,
            amplitude,
            fixed: false,
            ms,
            offset: [0; 2],
        })
    }
    fn sample(&mut self, v: &mut Variables) {
        let a = self.amplitude;
        let d = if a & 2 == 0 { -a } else { a };
        self.offset = match self.mode {
            0 if self.fixed => [0, d.signum() * 20],
            0 => [0, d],
            1 => [d, 0],
            _ => [
                [0, -a],
                [a, -a],
                [a, 0],
                [a, a],
                [0, a],
                [-a, a],
                [-a, 0],
                [-a, -a],
            ][(v.random() & 7) as usize],
        };
    }
}
#[derive(Default, Serialize, Deserialize)]
struct State {
    cursor: Cursor,
    progress_loaded: bool,
    calls: Vec<Cursor>,
    vars: Variables,
    objects: Objects,
    portraits: Vec<Option<Image>>,
    sheets: [Option<Image>; 2],
    parts: Vec<Part>,
    overlay: Option<Image>,
    wipe: Option<Image>,
    strings: [String; 10],
    #[serde(default)]
    default_names: [String; 2],
    marks: BTreeSet<u32>,
    seen: BTreeSet<String>,
    #[serde(default)]
    visited: BTreeSet<String>,
    already_read: bool,
    title: String,
    deadline: u64,
    shake: Option<Shake>,
    #[serde(default)]
    motion: motion::Motion,
    effect: special::Effect,
    #[serde(default)]
    bg_anim: Option<timeline::Background>,
    #[serde(default)]
    effects: Option<timeline::Effects>,
    scroll: Option<special::Scroll>,
    click: bool,
    voice_wait: bool,
    down: u64,
    halted: bool,
    background: Option<[u8; 4]>,
    image: Option<String>,
    text: String,
    speaker: String,
    #[serde(default)]
    dialogue: dialogue::Dialogue,
    menu: Option<Menu>,
    selected: usize,
    hidden: bool,
    multiline: bool,
    music: i32,
    #[serde(default)]
    details: records::Details,
    #[serde(default)]
    last_voice: Option<String>,
    #[serde(default)]
    voice_speaker: String,
    #[serde(default)]
    line_voice: Option<String>,
}

pub(super) struct Player {
    id: ClientId,
    config: Config,
    text_settings: dialogue::Settings,
    pool: TaskPool,
    progress_pool: TaskPool,
    pending: Option<Task<(Script, Option<i32>, Option<Script>, Option<records::Global>)>>,
    ui: interface::Interface,
    skin: skin::Skin,
    records: records::Records,
    loading: Option<Task<Prepared>>,
    live_layers: BTreeSet<u32>,
    masks: motion::Masks,
    palette: menu::Palette,
    anim: anim::Anim,
    roll: Option<roll::Roll>,
    modal: Option<modal::Modal>,
    replay: Option<catalogue::Replay>,
    slots: Option<Task<Receipt>>,
    script: Option<Script>,
    audio: PreparedAudioChannels,
    sound: Option<Task<AudioRequest>>,
    state: State,
    dirty: bool,
    transition: Option<u8>,
    hover: [i32; 2],
    pointer_missed: bool,
}
pub(super) fn component(s: &str) -> Result<&str> {
    ensure!(
        !s.is_empty()
            && s.len() <= 128
            && !s.contains(['/', '\\', ':', '\0'])
            && s != "."
            && s != "..",
        "invalid Marble resource name"
    );
    Ok(s)
}
// The dispatch indices differ. 00425702 uses 0 for a cut, while
// 00426236 uses 4 and coerces negative operands to effect 1.
fn transition(profile: crate::Profile, raw: &str) -> Result<Option<u8>> {
    use crate::Profile::*;
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let code = raw.parse::<i32>()?;
    Ok(match (profile, code) {
        (Marble64, 1..=24) | (Marble65, 1..=3 | 5..=22) => Some(code as u8),
        (Marble65, n) if n < 0 => Some(1),
        _ => None,
    })
}
// 00422530 and 00422f80 accept a space or comma before the effect.
fn graphic_args(profile: crate::Profile, raw: &str) -> Result<(&str, Option<u8>)> {
    let (name, tail) = raw.split_once([',', ' ']).unwrap_or((raw, ""));
    ensure!(!name.contains(['[', ']']), "invalid Marble image name");
    Ok((
        component(name)?,
        transition(profile, tail.trim_start_matches([',', ' ']))?,
    ))
}
fn color(raw: &str) -> Result<[u8; 4]> {
    // The engine accepts G as full intensity. F is 240, not 255.
    let mut out = [255; 4];
    let [b'S' | b's', r, g, b] = raw.as_bytes() else {
        bail!("unsupported Marble bg operand {raw:?}")
    };
    for (i, byte) in [r, g, b].into_iter().enumerate() {
        out[i] = match byte.to_ascii_uppercase() {
            b'0'..=b'9' => (*byte - b'0') << 4,
            x @ b'A'..=b'F' => (x - b'A' + 10) << 4,
            b'G' => 255,
            _ => 0,
        };
    }
    Ok(out)
}
fn clear_path() -> Result<VfsPath> {
    Ok(VfsPath::new(Mount::Save, "marble-clear.bin")?)
}
fn read_clears(fs: &dyn crysirror_core::service::ClientStorage) -> Result<i32> {
    let path = clear_path()?;
    if !fs.exists(&path) {
        return Ok(0);
    }
    let f = fs.open_read(&path)?;
    ensure!(f.len()? == 4, "Marble completion counter length");
    let mut buf = [0; 4];
    crysirror_resource::read_exact_at(f.as_ref(), 0, &mut buf)?;
    Ok(i32::from_le_bytes(buf))
}
impl State {
    fn caption(&self, caption: &str) -> Result<String> {
        if let Some(slot) = caption.strip_prefix('＄') {
            let ch = slot.chars().next().context("missing speaker slot")?;
            ensure!(('０'..='９').contains(&ch), "invalid speaker slot");
            Ok(self.strings[(ch as u32 - '０' as u32) as usize].clone())
        } else {
            Ok(caption.to_owned())
        }
    }
    fn clears(&mut self, count: i32) -> Result<()> {
        self.progress_loaded = true;
        self.vars.system[100] = count;
        if count != 0 {
            self.vars.assign("E999=1")?;
        }
        Ok(())
    }
}
impl Player {
    pub(super) fn new(id: ClientId, config: Config) -> Result<Self> {
        component(&config.entry)?;
        ensure!(
            config.entry.to_ascii_lowercase().ends_with(".s"),
            "invalid Marble entry"
        );
        let cursor = Cursor {
            path: config.entry.clone(),
            ..Default::default()
        };
        let mut vars = Variables::default();
        vars.sprite_init();
        Ok(Self {
            id,
            config,
            text_settings: Default::default(),
            pool: TaskPool::serial("marble")?,
            progress_pool: TaskPool::serial("marble-progress")?,
            pending: None,
            ui: Default::default(),
            skin: Default::default(),
            records: Default::default(),
            loading: None,
            live_layers: BTreeSet::new(),
            masks: Default::default(),
            palette: Default::default(),
            anim: Default::default(),
            roll: None,
            modal: None,
            replay: None,
            slots: None,
            script: None,
            audio: PreparedAudioChannels::new(id),
            sound: None,
            state: State {
                cursor,
                vars,
                ..Default::default()
            },
            dirty: false,
            transition: None,
            hover: [-1; 2],
            pointer_missed: false,
        })
    }
    fn load(&mut self, h: &mut dyn HostServices) -> Result<()> {
        if self.pending.is_none() {
            let fs = h.storage(self.id)?;
            let file = component(&self.state.cursor.path)?.to_owned();
            let first = !self.state.progress_loaded;
            let config_needed = !self.ui.initialized;
            self.pending = Some(self.pool.spawn(move |cancel| {
                cancel.check()?;
                let files = fs.list(Mount::Asset, "")?;
                let defaults = if config_needed
                    && let Some(config) = files.iter().find(|n| n.eq_ignore_ascii_case("_CONFIG.S"))
                {
                    let file = fs.open_asset(&VfsPath::new(Mount::Asset, config)?)?;
                    let bytes =
                        crysirror_resource::io::read_all_checked(file.as_ref(), 4 << 20, &|| {
                            cancel.check()
                        })?;
                    Some(Script::parse(&bytes)?)
                } else {
                    None
                };
                let file = files
                    .into_iter()
                    .find(|n| n.eq_ignore_ascii_case(&file))
                    .with_context(|| format!("missing Marble script {file}"))?;
                let reader = fs.open_asset(&VfsPath::new(Mount::Asset, &file)?)?;
                let bytes =
                    crysirror_resource::io::read_all_checked(reader.as_ref(), 4 << 20, &|| {
                        cancel.check()
                    })?;
                let count = first.then(|| read_clears(fs.as_ref())).transpose()?;
                let global = if config_needed {
                    records::Global::read(fs.as_ref())?
                } else {
                    None
                };
                Ok((Script::parse(&bytes)?, count, defaults, global))
            })?);
        }
        let Some((script, count, defaults, global)) =
            self.pending.as_mut().unwrap().poll_owner()?
        else {
            return Ok(());
        };
        self.ui.initialized = true;
        if let Some(defaults) = defaults {
            self.skin
                .start(&defaults, h, self.id, self.config.profile)?;
            self.ui.configure(&defaults, &mut self.text_settings);

            for row in defaults.lines {
                let Some((key, value)) = row.split_once(':') else {
                    continue;
                };
                let index = match key {
                    "DEFAULT_NAME" => 0,
                    "DEFAULT_NAME2" => 1,
                    _ => continue,
                };
                ensure!(
                    encoding_rs::SHIFT_JIS.encode(value).0.len() < 64,
                    "Marble name exceeds slot size"
                );
                if count.is_none() {
                    continue;
                }
                self.state.default_names[index] = value.to_owned();
                self.state.strings[index] = value.to_owned();
            }
        }
        if let Some(global) = global {
            self.install_progress(global);
        }
        if let Some(count) = count {
            self.state.clears(count)?;
        }
        if let Some(label) = self.state.cursor.label.take() {
            self.state.cursor.line = script.label(&label)?;
        }
        ensure!(
            self.state.cursor.line <= script.lines.len(),
            "script cursor out of bounds"
        );
        self.state.unlock()?;
        self.records.changed = true;
        self.script = Some(script);
        self.pending = None;
        Ok(())
    }
    fn play(
        &mut self,
        h: &mut dyn HostServices,
        channel: u32,
        name: &str,
        looping: bool,
    ) -> Result<()> {
        if channel == 1 {
            // A CV row may precede the name row (Marble65) or follow it
            // (Marble64). Inspect without consuming the next instruction.
            self.state.voice_speaker = if self.config.profile == crate::Profile::Marble65
                && let Some(name) = self
                    .script
                    .as_ref()
                    .and_then(|script| script.lines.get(self.state.cursor.line))
                    .and_then(|line| line.strip_prefix('>'))
            {
                self.state.caption(name)?
            } else {
                self.state.speaker.clone()
            };
            self.state.last_voice = Some(name.into());
            self.state.line_voice = Some(name.into());
        }
        let (dir, bus) = match channel {
            0 => ("bgm", PcmBus::Music),
            1 => ("voice", PcmBus::Voice),
            _ => ("se", PcmBus::Sfx),
        };
        let path = VfsPath::new(Mount::Asset, &format!("{dir}/{}", component(name)?))?;
        let start_frame = if channel == 0 {
            self.ui.resume_frame.take()
        } else {
            None
        };
        self.queue_sound(
            h,
            channel,
            path,
            AudioParameters {
                bus,
                gain: self.ui.prefs.gain(channel, &self.state.voice_speaker),
                start_frame,
                clamp_range: true,
                looping,
                ..Default::default()
            },
        )
    }
    fn transfer(&mut self, target: &str, call: bool) -> Result<()> {
        let arg = target
            .split_whitespace()
            .next()
            .context("missing script name")?;
        let (file, label) = arg
            .split_once(':')
            .map_or((arg, None), |(f, l)| (f, Some(l.to_owned())));
        let file = if let Some(index) = file.strip_prefix('$') {
            self.state
                .strings
                .get(index.parse::<usize>()?)
                .context("invalid string slot")?
        } else {
            file
        };
        let name = component(file)?;
        let path = if name.to_ascii_lowercase().ends_with(".s") {
            name.to_owned()
        } else {
            format!("{name}.S")
        };
        let new = Cursor {
            path,
            line: 0,
            label,
        };
        ensure!(
            !call || self.state.calls.len() < 18,
            "Marble call stack limit"
        );
        let old = std::mem::replace(&mut self.state.cursor, new);
        if call {
            self.state.calls.push(old)
        } else {
            self.state.calls.clear()
        }
        self.script = None;
        Ok(())
    }
    fn execute(&mut self, h: &mut dyn HostServices, line: &str) -> Result<Option<VmYield>> {
        let s = &mut self.state;
        match line.as_bytes().first().copied() {
            None => {
                if s.multiline && !s.text.is_empty() {
                    ensure!(s.text.len() < 16384, "text limit");
                    s.text.push('\n');
                }
                return Ok(None);
            }
            Some(b':' | b';' | b'}') => return Ok(None),
            Some(b'{') => {
                let script = self.script.as_ref().unwrap();
                s.cursor.line = if let Some(target) = line.strip_prefix("{:") {
                    script.group_end(s.cursor.line, target.split('(').next().unwrap())?
                } else {
                    script.branch(s.cursor.line, None)?
                };
                return Ok(None);
            }
            Some(b'!') => {
                s.vars.assign(&line[1..])?;
                self.records.changed = true;
                return Ok(None);
            }
            Some(b'@' | b'*') => (),
            Some(b'+' | b'=' | b'\\' | b'~') => {
                return Ok(Some(self.text_click(h.now_ms())));
            }
            Some(b'>') => {
                if s.vars.system[150] == 0 {
                    if !s.multiline {
                        s.text.clear();
                        s.dialogue.clear_page();
                    }
                    s.speaker = s.caption(&line[1..])?;
                    s.hidden = false;
                    self.dirty = true;
                }
                return Ok(None);
            }
            _ => return self.dialogue(h, line),
        }
        let (op, arg) = script::opcode(self.config.profile, line)?;
        match op {
            0 | 19 => {
                let (arg, fx) = graphic_args(self.config.profile, arg)?;
                self.transition = fx;
                s.portraits.clear();
                s.scroll = None;
                s.parts.clear();
                s.effect = Default::default();
                s.motion.reset();
                self.masks.reset();
                s.objects.visible.clear();
                ensure!(
                    s.seen.len() < 4000 || s.seen.contains(&arg.to_ascii_uppercase()),
                    "too many Marble gallery stems"
                );
                self.records.changed |= s.seen.insert(arg.to_ascii_uppercase());
                if arg.len() == 4 && arg.starts_with(['s', 'S']) {
                    s.image = None;
                    s.background = Some(color(arg)?);
                } else {
                    s.image = Some(format!("gra/{}", component(arg)?));
                }
                self.dirty = true;
                if op == 0 {
                    return Ok(Some(VmYield::BudgetExhausted));
                }
            }
            1 => {
                let number = arg.parse::<i32>()?;
                if number > 0 && number != s.music {
                    self.play(h, 0, &format!("M{number:02}"), true)?;
                } else if number <= 0 {
                    self.audio.stop(h, 0, number.unsigned_abs() as f32)?;
                }
                self.state.music = number.max(0);
            }
            2 => self.play(h, 1, arg, false)?,
            3 => {
                // 0043c0f4 only assigns the new PC for a nonnegative search result.
                match self.script.as_ref().unwrap().label(arg) {
                    Ok(target) => s.cursor.line = target,
                    Err(e) => {
                        let _ = h.append_log(self.id, &format!("Marble: {e}, go falls through"));
                    }
                }
            }
            4 => {
                let arg = arg.to_ascii_uppercase();
                let (effect, slot) = if let Some(n) = arg.strip_suffix('L') {
                    (n, Some(0))
                } else if let Some(n) = arg.strip_suffix('R') {
                    (n, Some(1))
                } else {
                    (arg.as_str(), None)
                };
                self.transition = transition(self.config.profile, effect)?;
                s.motion.portrait_change(&mut self.masks);
                if let Some(slot) = slot {
                    s.portraits.resize(2, None);
                    s.portraits[slot] = None;
                } else {
                    s.portraits.clear();
                }
                self.dirty = true;
                if self.transition.is_some() {
                    return Ok(Some(VmYield::BudgetExhausted));
                }
            }
            7 if !arg.is_empty() => {
                s.named_switch(self.script.as_ref().unwrap(), arg)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            5 | 7 => {
                ensure!(arg.is_empty(), "unexpected Marble select argument");
                s.branches(self.script.as_ref().unwrap(), op == 5)?;
                self.dirty = true;
                return Ok(Some(if s.menu.is_some() {
                    VmYield::WaitForInput
                } else {
                    VmYield::BudgetExhausted
                }));
            }
            6 => {
                self.companion(h, "MAP", sidecar::Action::Click(component(arg)?.to_owned()))?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            8 | 14 => {
                self.transfer(arg, op == 14)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            9 => {
                s.voice_wait = true;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            10 => {
                // 00423b38 parses up to four names and a trailing effect.
                let mut fields = arg.split(',').map(str::trim).collect::<Vec<_>>();
                if let Some(last) = fields
                    .last()
                    .filter(|n| n.as_bytes().first().is_some_and(u8::is_ascii_digit))
                {
                    self.transition = transition(self.config.profile, last)?;
                    fields.pop();
                }
                self.portrait_load(h, &fields)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            11 => {
                s.vars.assign(arg)?;
                self.records.changed = true;
            }
            12 => {
                let (condition, action) = arg.split_once(')').context("missing if terminator")?;
                if s.vars.condition(condition.trim_start_matches('('))? {
                    let action = action.trim_start();
                    if action.starts_with(['@', '*', '!']) {
                        ensure!(
                            action.len() < line.len() && line.len() <= 200,
                            "nested Marble if exceeds limit"
                        );
                        return self.execute(h, action);
                    }
                    if !action.starts_with(' ') && !action.is_empty() {
                        s.cursor.line = self.script.as_ref().unwrap().label(action)?;
                    }
                }
            }
            13 => {
                ensure!(s.parts.len() < 48, "Marble part layer limit");
                let image = s.sheets[0]
                    .as_ref()
                    .context("ptset without partsload")?
                    .clone();
                let mut fields = arg.split(',');
                let mut coords = [0; 6];
                for n in &mut coords {
                    *n = s.vars.eval(
                        fields
                            .next()
                            .context("missing Marble part coordinate")?
                            .trim(),
                    )?;
                }
                let part = Part { image, coords };
                ensure!(
                    fields.next().is_none() && part.valid(),
                    "invalid Marble part source rectangle"
                );
                s.parts.push(part);
                self.dirty = true;
            }
            15 => {
                if let Some(c) = s.calls.pop() {
                    s.cursor = c;
                    self.script = None;
                    return Ok(Some(VmYield::BudgetExhausted));
                }
                if self.replay.is_some() {
                    self.end_replay(h)?;
                    return Ok(Some(VmYield::BudgetExhausted));
                }
                s.halted = true;
            }
            16 => {
                let mode = arg.parse::<i32>()?;
                s.vars.system[37] = 0xffffff;
                if mode != s.vars.system[150] {
                    s.text.clear();
                    s.dialogue.clear_page();
                    s.vars.system[150] = i32::from(s.vars.system[150] == 0);
                    s.hidden = false;
                    self.dirty = true;
                }
                return Ok(Some(VmYield::BudgetExhausted));
            }
            17 | 32 => {
                self.open_slots(h, op == 32)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            18 => s.vars.game_init(),
            20 if s.vars.system[150] != 0 || !s.multiline => (),
            20 | 34 => {
                s.hidden = op == 20;
                self.dirty = true;
            }
            21 if arg == "5" => {
                self.companion(h, "ENDROLL", sidecar::Action::Roll(roll::Kind::End))?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            21 => {
                self.dirty = true;
                return Ok(Some(s.special(arg, h.now_ms())?));
            }
            22 => {
                // The x86 routine increments Clear, writes S100 and sets E999.
                // Keep its counter separate from rollback and save slots.
                let fs = h.storage(self.id)?;
                self.slots = Some(self.pool.spawn(move |cancel| {
                    cancel.check()?;
                    let count = read_clears(fs.as_ref())?.wrapping_add(1);
                    cancel.check()?;
                    fs.write_atomic(&clear_path()?, &count.to_le_bytes())?;
                    Ok(Receipt::Cleared(count))
                })?);
                return Ok(Some(VmYield::BudgetExhausted));
            }
            23 => {
                let mut names = arg
                    .split(',')
                    .map(|n| component(n.trim()).map(|n| format!("gra/{n}")));
                let first = names.next().context("missing part sheet")??;
                let second = names.next().transpose()?;
                ensure!(names.next().is_none(), "too many Marble partsload sheets");
                let fs = h.storage(self.id)?;
                self.loading = Some(self.pool.spawn(move |cancel| {
                    cancel.check()?;
                    let sheet = Image::read(fs.as_ref(), first)?;
                    cancel.check()?;
                    let secondary = second.map(|n| Image::read(fs.as_ref(), n)).transpose()?;
                    Ok(Prepared::Parts(sheet, secondary))
                })?);
                return Ok(Some(VmYield::BudgetExhausted));
            }
            24 | 43 => {
                self.modal(h, op, arg)?;
                return Ok(Some(if op == 43 {
                    VmYield::WaitForInput
                } else {
                    VmYield::BudgetExhausted
                }));
            }
            25 => {
                let n = arg.parse::<i32>()?;
                if (0..=80000).contains(&n) {
                    s.already_read = !s.marks.insert(n as u32);
                    self.records.changed |= !s.already_read;
                    if !s.already_read && self.ui.prefs.stop_unread {
                        s.dialogue.fast = false;
                        s.dialogue.ctrl = false;
                    }
                }
            }
            26 => {
                let (arg, fx) = graphic_args(self.config.profile, arg)?;
                self.transition = fx;
                if arg.starts_with(['S', 's']) {
                    s.background = Some(color(arg)?);
                    s.image = None;
                } else {
                    ensure!(
                        s.seen.len() < 4000 || s.seen.contains(&arg.to_ascii_uppercase()),
                        "too many Marble gallery stems"
                    );
                    self.records.changed |= s.seen.insert(arg.to_ascii_uppercase());
                    s.image = Some(format!("gra/{}", component(arg)?));
                }
                s.portraits.clear();
                s.scroll = None;
                s.parts.clear();
                s.effect = Default::default();
                s.motion.reset();
                self.masks.reset();
                s.objects.visible.clear();
                self.dirty = true;
                if self.transition.is_some() {
                    return Ok(Some(VmYield::BudgetExhausted));
                }
            }
            27 => {
                s.objects.fix();
                s.vars.system[23] = 0;
                self.dirty = true;
            }
            28 => {
                let ticks = arg.parse::<u32>()? / 30;
                if ticks == 0 {
                    s.click = true;
                    return Ok(Some(VmYield::WaitForInput));
                }
                s.deadline = h.now_ms().saturating_add(u64::from(ticks) * 30);
                return Ok(Some(VmYield::WaitUntil(s.deadline)));
            }
            29 | 56 => {
                let (name, group) = if op == 29 {
                    ("SELTREE", Some(arg.parse::<u8>()?))
                } else {
                    ensure!(arg.is_empty(), "unexpected Marble replay argument");
                    ("SYS_FLASHBAK", None)
                };
                self.companion(h, name, sidecar::Action::Catalogue(group))?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            30 => {
                let slot = arg
                    .get(..1)
                    .context("missing string slot")?
                    .parse::<usize>()?;
                let value = arg.get(2..).context("missing string value")?;
                ensure!(
                    encoding_rs::SHIFT_JIS.encode(value).0.len() < 64,
                    "string exceeds native slot"
                );
                s.strings[slot] = value.to_owned();
            }
            31 | 44 | 64 => {
                // 00429258 direct, 00424dbc overlay, Marble65 00441f25 wipe.
                // The wipe mask and overlay use distinct image buffers.
                let mut fields = arg.split([',', ' ']).filter(|f| !f.is_empty());
                let name = component(fields.next().context("missing Marble image")?)?;
                let mut at = [0, 0];
                let mut deadline = 0;
                if op == 31 {
                    ensure!(s.parts.len() < 48, "Marble part layer limit");
                    let ms = fields.next().unwrap_or("0").parse::<u32>()?;
                    deadline = h.now_ms().saturating_add(ms.into());
                    for v in &mut at {
                        *v = fields.next().unwrap_or("0").parse()?;
                    }
                }
                if op == 44 {
                    self.transition =
                        transition(self.config.profile, fields.next().unwrap_or("0"))?;
                    for id in [21, 22] {
                        if let Some(raw) = fields.next() {
                            s.vars.system[id] = raw.parse()?;
                        }
                    }
                    ensure!(fields.next().is_none(), "extra Marble overlay arguments");
                    s.multiline = false;
                    if name.eq_ignore_ascii_case("OFF") {
                        s.vars.system[35] = 0;
                        self.dirty = true;
                        return Ok(Some(VmYield::BudgetExhausted));
                    }
                }
                ensure!(
                    fields.next().is_none(),
                    "unsupported Marble image parameters"
                );
                let fs = h.storage(self.id)?;
                let path = format!("gra/{name}");
                self.loading = Some(self.pool.spawn(move |cancel| {
                    cancel.check()?;
                    let image = Image::read(fs.as_ref(), path)?;
                    Ok(match op {
                        31 => Prepared::Direct(image, at, deadline),
                        44 => Prepared::Overlay(image),
                        _ => Prepared::Wipe(image),
                    })
                })?);
                return Ok(Some(VmYield::BudgetExhausted));
            }
            33 => {
                s.vars.system[60] = 0;
                s.vars.system[61] = 0;
                s.vars.system[26] = 0;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            35 => {
                ensure!(
                    encoding_rs::SHIFT_JIS.encode(arg).0.len() <= 63,
                    "Marble title exceeds native limit"
                );
                s.title = arg.to_owned();
            }
            36 => {
                let line = s
                    .cursor
                    .line
                    .checked_sub(1)
                    .context("backto outside script")?;
                s.vars.system[10] = *self
                    .script
                    .as_ref()
                    .unwrap()
                    .offsets
                    .get(line)
                    .context("backto cursor out of range")?
                    as i32;
            }
            37 => {
                let label = if self.config.profile == crate::Profile::Marble64 {
                    Some(component(arg)?.to_owned())
                } else {
                    None
                };
                self.companion(h, "MAPCTRL", sidecar::Action::Board(label))?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            38 => {
                s.bg_anim(arg, h.now_ms())?;
                self.dirty = true;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            59 => {
                self.companion(
                    h,
                    "EFFECT",
                    sidecar::Action::Effect(component(arg)?.to_owned()),
                )?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            39 | 54 => {
                let (name, kind) = if op == 39 {
                    (arg, roll::Kind::Roll)
                } else if self.config.profile == crate::Profile::Marble64 {
                    (arg, roll::Kind::Scrolling)
                } else {
                    ensure!(arg.is_empty(), "unexpected Marble65 sroll argument");
                    ("SROLL", roll::Kind::Fixed)
                };
                self.companion(h, name, sidecar::Action::Roll(kind))?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            40 => {
                self.anim(h, arg)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            41 => {
                let mut shake = Shake::parse(arg)?;
                if shake.amplitude > 0 && !(self.ui.prefs.suppress && s.dialogue.skipping()) {
                    shake.sample(&mut s.vars);
                    s.deadline = h.now_ms().saturating_add(u64::from(shake.ms));
                    s.shake = Some(shake);
                    self.dirty = true;
                    return Ok(Some(VmYield::WaitUntil(s.deadline)));
                }
                return Ok(Some(VmYield::BudgetExhausted));
            }
            42 => {
                let which = if arg.is_empty() {
                    s.vars.system[6]
                } else {
                    s.vars.eval(arg)?
                };
                if which >= 0 {
                    s.cursor.line = self
                        .script
                        .as_ref()
                        .unwrap()
                        .branch(s.cursor.line, Some(which as usize))?;
                }
            }
            45 | 58 => {
                self.gallery(h, (op == 45).then_some(arg))?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            46 | 47 => self.play(h, 2, arg, op == 47)?,
            48 => self.audio.stop(h, 2, 0.)?,
            49 => s.halted = true,
            50 => s.vars.record(),
            51 => {
                s.text.clear();
                s.dialogue.sizes.clear();
                s.multiline = arg.parse::<i32>()? != 0;
                self.dirty = true;
            }
            53 => match s.objects.command(&mut s.vars, arg, self.config.profile)? {
                Change::Unchanged => (),
                Change::Draw(ms) => {
                    self.dirty = true;
                    if ms != 0 {
                        s.deadline = h.now_ms().saturating_add(u64::from(ms));
                        return Ok(Some(VmYield::WaitUntil(s.deadline)));
                    }
                }
                Change::Show(base) => {
                    if let Some(stem) = base {
                        s.image = Some(format!("gra/{stem}"));
                        s.portraits.clear();
                        s.scroll = None;
                        s.parts.clear();
                        s.motion.reset();
                        self.masks.reset();
                    }
                    self.dirty = true;
                    return Ok(Some(VmYield::BudgetExhausted));
                }
                Change::Load(slot, name) => {
                    let fs = h.storage(self.id)?;
                    self.loading = Some(self.pool.spawn(move |cancel| {
                        cancel.check()?;
                        Ok(Prepared::Object(slot, Image::read(fs.as_ref(), name)?))
                    })?);
                    return Ok(Some(VmYield::BudgetExhausted));
                }
            },
            55 => {
                let mut fields = arg.split(',').map(str::trim);
                let name = component(fields.next().context("missing scroll image")?)?;
                let dir = fields
                    .next()
                    .context("missing scroll direction")?
                    .parse::<u8>()?;
                let ms = fields
                    .next()
                    .context("missing scroll delay")?
                    .parse::<u32>()?;
                // 00429620 / 004298a0 dispatch the transition before scrolling.
                self.transition = transition(
                    self.config.profile,
                    fields.next().context("missing scroll transition")?,
                )?;
                ensure!(
                    dir <= 3 && ms > 0 && fields.next().is_none(),
                    "invalid Marble scroll parameters"
                );
                let path = format!("gra/{name}");
                let fs = h.storage(self.id)?;
                self.loading = Some(self.pool.spawn(move |cancel| {
                    cancel.check()?;
                    Ok(Prepared::Scroll(Image::read(fs.as_ref(), path)?, dir, ms))
                })?);
                return Ok(Some(VmYield::BudgetExhausted));
            }
            // chgprm returns immediately in both shipping dispatches
            // (0044dd74 and 00450e3c). No writes or operands.
            57 => return Ok(Some(VmYield::BudgetExhausted)),
            // EXIT (0043f055 / 00441d83) and VEND both return from
            // the active viewer. Only EXITGAME closes the application.
            52 | 60 => {
                self.end_replay(h)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            61 => {
                self.manpu(h, arg)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            63 => {
                self.efxanim(h, arg)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            62 if !arg.eq_ignore_ascii_case("INIT") => {
                self.move_portraits(h, arg)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            62 if arg.eq_ignore_ascii_case("INIT") => {
                s.vars.sprite_init();
                return Ok(Some(VmYield::BudgetExhausted));
            }
            _ => bail!(
                "unsupported Marble command {op} ({})",
                script::prefix(self.config.profile, op).unwrap().trim()
            ),
        }
        Ok(None)
    }
    fn tick(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        if let Some(e) = self.audio.poll(h)?.first() {
            bail!("Marble audio {e:?}")
        }
        if let Some(task) = &mut self.sound {
            let Some(request) = task.poll_owner()? else {
                return Ok(VmYield::BudgetExhausted);
            };
            self.sound = None;
            self.audio.begin(h, request)?;
        }
        if self.state.progress_loaded && !self.ui.initialized && self.script.is_none() {
            self.load(h)?;
            return Ok(VmYield::BudgetExhausted);
        }
        if !self.skin.poll(h, self.id)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(status) = self.bg_tick(h.now_ms()) {
            return Ok(status);
        }
        if self.ui.prefs.suppress
            && self.state.dialogue.skipping()
            && self.state.effects.take().is_some()
        {
            self.dirty = true;
        }
        if let Some(effect) = &mut self.state.effects {
            self.dirty = true;
            if let Some(end) = effect.advance(h.now_ms()) {
                return Ok(VmYield::WaitUntil(end));
            }
            self.state.effects = None;
        }
        let mut input = input;
        if self.ui.prefs.swap {
            let swap = |bits: u64| {
                let clear = bits & !(buttons::CTRL | buttons::SHIFT);
                clear
                    | if bits & buttons::CTRL != 0 {
                        buttons::SHIFT
                    } else {
                        0
                    }
                    | if bits & buttons::SHIFT != 0 {
                        buttons::CTRL
                    } else {
                        0
                    }
            };
            input.buttons_down = swap(input.buttons_down);
            input.buttons_pressed = swap(input.buttons_pressed);
        }
        if self.records.editing.is_none() && !matches!(self.modal, Some(modal::Modal::Names { .. }))
        {
            if let Ok(obs) = h.input_sources(self.id)
                && obs.client == self.id
                && obs.sources.extended_keys & crysirror_core::service::extended_keys::KEY_X != 0
            {
                input.buttons_down |= buttons::MOUSE_RIGHT;
            }
            if input.buttons_pressed & buttons::KEY_Z != 0 {
                input.buttons_pressed |= buttons::ENTER;
            }
            if input.buttons_down & buttons::KEY_Z != 0 {
                input.buttons_down |= buttons::ENTER;
            }
        }
        if self.modal.is_some() {
            return self.modal_tick(h, input);
        }
        if self.records.refresh {
            self.records.refresh = false;
            if let Some(Menu::Slots { save, page, .. }) = self.state.menu {
                self.ui.slot_focus =
                    Some(page * 10 + self.state.selected.min(records::rows(save, page) - 1));
                self.open_slots(h, save)?;
                return Ok(VmYield::BudgetExhausted);
            }
        }
        if self.poll_date(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(job) = &mut self.slots {
            let Some(result) = job.poll_owner()? else {
                return Ok(VmYield::BudgetExhausted);
            };
            self.slots = None;
            match result {
                Receipt::Saved => {
                    if self.skin.active() {
                        self.notice("セーブしました", h.now_ms())
                    }
                }
                Receipt::Script(action, script) => {
                    self.apply_companion(action, script, h.now_ms())?
                }
                Receipt::Viewer(v) => {
                    self.open_viewer(h, v)?;
                    return Ok(if self.sound.is_some() {
                        VmYield::BudgetExhausted
                    } else {
                        VmYield::WaitForInput
                    });
                }
                Receipt::Gallery { mut names, unlock } => {
                    if unlock {
                        self.records.changed = true;
                        self.state
                            .seen
                            .extend(names.into_iter().map(|s| s.to_ascii_uppercase()));
                        ensure!(
                            self.state.seen.len() <= 4000,
                            "too many Marble gallery stems"
                        );
                    } else {
                        names.retain(|s| self.state.seen.contains(&s.to_ascii_uppercase()));
                        self.modal = Some(modal::Modal::Gallery {
                            images: names,
                            index: 0,
                        });
                        self.dirty = true;
                        return Ok(VmYield::WaitForInput);
                    }
                }
                Receipt::Cleared(count) => self.state.clears(count)?,
                Receipt::Slots(save, page, info) => {
                    self.records.info = *info;
                    self.state.selected = self.ui.slot_focus.take().unwrap_or(0) % 10;
                    self.state.menu = Some(Menu::Slots {
                        save,
                        page,
                        occupied: std::array::from_fn(|i| self.records.info[i].is_some()),
                    });
                    self.dirty = true;
                }
                Receipt::Refresh(save, i) => {
                    self.ui.slot_focus = Some(i);
                    self.open_slots(h, save)?;
                    return Ok(VmYield::BudgetExhausted);
                }
                Receipt::Empty => {
                    self.notice("クイックセーブがありません", h.now_ms());
                }
                Receipt::Loaded(data) => {
                    self.resume_point(h, &data, input.buttons_down)?;
                    self.ui.history.clear();
                    self.ui.current = 0;
                    self.ui.checkpoint = self.state.click;
                    return Ok(VmYield::BudgetExhausted);
                }
            }
            if !self.prepare_palette(h)? {
                return Ok(VmYield::BudgetExhausted);
            }
            return Ok(
                if let Some(Menu::Map {
                    timeout: Some((end, _)),
                    ..
                }) = &self.state.menu
                {
                    VmYield::WaitUntil(*end)
                } else if self.state.menu.is_some() {
                    VmYield::WaitForInput
                } else {
                    VmYield::BudgetExhausted
                },
            );
        }
        let s = &mut self.state;
        if let Some(job) = &mut self.loading {
            let Some(prepared) = job.poll_owner()? else {
                return Ok(VmYield::BudgetExhausted);
            };
            match prepared {
                Prepared::Parts(sheet, second) => {
                    s.vars.system[15] = i32::from(second.is_some());
                    s.sheets = [Some(sheet), second];
                }
                Prepared::Overlay(image) => {
                    s.vars.system[35] = 1;
                    s.overlay = Some(image);
                    self.dirty = true;
                }
                Prepared::Wipe(image) => s.wipe = Some(image),
                Prepared::Scroll(image, dir, ms) => {
                    let scroll = special::Scroll {
                        image,
                        dir,
                        ms,
                        pos: 0,
                    };
                    ensure!(
                        scroll.valid(),
                        "Marble scroll image is smaller than viewport"
                    );
                    s.background = None;
                    s.image = None;
                    s.portraits.clear();
                    s.objects.visible.clear();
                    s.parts.clear();
                    s.effect = Default::default();
                    s.motion.reset();
                    self.masks.reset();
                    s.deadline = h.now_ms().saturating_add(u64::from(ms));
                    s.scroll = Some(scroll);
                    self.dirty = true;
                }
                Prepared::Direct(image, [x, y], deadline) => {
                    s.sheets[0] = Some(image.clone());
                    let [w, h] = image.size;
                    s.parts.push(Part {
                        image,
                        coords: [0, 0, w, h, x, y],
                    });
                    s.deadline = deadline;
                    self.dirty = true;
                }
                Prepared::Object(slot, image) => s.objects.loaded(slot, image),
                Prepared::Manpu(image) => self.begin_manpu(image, h)?,
                Prepared::Efx(images, ms) => self.begin_frames(images, ms),
                Prepared::Portraits(images, missing) => {
                    for name in missing {
                        let _ = h.append_log(
                            self.id,
                            &format!("Marble: missing portrait {name}, slot unchanged"),
                        );
                    }
                    s.motion.portrait_change(&mut self.masks);
                    s.motion
                        .portraits_ready(h.now_ms(), &mut s.deadline, &mut s.vars);
                    s.portraits = images;
                    self.dirty = true;
                }
            }
            self.loading = None;
            return Ok(VmYield::BudgetExhausted);
        }
        if !self.prepare_palette(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(y) = self.motion_tick(h)? {
            return Ok(y);
        }
        let s = &mut self.state;
        let mut edges = input.buttons_pressed | (input.buttons_down & !s.down);

        s.down = input.buttons_down;
        if self.roll.is_some() {
            return self.roll_tick(h, edges);
        }
        if self.anim.active() {
            return self.anim_tick(h, edges);
        }
        if s.halted {
            return Ok(VmYield::Halted);
        }
        if s.voice_wait {
            if self.audio.is_pending(1) || h.audio_playing(self.id, 1)? {
                return Ok(VmYield::BudgetExhausted);
            }
            s.voice_wait = false;
        }
        if self.slot_controls(h, input, &mut edges)? {
            return Ok(if self.slots.is_some() {
                VmYield::BudgetExhausted
            } else {
                VmYield::WaitForInput
            });
        }
        if let Some(y) = self.interface_tick(h, input, edges)? {
            return Ok(y);
        }
        let s = &mut self.state;
        let advance = edges & (buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE) != 0;
        if s.menu.is_none() {
            s.dialogue
                .input(self.config.profile, input.buttons_down, edges);
            if self.ui.prefs.stop_unread && !s.already_read {
                s.dialogue.fast = false;
                s.dialogue.ctrl = false;
            }
        }
        if s.click && s.menu.is_none() {
            s.dialogue
                .arm_auto(self.config.profile, &s.text, h.now_ms());
            if !advance && !s.dialogue.skipping() {
                if let Some(end) = s.dialogue.auto_until {
                    if h.now_ms() < end {
                        return Ok(VmYield::WaitUntil(end));
                    }
                    if self.audio.is_pending(1) || h.audio_playing(self.id, 1)? {
                        return Ok(VmYield::BudgetExhausted);
                    }
                } else {
                    return Ok(VmYield::WaitForInput);
                }
            }
            if advance && !self.ui.prefs.keep_voice && s.line_voice.is_some() {
                self.audio.stop(h, 1, 0.)?
            }
            s.line_voice = None;
            s.click = false;
            s.dialogue.auto_until = None;
            if s.dialogue.retain {
                s.dialogue.retain = false;
            } else {
                s.text.clear();
                s.speaker.clear();
                s.dialogue.clear_page();
            }
            self.dirty = true;
        }
        if let Some(glyph) = s.dialogue.timer
            && s.menu.is_none()
        {
            if glyph && advance {
                s.dialogue.reveal = true;
            }
            if s.dialogue.skipping() || (glyph && s.dialogue.reveal) {
                s.deadline = 0;
            }
            if h.now_ms() >= s.deadline {
                s.dialogue.timer = None;
            }
        }
        if let Some(scroll) = &mut s.scroll {
            let skip = self.ui.prefs.suppress && s.dialogue.skipping()
                || edges & (buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE) != 0;
            self.dirty |= scroll.advance(h.now_ms(), &mut s.deadline, skip);
        }
        if h.now_ms() < s.deadline {
            return Ok(VmYield::WaitUntil(s.deadline));
        }
        if s.effect.animated() {
            self.dirty = true;
            let steps = h.now_ms().saturating_sub(s.deadline) / 20 + 1;
            if s.effect.advance(steps) {
                s.deadline = s.deadline.saturating_add(steps * 20);
                return Ok(VmYield::WaitUntil(s.deadline));
            }
        }
        if let Some(mut shake) = s.shake.take() {
            self.dirty = true;
            let ms = u64::from(shake.ms);
            let steps = (h.now_ms().saturating_sub(s.deadline) / ms).saturating_add(1);
            if steps <= ((shake.amplitude - 1) / 2) as u64 {
                shake.amplitude -= (steps * 2) as i32;
                shake.sample(&mut s.vars);
                s.deadline = s.deadline.saturating_add(steps * ms);
                s.shake = Some(shake);
                return Ok(VmYield::WaitUntil(s.deadline));
            }
        }
        let slot_panel = matches!(s.menu, Some(Menu::Slots { .. }));
        if let Some(result) = self.select(h, input, edges)? {
            return Ok(result);
        }
        if self.state.click || slot_panel && self.state.dialogue.timer.is_some() {
            return Ok(VmYield::BudgetExhausted);
        }
        if self.script.is_none() {
            self.load(h)?;
            return Ok(VmYield::BudgetExhausted);
        }
        if !self.state.dialogue.tail.is_empty() {
            let text = std::mem::take(&mut self.state.dialogue.tail);
            if let Some(y) = self.dialogue(h, &text)? {
                return Ok(y);
            }
        }
        for _ in 0..budget {
            let index = self.state.cursor.line;
            let Some(line) = self.script.as_ref().unwrap().lines.get(index).cloned() else {
                self.state.halted = true;
                break;
            };
            self.state.cursor.line += 1;
            let result = self
                .execute(h, &line)
                .with_context(|| format!("{} line {}", self.state.cursor.path, index + 1))?;
            if let Some(y) = result {
                return Ok(y);
            }
            if self.sound.is_some() {
                return Ok(VmYield::BudgetExhausted);
            }
            if self.state.halted {
                break;
            }
        }
        Ok(if self.state.halted {
            VmYield::Halted
        } else {
            VmYield::BudgetExhausted
        })
    }
}
impl VmAdapter for Player {
    fn engine_id(&self) -> &'static str {
        "marble"
    }
    fn snapshot_schema(&self) -> u32 {
        1
    }
    fn preparation_pending(&self) -> bool {
        self.skin.deferred.is_some()
            || !self.state.halted
                && ((self.state.progress_loaded && !self.ui.initialized && self.script.is_none())
                    || (self.script.is_none()
                        && self.modal.is_none()
                        && !self.state.click
                        && self.state.menu.is_none())
                    || self.masks.pending()
                    || self.skin.pending()
                    || self.palette.pending()
                    || self.anim.loading()
                    || self.sound.is_some()
                    || self.loading.is_some()
                    || self.records.date.is_some()
                    || self.slots.is_some())
    }
    fn step(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> crysirror_core::Result<VmYield> {
        let status = match self.skin.deferred.take() {
            Some(status) => Ok(status),
            None => self.tick(h, input, budget),
        };
        let result = status.and_then(|y| {
            if self.dirty && !self.skin.prepare_objects(h, self.id, &self.state)? {
                self.skin.deferred = Some(y);
                return Ok(VmYield::BudgetExhausted);
            }
            self.remember(h);
            self.sync_progress(h)?;
            self.present(h)?;
            self.masks.release(h, self.id)?;
            self.skin.release_objects(h, self.id, &self.state)?;
            let y = self.wake_background(h.now_ms(), y);
            Ok(self.wake_ui(y))
        });
        if result.is_err() || matches!(result, Ok(VmYield::Halted)) {
            if let Some((handle, _)) = self.records.editing.take() {
                h.release_text_input_session(self.id, handle)?;
            }
            self.close_modal(h)
                .map_err(|err| Error::Io(err.to_string()))?;
            self.audio.shutdown(h)?;
        }
        result.map_err(|e| Error::Io(format!("Marble {e:#}")))
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        if self.skin.deferred.is_some()
            || self.modal.is_some()
            || self.records.editing.is_some()
            || self.anim.active()
            || self.roll.is_some()
            || self.replay.is_some()
        {
            return Err(Error::Unsupported("Marble modal session in progress"));
        }
        if self.sound.is_some()
            || self.loading.is_some()
            || self.masks.pending()
            || self.records.date.is_some()
            || self.slots.is_some()
        {
            return Err(Error::Unsupported("Marble storage transaction in flight"));
        }
        let data = serde_json::to_vec(&(&self.config, &self.state))
            .map_err(|e| Error::Io(e.to_string()))?;
        if data.len() > 2 << 20 {
            return Err(Error::Limit("Marble snapshot"));
        }
        Ok(data)
    }
    fn restore(&mut self, bytes: &[u8]) -> crysirror_core::Result<()> {
        if self.skin.deferred.is_some()
            || self.modal.is_some()
            || self.records.editing.is_some()
            || self.anim.active()
            || self.roll.is_some()
            || self.replay.is_some()
        {
            return Err(Error::Unsupported("Marble modal session in progress"));
        }
        if bytes.len() > 2 << 20 {
            return Err(Error::Limit("Marble snapshot"));
        }
        let (config, state): (Config, State) =
            serde_json::from_slice(bytes).map_err(|e| Error::Io(e.to_string()))?;
        if config.entry != self.config.entry
            || config.profile != self.config.profile
            || state.calls.len() > 18
            || state
                .menu
                .as_ref()
                .is_some_and(|m| !m.valid(state.selected))
            || state.speaker.len() > 6144
            || state.voice_speaker.len() > 6144
            || state
                .strings
                .iter()
                .chain(&state.default_names)
                .any(|v| v.len() >= 192)
            || state
                .last_voice
                .iter()
                .chain(&state.line_voice)
                .any(|n| component(n).is_err())
            || state.details.comment.chars().count() > 15
            || state.details.title.len() > 192
            || state.details.date.len() > 48
            || !state.vars.valid()
            || !state.objects.valid()
            || !state.motion.valid()
            || state.bg_anim.as_ref().is_some_and(|bg| !bg.valid())
            || state.effects.as_ref().is_some_and(|fx| !fx.valid())
            || !state.effect.valid()
            || state.scroll.as_ref().is_some_and(|scroll| !scroll.valid())
            || state
                .shake
                .as_ref()
                .is_some_and(|v| v.ms == 0 || v.amplitude <= 0 || v.mode > 2)
            || !state
                .overlay
                .iter()
                .chain(state.wipe.iter())
                .all(Image::valid)
            || state.parts.len() > 48
            || !state.parts.iter().all(Part::valid)
            || !state.sheets.iter().flatten().all(Image::valid)
            || state.portraits.len() > 4
            || !state.portraits.iter().flatten().all(Image::valid)
            || state
                .image
                .as_deref()
                .is_some_and(|p| !p.strip_prefix("gra/").is_some_and(|n| component(n).is_ok()))
            || state.visited.len() > 2000
            || state.visited.iter().any(|name| component(name).is_err())
            || state.seen.len() > 4000
            || state.seen.iter().any(|name| component(name).is_err())
            || state.marks.last().is_some_and(|n| *n > 80000)
            || state
                .calls
                .iter()
                .chain(std::iter::once(&state.cursor))
                .any(|c| {
                    component(&c.path).is_err()
                        || !c.path.to_ascii_lowercase().ends_with(".s")
                        || c.line > 65536
                })
            || !state.dialogue.valid(&state.text)
            || state.dialogue.tail.len() > 6144
            || state.text.len() > 16384
        {
            return Err(Error::Io("incompatible Marble snapshot".into()));
        }
        if self.records.date.is_some() || self.slots.is_some() {
            return Err(Error::Unsupported("Marble slot transaction in flight"));
        }
        if let Some(task) = self.pending.take() {
            task.cancel();
        }
        if let Some(task) = self.loading.take() {
            task.cancel();
        }
        self.script = None;
        self.masks.reset();
        self.transition = None;
        self.sound = None;
        self.palette = Default::default();
        self.pointer_missed = false;
        self.hover = [-1; 2];
        self.ui.panel = None;
        self.ui.hidden = false;
        self.ui.hover = None;
        self.ui.current = 0;
        self.ui.history.clear();
        self.ui.checkpoint = state.click;
        self.records.delete = false;
        self.records.overwrite = false;
        self.records.refresh = matches!(state.menu, Some(Menu::Slots { .. }));
        self.state = state;
        if let Some(g) = &self.records.global {
            g.merge(&mut self.state);
        }
        self.dirty = true;
        Ok(())
    }
    fn diagnostics(&self) -> Vec<u8> {
        json!({"script":self.state.cursor.path,"line":self.state.cursor.line+1,"title":self.state.title,"depth":self.state.calls.len(),"read":self.state.already_read}).to_string().into_bytes()
    }
}

#[cfg(test)]
mod tests;
