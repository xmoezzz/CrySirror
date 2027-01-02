// SPDX-License-Identifier: MPL-2.0
//! Early YaneSDK clients. Both have record-based continuations, but they
//! have different loaders, commands and resource namespaces.
use super::*;
use crysirror_core::service::ClientStorage;
mod controls;
use controls::Menu;
mod html;
mod view;
mod wish;

#[derive(Clone, Debug)]
enum Op {
    Line(String),
    ClearText,
    Image(usize, i32, String),
    Clear(usize),
    Audio(u32, String, bool),
    Stop(u32),
    Cd(u8),
    Effect(u8, u8),
    Shake(u16, u16),
    Delay(u16),
    Branch(u16, i32, usize),
    Jump(usize),
    Select(Vec<(String, usize)>),
    Flag(u16, Option<i32>),
    Scene(u16),
    Mark(u16),
    Day(u16),
    Interlude(u16),
    Ending,
    Finish,
    Return,
    If(u16, usize),
    Face(String),
    Name(String),
}
#[derive(Default)]
struct Book {
    slots: BTreeMap<usize, Vec<u8>>,
    assets: BTreeMap<String, String>,
    code: BTreeMap<u16, Vec<Op>>,
    names: BTreeMap<u16, String>,
    schedule: Vec<u16>,
    layout: html::Layout,
}
fn decode(bytes: &[u8]) -> Result<String> {
    let (s, errors) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(bytes);
    ensure!(!errors, "invalid CP932 scenario");
    Ok(s.into_owned())
}
impl Book {
    fn path(&self, key: &str) -> Result<&str> {
        self.assets
            .get(&key.to_ascii_lowercase())
            .map(String::as_str)
            .with_context(|| format!("missing YaneSDK asset {key}"))
    }
    fn cd_track(&self, track: u8) -> Option<&str> {
        ["wav", "ogg", "flac"]
            .into_iter()
            .find_map(|ext| self.path(&format!("cdda/track{track:02}.{ext}")).ok())
    }
    fn read(
        &self,
        fs: &dyn ClientStorage,
        key: &str,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<Vec<u8>> {
        let path = VfsPath::new(Mount::Asset, self.path(key)?)?;
        crysirror_resource::io::read_all_checked(fs.open_asset(&path)?.as_ref(), 2 << 20, check)
    }
    fn load(fs: &dyn ClientStorage, html: bool, check: &dyn Fn() -> Result<()>) -> Result<Self> {
        let mut book = Self::default();
        let dirs = if html {
            &[
                "cfg",
                "cfg/interface",
                "scn",
                "grp/sc",
                "grp/bg",
                "grp/face",
                "interface/main",
                "interface/common/name",
                "interface/title",
                "interface/title/menu",
                "snd",
            ][..]
        } else {
            &["sc", "gr", "v"][..]
        };
        for dir in dirs {
            check()?;
            for n in fs
                .list(Mount::Asset, dir)
                .with_context(|| format!("listing {dir}"))?
            {
                let key = format!("{dir}/{n}");
                book.assets.insert(key.to_ascii_lowercase(), key);
            }
        }
        // A local CDDA companion is optional. Never search outside the asset mount.
        if !html
            && let Some(cd) = fs
                .list(Mount::Asset, "")?
                .into_iter()
                .find(|p| p.eq_ignore_ascii_case("cdda"))
        {
            for file in fs.list(Mount::Asset, &cd)? {
                let key = format!("{cd}/{file}");
                book.assets.insert(key.to_ascii_lowercase(), key);
            }
        }
        let tables = if html {
            Some(html::Tables::load(&mut book, fs, check)?)
        } else {
            for k in book.assets.keys() {
                if let Some(n) = k
                    .strip_prefix("sc/scr")
                    .and_then(|x| x.strip_suffix(".scd"))
                    .and_then(|x| x.parse::<u16>().ok())
                {
                    book.names.insert(n, k.clone());
                }
            }
            None
        };
        ensure!(
            book.names.contains_key(&0) && book.names.len() <= 1024,
            "invalid YaneSDK scenario set"
        );
        let mut records = 0;
        let mut total = 0;
        for (&n, key) in &book.names {
            check()?;
            let data = book.read(fs, key, check)?;
            total += data.len();
            ensure!(total <= 16 << 20, "oversized YaneSDK scenario set");
            let ops = if let Some(t) = &tables {
                t.parse(&decode(&data)?)
            } else {
                wish::parse(&data)
            }
            .with_context(|| key.clone())?;
            records += ops.len();
            ensure!(records <= 262144, "oversized YaneSDK program");
            book.code.insert(n, ops);
        }
        if !html {
            wish::validate(&book.code)?;
            book.slots = controls::slots(&book, fs, check)?;
        }
        Ok(book)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Session {
    #[serde(default)]
    ui: controls::Controls,
    playing: bool,
    scene: u16,
    pc: usize,
    lines: u32,
    branches: u32,
    flags: BTreeMap<u16, i32>,
    day: u16,
    mark: Option<u16>,
    cd: Option<u8>,
    pictures: [Option<(i32, String)>; 5],
    face: Option<String>,
    name: Option<String>,
    line: String,
    choices: Vec<(String, usize)>,
    focus: usize,
    until: u64,
    hidden: bool,
    painted: Vec<u32>,
    mouse: Option<[i32; 2]>,
    held: u64,
}
struct Machine {
    pending: Option<controls::Pending>,
    blink: bool,
    id: ClientId,
    cfg: Config,
    html: bool,
    s: Session,
    pool: TaskPool,
    loading: Option<Task<Book>>,
    book: Option<Book>,
    audio: PreparedAudioChannels,
    dirty: bool,
    transition: u32,
    shake: Option<u16>,
}
pub(super) fn create(id: ClientId, cfg: Config) -> Result<Box<dyn VmAdapter>> {
    ensure!(
        !cfg.executable.contains(['/', '\\'])
            && cfg.executable.to_ascii_lowercase().ends_with(".exe")
            && cfg.movie.is_none()
            && cfg.system.is_none(),
        "invalid YaneSDK config"
    );
    Ok(Box::new(Machine {
        pending: None,
        blink: true,
        id,
        html: cfg.script.eq_ignore_ascii_case("scn.dat"),
        cfg,
        s: Default::default(),
        pool: TaskPool::new("yanesdk", 1, 1)?,
        loading: None,
        book: None,
        audio: PreparedAudioChannels::new(id),
        dirty: true,
        transition: 0,
        shake: None,
    }))
}
fn sound(channel: u32, path: &str, looping: bool) -> Result<AudioRequest> {
    Ok(AudioRequest::PlayAsset {
        channel,
        source: AudioAsset {
            path: VfsPath::new(Mount::Asset, path)?,
            frame_limit: None,
        },
        intro: None,
        parameters: AudioParameters {
            bus: match channel {
                0 => PcmBus::Music,
                2 => PcmBus::Voice,
                _ => PcmBus::Sfx,
            },
            looping,
            ..Default::default()
        },
    })
}
impl Machine {
    fn ready(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        if self.book.is_some() {
            return Ok(true);
        }
        if self.loading.is_none() {
            let fs = h.storage(self.id)?;
            let html = self.html;
            self.loading = Some(
                self.pool
                    .spawn(move |cancel| Book::load(fs.as_ref(), html, &|| cancel.check()))?,
            );
        }
        if let Some(b) = self.loading.as_mut().unwrap().poll_owner()? {
            self.loading = None;
            self.book = Some(b);
            return Ok(true);
        }
        Ok(false)
    }
    fn title(&mut self, h: &mut dyn HostServices) -> Result<()> {
        for i in 0..3 {
            self.audio.stop(h, i, 0.)?;
        }
        let s = &mut self.s;
        s.flags.retain(|k, _| *k >= 256);
        *s = Session {
            ui: s.ui.preferences(),
            flags: std::mem::take(&mut s.flags),
            painted: std::mem::take(&mut s.painted),
            held: s.held,
            ..Default::default()
        };
        self.dirty = true;
        Ok(())
    }
    fn execute(&mut self, h: &mut dyn HostServices, budget: u32, skip: bool) -> Result<()> {
        let book = self.book.as_ref().unwrap();
        let s = &mut self.s;
        for _ in 0..budget.clamp(1, 512) {
            let script = book.code.get(&s.scene).context("unknown YaneSDK scene")?;
            if self.html && s.pc == script.len() {
                let i = book
                    .schedule
                    .iter()
                    .position(|&n| n == s.scene)
                    .context("unscheduled HTML scene")?;
                if let Some(&next) = book.schedule.get(i + 1) {
                    s.scene = next;
                    s.pc = 0;
                    continue;
                }
                return self.title(h);
            }
            let op = script.get(s.pc).context("invalid scenario jump")?;
            s.pc += 1;
            self.dirty = true;
            match op {
                Op::Line(t) => {
                    s.line = t.clone();
                    if !self.html {
                        if s.ui.history.len() == 16 {
                            s.ui.history.remove(0);
                        }
                        s.ui.history.push(t.clone());
                        s.ui.next = h.now_ms().saturating_add(2500);
                    }
                    s.lines = s.lines.saturating_add(1);
                    break;
                }
                Op::ClearText => s.line.clear(),
                Op::Image(i, x, k) => {
                    s.pictures[*i] = Some((*x, k.clone()));
                }
                Op::Clear(i) => s.pictures[*i] = None,
                Op::Name(k) => s.name = Some(k.clone()),
                Op::Face(k) => s.face = Some(k.clone()),
                Op::Audio(channel, key, looping) => {
                    let path = book.path(key)?;
                    self.audio.begin(h, sound(*channel, path, *looping)?)?;
                }
                Op::Stop(c) => {
                    if *c == 0 {
                        s.cd = None;
                    }
                    self.audio.stop(h, *c, 0.)?;
                }
                Op::Cd(track) => {
                    s.cd = Some(*track);
                    if let Some(path) = book.cd_track(*track) {
                        self.audio.begin(h, sound(0, path, true)?)?;
                    } else {
                        self.audio.stop(h, 0, 0.)?;
                    }
                }
                Op::Effect(style, speed) => {
                    if !skip && !s.ui.no_fx && *speed != 0 {
                        self.transition = if *style < 4 { 250 } else { 450 };
                    }
                }
                Op::Shake(axis, ms) => {
                    if !skip {
                        self.shake = Some(if *axis == 0 { 5 } else { 9 });
                        self.transition = (*ms).into();
                        s.until = h.now_ms() + u64::from(*ms);
                        break;
                    }
                }
                Op::Delay(ms) => {
                    if !skip {
                        s.until = h.now_ms() + u64::from(*ms);
                        break;
                    }
                }
                Op::Branch(k, value, dest) => {
                    if s.flags.get(k).copied().unwrap_or_default() == *value {
                        s.pc = *dest
                    }
                }
                Op::If(k, dest) => {
                    if s.flags.get(k).copied().unwrap_or_default() == 0 {
                        s.pc = *dest
                    }
                }
                Op::Jump(dest) => s.pc = *dest,
                Op::Select(items) => {
                    s.ui.fast = false;
                    s.choices = items.clone();
                    s.focus = 0;
                    break;
                }
                Op::Flag(k, delta) => {
                    let v = s.flags.entry(*k).or_default();
                    *v = delta.map_or(1, |d| v.wrapping_add(d));
                }
                Op::Scene(0) | Op::Return => return self.title(h),
                Op::Scene(n) => {
                    s.scene = *n;
                    s.pc = 0;
                }
                Op::Mark(k) => s.mark = Some(*k),
                Op::Day(day) => s.day = *day,
                Op::Interlude(id) => {
                    s.day = *id;
                    if !skip {
                        self.transition = 500;
                        s.until = h.now_ms() + 500;
                        break;
                    }
                }
                Op::Ending => {
                    s.flags.insert(0x155, 1);
                }
                Op::Finish => {
                    s.flags.insert(256, 1);
                }
            }
        }
        Ok(())
    }
    fn tick(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        if !self.ready(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        for failure in self.audio.poll(h)? {
            log::warn!("YaneSDK audio: {failure:?}");
        }
        if self.poll_write(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some((_, _, period)) = &self.book.as_ref().unwrap().layout.prompt {
            let on = h.now_ms() / period % 2 == 0;
            if on != self.blink {
                self.blink = on;
                self.dirty |= self.s.playing && !self.s.line.is_empty();
            }
        }
        let s = &mut self.s;
        let keys = input.buttons_pressed | (input.buttons_down & !s.held);
        s.held = input.buttons_down;
        let p = [input.pointer_x, input.pointer_y];
        let moved = s.mouse.replace(p) != Some(p);
        let skip = s.held & buttons::CTRL != 0 || s.ui.fast;
        let mut run = false;
        if s.ui.menu.is_some() {
            run = self.menu_input(h, keys, p, moved)?;
        } else if !s.playing || !s.choices.is_empty() {
            let n = if s.playing {
                s.choices.len()
            } else if self.html {
                2
            } else {
                4
            };
            let hit = (0..n).find(|&i| view::inside(view::row(self.html, s.playing, n, i), p));
            if moved && let Some(i) = hit {
                s.focus = i;
                self.dirty = true;
            }
            if keys & (buttons::UP | buttons::DOWN) != 0 {
                s.focus = (s.focus + if keys & buttons::UP != 0 { n - 1 } else { 1 }) % n;
                self.dirty = true;
            }
            if keys & buttons::ESCAPE != 0 && s.playing {
                self.title(h)?;
            } else if let Some(i) = if keys & buttons::MOUSE_LEFT != 0 {
                hit
            } else if keys & ADVANCE != 0 {
                Some(s.focus)
            } else {
                None
            } {
                if s.playing {
                    s.pc = s.choices[i].1;
                    s.branches = s.branches.saturating_add(1);
                    s.choices.clear();
                    run = true;
                } else if !self.html && matches!(i, 1 | 2) {
                    s.ui.open(if i == 1 { Menu::Load } else { Menu::Options });
                    self.dirty = true;
                } else if i != 0 {
                    return Ok(VmYield::Halted);
                } else {
                    s.playing = true;
                    run = true;
                }
                if run {
                    s.focus = 0;
                }
            }
        } else if keys & buttons::ESCAPE != 0 {
            self.title(h)?;
        } else if !self.html
            && !s.hidden
            && !s.line.is_empty()
            && Self::message_input(s, &mut self.dirty, keys, p)
        {
            // Controls consume the click before normal dialogue advancement.
        } else if keys & buttons::MOUSE_RIGHT != 0 || (s.hidden && keys & ADVANCE != 0) {
            s.hidden = !s.hidden;
            self.dirty = true;
        } else if !s.hidden
            && (skip
                || keys & ADVANCE != 0
                || (s.ui.auto && s.ui.back == 0 && !s.line.is_empty() && h.now_ms() >= s.ui.next)
                || (s.line.is_empty() && h.now_ms() >= s.until))
        {
            if self.html && !s.line.is_empty() {
                s.face = None;
                s.name = None;
            }
            s.line.clear();
            s.until = 0;
            run = true;
        }
        if run {
            self.execute(h, budget, skip)?;
        }
        if self.dirty {
            self.paint(h)?;
            self.dirty = false;
        }
        Ok(VmYield::BudgetExhausted)
    }
}
impl VmAdapter for Machine {
    fn engine_id(&self) -> &'static str {
        "yaneurao"
    }
    fn snapshot_schema(&self) -> u32 {
        2
    }
    fn preparation_pending(&self) -> bool {
        self.pending.is_some() || self.loading.is_some() || (0..3).any(|n| self.audio.is_pending(n))
    }
    fn step(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> crysirror_core::Result<VmYield> {
        self.tick(h, input, budget).map_err(|e| {
            Error::Io(format!(
                "YaneSDK {} scene {} record {}: {e:#}",
                self.cfg.script, self.s.scene, self.s.pc
            ))
        })
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        if self.pending.is_some() {
            return Err(Error::Unsupported("Wish save pending"));
        }
        serde_json::to_vec(&(&self.cfg, &self.s)).map_err(|_| Error::CorruptSnapshot)
    }
    fn restore(&mut self, bytes: &[u8]) -> crysirror_core::Result<()> {
        if bytes.len() > 2 << 20 {
            return Err(Error::CorruptSnapshot);
        }
        let (cfg, s): (Config, Session) =
            serde_json::from_slice(bytes).map_err(|_| Error::CorruptSnapshot)?;
        if cfg != self.cfg {
            return Err(Error::SnapshotMismatch("YaneSDK profile"));
        }
        if self.pending.is_some()
            || !s.ui.valid()
            || s.choices.len() > 3
            || s.focus
                >= if !s.playing && !self.html {
                    4
                } else if s.choices.is_empty() {
                    2
                } else {
                    s.choices.len()
                }
            || s.pictures
                .iter()
                .flatten()
                .any(|(x, _)| !(0..=640).contains(x))
            || s.painted.iter().any(|&i| i > 113)
            || s.flags.len() > 640
        {
            return Err(Error::CorruptSnapshot);
        }
        self.audio = PreparedAudioChannels::new(self.id);
        self.s = s;
        self.transition = 0;
        self.shake = None;
        self.dirty = true;
        Ok(())
    }
    fn diagnostics(&self) -> Vec<u8> {
        let s = &self.s;
        let book = self.book.as_ref();
        serde_json::to_vec(&json!({
            "page": if s.playing {"Game"} else {"Title"},
            "profile": self.cfg.script,
            "scene": s.scene,
            "scenario": book.and_then(|b| b.names.get(&s.scene)),
            "scripts": book.map(|b|b.code.len()),
            "pc": s.pc,
            "lines": s.lines,
            "branches": s.branches,
            "choices": s.choices.len(),
            "focus": s.focus,"menu":s.ui.menu,"back":s.ui.back,"hidden":s.hidden,"fast":s.ui.fast,
            "saved":book.map(|b|b.slots.len()),
            "wait": !s.line.is_empty(),
            "cd": s.cd,
            "cd_available": s.cd.and_then(|track|book.map(|b| b.cd_track(track).is_some())),
            "pictures": s.pictures.iter().flatten().count()
        }))
        .unwrap_or_default()
    }
}
