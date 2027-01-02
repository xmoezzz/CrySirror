// SPDX-License-Identifier: MPL-2.0
//! Shared message panels for classic GDL and YUKI. In YUKI style 5 the
//! third 21 member is a full-screen indexed hit plane.
//! The four command rows and three permanent controls use different atlases.
mod classic;
use super::*;
use crysirror_core::region_map::contains_rect;
use services::Services;

type Rect = [i32; 4];
const MENU: u8 = 4;
const SKIP: u8 = 5;
const AUTO: u8 = 6;
const BASE: u32 = 31000;
const SLOT_LIMIT: u64 = 24 << 20;

#[derive(Serialize, Deserialize)]
struct Layout {
    mask: String,
    areas: [Rect; 7],
    commands: String,
}

impl Layout {
    fn parse(mask: String, raw: &[u8]) -> Result<Self> {
        ensure!(
            raw.len() >= 16
                && u32::from_le_bytes(raw[8..12].try_into()?) == 640
                && i32::from_le_bytes(raw[12..16].try_into()?).unsigned_abs() == 480,
            "invalid message menu mask dimensions"
        );
        let (size, pixels) = crysirror_formats_arc::ikura_labels(raw)?;
        ensure!(size == [640, 480], "invalid message menu mask");
        let mut areas = [[640, 480, 0, 0]; 7];
        let mut counts = [0; 7];
        for (i, &label) in pixels.iter().enumerate() {
            if label == 255 {
                continue;
            }
            let n = usize::from(label);
            let r = areas.get_mut(n).context("unknown message button label")?;
            let (x, y) = ((i % 640) as i32, (i / 640) as i32);
            r[0] = r[0].min(x);
            r[1] = r[1].min(y);
            r[2] = r[2].max(x + 1);
            r[3] = r[3].max(y + 1);
            counts[n] += 1;
        }
        for (i, r) in areas.iter_mut().enumerate() {
            r[2] -= r[0];
            r[3] -= r[1];
            ensure!(
                r[2] > 0 && r[3] > 0 && counts[i] == r[2] * r[3],
                "nonrectangular message button {i}"
            );
        }
        let commands = format!(
            "{}.GG3",
            mask.strip_suffix("_S.GGD")
                .context("unknown command atlas naming")?
        );
        Ok(Self {
            mask,
            commands,
            areas,
        })
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq)]
enum Panel {
    #[default]
    Closed,
    Commands,
    Popup(u32),
    Help,
    Confirm(bool),
    Hidden,
    Log(usize),
    Options,
    Slots {
        save: bool,
        page: u8,
        confirm: Option<u8>,
    },
}
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Manual,
    Skip,
    Auto,
}
enum Ready {
    Layout(Layout),
    Slots(u64),
    Written,
    Loaded(Vec<u8>),
}

#[derive(Serialize, Deserialize, Default)]
pub(super) struct Controls {
    pub active: bool,
    #[serde(default)]
    classic: classic::Classic,
    layout: Option<Layout>,
    mode: Mode,
    panel: Panel,
    hover: Option<u8>,
    speed: u8,
    due: u64,
    shown: u32,
    occupied: u64,
    notice: String,
    #[serde(skip)]
    job: Option<Task<Ready>>,
}

fn hit(r: Rect, input: InputFrame) -> bool {
    contains_rect(
        r.map(i64::from),
        [input.pointer_x.into(), input.pointer_y.into()],
    )
}
fn slot(prefix: &str, n: u8) -> Result<VfsPath> {
    ensure!(n < 60, "invalid message slot");
    Ok(VfsPath::new(Mount::Save, &format!("{prefix}{n:02}.json"))?)
}
enum Action {
    Stay,
    Next,
    Voices,
    Gain(u8),
    Title,
    Quit,
    List,
    Save(Option<u8>),
    Load(Option<u8>),
}

