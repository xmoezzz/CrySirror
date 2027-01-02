// SPDX-License-Identifier: MPL-2.0
//! Classic GDL opens its host popup from the mouse handler (00428030),
//! independently of the script's 85 polling loop. F4 sets the popup gate
//! (00435C50), F5 sets the save-item gate (00435C80 / 00426140).
use super::*;
use crysirror_core::service::EngineQuery;
use crysirror_runtime::classic::panel;
use std::collections::BTreeSet;

const FULLSCREEN: u32 = 1;
const HIDE: u32 = 2;
const OPTIONS: u32 = 3;
const LOAD: u32 = 4;
const SAVE: u32 = 5;
const SKIP_ALL: u32 = 6;
const SKIP_READ: u32 = 7;
const AUTO_PLAY: u32 = 8;
const LOG: u32 = 9;
const HELP: u32 = 10;
const TITLE: u32 = 11;
const QUIT: u32 = 12;
pub(super) const BGM: Rect = [88, 218, 464, 46];
pub(super) const SE: Rect = [88, 282, 464, 46];
const YES: Rect = [128, 268, 160, 40];
const NO: Rect = [352, 268, 160, 40];

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Classic {
    pub paused: Option<u64>,
    title: Option<String>,
    // Read state belongs to the ISF member and record, never the translated string.
    seen: BTreeMap<String, BTreeSet<u32>>,
    known: bool,
    pub(super) read_only: bool,
    fullscreen: bool,
    release: bool,
    pulse: bool,
    auto_pending: bool,
}

impl Classic {
    pub(super) fn merge_read(&mut self, previous: &mut Self) {
        for (key, lines) in std::mem::take(&mut previous.seen) {
            self.seen.entry(key).or_default().extend(lines)
        }
    }
}
impl Controls {
    pub fn paused(&self) -> bool {
        self.classic.paused.is_some()
    }
    pub fn mark_title(&mut self, vm: &Machine) {
        if vm.script.eq_ignore_ascii_case("TITLE.ISF") && self.classic.title.is_none() {
            self.classic.title = Some(vm.member());
        }
    }
    pub fn classic_line(&mut self, vm: &Machine, pc: u32, now: u64) {
        self.classic.auto_pending = true;
        self.classic.known = !self.classic.seen.entry(vm.member()).or_default().insert(pc);
        if self.classic.read_only && !self.classic.known {
            self.stop()
        }
        self.due = now.saturating_add(self.interval());
    }
    pub fn classic_advance(&mut self, now: u64) -> bool {
        // Original scripts also poll 85 until the key has been released.
        // A continuously held synthetic Enter traps them in the release loop.
        if std::mem::take(&mut self.classic.pulse) {
            return false;
        }
        self.classic.pulse = match self.mode {
            Mode::Manual => false,
            Mode::Skip => true,
            Mode::Auto => self.classic.auto_pending && now >= self.due,
        };
        if self.classic.pulse {
            self.classic.auto_pending = false;
        }
        self.classic.pulse
    }
    pub fn classic_auto_wait(&self, now: u64) -> bool {
        self.mode == Mode::Auto && self.classic.auto_pending && now < self.due
    }

    pub fn open_popup(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        s: &Services,
        input: InputFrame,
    ) -> Result<()> {
        let text = s.windows.dialogue_visible();
        let fullscreen = h.window_fullscreen(id)?.unwrap_or(self.classic.fullscreen);
        let items = [
            (
                FULLSCREEN,
                if fullscreen {
                    "ウィンドウモード"
                } else {
                    "フルスクリーンモード"
                },
                true,
            ),
            (HIDE, "ウィンドウの消去", text),
            (OPTIONS, "プロパティ", true),
            (LOAD, "LOAD", true),
            (SAVE, "SAVE", s.menu_focus && text),
            (SKIP_ALL, "メッセージスキップ", text),
            (SKIP_READ, "既読メッセージスキップ", text),
            (AUTO_PLAY, "オートクリック", text),
            (
                LOG,
                "既読メッセージの再表示",
                !s.windows.history().is_empty(),
            ),
            (HELP, "HELP", true),
            (
                TITLE,
                "タイトルに戻る",
                self.classic.title.is_some() && text,
            ),
            (QUIT, "ゲーム終了", true),
        ];
        let at = [
            input.pointer_x.clamp(0, 640 - 220),
            input.pointer_y.clamp(0, 480 - 24 * items.len() as i32),
        ];
        let commands = panel::open_menu(&items, at);
        let bar = commands
            .last()
            .and_then(|v| v["id"].as_u64())
            .context("missing context menu id")? as u32;
        h.submit_engine(id, 1, &serde_json::to_vec(&json!({"ui":commands}))?)?;
        self.classic.fullscreen = fullscreen;
        self.classic.paused = Some(h.now_ms());
        self.panel = Panel::Popup(bar);
        self.notice.clear();
        self.stop();
        Ok(())
    }

