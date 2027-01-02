// SPDX-License-Identifier: MPL-2.0
//! The scenario keeps its wait while an input surface is open. A click is
//! consumed by exactly one surface, including when dismissing a window.
use super::*;
use crate::Profile;
use records::Preferences;
use serde_json::Value;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Hide,
    Save,
    Load,
    QuickSave,
    QuickLoad,
    Skip,
    Log,
    Auto,
    Settings,
    Replay,
    Title,
    Quit,
    Panic,
    Back,
    Menu,
    Older,
    Newer,
}
use Action::*;
const MENU: [(Action, &str); 12] = [
    (Auto, "自動送り"),
    (Skip, "スキップ"),
    (Log, "バックログ"),
    (Hide, "ウィンドウ消去"),
    (Replay, "直前の音声を再生"),
    (QuickLoad, "クイックロード"),
    (QuickSave, "クイックセーブ"),
    (Load, "ロード"),
    (Save, "セーブ"),
    (Settings, "設定"),
    (Title, "タイトルへ戻る"),
    (Quit, "終了"),
];
#[derive(Clone, Copy, Debug)]
pub(super) enum Panel {
    Menu(usize),
    History(usize),
    Config(usize),
    Title,
    Quit,
    Panic,
}
pub(super) struct Page {
    text: String,
    speaker: String,
    voice: Option<String>,
    data: Vec<u8>,
}
#[derive(Default)]
pub(super) struct Interface {
    pub initialized: bool,
    pub prefs: Preferences,
    pub panel: Option<Panel>,
    pub hover: Option<Action>,
    pub hidden: bool,
    pub checkpoint: bool,
    pub history: VecDeque<Page>,
    pub current: usize,
    pub resume_frame: Option<u64>,
    pub slot_focus: Option<usize>,
    notice: Option<(&'static str, u64)>,
    speakers: Vec<String>,
    actor: usize,
    default_font: Option<u16>,
}
pub(super) fn inside(input: InputFrame, [x, y, w, h]: [i32; 4]) -> bool {
    (x..x + w).contains(&input.pointer_x) && (y..y + h).contains(&input.pointer_y)
}
impl Interface {
    pub fn configure(&mut self, c: &Script, text: &mut dialogue::Settings) {
        for line in &c.lines {
            let Some((key, val)) = line.split_once(':') else {
                continue;
            };
            match key {
                "FONT_SIZE" => {
                    if let Ok(size @ 12..=48) = val.parse::<u16>() {
                        text.normal = size;
                    }
                }
                "NAME" => {
                    if let Some(name) = val.split(',').nth(1)
                        && !name.is_empty()
                        && name.len() <= 192
                        && !self.speakers.iter().any(|s| s == name)
                        && self.speakers.len() < 128
                    {
                        self.speakers.push(name.into())
                    }
                }
                _ => {}
            }
        }
        self.prefs.font = text.normal;
        self.default_font = Some(text.normal);
    }
    fn config_rows(&self, page: usize) -> Vec<(&'static str, String)> {
        let p = &self.prefs;
        let on = |v| if v { "ON".to_owned() } else { "OFF".to_owned() };
        match page {
            0 => vec![
                ("未読でスキップを止める", on(p.stop_unread)),
                ("選択時にスキップを解除", on(p.stop_choice)),
                ("スキップ中の演出を省略", on(p.suppress)),
                (
                    "右クリック",
                    ["メニュー", "枠を隠す", "スキップ", "オート", "パニック"][p.right as usize]
                        .into(),
                ),
                (
                    "ホイール",
                    if p.wheel_rewind {
                        "巻き戻し"
                    } else {
                        "ログ"
                    }
                    .into(),
                ),
                ("自動送りの間隔", p.speed.to_string()),
                ("Ctrl と Shift を入れ換える", on(p.swap)),
                ("グラフィック高速表示", on(p.fast_graphics)),
            ],
            1 => {
                let level = |i: usize| {
                    if p.mute[i] {
                        "OFF".into()
                    } else {
                        format!("{}%", p.volume[i])
                    }
                };
                let mut rows = vec![
                    ("ＢＧＭ", level(0)),
                    ("音声", level(1)),
                    ("効果音", level(2)),
                    ("クリック後も音声を続ける", on(p.keep_voice)),
                    ("全体音量", format!("{}%", p.master)),
                ];
                if let Some(name) = self.speakers.get(self.actor) {
                    rows.push(("キャラクター", name.clone()));
                    rows.push((
                        "個別音量",
                        format!("{}%", p.speakers.get(name).unwrap_or(&100)),
                    ));
                }
                rows
            }
            _ => vec![
                ("文字サイズ", format!("{} px", p.font)),
                ("太字", on(p.bold)),
                (
                    "表示間隔",
                    p.pace
                        .map(|n| format!("{} ms", n * 55))
                        .unwrap_or_else(|| "標準".into()),
                ),
                ("背景　赤", p.tint[0].to_string()),
                ("背景　緑", p.tint[1].to_string()),
                ("背景　青", p.tint[2].to_string()),
                ("不透明度", p.tint[3].to_string()),
            ],
        }
    }
    fn setting(&mut self, page: usize, row: usize, inc: i32) {
        let n =
            |a: u8, step: i32, lo: i32, hi: i32| (i32::from(a) + inc * step).clamp(lo, hi) as u8;
        let p = &mut self.prefs;
        match (page, row) {
            (0, 0) => p.stop_unread = !p.stop_unread,
            (0, 1) => p.stop_choice = !p.stop_choice,
            (0, 2) => p.suppress = !p.suppress,
            (0, 3) => p.right = (i32::from(p.right) + inc).rem_euclid(5) as u8,
            (0, 4) => p.wheel_rewind = !p.wheel_rewind,
            (0, 5) => p.speed = n(p.speed, 1, 1, 16),
            (0, 6) => p.swap = !p.swap,
            (0, 7) => p.fast_graphics = !p.fast_graphics,
            (1, 0..=2) if inc == 0 => p.mute[row] = !p.mute[row],
            (1, 0..=2) => p.volume[row] = n(p.volume[row], 5, 0, 100),
            (1, 3) => p.keep_voice = !p.keep_voice,
            (1, 4) => p.master = n(p.master, 5, 0, 100),
            (1, 5) if !self.speakers.is_empty() => {
                self.actor =
                    (self.actor as i32 + inc).rem_euclid(self.speakers.len() as i32) as usize
            }
            (1, 6) => {
                if let Some(name) = self.speakers.get(self.actor) {
                    let volume = p.speakers.entry(name.clone()).or_insert(100);
                    *volume = n(*volume, 5, 0, 100);
                }
            }
            (2, 0) => p.font = (i32::from(p.font) + inc).clamp(18, 24) as u16,
            (2, 1) => p.bold = !p.bold,
            (2, 2) => {
                p.pace = match p.pace.map_or(-1, |v| v as i32) + inc {
                    0..=10 => Some((p.pace.map_or(-1, |v| v as i32) + inc) as u32),
                    _ => None,
                }
            }
            (2, 3..=6) => p.tint[row - 3] = n(p.tint[row - 3], 15, 0, 255),
            _ => {}
        }
    }
}
impl Player {
    pub(super) fn notice(&mut self, msg: &'static str, now: u64) {
        self.ui.notice = Some((msg, now.saturating_add(1400)));
        self.dirty = true;
    }
    pub(super) fn wake_ui(&self, status: VmYield) -> VmYield {
        if self.skin.pending() || self.records.writer.is_some() && matches!(status, VmYield::Halted)
        {
            return VmYield::BudgetExhausted;
        }
        if matches!(status, VmYield::WaitForInput | VmYield::WaitUntil(_))
            && self.skin.active()
            && (self.ui.notice.is_some()
                || self.records.writer.is_some()
                || self.state.click
                    && self.state.menu.is_none()
                    && self.ui.panel.is_none()
                    && !self.ui.hidden)
        {
            return VmYield::BudgetExhausted;
        }
        status
    }
    pub(super) fn remember(&mut self, h: &dyn HostServices) {
        if !self.ui.checkpoint
            || self.state.text.is_empty()
            || !self.state.click
            || self.sound.is_some()
        {
            return;
        }
        self.ui.checkpoint = false;
        if self.replay.is_some() {
            return;
        }
        self.state.details.music_frame = self.music_position(h).ok().flatten();
        let Ok(data) = self.snapshot() else { return };
        let ui = &mut self.ui;
        ui.history.truncate(ui.current + 1);
        let speaker = self.state.speaker.clone();
        if !speaker.is_empty()
            && speaker.len() <= 192
            && ui.speakers.len() < 256
            && !ui.speakers.contains(&speaker)
        {
            ui.speakers.push(speaker.clone());
        }
        ui.history.push_back(Page {
            text: self.state.text.clone(),
            speaker,
            voice: self.state.line_voice.clone(),
            data,
        });
        while ui.history.len() > 96
            || ui.history.iter().map(|p| p.data.len()).sum::<usize>() > 12 << 20
        {
            ui.history.pop_front();
        }
        ui.current = ui.history.len().saturating_sub(1);
    }
    pub(super) fn resume_point(
        &mut self,
        h: &mut dyn HostServices,
        data: &[u8],
        down: u64,
    ) -> Result<()> {
        let clears = self.state.vars.system[100];
        let history = std::mem::take(&mut self.ui.history);
        let result = self.restore(data);
        self.ui.history = history;
        result?;
        self.records.changed = true;
        self.state.clears(clears.max(self.state.vars.system[100]))?;
        self.audio.shutdown(h)?;
        self.state.down = down;
        self.state.deadline = 0;
        self.state.dialogue.auto_until = None;
        self.state.dialogue.fast = false;
        self.state.dialogue.auto = 0;
        self.ui.checkpoint = false;
        if self.state.music > 0 {
            self.ui.resume_frame = self.state.details.music_frame;
            self.play(h, 0, &format!("M{:02}", self.state.music), true)?;
        }
        Ok(())
    }
    fn goto_history(&mut self, h: &mut dyn HostServices, i: usize, down: u64) -> Result<()> {
        if let Some(page) = self.ui.history.get(i) {
            let data = page.data.clone();
            self.resume_point(h, &data, down)?;
            self.ui.current = i;
        }
        Ok(())
    }
    fn replay_line(
        &mut self,
        h: &mut dyn HostServices,
        name: Option<String>,
        speaker: String,
    ) -> Result<()> {
        if let Some(name) = name {
            let path = VfsPath::new(Mount::Asset, &format!("voice/{}", component(&name)?))?;
            self.queue_sound(
                h,
                1,
                path,
                AudioParameters {
                    bus: PcmBus::Voice,
                    gain: self.ui.prefs.gain(1, &speaker),
                    ..Default::default()
                },
            )?;
        } else {
            self.notice("音声がありません", h.now_ms())
        }
        Ok(())
    }
    fn action(&mut self, h: &mut dyn HostServices, a: Action, input: InputFrame) -> Result<()> {
        self.dirty = true;
        self.ui.panel = None;
        self.ui.hover = None;
        let d = &mut self.state.dialogue;
        let auto = d.auto != 0;
        let fast = d.fast;
        d.auto = 0;
        d.fast = false;
        d.auto_until = None;
        match a {
            Auto => {
                if !auto {
                    d.auto = self.ui.prefs.speed
                }
            }
            Skip => d.fast = !fast,
            Hide => self.ui.hidden = true,
            Log => {
                if self.ui.history.is_empty() {
                    self.notice("履歴がありません", h.now_ms())
                } else {
                    self.ui.panel = Some(Panel::History(
                        self.ui.current.min(self.ui.history.len() - 1),
                    ))
                }
            }
            Menu => self.ui.panel = Some(Panel::Menu(0)),
            Title => self.ui.panel = Some(Panel::Title),
            Quit => self.ui.panel = Some(Panel::Quit),
            Panic => {
                if h.storage(self.id)?
                    .exists(&VfsPath::new(Mount::Asset, "panic.bmp")?)
                {
                    self.ui.panel = Some(Panel::Panic)
                } else {
                    self.notice("panic.bmp がありません", h.now_ms());
                }
            }
            Settings => {
                self.ui.actor = self
                    .ui
                    .speakers
                    .iter()
                    .position(|s| s == &self.state.speaker)
                    .unwrap_or(0);
                self.ui.panel = Some(Panel::Config(0))
            }
            Save | Load | QuickSave | QuickLoad if self.replay.is_some() => {
                self.notice("回想中は使用できません", h.now_ms())
            }
            Save | Load => self.open_slots(h, a == Save)?,
            QuickSave | QuickLoad => self.slot_action(h, records::QUICK, a == QuickSave)?,
            Replay => self.replay_line(
                h,
                self.state.last_voice.clone(),
                self.state.voice_speaker.clone(),
            )?,
            Older | Newer => {
                let i = if a == Older {
                    self.ui.current.saturating_sub(1)
                } else {
                    self.ui.current + 1
                };
                if i != self.ui.current {
                    self.goto_history(h, i, input.buttons_down)?;
                }
            }
            Back => {}
        }
        Ok(())
    }
    pub(super) fn interface_tick(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        edges: u64,
    ) -> Result<Option<VmYield>> {
        let pressed = |mask| edges & mask != 0;
        let click = pressed(buttons::MOUSE_LEFT);
        let accept = pressed(buttons::ENTER | buttons::SPACE);
        let cancel = pressed(buttons::MOUSE_RIGHT | buttons::ESCAPE);
        let hit = |r| click && inside(input, r);
        let now = h.now_ms();
        if self.ui.notice.is_some_and(|(_, end)| now >= end) {
            self.ui.notice = None;
            self.dirty = true;
        }
        if self.state.menu.is_some() {
            if self.ui.prefs.stop_choice
                && !matches!(self.state.menu, Some(super::Menu::Slots { .. }))
            {
                self.state.dialogue.fast = false;
                self.state.dialogue.auto = 0;
                self.state.dialogue.auto_until = None;
            }
            return Ok(None);
        }
        if self.ui.hidden {
            if click || accept || cancel || pressed(buttons::KEY_W) {
                self.ui.hidden = false;
                self.dirty = true;
            }
            return Ok(Some(VmYield::WaitForInput));
        }
        if let Some(panel) = self.ui.panel {
            if cancel {
                self.ui.panel = None;
                self.dirty = true;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            match panel {
                Panel::Menu(mut index) => {
                    if pressed(buttons::UP) {
                        index = (index + MENU.len() - 1) % MENU.len()
                    }
                    if pressed(buttons::DOWN) {
                        index = (index + 1) % MENU.len()
                    }
                    let hover = (0..MENU.len()).find(|&i| inside(input, menu_rect(i)));
                    if self.hover != [input.pointer_x, input.pointer_y]
                        && let Some(i) = hover
                    {
                        index = i;
                    }
                    self.hover = [input.pointer_x, input.pointer_y];
                    self.ui.panel = Some(Panel::Menu(index));
                    self.dirty = true;
                    if accept || click {
                        self.action(
                            h,
                            if click {
                                hover.map_or(Back, |i| MENU[i].0)
                            } else {
                                MENU[index].0
                            },
                            input,
                        )?;
                    }
                }
                Panel::Config(mut page) => {
                    if pressed(buttons::TAB) {
                        page = (page + 1) % 3
                    }
                    for i in 0..3 {
                        if hit(tab(i)) {
                            page = i
                        }
                    }
                    self.ui.panel = Some(Panel::Config(page));
                    if hit([532, 478, 148, 38]) || accept {
                        self.ui.panel = None
                    }
                    let change = (0..self.ui.config_rows(page).len()).find(|&i| {
                        hit(config_row(i))
                            && ((434..474).contains(&input.pointer_x)
                                || input.pointer_x >= 638
                                || page == 1 && i < 3 && input.pointer_x < 434)
                    });
                    if change.is_some() || hit([120, 478, 148, 38]) {
                        if let Some(row) = change {
                            self.ui.setting(
                                page,
                                row,
                                if input.pointer_x < 434 {
                                    0
                                } else if input.pointer_x < 556 {
                                    -1
                                } else {
                                    1
                                },
                            );
                        } else {
                            self.ui.prefs = Preferences {
                                font: self.ui.default_font.unwrap_or(19),
                                ..Default::default()
                            }
                        }
                        self.text_settings.normal = self.ui.prefs.font;
                        self.records.changed = true;
                        if page == 1 || change.is_none() {
                            for ch in 0..3 {
                                if !self.audio.is_pending(ch)
                                    && !matches!(h.audio_info(self.id, ch), Ok(Some(_)))
                                {
                                    continue;
                                }
                                self.audio.gain(
                                    h,
                                    ch,
                                    self.ui.prefs.gain(ch, &self.state.voice_speaker),
                                    30.,
                                )?;
                            }
                        }
                    }
                    self.dirty = true;
                }
                Panel::History(mut i) => {
                    let up = pressed(buttons::UP | buttons::WHEEL_UP | buttons::PAGE_UP)
                        || hit([74, 494, 110, 40]);
                    let down = pressed(buttons::DOWN | buttons::WHEEL_DOWN | buttons::PAGE_DOWN)
                        || hit([194, 494, 110, 40]);
                    if up {
                        i = i.saturating_sub(1)
                    }
                    if down {
                        i = (i + 1).min(self.ui.history.len() - 1)
                    }
                    self.ui.panel = Some(Panel::History(i));
                    self.dirty |= up || down;
                    if hit([316, 494, 110, 40]) || pressed(buttons::KEY_V) {
                        self.replay_line(
                            h,
                            self.ui.history[i].voice.clone(),
                            self.ui.history[i].speaker.clone(),
                        )?;
                    }
                    if hit([438, 494, 140, 40]) {
                        self.goto_history(h, i, input.buttons_down)?;
                    }
                    if hit([590, 494, 130, 40]) || accept || pressed(buttons::BACKSPACE) {
                        self.ui.panel = None;
                        self.dirty = true
                    }
                }
                Panel::Panic => {
                    if click || accept {
                        self.ui.panel = None;
                        self.dirty = true;
                    }
                }
                Panel::Quit => {
                    if hit([402, 311, 144, 40]) {
                        self.ui.panel = None;
                        self.dirty = true;
                    }
                    if hit([246, 311, 144, 40]) || accept {
                        self.ui.panel = None;
                        self.state.halted = true;
                        self.dirty = true;
                        return Ok(Some(VmYield::Halted));
                    }
                }
                Panel::Title => {
                    if hit([402, 311, 144, 40]) {
                        self.ui.panel = None;
                        self.dirty = true;
                    }
                    if hit([246, 311, 144, 40]) || accept {
                        self.audio.shutdown(h)?;
                        let s = &mut self.state;
                        *s = State {
                            vars: std::mem::take(&mut s.vars),
                            strings: std::mem::take(&mut s.strings),
                            default_names: std::mem::take(&mut s.default_names),
                            marks: std::mem::take(&mut s.marks),
                            seen: std::mem::take(&mut s.seen),
                            visited: std::mem::take(&mut s.visited),
                            progress_loaded: true,
                            ..Default::default()
                        };
                        s.vars.game_init();
                        self.replay = None;
                        self.ui.panel = None;
                        self.ui.history.clear();
                        self.ui.current = 0;
                        self.ui.checkpoint = false;
                        self.masks.reset();
                        self.transfer(&self.config.entry.clone(), false)?;
                        self.dirty = true;
                    }
                }
            }
            return Ok(Some(if self.ui.panel.is_none() || self.sound.is_some() {
                VmYield::BudgetExhausted
            } else {
                VmYield::WaitForInput
            }));
        }
        if !self.state.click && self.state.dialogue.timer != Some(true) {
            return Ok(None);
        }
        self.remember(h);
        if self.skin.active() && self.state.click {
            let frame = (now / self.skin.timing % u64::from(self.skin.frames)) as u32;
            self.dirty |= frame != self.skin.frame;
            self.skin.frame = frame;
        }
        if self.state.text.is_empty() {
            return Ok(None);
        }
        let hover = if self.skin.active() && !self.state.hidden && self.state.vars.system[150] == 0
        {
            self.skin
                .buttons(self.config.profile)
                .into_iter()
                .find(|b| inside(input, b.rect))
                .map(|b| b.action)
        } else {
            None
        };
        self.dirty |= hover != self.ui.hover;
        self.ui.hover = hover;
        if self.state.dialogue.auto != 0
            && self.config.profile == Profile::Marble65
            && hit([772, 410, 24, 170])
        {
            let speed = ((input.pointer_y - 429) / 8 + 1).clamp(1, 16) as u8;
            self.state.dialogue.auto = speed;
            self.state.dialogue.auto_until = None;
            self.ui.prefs.speed = speed;
            self.records.changed = true;
            self.dirty = true;
            return Ok(Some(VmYield::BudgetExhausted));
        }
        let a = if cancel {
            Some([Menu, Hide, Skip, Auto, Panic][self.ui.prefs.right as usize])
        } else if pressed(buttons::BACKSPACE) {
            Some(Log)
        } else if pressed(buttons::KEY_W) {
            Some(Hide)
        } else if pressed(buttons::KEY_S) {
            Some(Save)
        } else if pressed(buttons::KEY_L) {
            Some(Load)
        } else if pressed(buttons::KEY_Q) {
            Some(QuickSave)
        } else if pressed(buttons::KEY_V) {
            Some(Replay)
        } else if pressed(buttons::LEFT) {
            Some(Older)
        } else if pressed(buttons::RIGHT) {
            Some(Newer)
        } else if pressed(buttons::WHEEL_UP) {
            Some(if self.ui.prefs.wheel_rewind {
                Older
            } else {
                Log
            })
        } else if pressed(buttons::WHEEL_DOWN) && self.ui.prefs.wheel_rewind {
            Some(Newer)
        } else if click {
            hover
        } else {
            None
        };
        if let Some(a) = a {
            self.action(h, a, input)?;
            return Ok(Some(VmYield::BudgetExhausted));
        }
        if (click || accept || pressed(buttons::SHIFT | buttons::CTRL)) && self.state.dialogue.fast
        {
            self.state.dialogue.fast = false;
            self.dirty = true;
            if click || accept {
                return Ok(Some(VmYield::BudgetExhausted));
            }
        }
        Ok(None)
    }
}
fn menu_rect(i: usize) -> [i32; 4] {
    [263, 60 + 40 * i as i32, 274, 38]
}
fn tab(i: usize) -> [i32; 4] {
    [120 + 188 * i as i32, 94, 184, 38]
}
fn config_row(i: usize) -> [i32; 4] {
    [120, 140 + 41 * i as i32, 560, 38]
}
pub(super) fn panel(
    put: &mut impl FnMut(u32, [i32; 4], Option<Value>),
    id: u32,
    r: [i32; 4],
    c: [u8; 4],
) {
    put(id, r, Some(json!({"kind":"solid","color":c})))
}
pub(super) fn label(
    put: &mut impl FnMut(u32, [i32; 4], Option<Value>),
    id: u32,
    r: [i32; 4],
    text: &str,
    size: u16,
) {
    put(
        id,
        r,
        Some(
            json!({"kind":"text","font":"default","color":[31,43,55,255],"size":size,"text":text}),
        ),
    )
}
pub(super) fn button(
    put: &mut impl FnMut(u32, [i32; 4], Option<Value>),
    id: u32,
    [x, y, w, h]: [i32; 4],
    text: &str,
    active: bool,
) {
    panel(
        put,
        id,
        [x, y, w, h],
        if active {
            [160, 217, 255, 255]
        } else {
            [223, 231, 238, 255]
        },
    );
    label(put, id + 1, [x + 11, y + 6, w - 14, h - 6], text, 18);
}
impl Player {
    pub(super) fn draw_interface(&self, put: &mut impl FnMut(u32, [i32; 4], Option<Value>)) {
        let bg = [247, 248, 250, 255];
        if let Some(super::Menu::Slots { save, page, .. }) = &self.state.menu {
            panel(put, 290, [38, 25, 724, 556], bg);
            label(
                put,
                291,
                [60, 40, 680, 32],
                if *save {
                    "セーブ　　　スロット　　　　　更新日時　　　コメント"
                } else {
                    "ロード　　　スロット　　　　　更新日時　　　コメント"
                },
                21,
            );
            label(
                put,
                361,
                [68, 486, 325, 30],
                &format!("ページ　{} / 10", page + 1),
                18,
            );
            button(put, 363, [491, 480, 100, 36], "前へ", false);
            button(put, 365, [615, 480, 124, 36], "次へ", false);
            for (i, info) in self.records.info.iter().enumerate() {
                if let Some(d) = info {
                    put(
                        350 + i as u32,
                        [240, 87 + 36 * i as i32, 490, 29],
                        Some(
                            json!({"kind":"text","font":"default","size":15,"text":format!("{}    {}   {}",d.title.chars().take(12).collect::<String>(),d.date,d.comment)}),
                        ),
                    );
                }
            }
            if self.records.delete || self.records.overwrite || self.records.editing.is_some() {
                let caption = self.records.editing.as_ref().map_or(
                    if self.records.overwrite {
                        "上書きしますか？"
                    } else {
                        "このデータを削除しますか？"
                    },
                    |(_, s)| s.as_str(),
                );
                label(put, 370, [70, 537, 425, 30], caption, 19);
                button(put, 371, [508, 530, 115, 36], "ＯＫ", true);
                button(put, 373, [636, 530, 115, 36], "取消", false);
            } else {
                button(put, 375, [508, 530, 115, 36], "ＯＫ", true);
                button(put, 377, [636, 530, 115, 36], "取消", false);
            }
            if !self.records.overwrite
                && !self.records.delete
                && self.records.editing.is_none()
                && self
                    .records
                    .info
                    .get(self.state.selected)
                    .is_some_and(Option::is_some)
            {
                button(put, 371, [60, 530, 152, 36], "削除", false);
                button(put, 373, [224, 530, 174, 36], "コメント登録", false);
            }
        }
        if let Some((msg, _)) = self.ui.notice {
            panel(put, 590, [195, 22, 410, 48], bg);
            label(put, 591, [212, 33, 380, 32], msg, 19);
        }
        match self.ui.panel {
            None => {}
            Some(Panel::Menu(idx)) => {
                panel(put, 600, [254, 51, 292, 496], bg);
                for (i, (_, name)) in MENU.iter().enumerate() {
                    button(put, 601 + i as u32 * 2, menu_rect(i), name, i == idx)
                }
            }
            Some(Panel::Panic) => put(
                680,
                [0, 0, 800, 600],
                Some(json!({"kind":"image","asset":"panic.bmp"})),
            ),
            Some(Panel::Title | Panel::Quit) => {
                panel(put, 600, [212, 222, 376, 152], bg);
                label(
                    put,
                    601,
                    [256, 254, 316, 40],
                    if matches!(self.ui.panel, Some(Panel::Quit)) {
                        "ゲームを終了しますか？"
                    } else {
                        "タイトルへ戻りますか？"
                    },
                    22,
                );
                button(put, 602, [246, 311, 144, 40], "はい", true);
                button(put, 604, [402, 311, 144, 40], "いいえ", false);
            }
            Some(Panel::Config(page)) => {
                panel(put, 600, [92, 44, 616, 486], bg);
                label(put, 601, [120, 58, 250, 30], "環境設定", 21);
                for (i, name) in ["システム", "音声", "テキスト"].iter().enumerate() {
                    button(put, 602 + i as u32 * 2, tab(i), name, i == page)
                }
                for (i, (name, val)) in self.ui.config_rows(page).iter().enumerate() {
                    let [x, y, _, _] = config_row(i);
                    let id = 610 + i as u32 * 7;
                    if page == 1 && i < 3 {
                        label(
                            put,
                            id,
                            [x, y + 8, 310, 30],
                            &format!(
                                "{}　{}",
                                if self.ui.prefs.mute[i] { "□" } else { "■" },
                                name
                            ),
                            19,
                        );
                    } else {
                        label(put, id, [x, y + 8, 310, 30], name, 19);
                    }
                    button(put, id + 1, [434, y, 40, 38], "−", false);
                    label(put, id + 3, [486, y + 9, 140, 28], val, 17);
                    button(put, id + 4, [638, y, 42, 38], "＋", false);
                }
                button(put, 670, [120, 478, 148, 38], "初期設定", false);
                button(put, 672, [532, 478, 148, 38], "閉じる", true);
            }
            Some(Panel::History(i)) => {
                panel(put, 600, [52, 44, 696, 510], bg);
                label(
                    put,
                    601,
                    [76, 62, 600, 35],
                    &format!("バックログ　　 {} / {}", i + 1, self.ui.history.len()),
                    22,
                );
                for (j, p) in self.ui.history.iter().take(i + 1).rev().take(3).enumerate() {
                    let y = 356 - 125 * j as i32;
                    if j == 0 {
                        panel(put, 602, [68, y - 6, 660, 121], [212, 235, 250, 255])
                    }
                    label(
                        put,
                        603 + j as u32,
                        [82, y, 634, 112],
                        &format!("{}　{}", p.speaker, p.text),
                        19,
                    );
                }
                for (j, (x, w, name)) in [
                    (74, 110, "前へ"),
                    (194, 110, "次へ"),
                    (316, 110, "音声"),
                    (438, 140, "巻き戻す"),
                    (590, 130, "閉じる"),
                ]
                .iter()
                .enumerate()
                {
                    button(put, 612 + j as u32 * 2, [*x, 494, *w, 40], name, j == 4)
                }
            }
        }
    }
}
