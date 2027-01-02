// SPDX-License-Identifier: MPL-2.0
//! TFormMain.PopupMenuMain and the modal VCL forms. The popup owns input
//! until dismissal. The retained scenario layers remain underneath it.
use super::*;

pub(super) const FIRST: u32 = 432;
pub(super) const END: u32 = 512;
const WIDTH: i32 = 236;
const ROW: i32 = 25;
const CHILD: i32 = 176;
const GRAY: [u8; 4] = [212, 208, 200, 255];
const BLUE: [u8; 4] = [10, 36, 106, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255; 4];

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Options {
    pub(super) speed: u8,
    pub(super) audio: [bool; 3],
    pub(super) effects: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            speed: 2,
            audio: [true; 3],
            effects: true,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Menu {
    popup: Option<Popup>,
    hidden_since: Option<u64>,
    pub(super) skipping: bool,
}
impl Menu {
    pub(super) fn valid(&self, script: &script::State) -> bool {
        if self.hidden_since.is_some() {
            return !self.skipping && self.popup.is_none() && script.message_visible();
        }
        self.popup.as_ref().is_none_or(|p| {
            (0..=640 - WIDTH).contains(&p.x)
                && (0..480).contains(&p.y)
                && p.submenu
                    .is_none_or(|i| p.view == View::Root && matches!(i, Save | Load))
                && !matches!(p.focus, Some(Slot(8..) | Audio(3..)))
                && !self.skipping
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum View {
    Root,
    Options,
    About,
    Return,
    Exit,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Item {
    Hide,
    Skip,
    Save,
    Load,
    Settings,
    Version,
    Title,
    Quit,
    Slot(u8),
    Screen,
    Faster,
    Slower,
    Audio(u8),
    Effects,
    Accept,
    Yes,
    No,
}
use Item::*;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Popup {
    since: u64,
    x: i32,
    y: i32,
    pointer: [i32; 2],
    view: View,
    focus: Option<Item>,
    submenu: Option<Item>,
    slots: u8,
    fullscreen: Option<bool>,
    changed: bool,
}

struct Entry {
    item: Item,
    rect: [i32; 4],
    label: String,
    enabled: bool,
}

impl Entry {
    fn hit(&self, [x, y]: [i32; 2]) -> bool {
        let [l, t, w, h] = self.rect;
        (l..l + w).contains(&x) && (t..t + h).contains(&y)
    }
}

#[derive(Default)]
struct Layout {
    boxes: Vec<([i32; 4], [u8; 4])>,
    captions: Vec<([i32; 4], String, [u8; 4])>,
    rows: Vec<Entry>,
}
impl Layout {
    fn panel(&mut self, [x, y, w, h]: [i32; 4]) {
        self.boxes.extend([
            ([x + 3, y + 3, w, h], [0, 0, 0, 75]),
            ([x, y, w, h], [64, 64, 64, 255]),
            ([x, y, w - 2, h - 2], WHITE),
            ([x + 2, y + 2, w - 4, h - 4], GRAY),
        ]);
    }
    fn caption(&mut self, x: i32, y: i32, w: i32, label: &str, color: [u8; 4]) {
        self.captions.push(([x, y, w, 22], label.into(), color));
    }
    fn row(&mut self, item: Item, rect: [i32; 4], label: impl Into<String>, enabled: bool) {
        self.rows.push(Entry {
            item,
            rect,
            label: label.into(),
            enabled,
        });
    }
    fn form(&mut self, title: &str, top: i32, height: i32) {
        self.panel([124, top, 392, height]);
        self.boxes.push(([128, top + 4, 384, 26], BLUE));
        self.caption(136, top + 7, 368, title, WHITE);
    }
    fn at(&self, p: [i32; 2]) -> Option<&Entry> {
        self.rows.iter().rev().find(|r| r.hit(p))
    }
    fn enabled(&self, item: Item) -> bool {
        self.rows.iter().any(|r| r.item == item && r.enabled)
    }
    fn next(&self, focus: Option<Item>, child: bool, reverse: bool) -> Option<Item> {
        let mut items = self
            .rows
            .iter()
            .filter(|r| r.enabled && matches!(r.item, Slot(_)) == child)
            .map(|r| r.item)
            .collect::<Vec<_>>();
        if reverse {
            items.reverse();
        }
        let i = items
            .iter()
            .position(|i| Some(*i) == focus)
            .map_or(0, |i| i + 1);
        items.get(i).or_else(|| items.first()).copied()
    }
    fn draw(&self, p: &Popup) -> Vec<Value> {
        let mut ops = vec![];
        let mut put = |rect: [i32; 4], paint: Value| {
            let id = FIRST + ops.len() as u32;
            ops.push(
                json!({"op":"put","layer":{"id":id,"order":[id,0],"rect":rect,"paint":paint}}),
            );
        };
        let solid = |color: [u8; 4]| json!({"kind":"solid","color":color});
        let text = |label: &str, color: [u8; 4]| json!({"kind":"text","font":"default","size":16,"text":label,"color":color});
        for &(rect, color) in &self.boxes {
            put(rect, solid(color));
        }
        for (rect, label, color) in &self.captions {
            put(*rect, text(label, *color));
        }
        for r in &self.rows {
            let [x, y, w, h] = r.rect;
            let selected = Some(r.item) == p.focus || Some(r.item) == p.submenu;
            let ink = if !r.enabled {
                [125, 125, 125, 255]
            } else if selected {
                WHITE
            } else {
                BLACK
            };
            let mut pad = 16;
            if p.view != View::Root {
                put(r.rect, solid([85, 85, 85, 255]));
                put([x, y, w - 1, h - 1], solid(WHITE));
                put(
                    [x + 2, y + 2, w - 4, h - 4],
                    solid(if selected { BLUE } else { GRAY }),
                );
                pad = ((w - 16 * r.label.chars().count() as i32) / 2).max(4);
            } else if selected {
                put(r.rect, solid(BLUE));
            }
            put(
                [x + pad, y + (h - 21) / 2, w - pad - 2, 22],
                text(&r.label, ink),
            );
            if matches!(r.item, Save | Load) {
                put([x + w - 21, y + 2, 19, 22], text("▶", ink));
            }
        }
        ops
    }
}

impl Popup {
    // 0x43F350: form state 9 exposes the scenario actions. +0x6CC
    // gates both slot trees. Modes 15..17 also disable message skip.
    fn layout(&self, state: &State, options: Options) -> Layout {
        let mut out = Layout::default();
        let script = &state.script;
        let play = state.page == Page::Play;
        match self.view {
            View::Root => {
                let mut rows = vec![];
                if play {
                    rows.extend([
                        (Hide, "ウィンドウの消去", script.message_visible()),
                        (Skip, "メッセージスキップ", script.can_skip()),
                    ]);
                    if script.slot_allowed() || script.message_visible() {
                        rows.extend([
                            (Save, "セーブ", script.slot_allowed()),
                            (Load, "ロード", script.slot_allowed()),
                        ]);
                    }
                }
                rows.extend([
                    (Settings, "設定", true),
                    (Version, "バージョン情報", true),
                    (Title, "タイトルメニューに戻る", state.page != Page::Menu),
                    (Quit, "ゲームの終了", true),
                ]);
                let separators = if rows.len() == 8 { 3 } else { 2 };
                let height = 8 + ROW * rows.len() as i32 + 8 * separators;
                let top = self.y.min(480 - height);
                out.panel([self.x, top, WIDTH, height]);
                let mut y = top + 4;
                for (action, label, enabled) in rows {
                    if matches!(action, Save | Version | Title) {
                        out.boxes
                            .push(([self.x + 5, y + 3, WIDTH - 10, 1], [130, 130, 130, 255]));
                        out.boxes.push(([self.x + 5, y + 4, WIDTH - 10, 1], WHITE));
                        y += 8;
                    }
                    out.row(action, [self.x + 4, y, WIDTH - 8, ROW], label, enabled);
                    y += ROW;
                }
                if let Some(action @ (Save | Load)) = self.submenu
                    && let Some(row) = out.rows.iter().find(|r| r.item == action && r.enabled)
                {
                    let x = if self.x + WIDTH + CHILD <= 640 {
                        self.x + WIDTH - 4
                    } else {
                        self.x - CHILD + 4
                    };
                    let top = (row.rect[1] - 4).min(480 - 8 - ROW * 8);
                    out.panel([x, top, CHILD, 8 + ROW * 8]);
                    for n in 0..8 {
                        let used = self.slots & (1 << n) != 0;
                        let name = if action == Save {
                            "セーブ"
                        } else {
                            "ロード"
                        };
                        let mark = if used { "●" } else { "　" };
                        out.row(
                            Slot(n),
                            [x + 4, top + 4 + ROW * i32::from(n), CHILD - 8, ROW],
                            format!("{name}データ　{}{mark}", n + 1),
                            action == Save || used,
                        );
                    }
                }
            }
            View::Options => {
                out.form("設定", 67, 346);
                out.caption(150, 115, 150, "画面の設定", BLACK);
                out.row(
                    Screen,
                    [320, 110, 164, 29],
                    if self.fullscreen == Some(true) {
                        "ウィンドウ"
                    } else {
                        "フルスクリーン"
                    },
                    self.fullscreen.is_some(),
                );
                out.caption(150, 153, 150, "メッセージの設定", BLACK);
                out.row(Faster, [320, 148, 40, 29], "←", options.speed > 0);
                out.caption(
                    380,
                    153,
                    60,
                    ["最速", "速い", "普通", "遅い"][options.speed as usize],
                    BLACK,
                );
                out.row(Slower, [444, 148, 40, 29], "→", options.speed < 3);
                for (n, (name, value)) in [
                    "ＢＧＭの設定",
                    "効果音の設定",
                    "ボイスの設定",
                    "エフェクトの設定",
                ]
                .into_iter()
                .zip(options.audio.into_iter().chain([options.effects]))
                .enumerate()
                {
                    let y = 186 + 38 * n as i32;
                    out.caption(150, y + 5, 160, name, BLACK);
                    out.row(
                        if n == 3 { Effects } else { Audio(n as u8) },
                        [320, y, 164, 29],
                        if value { "あり" } else { "なし" },
                        true,
                    );
                }
                out.row(Accept, [264, 365, 112, 30], "ＯＫ", true);
            }
            View::About => {
                out.form("バージョン情報", 165, 150);
                out.caption(249, 215, 160, "Version.1.00", BLACK);
                out.row(Accept, [264, 262, 112, 30], "ＯＫ", true);
            }
            View::Return | View::Exit => {
                let back = self.view == View::Return;
                out.form(
                    if back {
                        "タイトルメニューに戻る"
                    } else {
                        "ゲームの終了"
                    },
                    165,
                    150,
                );
                out.caption(
                    if back { 166 } else { 211 },
                    215,
                    340,
                    if back {
                        "タイトルへ戻ってもよろしいですか？"
                    } else {
                        "終了してもよろしいですか？"
                    },
                    BLACK,
                );
                out.row(Yes, [182, 262, 112, 30], "はい", true);
                out.row(No, [346, 262, 112, 30], "いいえ", true);
            }
        }
        out
    }
}

impl Popup {
    fn input(&mut self, layout: &Layout, point: [i32; 2], keys: u64) -> Option<Item> {
        if keys & buttons::MOUSE_RIGHT != 0 {
            return Some(No);
        }
        if keys & buttons::ESCAPE != 0 {
            return if self.submenu.is_some() {
                self.focus = self.submenu.take();
                None
            } else {
                Some(No)
            };
        }
        let click = keys & buttons::MOUSE_LEFT != 0;
        if click || self.pointer != point {
            self.pointer = point;
            if let Some(r) = layout.at(point) {
                self.focus = r.enabled.then_some(r.item);
                if !matches!(r.item, Slot(_)) {
                    self.submenu = self.focus.filter(|i| matches!(i, Save | Load));
                }
                if click {
                    return self.focus;
                }
            } else if click && self.view == View::Root {
                return Some(No);
            } else if self.view == View::Root {
                self.focus = None;
            }
        }
        if self.view == View::Root && keys & buttons::LEFT != 0 {
            self.focus = self.submenu.take().or(self.focus);
        } else if keys & (buttons::UP | buttons::DOWN) != 0
            || (self.view != View::Root && keys & (buttons::LEFT | buttons::RIGHT) != 0)
        {
            self.focus = layout.next(
                self.focus,
                self.submenu.is_some(),
                keys & (buttons::UP | buttons::LEFT) != 0,
            );
        } else if keys & (buttons::ENTER | buttons::SPACE) != 0
            || (keys & buttons::RIGHT != 0 && matches!(self.focus, Some(Save | Load)))
        {
            return self.focus.filter(|i| layout.enabled(*i));
        }
        None
    }
}
impl Player {
    pub(super) fn options(&self) -> Options {
        self.state
            .progress
            .as_ref()
            .map_or_else(Options::default, |p| p.options)
    }
    fn option(&mut self, h: &mut dyn HostServices, item: Item) -> Result<()> {
        let mut options = self.options();
        match item {
            Faster => options.speed = options.speed.saturating_sub(1),
            Slower => options.speed = (options.speed + 1).min(3),
            Effects => options.effects = !options.effects,
            Audio(n @ 0..=2) => {
                let enabled = &mut options.audio[n as usize];
                *enabled = !*enabled;
                if !*enabled {
                    self.audio.stop(h, n.into(), 0.)?;
                }
            }
            _ => bail!("invalid option"),
        }
        let profile = self.state.progress.as_mut().context("missing profile")?;
        profile.options = options;
        if item == Audio(0) && options.audio[0] {
            match self.state.page {
                Page::Play => {
                    if let Some((path, looping)) = self.state.script.music.clone() {
                        self.sound(h, true, &path, looping)?;
                    }
                }
                Page::Menu | Page::Load | Page::Extra => {
                    self.sound(h, true, "mmkmenu.mid", true)?
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn resume_clocks(&mut self, from: u64, now: u64) {
        self.state.script.rebase(from, now);
        if let Some(clock) = &mut self.state.clock {
            *clock = clock.saturating_add(now.saturating_sub(from));
        }
    }
    fn dismiss(&mut self, h: &mut dyn HostServices, since: u64) -> Result<Option<VmYield>> {
        self.resume_clocks(since, h.now_ms());
        self.replace_layers(h, vec![], FIRST)?;
        Ok(Some(VmYield::BudgetExhausted))
    }
    pub(super) fn menu_tick(
        &mut self,
        h: &mut dyn HostServices,
        f: InputFrame,
        keys: u64,
    ) -> Result<Option<VmYield>> {
        let point = [f.pointer_x, f.pointer_y];
        let now = h.now_ms();
        if let Some(since) = self.state.menu.hidden_since {
            if keys
                & (buttons::MOUSE_LEFT
                    | buttons::MOUSE_RIGHT
                    | buttons::ESCAPE
                    | buttons::SPACE
                    | buttons::ENTER)
                == 0
            {
                return Ok(Some(VmYield::WaitForInput));
            }
            self.state.menu.hidden_since = None;
            self.resume_clocks(since, now);
            self.repaint_dialogue(h)?;
            return Ok(Some(VmYield::BudgetExhausted));
        }
        if self.state.menu.skipping {
            if self.state.page != Page::Play || self.state.script.stop_skipping() {
                self.state.menu.skipping = false;
            } else if keys
                & (buttons::MOUSE_LEFT
                    | buttons::MOUSE_RIGHT
                    | buttons::ESCAPE
                    | buttons::SPACE
                    | buttons::ENTER)
                != 0
            {
                self.state.menu.skipping = false;
                return Ok(Some(VmYield::BudgetExhausted));
            }
        }
        let previous = self.state.menu.popup.take();
        let mut p = if let Some(p) = &previous {
            p.clone()
        } else {
            if keys & buttons::MOUSE_RIGHT == 0
                || matches!(self.state.page, Page::Album | Page::Quit)
                || (self.state.page == Page::Play
                    && (!self.state.script.popup_allowed() || self.program.is_none()))
            {
                return Ok(None);
            }
            self.reveal_tick(h, keys)?;
            let mut slots = 0;
            if self.state.page == Page::Play && self.state.script.slot_allowed() {
                let storage = h.storage(self.id)?;
                for n in 0..8 {
                    if storage
                        .metadata(Mount::Save, slots::path(n)?.relative())?
                        .is_some_and(|m| !m.is_directory)
                    {
                        slots |= 1 << n;
                    }
                }
            }
            Popup {
                since: now,
                x: point[0].clamp(0, 640 - WIDTH),
                y: point[1].clamp(0, 479),
                view: View::Root,
                pointer: point,
                focus: None,
                submenu: None,
                slots,
                fullscreen: None,
                changed: false,
            }
        };
        if p.view == View::Options {
            p.fullscreen = h.window_fullscreen(self.id)?;
        }
        if previous.is_some() {
            let layout = p.layout(&self.state, self.options());
            if let Some(action) = p.input(&layout, point, keys) {
                match action {
                    No | Accept => {
                        if p.view == View::Options && p.changed {
                            let profile =
                                self.state.progress.as_ref().context("missing profile")?;
                            self.saving = Some(h.storage(self.id)?.begin_write_atomic(
                                &progress::Progress::path()?,
                                serde_json::to_vec(profile)?.into(),
                            )?);
                        }
                        return self.dismiss(h, p.since);
                    }
                    Hide => {
                        self.state.menu.hidden_since = Some(p.since);
                        self.replace_layers(h, vec![], 16)?;
                        return Ok(Some(VmYield::WaitForInput));
                    }
                    Skip => {
                        self.state.menu.skipping = true;
                        return self.dismiss(h, p.since);
                    }
                    Save | Load => {
                        p.submenu = Some(action);
                        if keys & buttons::MOUSE_LEFT == 0 {
                            p.focus = p
                                .layout(&self.state, self.options())
                                .next(None, true, false);
                        }
                    }
                    Slot(n) => {
                        let result = self.dismiss(h, p.since)?;
                        match p.submenu {
                            Some(Save) => self.save_slot(h, n)?,
                            Some(Load) => self.load_slot(h, n)?,
                            _ => bail!("no slot menu"),
                        }
                        return Ok(result);
                    }
                    Version | Title | Quit | Settings => {
                        p.submenu = None;
                        (p.view, p.focus) = match action {
                            Version => (View::About, Some(Accept)),
                            Title => (View::Return, Some(No)),
                            Quit => (View::Exit, Some(No)),
                            _ => {
                                p.fullscreen = h.window_fullscreen(self.id)?;
                                (View::Options, Some(Accept))
                            }
                        };
                    }
                    Yes => {
                        self.audio.shutdown(h)?;
                        self.layers(h, vec![])?;
                        self.program = None;
                        self.shown = None;
                        self.state.script = Default::default();
                        self.state.clock = None;
                        self.state.hover = None;
                        self.state.page = if p.view == View::Exit {
                            Page::Quit
                        } else {
                            Page::Menu
                        };
                        return Ok(Some(if self.state.page == Page::Quit {
                            VmYield::Halted
                        } else {
                            VmYield::BudgetExhausted
                        }));
                    }
                    Screen => {
                        let enabled = !p.fullscreen.context("missing display mode")?;
                        h.submit_engine(
                            self.id,
                            1,
                            &serde_json::to_vec(
                                &json!({"ui":[{"op":"set_fullscreen","enabled":enabled}]}),
                            )?,
                        )?;
                    }
                    Faster | Slower | Audio(_) | Effects => {
                        self.option(h, action)?;
                        p.changed = true;
                    }
                }
            }
        }
        // Moving within a row does not change any retained layer.
        if previous.is_none_or(|mut old| {
            old.pointer = p.pointer;
            old != p || keys != 0
        }) {
            let layers = p.layout(&self.state, self.options()).draw(&p);
            self.replace_layers(h, layers, FIRST)?;
        }
        let poll = p.view == View::Options;
        self.state.menu.popup = Some(p);
        Ok(Some(if poll {
            VmYield::BudgetExhausted
        } else {
            VmYield::WaitForInput
        }))
    }
}
