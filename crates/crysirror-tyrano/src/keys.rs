// SPDX-License-Identifier: MPL-2.0
//! Keyboard and mouse-button actions (`kag.key_mouse.js`).
//!
//! 4.x and later read `window.__tyrano_key_config` (`data/system/KeyConfig.js`):
//! `key` maps a `keyCode` (4.x) or a `KeyboardEvent.key` name (4.50+
//! name form, 5.x/6.x) to an action, `mouse` maps `right`, `center`,
//! `wheel_up`/`wheel_down`. An action is a name with options
//! (`"ok -a"`, `"focus_index index=1"`), a function, or (4.x gestures) an
//! object with `action`. Without a key configuration (2.x–3.x),
//! Enter/Space click the event layer, Escape hides the message window
//! and a right click opens the menu while its button shows, else hides
//! the message window.
//!
//! The host's buttons are mapped to their browser `keyCode`/`key`.
//! Keyboard focus follows the plugin tab order. Unsupported actions are reported once.
use crate::dom::Id;
use crate::vm::{Pm, Vm};
use anyhow::Result;
use crysirror_core::service::buttons as b;
use serde_json::Value as J;

/// Host button → (`keyCode`, `key`).
const KEYS: &[(u64, u32, &str)] = &[
    (b::ENTER, 13, "Enter"),
    (b::SPACE, 32, " "),
    (b::ESCAPE, 27, "Escape"),
    (b::TAB, 9, "Tab"),
    (b::BACKSPACE, 8, "Backspace"),
    (b::SHIFT, 16, "Shift"),
    (b::CTRL, 17, "Control"),
    (b::ALT, 18, "Alt"),
    (b::LEFT, 37, "ArrowLeft"),
    (b::UP, 38, "ArrowUp"),
    (b::RIGHT, 39, "ArrowRight"),
    (b::DOWN, 40, "ArrowDown"),
    (b::PAGE_UP, 33, "PageUp"),
    (b::PAGE_DOWN, 34, "PageDown"),
    (b::END, 35, "End"),
    (b::HOME, 36, "Home"),
    (b::INSERT, 45, "Insert"),
    (b::DELETE, 46, "Delete"),
    (b::KEY_0, 48, "0"),
    (b::KEY_1, 49, "1"),
    (b::KEY_2, 50, "2"),
    (b::KEY_3, 51, "3"),
    (b::KEY_4, 52, "4"),
    (b::KEY_5, 53, "5"),
    (b::KEY_6, 54, "6"),
    (b::KEY_7, 55, "7"),
    (b::KEY_8, 56, "8"),
    (b::KEY_9, 57, "9"),
    (b::KEY_A, 65, "a"),
    (b::KEY_B, 66, "b"),
    (b::KEY_C, 67, "c"),
    (b::KEY_D, 68, "d"),
    (b::KEY_E, 69, "e"),
    (b::KEY_F, 70, "f"),
    (b::KEY_H, 72, "h"),
    (b::KEY_I, 73, "i"),
    (b::KEY_J, 74, "j"),
    (b::KEY_L, 76, "l"),
    (b::KEY_M, 77, "m"),
    (b::KEY_N, 78, "n"),
    (b::KEY_Q, 81, "q"),
    (b::KEY_R, 82, "r"),
    (b::KEY_S, 83, "s"),
    (b::KEY_T, 84, "t"),
    (b::KEY_V, 86, "v"),
    (b::KEY_W, 87, "w"),
    (b::KEY_Z, 90, "z"),
    (b::F1, 112, "F1"),
    (b::F2, 113, "F2"),
    (b::F3, 114, "F3"),
    (b::F4, 115, "F4"),
    (b::F5, 116, "F5"),
    (b::F6, 117, "F6"),
    (b::F7, 118, "F7"),
    (b::F8, 119, "F8"),
    (b::F9, 120, "F9"),
    (b::F10, 121, "F10"),
    (b::F11, 122, "F11"),
    (b::F12, 123, "F12"),
];

#[derive(Debug, Default)]
pub struct Keys {
    /// `__tyrano_key_config` once read (`Null` when the game has none).
    config: Option<J>,
    down: u64,
    /// `holdskip` started skipping on this button.
    hold: Option<u64>,
    reported: std::collections::BTreeSet<String>,
}

impl Vm {
    fn key_config(&mut self) -> J {
        if let Some(c) = &self.keys.config {
            return c.clone();
        }
        let s = self.emb_string("typeof __tyrano_key_config === 'undefined' ? 'null' : JSON.stringify(__tyrano_key_config, function (k, v) { return typeof v === 'function' ? '__function__' : v; })");
        let c: J = serde_json::from_str(&s).unwrap_or(J::Null);
        self.keys.config = Some(c.clone());
        c
    }