impl Controls {
    pub fn next_auto(&self) -> u64 {
        self.due
    }
    pub fn stop(&mut self) {
        self.mode = Mode::Manual;
        self.classic.read_only = false;
    }
    pub fn interrupt(&mut self, input: InputFrame, down: u64) -> bool {
        let pressed = input.buttons_pressed | (input.buttons_down & !down);
        if !self.active
            && (self.layout.is_some() || pressed & buttons::MOUSE_RIGHT == 0)
            && self.mode != Mode::Manual
            && pressed
                & (buttons::MOUSE_LEFT
                    | buttons::ENTER
                    | buttons::SPACE
                    | buttons::ESCAPE
                    | buttons::MOUSE_RIGHT)
                != 0
        {
            self.stop();
            return true;
        }
        false
    }
    pub fn pending(&self) -> bool {
        self.job.is_some()
    }
    pub fn checked(&self) -> bool {
        !(self.paused() && self.active)
            && (!matches!(
                self.panel,
                Panel::Popup(_) | Panel::Confirm(_) | Panel::Help
            ) || self.paused())
            && self.shown <= 64
            && self.speed < 4
            && self.hover.is_none_or(|i| i < 7)
            && !matches!(
                self.panel,
                Panel::Slots { page: 6.., .. } | Panel::Log(100..)
            )
            && self.layout.as_ref().is_none_or(|l| {
                l.areas.iter().all(|&[x, y, w, h]| {
                    (0..640).contains(&x)
                        && (0..480).contains(&y)
                        && (1..=640 - x).contains(&w)
                        && (1..=480 - y).contains(&h)
                })
            })
    }
    fn interval(&self) -> u64 {
        [2000, 3000, 4500, 1000][usize::from(self.speed)]
    }
    fn prepare(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        pool: &TaskPool,
        s: &Services,
    ) -> Result<()> {
        let mask = &s.windows.toolbar().context("message window missing")?[2];
        if self.layout.as_ref().is_some_and(|l| l.mask == *mask) {
            return Ok(());
        }
        let fs = h.storage(id)?;
        let mask = mask.clone();
        self.layout = None;
        self.job = Some(pool.spawn(move |cancel| {
            let file = fs.open_asset(&VfsPath::new(Mount::Asset, &mask)?)?;
            let raw = crysirror_resource::io::read_all_checked(file.as_ref(), 4 << 20, &|| {
                cancel.check()
            })?;
            Ok(Ready::Layout(Layout::parse(mask, &raw)?))
        })?);
        Ok(())
    }
    pub fn begin(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        pool: &TaskPool,
        s: &Services,
        now: u64,
    ) -> Result<()> {
        if !s.text_focus {
            self.stop();
        }
        self.active = true;
        self.due = now.saturating_add(self.interval());
        self.hover = None;
        self.notice.clear();
        self.prepare(id, h, pool, s)?;
        if !self.pending() {
            self.paint(id, h, s)?;
        }
        Ok(())
    }
    fn input(
        &mut self,
        s: &Services,
        input: InputFrame,
        keys: u64,
        now: u64,
        voice: bool,
    ) -> Action {
        let click = keys & buttons::MOUSE_LEFT != 0;
        let cancel = keys & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0;
        let space = keys & buttons::SPACE != 0;
        let up = keys & (buttons::PAGE_UP | buttons::UP) != 0;
        let down = keys & (buttons::PAGE_DOWN | buttons::DOWN) != 0;
        let menu = self.panel == Panel::Commands;
        self.hover = None;
        match self.panel {
            Panel::Popup(_) => return Action::Stay,
            Panel::Help => {
                if cancel || space || keys & buttons::ENTER != 0 || click && hit(CLOSE, input) {
                    self.panel = Panel::Closed
                }
                return Action::Stay;
            }
            Panel::Confirm(quit) => return self.confirm(input, keys, quit),
            Panel::Hidden => {
                if cancel || space || click || keys & buttons::ENTER != 0 {
                    self.panel = Panel::Closed;
                }
                return Action::Stay;
            }
            Panel::Log(mut offset) => {
                let last = s.windows.history().len().min(100).saturating_sub(5);
                if cancel || space || keys & buttons::ENTER != 0 || click && hit(CLOSE, input) {
                    self.panel = Panel::Closed
                } else {
                    if up || click && hit(OLDER, input) {
                        offset = offset.saturating_add(5).min(last)
                    }
                    if down || click && hit(NEWER, input) {
                        offset = offset.saturating_sub(5)
                    }
                    if keys & buttons::HOME != 0 {
                        offset = last
                    }
                    if keys & buttons::END != 0 {
                        offset = 0
                    }
                    self.panel = Panel::Log(offset)
                }
                return Action::Stay;
            }
            Panel::Options => {
                if cancel || keys & buttons::ENTER != 0 || click && hit(CLOSE, input) {
                    self.panel = Panel::Closed
                } else if click && hit(SPEED, input) {
                    self.speed = (self.speed + 1) % 4
                } else if self.paused() && click && hit(classic::BGM, input) {
                    return Action::Gain(1);
                } else if self.paused() && click && hit(classic::SE, input) {
                    return Action::Gain(2);
                } else if click && hit(VOICES, input) && s.sound.has_voice_options() {
                    self.panel = Panel::Closed;
                    return Action::Voices;
                }
                return Action::Stay;
            }
            Panel::Slots {
                save,
                page,
                confirm,
            } => {
                if cancel || click && hit(EXIT, input) {
                    self.panel = Panel::Closed
                } else if click {
                    for i in 0..=5 {
                        if hit(tab(i), input) && (i != 5 || !save && !self.paused()) {
                            self.panel = Panel::Slots {
                                save,
                                page: i,
                                confirm: None,
                            };
                            return Action::Stay;
                        }
                    }
                    for i in 0..10 {
                        if !hit(cell(i), input) {
                            continue;
                        }
                        let n = page * 10 + i;
                        let exists = self.occupied & (1 << n) != 0;
                        if save {
                            if !exists || confirm == Some(n) {
                                return Action::Save(Some(n));
                            }
                            self.panel = Panel::Slots {
                                save,
                                page,
                                confirm: Some(n),
                            };
                        } else if exists {
                            return Action::Load(Some(n));
                        }
                    }
                }
                return Action::Stay;
            }
            Panel::Commands | Panel::Closed => {}
        }
        self.hover = self.layout.as_ref().and_then(|l| {
            l.areas.iter().enumerate().find_map(|(i, &r)| {
                let enabled = if i <= 4 {
                    s.menu_focus && (menu || i == 4)
                } else {
                    s.text_focus
                };
                (enabled && hit(r, input)).then_some(i as u8)
            })
        });
        if cancel || space {
            self.mode = Mode::Manual;
            self.panel = if menu { Panel::Closed } else { Panel::Hidden };
            return Action::Stay;
        }
        if click && let Some(target) = self.hover {
            self.panel = Panel::Closed;
            let was = self.mode;
            self.mode = Mode::Manual;
            match target {
                0 | 1 => {
                    self.panel = Panel::Slots {
                        save: target == 0,
                        page: 0,
                        confirm: None,
                    };
                    return Action::List;
                }
                2 => self.panel = Panel::Options,
                3 => self.panel = Panel::Log(0),
                MENU if !menu => self.panel = Panel::Commands,
                SKIP if was != Mode::Skip => self.mode = Mode::Skip,
                AUTO if was != Mode::Auto => {
                    self.mode = Mode::Auto;
                    self.due = now.saturating_add(self.interval())
                }
                _ => {}
            }
            return Action::Stay;
        }
        if menu {
            if click {
                self.panel = Panel::Closed
            }
            return Action::Stay;
        }
        if s.menu_focus
            && keys & (buttons::PAGE_UP | buttons::HOME | buttons::F5 | buttons::F7) != 0
        {
            self.mode = Mode::Manual;
            if keys & buttons::F5 != 0 {
                return Action::Save(None);
            }
            if keys & buttons::F7 != 0 {
                return Action::Load(None);
            }
            self.panel = Panel::Log(0);
            return Action::Stay;
        }
        if click || keys & buttons::ENTER != 0 {
            let skipping = self.mode == Mode::Skip;
            self.mode = Mode::Manual;
            return if skipping { Action::Stay } else { Action::Next };
        }
        if s.text_focus && (input.buttons_down | keys) & (buttons::CTRL | buttons::SHIFT) != 0 {
            self.mode = Mode::Manual;
            return Action::Next;
        }
        if self.mode == Mode::Skip || self.mode == Mode::Auto && now >= self.due && !voice {
            Action::Next
        } else {
            Action::Stay
        }
    }
}