    pub(super) fn poll_popup(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        s: &Services,
        bar: u32,
        keys: u64,
    ) -> Result<Action> {
        let open: Option<bool> =
            serde_json::from_slice(&h.query_engine(id, EngineQuery::ContextMenuOpen(bar))?)?;
        let cancel = keys & buttons::MOUSE_RIGHT != 0;
        if open == Some(true) && !cancel {
            return Ok(Action::Stay);
        }
        let chosen = if open == Some(false) {
            panel::poll_menu(h, id)?
        } else {
            None
        };
        h.submit_engine(
            id,
            1,
            &serde_json::to_vec(&json!({"ui":[{"op":"remove_menu","id":bar}]}))?,
        )?;
        self.panel = Panel::Closed;
        let text = s.windows.dialogue_visible();
        match chosen {
            Some(FULLSCREEN) => {
                self.classic.fullscreen = !self.classic.fullscreen;
                h.submit_engine(
                    id,
                    1,
                    &serde_json::to_vec(
                        &json!({"ui":[{"op":"set_fullscreen","enabled":self.classic.fullscreen}]}),
                    )?,
                )?;
            }
            Some(HIDE) if text => self.panel = Panel::Hidden,
            Some(OPTIONS) => self.panel = Panel::Options,
            Some(LOAD | SAVE) if chosen == Some(LOAD) || s.menu_focus && text => {
                self.panel = Panel::Slots {
                    save: chosen == Some(SAVE),
                    page: 0,
                    confirm: None,
                };
                return Ok(Action::List);
            }
            Some(SKIP_ALL | SKIP_READ) if text => {
                self.classic.read_only = chosen == Some(SKIP_READ);
                if !self.classic.read_only || self.classic.known {
                    self.mode = Mode::Skip
                }
            }
            Some(AUTO_PLAY) if text => self.mode = Mode::Auto,
            Some(LOG) if !s.windows.history().is_empty() => self.panel = Panel::Log(0),
            Some(HELP) => self.panel = Panel::Help,
            Some(TITLE) if self.classic.title.is_some() && text => {
                self.panel = Panel::Confirm(false)
            }
            Some(QUIT) => self.panel = Panel::Confirm(true),
            _ => {}
        }
        Ok(Action::Stay)
    }

    pub(super) fn classic_panel(&self, ops: &mut Layers, s: &Services) {
        match self.panel {
            Panel::Options => {
                ops.button(BGM, &format!("BGM     {}%", s.sound.gain(1)), false);
                ops.button(SE, &format!("SE       {}%", s.sound.gain(2)), false);
            }
            Panel::Confirm(quit) => {
                ops.solid([72, 151, 496, 193], [31, 34, 57, 251]);
                ops.text(
                    [125, 192, 410, 44],
                    if quit {
                        "ゲームを終了しますか？"
                    } else {
                        "タイトルに戻りますか？"
                    },
                    20,
                );
                ops.button(YES, "   はい", false);
                ops.button(NO, "   いいえ", false);
            }
            Panel::Help => {
                ops.solid([26, 20, 588, 440], [31, 34, 57, 251]);
                for (i, line) in [
                    "HELP",
                    "左クリック / Enter     メッセージ送り",
                    "右クリック     メニューを表示・閉じる",
                    "ウィンドウの消去     クリックで表示を復帰",
                    "スキップ / オート     左クリックで解除",
                    "既読メッセージの再表示     ↑ ↓ でページ移動",
                    "プロパティ     自動送りの間隔・音量を変更",
                ]
                .iter()
                .enumerate()
                {
                    ops.text([48, 52 + 46 * i as i32, 550, 36], line, 18);
                }
                ops.button(CLOSE, "Close", false);
            }
            _ => {}
        }
    }
    pub(super) fn confirm(&mut self, input: InputFrame, keys: u64, quit: bool) -> Action {
        let click = keys & buttons::MOUSE_LEFT != 0;
        if click && hit(YES, input) {
            self.panel = Panel::Closed;
            return if quit { Action::Quit } else { Action::Title };
        }
        if keys & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0 || click && hit(NO, input) {
            self.panel = Panel::Closed
        }
        Action::Stay
    }
    pub fn consume_release(&mut self, input: InputFrame) -> bool {
        if !self.classic.release {
            return false;
        }
        let buttons = buttons::MOUSE_LEFT | buttons::MOUSE_RIGHT | buttons::ENTER;
        self.classic.release =
            input.buttons_pressed & buttons == 0 && input.buttons_down & buttons != 0;
        self.classic.release
    }
    pub(super) fn resume(&mut self, now: u64, vm: &mut Machine, until: &mut u64) {
        let Some(start) = self.classic.paused.take() else {
            return;
        };
        // Keep the remaining wait and elapsed FA counter even across slot loads.
        *until = now.saturating_add(until.saturating_sub(start));
        vm.deadline = now.saturating_add(vm.deadline.saturating_sub(start));
        if let Some((at, base)) = vm.counter {
            vm.counter = Some((now, base.wrapping_add(start.saturating_sub(at) as i32)));
        }
        self.due = now.saturating_add(self.interval());
        self.classic.release = true;
        self.classic.pulse = false;
        self.classic.auto_pending = true;
    }
}

impl Player {
    pub(super) fn leave_classic(
        &mut self,
        h: &mut dyn HostServices,
        quit: bool,
    ) -> Result<VmYield> {
        let state = &mut self.state;
        state.services.windows.display(self.id, h, false)?;
        state.services.animation.release(self.id, h)?;
        self.audio.shutdown(h)?;
        if quit {
            state.halted = true;
            return Ok(VmYield::Halted);
        }
        let title = state
            .ui
            .classic
            .title
            .as_ref()
            .context("missing ISF title")?;
        state.vm.return_title(title)?;
        state.ui.classic.paused = None;
        state.ui.stop();
        state.ui.classic.release = true;
        state.services.regions = Default::default();
        state.services.chapter.clear();
        state.services.text_focus = false;
        state.services.menu_focus = false;
        state.services.wait_voice = false;
        state.click = false;
        state.until = 0;
        self.audio = PreparedAudioChannels::new(self.id);
        Ok(VmYield::BudgetExhausted)
    }
}
