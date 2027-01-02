// SPDX-License-Identifier: MPL-2.0
//! Message-window policies, history and scripted system controls. The scene
//! owns paint, text layout and button hit-testing.
use super::*;
use crate::dispatch::{CONFIRM, submit};
use Operand::{Bool, Int, Object};
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
const LOG: u32 = 0x7600;
const CURSOR: u32 = 0x7400;
const LIMIT: usize = 256 << 10;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    window: u32,
    text: String,
    voice: Option<String>,
}
impl Entry {
    fn bytes(&self) -> usize {
        self.text.len() + self.voice.as_ref().map_or(0, String::len)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Cursor {
    atlas: u32,
    rect: [u32; 6],
    frames: u32,
    ms: u32,
}
impl Cursor {
    fn validate(&self) -> Result<()> {
        let [_, _, x, _, w, h] = self.rect;
        ensure!(
            (1..=256).contains(&self.frames)
                && self.ms > 0
                && w > 0
                && h > 0
                && w.checked_mul(self.frames)
                    .and_then(|n| x.checked_add(n))
                    .is_some(),
            "invalid SNX cursor"
        );
        Ok(())
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Dialogue {
    pub(super) hidden: bool,
    right_click: bool,
    auto: bool,
    skip: bool,
    read: bool,
    since: u64,
    #[serde(default)]
    playing: Option<u32>,
    voices: BTreeMap<u32, String>,
    history: VecDeque<Entry>,
    position: Option<usize>,
    history_window: Option<(u32, u32)>,
    history_voice: Option<[u32; 5]>,
    history_locked: bool,
    cursors: BTreeMap<u32, Cursor>,
    enabled: [bool; 3],
    shown: Option<(u32, u32)>,
}
impl Dialogue {
    pub(super) fn validate(&self) -> Result<()> {
        ensure!(
            self.history.len() <= 500
                && self.history.iter().map(Entry::bytes).sum::<usize>() <= LIMIT
                && self.position.is_none_or(|i| i < self.history.len()),
            "invalid SNX history"
        );
        ensure!(
            self.voices.len() <= 128 && self.voices.values().all(|v| v.len() <= 1024),
            "invalid SNX dialogue voice"
        );
        for (&i, c) in &self.cursors {
            ensure!(i < 3, "invalid SNX cursor index");
            c.validate()?;
        }
        if let Some((i, f)) = self.shown {
            ensure!(
                self.cursors.get(&i).is_some_and(|c| f < c.frames),
                "invalid SNX cursor frame"
            );
        }
        Ok(())
    }
    pub(super) fn line(
        &mut self,
        window: u32,
        _id: u32,
        text: &str,
        voice: Option<&str>,
        history: bool,
        read: bool,
        now: u64,
    ) {
        if let Some(v) = voice {
            self.voices.insert(window, v.into());
        }
        if history {
            let entry = Entry {
                window,
                text: text.into(),
                voice: voice.map(str::to_owned),
            };
            let mut size = self.history.iter().map(Entry::bytes).sum::<usize>() + entry.bytes();
            self.history.push_back(entry);
            while self.history.len() > 500 || size > LIMIT {
                size -= self.history.pop_front().unwrap().bytes();
            }
        }
        self.playing = voice.map(|_| window);
        self.read = read;
        self.since = now;
    }
    pub(super) fn reset(&mut self) {
        self.history.clear();
        self.position = None;
        self.voices.clear();
        self.shown = None;
        self.playing = None;
        self.auto = false;
        self.skip = false;
        self.hidden = false;
    }
    pub(super) fn clear(&self, layers: &mut Vec<Value>) {
        if self.shown.is_some() {
            layers.push(json!({"op":"remove","id":CURSOR}));
        }
        self.clear_history(layers);
    }
    fn clear_history(&self, layers: &mut Vec<Value>) {
        if let Some(i) = self.position {
            layers.push(json!({"op":"remove","id":LOG}));
            layers.push(json!({"op":"remove","id":LOG+1}));
            if self.history[i].voice.is_some() && self.history_voice.is_some() {
                layers.push(json!({"op":"remove","id":LOG+2}));
            }
        }
    }
    pub(super) fn clear_cursor(&mut self) {
        self.shown = None;
    }
    pub(super) fn in_history(&self) -> bool {
        self.position.is_some()
    }
    fn cursor(&self) -> Option<(u32, &Cursor)> {
        let i = if self.auto { 2 } else { 0 };
        (self.enabled[i] && !self.hidden).then_some(())?;
        Some((i as u32, self.cursors.get(&(i as u32))?))
    }
}

impl State {
    fn message_visibility(&self, hide: bool) -> Vec<Value> {
        let mut layers = self.graphics.message_visibility(hide);
        layers.extend(self.text_slots.visibility(!hide));
        if self.text_visible {
            layers.push(json!({"op":"set_visible","id":1,"visible":!hide}));
        }
        layers
    }
}

impl Vm {
    fn hide_dialogue(&mut self, h: &mut dyn HostServices, hide: bool) -> Result<()> {
        let s = &mut self.state;
        let mut layers = s.message_visibility(hide);
        let mut ui = Vec::new();
        if hide {
            s.hud.clear(&mut layers, &mut ui);
        } else {
            s.hud
                .restore(&s.graphics, self.config.canvas, &mut layers, &mut ui)?;
        }
        if !layers.is_empty() || !ui.is_empty() {
            submit(h, self.id, json!({"layers":layers,"ui":ui}))?;
        }
        s.dialogue.hidden = hide;
        s.graphics.set_hidden(hide);
        Ok(())
    }
    fn replay_voice(&mut self, h: &mut dyn HostServices, window: u32, name: &str) -> Result<()> {
        let channel = self.state.text_slots.voice_channel(window);
        self.playback(h, channel, VfsPath::new(Mount::Asset, name)?, false, true)?;
        Ok(())
    }
    pub(super) fn show_history(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let d = &self.state.dialogue;
        let i = d.position.context("SNX history not open")?;
        let (window, atlas) = d.history_window.context("SNX history not configured")?;
        let (_, [w, height]) = self
            .state
            .graphics
            .atlas(atlas)
            .context("missing SNX history image")?;
        let entry = &d.history[i];
        let mut bg = self
            .state
            .graphics
            .sprite(atlas, [0, 0, 0, 0, w, height], LOG, None, false, false)?
            .0;
        bg["layer"]["order"] = json!([1, LOG]);
        let mut layers = self.state.message_visibility(true);
        layers.extend([
            bg,
            self.state
                .text_slots
                .history(h, self.id, window, LOG + 1, &entry.text)?,
        ]);
        if entry.voice.is_some()
            && let Some([a, x, y, w, height]) = d.history_voice
        {
            layers.push(
                self.state
                    .graphics
                    .sprite(a, [0, 0, x, y, w, height], LOG + 2, None, false, false)?
                    .0,
            );
        }
        submit(h, self.id, json!({"layers":layers}))
    }
    fn scroll_history(&mut self, h: &mut dyn HostServices, older: bool) -> Result<()> {
        let d = &mut self.state.dialogue;
        let i = d.position.context("SNX history not open")?;
        let next = if older {
            i.saturating_sub(1)
        } else {
            (i + 1).min(d.history.len() - 1)
        };
        if next != i {
            let mut layers = vec![];
            d.clear_history(&mut layers);
            submit(h, self.id, json!({"layers":layers}))?;
            d.position = Some(next);
            self.show_history(h)?;
        }
        Ok(())
    }
    pub(super) fn dialogue_call(&mut self, h: &mut dyn HostServices, op: u32) -> Result<()> {
        let d = &mut self.state.dialogue;
        match (op, self.state.stack.as_slice()) {
            (60, []) => {
                let next = !d.hidden;
                self.hide_dialogue(h, next)?;
            }
            (73, [Bool(b)]) => d.right_click = *b,
            (76, []) => {
                d.skip = !d.skip;
                d.auto = false;
            }
            (80, [window, image]) => d.history_window = Some((window.int()?, image.int()?)),
            (81, [a, x, y, w, height]) => {
                d.history_voice = Some([a.int()?, x.int()?, y.int()?, w.int()?, height.int()?])
            }
            (82, []) => {
                d.auto = false;
                d.skip = false;
                if !d.history.is_empty() {
                    d.position = Some(d.history.len() - 1);
                    self.show_history(h)?;
                    self.state.wait = Wait::Backlog;
                }
            }
            (83 | 84, []) => self.scroll_history(h, op == 83)?,
            (86, [Bool(locked)]) => d.history_locked = *locked,
            (89, [Int(i @ 0..=2), Bool(on)]) => d.enabled[*i as usize] = *on,
            (90, [Int(i @ 0..=2), a, x, y, sx, sy, w, height, frames, ms]) => {
                let cursor = Cursor {
                    atlas: a.int()?,
                    rect: [
                        x.int()?,
                        y.int()?,
                        sx.int()?,
                        sy.int()?,
                        w.int()?,
                        height.int()?,
                    ],
                    frames: frames.int()?,
                    ms: ms.int()?,
                };
                cursor.validate()?;
                d.cursors.insert(*i, cursor);
            }
            (112, [Int(i) | Object(i)]) => {
                if let Some(name) = d.voices.get(i).cloned() {
                    let window = *i;
                    self.replay_voice(h, window, &name)?;
                }
            }
            (114, []) => self.reset_route(h, false)?,
            (121, []) => {
                d.auto = !d.auto;
                d.skip = false;
                d.since = h.now_ms();
            }
            _ => bail!("unsupported SNX dialogue SYS {op} operands"),
        }
        Ok(())
    }
    pub(super) fn text_ticks(&self) -> bool {
        let d = &self.state.dialogue;
        d.skip || d.auto || d.cursor().is_some()
    }
    fn cursor(&mut self, h: &mut dyn HostServices, visible: bool) -> Result<()> {
        let d = &mut self.state.dialogue;
        if visible && let Some((i, c)) = d.cursor() {
            let f = ((h.now_ms().saturating_sub(d.since) / u64::from(c.ms)) % u64::from(c.frames))
                as u32;
            if d.shown == Some((i, f)) {
                return Ok(());
            }
            let mut rect = c.rect;
            rect[2] += f * rect[4];
            let cmd = self
                .state
                .graphics
                .sprite(c.atlas, rect, CURSOR, None, false, false)?
                .0;
            submit(h, self.id, json!({"layers":[cmd]}))?;
            d.shown = Some((i, f));
        } else if d.shown.is_some() {
            submit(h, self.id, json!({"layers":[{"op":"remove","id":CURSOR}]}))?;
            d.shown = None;
        }
        Ok(())
    }
    pub(super) fn poll_dialogue(
        &mut self,
        h: &mut dyn HostServices,
        pressed: u64,
    ) -> Result<Option<VmYield>> {
        let wait = self.state.wait;
        if !wait.is_text() && !matches!(wait, Wait::Grid { .. } | Wait::Backlog) {
            return Ok(None);
        }
        // The host routes pointer edges over retained buttons to the
        // owning UI tree. Read those edges through the scoped root as well
        // as the ordinary VM input, without bypassing modal ownership.
        let mut pressed = pressed;
        if self.state.hud.present() && !self.state.dialogue.hidden
            || matches!(wait, Wait::Grid { .. })
        {
            let root = if matches!(wait, Wait::Grid { .. }) {
                graphics::GRID
            } else {
                hud::ROOT
            };
            let status = h.query_engine(
                self.id,
                crysirror_core::service::EngineQuery::UiInteraction(root),
            )?;
            ensure!(status.len() <= 65536, "invalid SNX widget input");
            let info: serde_json::Value = serde_json::from_slice(&status)?;
            pressed |= info["pointer_buttons_pressed"].as_u64().unwrap_or_default()
                & (buttons::MOUSE_LEFT | buttons::MOUSE_RIGHT | buttons::MOUSE_MIDDLE);
        }
        let right = pressed & (buttons::MOUSE_RIGHT | buttons::ESCAPE) != 0;
        if wait.is_text() && self.state.dialogue.hidden {
            if right || pressed & CONFIRM != 0 {
                self.hide_dialogue(h, false)?;
            }
            return Ok(Some(VmYield::WaitForInput));
        }
        if right
            && self.state.dialogue.right_click
            && self.rclick.is_none()
            && self.state.progress.ready()
            && !self.state.progress.busy()
            && (wait.is_text() || matches!(wait, Wait::Grid { cancel: false, .. }))
        {
            self.cursor(h, false)?;
            self.state.dialogue.skip = false;
            self.state.dialogue.auto = false;
            self.interrupt("RCLICK.SNX".into(), true)?;
            return Ok(Some(VmYield::BudgetExhausted));
        }
        if self.poll_hud(h, &mut pressed)? || self.audio_pending() {
            self.cursor(h, false)?;
            return Ok(Some(VmYield::BudgetExhausted));
        }
        match wait {
            Wait::Backlog => {
                if pressed & (buttons::UP | buttons::PAGE_UP | buttons::WHEEL_UP) != 0 {
                    self.scroll_history(h, true)?;
                } else if pressed & (buttons::DOWN | buttons::PAGE_DOWN | buttons::WHEEL_DOWN) != 0
                {
                    self.scroll_history(h, false)?;
                } else if pressed & buttons::KEY_R != 0 {
                    let d = &self.state.dialogue;
                    let entry = &d.history[d.position.unwrap()];
                    if let Some(voice) = entry.voice.clone() {
                        self.replay_voice(h, entry.window, &voice)?;
                        return Ok(Some(VmYield::BudgetExhausted));
                    }
                } else if right || pressed & CONFIRM != 0 {
                    let mut layers = vec![];
                    self.state.dialogue.clear_history(&mut layers);
                    layers.extend(self.state.message_visibility(self.state.dialogue.hidden));
                    submit(h, self.id, json!({"layers":layers}))?;
                    self.state.dialogue.position = None;
                    self.state.wait = Wait::None;
                }
            }
            Wait::Grid { dest, cancel } => {
                let choice = if right && cancel {
                    u32::MAX
                } else if let Some(hud::Event(index)) = self.state.graphics.selection(h, self.id)? {
                    self.ui_sound(
                        h,
                        self.state
                            .graphics
                            .grid_audio
                            .as_ref()
                            .and_then(|s| s.click.clone()),
                    )?;
                    index as u32
                } else {
                    self.grid_hover(h)?;
                    return Ok(Some(if self.audio_pending() {
                        VmYield::BudgetExhausted
                    } else {
                        VmYield::WaitForInput
                    }));
                };
                self.state.regs.store(dest, Int(choice))?;
                self.state.wait = Wait::None;
                if self.audio_pending() {
                    return Ok(Some(VmYield::BudgetExhausted));
                }
            }
            Wait::Text | Wait::TextClear { .. } => {
                let d = &mut self.state.dialogue;
                let erase = pressed & buttons::MOUSE_MIDDLE != 0;
                if (erase || (!d.history_locked && pressed & buttons::WHEEL_UP != 0))
                    && let Some(script) = self.state.hud.shortcut(erase)
                {
                    self.cursor(h, false)?;
                    self.interrupt(script, false)?;
                    return Ok(Some(VmYield::BudgetExhausted));
                }
                if d.skip
                    && !d.read
                    && self.state.sound.setting(74, &self.state.regs)?.unwrap_or(0) == 0
                {
                    d.skip = false;
                }
                if d.auto
                    && let Some(window) = d.playing
                {
                    let channel = self
                        .state
                        .text_slots
                        .voice_channel(window)
                        .map_or(dispatch::VOICE, |n| 2 + n);
                    if h.audio_playing(self.id, channel)? {
                        d.since = h.now_ms();
                    } else {
                        d.playing = None;
                    }
                }
                let ms = 350
                    + self
                        .state
                        .sound
                        .setting(119, &self.state.regs)?
                        .unwrap_or(200)
                        .min(7500)
                        * 8;
                let advance =
                    d.skip || d.auto && h.now_ms().saturating_sub(d.since) >= u64::from(ms);
                if pressed & CONFIRM != 0 {
                    d.auto = false;
                    d.skip = false;
                }
                if advance || pressed & CONFIRM != 0 {
                    self.cursor(h, false)?;
                    if let Wait::TextClear { slot } = wait {
                        self.clear_waited_line(h, slot)?;
                    }
                    self.state.wait = Wait::None;
                } else if self.text_ticks() {
                    self.cursor(h, true)?;
                    return Ok(Some(VmYield::BudgetExhausted));
                }
            }
            _ => {}
        }
        Ok(None)
    }
}