    /// One frame of host buttons.
    pub fn buttons(&mut self, down: u64, pressed: u64) -> Result<()> {
        let pressed = pressed | (down & !self.keys.down);
        let released = self.keys.down & !down;
        self.keys.down = down;
        if let Some(h) = self.keys.hold
            && released & h != 0
        {
            self.keys.hold = None;
            self.stat.is_skip = false;
        }
        if pressed == 0 {
            return Ok(());
        }
        // A focused text box keeps its keys (`e.stopPropagation()`).
        let typing = self.ui.focus.is_some();
        let config = self.key_config();
        if config.is_null() {
            return self.legacy_buttons(pressed, typing);
        }
        for &(bit, code, name) in KEYS {
            if pressed & bit == 0 || typing {
                continue;
            }
            let keys = &config["key"];
            let (action, path) = if !keys[name].is_null() {
                (keys[name].clone(), format!("key[{}]", serde_json::to_string(name)?))
            } else if !keys[code.to_string()].is_null() {
                (keys[code.to_string()].clone(), format!("key[\"{code}\"]"))
            } else {
                continue;
            };
            self.key_action(&action, &path, bit)?;
        }
        for (bit, name) in [(b::MOUSE_RIGHT, "right"), (b::MOUSE_MIDDLE, "center"), (b::WHEEL_UP, "wheel_up"), (b::WHEEL_DOWN, "wheel_down")] {
            if pressed & bit != 0 {
                let a = config["mouse"][name].clone();
                if !a.is_null() {
                    self.key_action(&a, &format!("mouse[\"{name}\"]"), bit)?;
                }
            }
        }
        self.run()
    }

    fn legacy_buttons(&mut self, pressed: u64, typing: bool) -> Result<()> {
        if !typing && pressed & (b::ENTER | b::SPACE) != 0 {
            self.key_role("ok", &Pm::new(), 0)?;
        }
        if !typing && pressed & b::ESCAPE != 0 {
            self.key_role("hidemessage", &Pm::new(), 0)?;
        }
        if pressed & b::MOUSE_RIGHT != 0 {
            let menu_button = self.stage.menu_button;
            if self.dom.alive(menu_button) && self.dom.node(menu_button).style.display && self.can_show_menu() {
                self.key_role("menu", &Pm::new(), 0)?;
            } else {
                self.key_role("hidemessage", &Pm::new(), 0)?;
            }
        }
        self.run()
    }

    fn key_action(&mut self, action: &J, path: &str, bit: u64) -> Result<()> {
        let text = match action {
            J::String(s) if s == "__function__" => {
                self.eval_script(&format!("__tyrano_key_config.{path}()"));
                return Ok(());
            }
            J::String(s) => s.clone(),
            J::Object(o) => match o.get("action") {
                Some(J::String(s)) => s.clone(),
                _ => return Ok(()),
            },
            _ => return Ok(()),
        };
        let mut words = text.split_whitespace();
        let Some(name) = words.next() else { return Ok(()) };
        let mut pm = Pm::new();
        let mut always = false;
        for w in words {
            match w.split_once('=') {
                Some((k, v)) => {
                    pm.insert(k.into(), v.into());
                }
                None if w == "-a" => always = true,
                None => {}
            }
        }
        if let J::Object(o) = action {
            for (k, v) in o {
                if let Some(s) = v.as_str() {
                    pm.insert(k.clone(), s.into());
                }
            }
        }
        if !self.stat.enable_keyconfig && !always {
            return Ok(());
        }
        self.key_role(name, &pm, bit)
    }

    /// `canShowMenu`: not while the free layer holds buttons, a menu or
    /// a dialog is open, or the game is mid-wait.
    fn can_show_menu(&self) -> bool {
        let free = self.stage.free;
        !self.modal_open() && !self.menu.open && !(self.dom.node(free).style.display && !self.dom.node(free).children.is_empty()) && (self.event_layer_shown() || self.stat.is_strong_stop)
    }

    // Built-in button, glink and link tags started carrying keyfocus in 5.15.
    pub(crate) fn register_key_focus(&mut self, id: Id, pm: &Pm) {
        let Some(value) = pm.get("keyfocus") else { return };
        if value == "false" || self.cfg("useKeyFocus") == "false" {
            return;
        }
        self.dom.add_class(id, "tyrano-focusable");
        let index = value.parse::<i32>().unwrap_or_default();
        self.dom.node_mut(id).attrs.insert("tabindex".into(), index.to_string());
    }

    fn focus_targets(&self) -> Vec<Id> {
        if self.modal_open() {
            return Vec::new();
        }
        let root = if self.menu.open { self.stage.menu } else { self.dom.root };
        let mut ids = self.dom.find_class(root, "tyrano-focusable");
        ids.retain(|&id| {
            let node = self.dom.node(id);
            node.attrs.contains_key("tabindex") && node.style.pointer_events && self.dom.shown(id)
        });
        ids.sort_by_key(|&id| self.dom.node(id).attrs["tabindex"].parse::<i32>().unwrap_or(0));
        ids
    }