const CLOSE: Rect = [472, 408, 120, 40];
const OLDER: Rect = [48, 408, 120, 40];
const NEWER: Rect = [184, 408, 120, 40];
const SPEED: Rect = [88, 154, 464, 46];
const VOICES: Rect = [88, 222, 464, 46];
const EXIT: Rect = [512, 12, 112, 32];
fn tab(i: u8) -> Rect {
    [
        256 + 32 * i32::from(i),
        12,
        if i == 5 { 80 } else { 32 },
        32,
    ]
}
fn cell(i: u8) -> Rect {
    [
        12 + 312 * i32::from(i / 5),
        54 + 84 * i32::from(i % 5),
        306,
        84,
    ]
}

#[derive(Default)]
struct Layers(Vec<Value>);
impl Layers {
    fn put(&mut self, r: Rect, paint: Value, crop: Option<Rect>) {
        let n = BASE + self.0.len() as u32;
        self.0.push(json!({"op":"put","layer":{"id":n,"order":[500,n],"rect":r,"paint":paint,"source_crop":crop}}));
    }
    fn solid(&mut self, r: Rect, color: [u8; 4]) {
        self.put(r, json!({"kind":"solid","color":color}), None)
    }
    fn text(&mut self, r: Rect, label: &str, size: i32) {
        self.put(r,json!({"kind":"text","font":"default","size":size,"color":[255,255,255,255],"text":label}),None)
    }
    fn button(&mut self, r: Rect, label: &str, selected: bool) {
        let [x, y, w, h] = r;
        self.solid(
            [x + 1, y + 1, w - 2, h - 2],
            if selected {
                [120, 74, 119, 255]
            } else {
                [59, 69, 106, 255]
            },
        );
        self.text([x + 9, y + (h - 17) / 2, w - 12, 24], label, 17);
    }
    fn sheet(&mut self, asset: &str, at: Rect, frame: Rect, size: [i32; 2]) {
        self.put(
            [at[0] - frame[0], at[1] - frame[1], size[0], size[1]],
            json!({"kind":"image","asset":asset}),
            Some(frame),
        );
    }
}