    fn focus_center(&self, id: Id) -> [f32; 2] {
        let bounds = self.hits.borrow();
        if let Some(hit) = bounds.iter().rev().find(|h| h.node == id) {
            let [x, y, w, h] = hit.rect;
            return [x + w * 0.5, y + h * 0.5];
        }
        let style = &self.dom.node(id).style;
        [style.left.unwrap_or_default(), style.top.unwrap_or_default()]
    }

    fn move_key_focus(&mut self, name: &str, pm: &Pm) -> Result<()> {
        let ids = self.focus_targets();
        if ids.is_empty() {
            return Ok(());
        }
        let current = ids.iter().position(|&id| self.dom.node(id).has_class("focus"));
        let target = match (name, current) {
            ("focus_index", _) => pm
                .get("index")
                .map_or(Some(1), |s| s.parse::<usize>().ok())
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| ids.get(i).copied()),
            (_, None) => ids.first().copied(),
            ("focus_prev", Some(i)) => Some(ids[(i + ids.len() - 1) % ids.len()]),
            ("focus_next", Some(i)) => Some(ids[(i + 1) % ids.len()]),
            (_, Some(i)) => {
                let [x, y] = self.focus_center(ids[i]);
                let choices = ids.iter().filter_map(|&id| {
                    let [u, v] = self.focus_center(id);
                    let (ahead, across) = match name {
                        "focus_left" => (x - u, v - y),
                        "focus_right" => (u - x, v - y),
                        "focus_up" => (y - v, u - x),
                        _ => (v - y, u - x),
                    };
                    (ahead > 0.).then(|| (id, ahead + across * across / ahead))
                });
                choices.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(id, _)| id)
            }
        };
        if let Some(id) = target {
            self.lend(|js| js.focus_element(Some(id))).map_err(anyhow::Error::msg)?;
            self.requests()?;
        }
        Ok(())
    }

    fn key_role(&mut self, name: &str, pm: &Pm, bit: u64) -> Result<()> {
        match name {
            "focus_index" | "focus_next" | "focus_prev" | "focus_left" | "focus_right" | "focus_up" | "focus_down" => {
                self.move_key_focus(name, pm)?;
            }
            "next" | "ok" => {
                if name == "ok"
                    && let Some(id) = self.focus_targets().into_iter().find(|&id| self.dom.node(id).has_class("focus"))
                {
                    let [x, y] = self.focus_center(id);
                    self.stat.is_skip = false;
                    self.stat.is_auto = false;
                    return self.click_element(id, x, y);
                }
                if self.modal_open() {
                    return self.modal_click("modal:ok");
                }
                if self.stat.is_hide_message {
                    self.show_message_layers();
                } else if self.event_layer_shown() {
                    self.click_event_layer();
                }
            }
            "cancel" => {
                if self.modal_open() {
                    return self.modal_click("modal:cancel");
                }
                if self.menu.open {
                    self.system_click("menu:close")?;
                } else if self.stat.is_hide_message {
                    self.show_message_layers();
                } else {
                    self.stat.is_skip = false;
                    self.stat.is_auto = false;
                }
            }
            "close" => {
                if self.menu.open {
                    self.system_click("menu:close")?;
                }
            }
            "hidemessage" => {
                if self.stat.is_hide_message {
                    self.show_message_layers();
                } else if self.can_show_menu() {
                    self.hide_message_layers();
                }
            }
            "holdskip" => {
                if self.can_show_menu() {
                    self.keys.hold = Some(bit);
                    self.stat.is_skip = true;
                    if self.event_layer_shown() {
                        self.click_event_layer();
                        self.stat.is_skip = true;
                    }
                }
            }
            "skip" | "auto" | "save" | "load" | "backlog" | "title" => {
                if self.can_show_menu() {
                    self.role(name, pm)?;
                }
            }
            "menu" => {
                if self.menu.open {
                    self.system_click("menu:close")?;
                } else if self.can_show_menu() {
                    self.role("menu", pm)?;
                }
            }
            "qsave" => self.role("quicksave", pm)?,
            "qload" => self.role("quickload", pm)?,
            "sleepgame" => {
                if self.can_show_menu() {
                    self.role("sleepgame", pm)?;
                }
            }
            "fullscreen" => self.role("fullscreen", pm)?,
            "default" | "default_debug" | "" => {}
            other => {
                if self.keys.reported.insert(other.to_string()) {
                    self.note(format!("key action {other} needs input this host does not have (not performed)"));
                }
            }
        }
        Ok(())
    }
}