impl Controls {
    fn paint(&mut self, id: ClientId, h: &mut dyn HostServices, s: &Services) -> Result<()> {
        let mut ops = Layers::default();
        if self.active && self.panel != Panel::Hidden {
            let sheets = s.windows.toolbar().context("missing message buttons")?;
            let layout = self.layout.as_ref().context("missing button layout")?;
            for (i, &area) in layout.areas.iter().enumerate() {
                let [_, _, w, height] = area;
                let i = i as u8;
                if i < MENU && self.panel != Panel::Commands {
                    continue;
                }
                let enabled = if i <= MENU {
                    s.menu_focus
                } else {
                    s.text_focus
                };
                let on = matches!((i, self.mode), (SKIP, Mode::Skip) | (AUTO, Mode::Auto))
                    || i == MENU && self.panel == Panel::Commands;
                // Sheets contain disabled, normal, hover and selected cells.
                let frame = if !enabled {
                    0
                } else if on {
                    3
                } else if self.hover == Some(i) {
                    2
                } else {
                    1
                };
                match i {
                    MENU => ops.sheet(
                        &sheets[1],
                        area,
                        [0, height * frame, w, height],
                        [w, height * 4],
                    ),
                    SKIP | AUTO => {
                        // The 72px cells include 8px of padding beyond the 64px hit area.
                        let src = if i == AUTO { 4 } else { 5 };
                        let width = w + 8;
                        ops.sheet(
                            &sheets[src],
                            [area[0] - if i == SKIP { 8 } else { 0 }, area[1], w, height],
                            [frame * width, 0, width, height],
                            [width * 4, height],
                        )
                    }
                    _ => ops.sheet(
                        &layout.commands,
                        area,
                        [frame * w, i32::from(i) * height, w, height],
                        [4 * w, 4 * height],
                    ),
                }
            }
        }
        if (self.active || self.paused()) && self.panel != Panel::Hidden {
            match self.panel {
                Panel::Log(offset) => {
                    ops.solid([26, 20, 588, 440], [31, 34, 57, 248]);
                    let history = s.windows.history();
                    let end = history.len().saturating_sub(offset);
                    ops.text(
                        [48, 32, 520, 28],
                        &format!("LOG    {end} / {}", history.len()),
                        20,
                    );
                    for (i, line) in history[end.saturating_sub(5)..end].iter().enumerate() {
                        let y = 68 + i as i32 * 66;
                        ops.solid([46, y, 548, 64], [48, 54, 82, 255]);
                        ops.text([56, y + 4, 530, 60], line, 16);
                    }
                    ops.button(OLDER, "Older", false);
                    ops.button(NEWER, "Newer", false);
                    ops.button(CLOSE, "Close", false);
                }
                Panel::Options => {
                    ops.solid([26, 20, 588, 440], [31, 34, 57, 248]);
                    ops.text([88, 85, 420, 32], "OPTIONS", 22);
                    ops.button(
                        SPEED,
                        &format!("AUTO    {} s", self.interval() as f32 / 1000.),
                        false,
                    );
                    if !self.paused() && s.sound.has_voice_options() {
                        ops.button(VOICES, "Voice settings", false)
                    }
                    ops.button(CLOSE, "Close", false);
                }
                Panel::Slots {
                    save,
                    page,
                    confirm,
                } => {
                    ops.solid([0, 0, 640, 480], [31, 34, 57, 251]);
                    ops.text([16, 16, 220, 32], if save { "SAVE" } else { "LOAD" }, 22);
                    for i in 0..=if save || self.paused() { 4 } else { 5 } {
                        let title = if i == 5 {
                            "Quick".into()
                        } else {
                            (i + 1).to_string()
                        };
                        ops.button(tab(i), &title, i == page);
                    }
                    ops.button(EXIT, "Exit", false);
                    for i in 0..10 {
                        let n = page * 10 + i;
                        let exists = self.occupied & (1 << n) != 0;
                        let label = if confirm == Some(n) {
                            "Confirm overwrite"
                        } else if exists {
                            "Saved"
                        } else {
                            "Empty"
                        };
                        let number = if page == 5 {
                            format!("Quick {}", i + 1)
                        } else {
                            format!("{:02}", n + 1)
                        };
                        ops.button(cell(i), &format!("{number}    {label}"), exists);
                    }
                }
                _ => {}
            }
            if self.paused() {
                self.classic_panel(&mut ops, s);
            }
            if !self.notice.is_empty() {
                ops.solid([16, 14, 358, 34], [31, 34, 57, 244]);
                ops.text([24, 20, 340, 24], &self.notice, 17);
            }
        }
        let count = ops.0.len() as u32;
        for i in count..self.shown {
            ops.0.push(json!({"op":"remove","id":BASE+i}))
        }
        if !ops.0.is_empty() {
            h.submit_engine(id, 1, &serde_json::to_vec(&json!({"layers":ops.0}))?)?;
        }
        self.shown = count;
        Ok(())
    }
}

impl Player {
    // Slot commands run at a YUKI wait or a suspended classic input loop.
    // Restore never resumes the selector or its storage job.
    fn slot_task(&mut self, h: &mut dyn HostServices, action: Action) -> Result<()> {
        let fs = h.storage(self.id)?;
        let prefix = if self.state.ui.paused() {
            "ikura-classic-slot-"
        } else {
            "ikura-slot-"
        };
        let writing = matches!(action, Action::Save(_));
        let data = if writing {
            let raw = self.snapshot()?;
            ensure!(raw.len() as u64 <= SLOT_LIMIT, "Ikura slot too large");
            Some(raw)
        } else {
            None
        };
        self.state.ui.job = Some(self.pool.spawn(move |cancel| {
            cancel.check()?;
            let number = match action {
                Action::List => {
                    let mut mask = 0u64;
                    for name in fs.list(Mount::Save, "")? {
                        if let Some(n) = name
                            .strip_prefix(prefix)
                            .and_then(|s| s.strip_suffix(".json"))
                            .and_then(|s| s.parse::<u8>().ok())
                            .filter(|n| *n < 60)
                        {
                            mask |= 1 << n;
                        }
                    }
                    return Ok(Ready::Slots(mask));
                }
                Action::Load(n) | Action::Save(n) => n,
                _ => unreachable!(),
            };
            let index = VfsPath::new(Mount::Save, "ikura-quick.idx")?;
            let n = if let Some(n) = number {
                n
            } else {
                let last = match fs.open_read(&index) {
                    Ok(file) => {
                        let b = read_all(file.as_ref(), 1)?;
                        ensure!(
                            b.len() == 1 && (50..60).contains(&b[0]),
                            "invalid quick slot"
                        );
                        b[0]
                    }
                    Err(Error::NotFound) if writing => 59,
                    Err(e) => return Err(e.into()),
                };
                if writing { 50 + (last - 49) % 10 } else { last }
            };
            let path = slot(prefix, n)?;
            if let Some(raw) = data {
                cancel.check()?;
                fs.write_atomic(&path, &raw)?;
                if number.is_none() {
                    fs.write_atomic(&index, &[n])?;
                }
                Ok(Ready::Written)
            } else {
                let file = fs.open_read(&path)?;
                Ok(Ready::Loaded(crysirror_resource::io::read_all_checked(
                    file.as_ref(),
                    SLOT_LIMIT,
                    &|| cancel.check(),
                )?))
            }
        })?);
        Ok(())
    }

    fn install_slot(&mut self, h: &mut dyn HostServices, raw: &[u8]) -> Result<()> {
        let Ok(mut saved) = self.decode_snapshot(raw) else {
            self.state.ui.notice = "Invalid save data".into();
            return self.state.ui.paint(self.id, h, &self.state.services);
        };
        if saved.halted
            || saved.ui.paused() != self.state.ui.paused()
            || (!saved.ui.paused() && (!saved.ui.active || saved.ui.layout.is_none()))
        {
            self.state.ui.notice = "Invalid message slot".into();
            return self.state.ui.paint(self.id, h, &self.state.services);
        }
        let current = &mut self.state;
        let speed = current.ui.speed;
        current.ui.active = false;
        current.ui.classic.paused = None;
        current.ui.paint(self.id, h, &current.services)?;
        current.services.windows.display(self.id, h, false)?;
        current.services.animation.release(self.id, h)?;
        self.audio.shutdown(h)?;
        saved
            .services
            .drawing
            .replace_page(self.id, h, &mut current.services.drawing)?;
        saved.services.windows.display(self.id, h, true)?;
        if saved.ui.paused() {
            saved.ui.resume(h.now_ms(), &mut saved.vm, &mut saved.until);
            saved.ui.classic.merge_read(&mut current.ui.classic);
            saved.ui.panel = Panel::Closed;
            saved.ui.shown = 0;
            saved.ui.notice.clear();
            saved.ui.speed = speed;
            saved.ui.stop();
        } else {
            saved.ui = Controls {
                active: true,
                layout: saved.ui.layout.take(),
                speed,
                ..Default::default()
            };
            saved.until = 0;
            saved.vm.deadline = 0;
        }
        saved.down = current.down;
        // ISF programs are immutable. Keep the decoded member only when
        // both its archive and script match the saved call frame.
        let retained = self
            .program
            .take()
            .filter(|(name, _)| saved.vm.is_current_member(name));
        self.install_snapshot(saved);
        self.program = retained;
        self.load(h)?;
        self.state.services.sound.resume_music(h, &mut self.audio)?;
        self.state.ui.paint(self.id, h, &self.state.services)
    }

    pub(super) fn poll_message(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        keys: u64,
    ) -> Result<Option<VmYield>> {
        let busy = Some(VmYield::BudgetExhausted);
        let wait = Some(VmYield::WaitForInput);
        let now = h.now_ms();
        let ui = &mut self.state.ui;
        let s = &mut self.state.services;
        if let Some(job) = ui.job.as_mut() {
            let res = job.poll_owner();
            if matches!(res, Ok(None)) {
                return Ok(busy);
            }
            ui.job = None;
            match res {
                Ok(Some(Ready::Layout(layout))) => ui.layout = Some(layout),
                Ok(Some(Ready::Slots(mask))) => ui.occupied = mask,
                Ok(Some(Ready::Written)) if ui.paused() => {
                    ui.resume(now, &mut self.state.vm, &mut self.state.until);
                    return Ok(busy);
                }
                Ok(Some(Ready::Written)) => ui.notice = "Saved".into(),
                Ok(Some(Ready::Loaded(raw))) => {
                    self.install_slot(h, &raw)?;
                    return Ok(busy);
                }
                Err(e) if !ui.paused() && ui.layout.is_none() => return Err(e),
                Err(e) => ui.notice = format!("Slot unavailable: {e}").chars().take(35).collect(),
                Ok(None) => unreachable!(),
            }
            ui.paint(self.id, h, s)?;
            return Ok(busy);
        }
        if !ui.paused() && ui.layout.is_none() {
            ui.prepare(self.id, h, &self.pool, s)?;
            return Ok(busy);
        }
        let previous = (ui.panel, ui.mode, ui.hover, ui.speed);
        let voice =
            ui.mode == Mode::Auto && (self.audio.is_pending(1) || h.audio_playing(self.id, 1)?);
        let dismiss = keys != 0 && !ui.notice.is_empty();
        if dismiss {
            ui.notice.clear()
        }
        let action = if let Panel::Popup(bar) = ui.panel {
            ui.poll_popup(self.id, h, s, bar, keys)?
        } else if ui.paused() && ui.panel == Panel::Closed {
            // An asynchronous save or a failed load has finished.
            if !ui.notice.is_empty() && keys == 0 {
                return Ok(wait);
            }
            Action::Stay
        } else {
            ui.input(s, input, keys, now, voice)
        };
        if matches!(action, Action::Next) {
            ui.active = false;
            ui.paint(self.id, h, s)?;
            return Ok(None);
        }
        if matches!(action, Action::Save(_) | Action::Load(_)) {
            ui.panel = Panel::Closed;
            ui.hover = None;
        }
        if previous.0 != ui.panel && (previous.0 == Panel::Hidden || ui.panel == Panel::Hidden) {
            s.windows.display(self.id, h, ui.panel != Panel::Hidden)?;
        }
        if dismiss || previous != (ui.panel, ui.mode, ui.hover, ui.speed) {
            ui.paint(self.id, h, s)?
        }
        match action {
            Action::Quit | Action::Title => {
                Ok(Some(self.leave_classic(h, matches!(action, Action::Quit))?))
            }
            Action::Gain(channel) => {
                let value = s.sound.gain(channel);
                s.sound.set_gain(
                    self.id,
                    h,
                    channel,
                    if value >= 100 {
                        0
                    } else {
                        (value + 10).min(100)
                    },
                )?;
                ui.paint(self.id, h, s)?;
                Ok(busy)
            }
            Action::Stay if ui.paused() && ui.panel == Panel::Closed => {
                ui.resume(now, &mut self.state.vm, &mut self.state.until);
                Ok(busy)
            }
            Action::Voices => {
                s.sound.open_options();
                Ok(busy)
            }
            Action::Stay => Ok(if ui.mode == Mode::Manual { wait } else { busy }),
            Action::Next => unreachable!(),
            action => {
                self.slot_task(h, action)?;
                Ok(busy)
            }
        }
    }
}
