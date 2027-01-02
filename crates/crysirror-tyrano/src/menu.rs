// SPDX-License-Identifier: MPL-2.0
//! Saving, loading and the system screens (`kag.menu.js`).
//!
//! The screens are the game's HTML templates (`tyrano/html/*.html`, or
//! the files `[sysview]` names) rendered with JsRender into the menu
//! layer; their controls (`.menu_close`, `.menu_save`, `.save_display_area`,
//! …) get the upstream behaviour and their `<script>`s run on the page.
//! Save slots live in the page's `localStorage` under the upstream keys
//! (`<projectID>_tyrano_data`, `_tyrano_quick_save`, `_tyrano_auto_save`)
//! with the upstream slot fields (title, date, thumbnail, position), so
//! scripts reading `menu.getSaveData()` see them; each slot also carries
//! this VM's snapshot under `crysirror`. A load resumes as upstream:
//! `[call storage=make.ks]` runs right after the saved position, then the
//! game continues (`yes`), stays stopped at `[s]` (`stop`), or waits.
use crate::dom::{Action, Dom, Id, Kind};
use crate::vm::{CallFrame, IfFrame, MacroFrame, Pm, Stat, Vm, g};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value as J, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub current: String,
    pub index: i64,
    pub call_stack: Vec<CallFrame>,
    pub macro_stack: Vec<MacroFrame>,
    pub if_stack: Vec<IfFrame>,
    pub macros: BTreeMap<String, (String, i64)>,
    pub stat: Stat,
    pub dom: Dom,
    pub fore: BTreeMap<String, usize>,
    pub back: BTreeMap<String, usize>,
    pub font: crate::text::FontStat,
    pub default_font: crate::text::FontStat,
    pub charas: crate::chara::Charas,
    /// Message settings: vertical text, glyph, `[message_config]`.
    pub vertical: bool,
    pub flag_glyph: bool,
    pub path_glyph: String,
    pub glyph_fix: Option<Pm>,
    pub message_config: BTreeMap<String, String>,
    pub keyframes: BTreeMap<String, crate::ui::Keyframe>,
    pub glink_config: Pm,
    pub f: J,
    pub mp: Vec<(String, String)>,
    pub bgm: Vec<(u32, (String, bool))>,
    pub title: String,
    pub backlog: Vec<String>,
    /// `stat.popopo`/`stat.popopo_chara`.
    #[serde(default)]
    pub popopo: crate::popopo::PopopoState,
    #[serde(default)]
    pub fuki: crate::fuki::Fuki,
    #[serde(default)]
    pub tmp_style: String,
    /// `three_save`: the 3D scene's stat, events and models.
    #[serde(default)]
    pub three: J,
}

#[derive(Debug, Default)]
pub struct Menu {
    pub open: bool,
    pub sysview: BTreeMap<String, String>,
    pub sleep: Option<(Snapshot, bool)>,
    /// `menu.snap`: the state taken when the menu opened.
    pub snap: Option<Snapshot>,
    pub checkpoints: BTreeMap<String, Snapshot>,
    /// The open screen (`save`, `load`, …).
    pub screen: String,
    pub clicked: bool,
}

/// `$(title).text()`: markup removed.
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    crysirror_html::parse::decode_entities(&out)
}

impl Vm {
    /// `menu.snapSave`: the state (position one before the running tag).
    pub fn snapshot(&mut self) -> Snapshot {
        let mut dom = self.dom.clone();
        // The menu layer is not part of the game screen.
        if let Some(m) = dom.get(self.stage.menu).map(|_| self.stage.menu) {
            dom.clear_children(m);
            dom.style(m).display = false;
        }
        Snapshot {
            current: self.current.clone(),
            index: self.index - 1,
            call_stack: self.call_stack.clone(),
            macro_stack: self.macro_stack.clone(),
            if_stack: self.if_stack.clone(),
            macros: self.macros.clone(),
            stat: self.stat.clone(),
            dom,
            fore: self.stage.fore.clone(),
            back: self.stage.back.clone(),
            font: self.text.font.clone(),
            default_font: self.text.default_font.clone(),
            charas: self.charas.clone(),
            vertical: self.text.vertical,
            flag_glyph: self.text.flag_glyph,
            path_glyph: self.text.path_glyph.clone(),
            glyph_fix: self.text.glyph_fix.clone(),
            message_config: self.text.message_config.clone(),
            keyframes: self.ui.keyframes.clone(),
            glink_config: self.ui.glink_config.clone(),
            f: self.js.get_json("TYRANO.kag.stat.f"),
            mp: self.js.mp(),
            bgm: self.audio.playing.iter().filter(|(c, (_, l))| *c < &crate::audio::SE_BASE || *l).map(|(k, v)| (*k, v.clone())).collect(),
            title: self.stat.title.clone(),
            backlog: self.text.backlog.clone(),
            popopo: self.popopo.clone(),
            fuki: self.fuki.clone(),
            tmp_style: self.tmp_style.clone(),
            three: self.three_save(),
        }
    }

    /// `menu.loadGameData`: the snapshot's state, then `[call make.ks]`
    /// after the saved position.
    pub fn restore(&mut self, s: Snapshot, auto_next: &str, keep_f: bool) -> Result<()> {
        self.anim.tweens.clear();
        self.anim.css.clear();
        self.anim.timers.clear();
        self.anim.count = 0;
        self.anim.quake = None;
        self.text.adding = None;
        self.text.skip_due = None;
        self.call_stack = s.call_stack;
        self.macro_stack = s.macro_stack;
        self.if_stack = s.if_stack;
        self.macros = s.macros;
        self.stat = s.stat;
        let mut auto = auto_next.to_string();
        if self.stat.is_strong_stop {
            auto = "stop".into();
        }
        if self.text.is_wait {
            auto = "yes".into();
        }
        self.stat.is_adding_text = false;
        self.stat.is_stop = false;
        self.text.is_wait = false;
        self.dom = s.dom;
        self.stage.fore = s.fore;
        self.stage.back = s.back;
        self.text.font = s.font;
        self.text.default_font = s.default_font;
        self.text.backlog = s.backlog;
        self.popopo = s.popopo;
        self.fuki = s.fuki;
        self.set_tmp_style(&s.tmp_style);
        self.charas = s.charas;
        self.text.vertical = s.vertical;
        self.text.flag_glyph = s.flag_glyph;
        self.text.path_glyph = s.path_glyph;
        self.text.glyph_fix = s.glyph_fix;
        self.text.message_config = s.message_config;
        self.ui.keyframes = s.keyframes;
        self.ui.glink_config = s.glink_config;
        self.ui.hovered = None;
        if !keep_f {
            self.js.set_json("TYRANO.kag.stat.f", &s.f)?;
        }
        self.js.set_mp(&s.mp)?;
        let _ = self.js.set_json("TYRANO.kag.variable.tf.system.backlog", &json!(self.text.backlog));
        // Sound: the saved loops resume, others stop.
        for c in self.audio.playing.keys().copied().collect::<Vec<_>>() {
            if !s.bgm.iter().any(|(k, _)| *k == c) {
                self.audio.out.push(crate::audio::Command::Stop { channel: c, fade_ms: 0. });
            }
        }
        for (c, (file, looping)) in &s.bgm {
            if self.audio.playing.get(c) != Some(&(file.clone(), *looping)) {
                self.audio.out.push(crate::audio::Command::Play { channel: *c, file: file.clone(), looping: *looping, gain: 1., fade_ms: 0. });
            }
        }
        self.audio.playing = s.bgm.into_iter().collect();
        let mb = self.stage.menu_button;
        if self.dom.alive(mb) {
            self.dom.style(mb).display = self.stat.visible_menu_button;
        }
        self.pending = 0;
        // `nextOrderWithIndex(index, storage, true, insert(call make.ks), "yes")`.
        let scenario = self.load_scenario(&s.current)?;
        let mut copy = (*scenario).clone();
        let at = usize::try_from(s.index + 1).unwrap_or(0).min(copy.tags.len());
        let call = crysirror_kag::Tag::new(
            "call",
            vec![crysirror_kag::Attribute::named("storage", crysirror_kag::AttributeValue::literal("make.ks")), crysirror_kag::Attribute::named("auto_next", crysirror_kag::AttributeValue::literal(auto))],
            crysirror_kag::TagOrigin::Bracket,
            crysirror_kag::SourceSpan::empty(0),
            crysirror_kag::SourceLocation::default(),
        );
        copy.tags.insert(at, call);
        self.scenario = std::sync::Arc::new(copy);
        self.current = s.current.clone();
        self.js.stat_set("current_scenario", json!(s.current));
        self.index = s.index;
        self.stat.is_strong_stop = false;
        self.stat.flag_ref_page = false;
        self.three_restore(&s.three)?;
        self.next();
        Ok(())
    }

    fn project_key(&mut self, suffix: &str) -> String {
        format!("{}{suffix}", self.cfg("projectID"))
    }

    fn storage_get(&mut self, key: &str) -> Option<J> {
        let k = serde_json::to_string(key).ok()?;
        let v = self.js.get_json(&format!("localStorage.getItem({k})"));
        v.as_str().and_then(|s| serde_json::from_str(s).ok())
    }

    fn storage_set(&mut self, key: &str, v: &J) -> Result<()> {
        let k = serde_json::to_string(key)?;
        let s = serde_json::to_string(&serde_json::to_string(v)?)?;
        self.lend(|js| js.eval_global(&format!("localStorage.setItem({k}, {s});"), "storage")).map_err(|e| anyhow::anyhow!(e))?;
        self.requests()
    }

    fn save_data(&mut self) -> J {
        self.lend(|js| js.get_json("TYRANO.kag.menu.getSaveData()"))
    }

    fn date_str(&mut self) -> String {
        let f = self.cfg("configSaveDateFormat");
        let f = if f.is_empty() { "yyyy/M/d h:mm:ss".to_string() } else { f };
        self.js.emb_string(&format!("$.getNowDate({})", serde_json::to_string(&f).unwrap_or_default()))
    }

    fn slot_json(&mut self, snap: &Snapshot) -> Result<J> {
        let title = strip_tags(&self.text.backlog.last().cloned().unwrap_or_default());
        Ok(json!({
            "title": title,
            "current_order_index": snap.index,
            "save_date": self.date_str(),
            "img_data": "",
            "stat": {"current_scenario": snap.current, "is_strong_stop": snap.stat.is_strong_stop, "load_auto_next": false, "title": snap.title},
            "crysirror": serde_json::to_value(snap)?,
        }))
    }

    /// `menu.doSave(num)`.
    pub fn do_save(&mut self, num: usize) -> Result<J> {
        let snap = match self.menu.snap.take() {
            Some(s) => s,
            None => self.snapshot(),
        };
        let slot = self.slot_json(&snap)?;
        let mut data = self.save_data();
        if let Some(a) = data["data"].as_array_mut() {
            while a.len() <= num {
                a.push(json!({"title": "not_saved", "current_order_index": 0, "save_date": "", "img_data": "", "stat": {}}));
            }
            a[num] = slot.clone();
        }
        let key = self.project_key("_tyrano_data");
        self.storage_set(&key, &data)?;
        Ok(slot)
    }

    /// `menu.loadGame(num)`.
    pub fn load_game(&mut self, num: usize) -> Result<()> {
        let data = self.save_data();
        let slot = &data["data"][num];
        if slot["save_date"].as_str().unwrap_or("").is_empty() {
            return Ok(());
        }
        self.load_slot(slot, "no")
    }

    fn load_slot(&mut self, slot: &J, auto: &str) -> Result<()> {
        match serde_json::from_value::<Snapshot>(slot["crysirror"].clone()) {
            Ok(s) => {
                self.close_menu();
                self.restore(s, auto, false)
            }
            Err(e) => {
                // A save written by the browser engine holds its layers'
                // HTML instead; reading it is not implemented.
                self.error(format!("save slot cannot be loaded ({e}); slots from the browser engine are not readable"));
                Ok(())
            }
        }
    }

    // -----------------------------------------------------------------
    // Screens.

    fn template_path(&self, which: &str) -> String {
        match self.menu.sysview.get(which).filter(|s| !s.is_empty()) {
            Some(p) => crate::files::normalize(p.trim_start_matches("./")),
            None => format!("tyrano/html/{which}.html"),
        }
    }

    /// `kag.html(name, data)` into the menu layer.
    fn show_template(&mut self, which: &str, data: J) -> Result<Option<Id>> {
        let path = self.template_path(which);
        let src = match self.files.read_text(&path) {
            Ok(s) => s,
            Err(e) => {
                self.error(format!("system screen {which}: {e}"));
                return Ok(None);
            }
        };
        let html = match crysirror_html::template::render(&src, &data) {
            Ok(h) => h,
            Err(e) => {
                self.error(format!("system screen {which}: {e}"));
                return Ok(None);
            }
        };
        let menu = self.stage.menu;
        let holder = self.dom.create(Kind::Div);
        self.dom.add_class(holder, "menu_screen_holder");
        self.dom.append(menu, holder);
        self.append_html(holder, &html);
        self.requests()?;
        self.menu.screen = which.to_string();
        self.menu.open = true;
        self.dom.style(menu).display = true;
        self.dom.style(menu).display_kind = Some(crate::dom::Display::Block);
        self.dom.style(menu).opacity = 1.;
        let mb = self.stage.menu_button;
        self.dom.style(mb).display = false;
        Ok(Some(holder))
    }

    fn bind(&mut self, root: Id, class: &str, what: &str) {
        for n in self.dom.find_class(root, class) {
            self.dom.node_mut(n).action = Some(Action::System(what.to_string()));
        }
    }

    /// `kag.menu.showMenu`.
    pub fn show_menu(&mut self) -> Result<()> {
        if !self.event_layer_shown() && !self.stat.is_strong_stop {
            return Ok(());
        }
        if self.text.is_wait {
            return Ok(());
        }
        self.stat.is_skip = false;
        self.stat.is_auto = false;
        self.menu.snap = Some(self.snapshot());
        let menu = self.stage.menu;
        self.dom.clear_children(menu);
        self.menu.clicked = false;
        let Some(root) = self.show_template("menu", json!({}))? else { return Ok(()) };
        for (c, w) in [("menu_close", "menu:close"), ("menu_save", "menu:save"), ("menu_load", "menu:load"), ("menu_window_close", "menu:window"), ("menu_skip", "menu:skip"), ("menu_back_title", "menu:title")] {
            self.bind(root, c, w);
        }
        self.fade_in_menu();
        Ok(())
    }

    fn fade_in_menu(&mut self) {
        let menu = self.stage.menu;
        self.dom.style(menu).opacity = 0.;
        self.animate(menu, vec![(crate::anim::Prop::Opacity, 1.)], 300, crate::anim::Easing::Swing, vec![]);
    }

    fn slots_data(&mut self) -> J {
        let mut d = self.save_data();
        if let Some(a) = d["data"].as_array_mut() {
            for (i, s) in a.iter_mut().enumerate() {
                s["num"] = json!(i);
                if let Some(o) = s.as_object_mut() {
                    o.remove("crysirror");
                }
            }
        }
        json!({"array_save": d["data"]})
    }

    /// `menu.displaySave` / `displayLoad`.
    pub fn display_slots(&mut self, save: bool) -> Result<()> {
        self.stat.is_skip = false;
        if self.menu.snap.is_none() {
            self.menu.snap = Some(self.snapshot());
        }
        let data = self.slots_data();
        // Upstream appends the screen to the menu layer and fades the
        // menu's own block out; dropping it is the same picture.
        let menu = self.stage.menu;
        for b in self.dom.find_class(menu, "block_menu") {
            self.dom.style(b).display = false;
        }
        let Some(root) = self.show_template(if save { "save" } else { "load" }, data)? else { return Ok(()) };
        let face = self.cfg("userFace");
        for l in self.dom.find_class(root, "save_list") {
            self.dom.style(l).font.face = Some(face.clone());
        }
        self.bind(root, "save_display_area", if save { "slot:save" } else { "slot:load" });
        self.bind(root, "menu_close", "menu:close");
        for b in self.dom.find_class(root, "button_smart") {
            self.dom.style(b).display = false;
        }
        if self.dom.find_class(menu, "block_menu").is_empty() {
            self.fade_in_menu();
        }
        Ok(())
    }

    /// `menu.displayLog`.
    pub fn display_log(&mut self) -> Result<()> {
        self.stat.is_skip = false;
        let menu = self.stage.menu;
        self.dom.clear_children(menu);
        let Some(root) = self.show_template("backlog", json!({}))? else { return Ok(()) };
        self.bind(root, "menu_close", "menu:close");
        let log: String = self.text.backlog.iter().map(|l| format!("{l}<br />")).collect();
        let face = self.cfg("userFace");
        for b in self.dom.find_class(root, "log_body") {
            self.dom.clear_children(b);
            self.append_html(b, &log);
            self.dom.style(b).font.face = Some(face.clone());
        }
        for b in self.dom.find_class(root, "button_smart") {
            self.dom.style(b).display = false;
        }
        self.fade_in_menu();
        Ok(())
    }

    pub fn close_menu(&mut self) {
        let menu = self.stage.menu;
        if !self.dom.alive(menu) {
            return;
        }
        self.dom.clear_children(menu);
        self.dom.style(menu).display = false;
        self.menu.open = false;
        self.menu.screen.clear();
        self.menu.snap = None;
        if self.stat.visible_menu_button {
            let mb = self.stage.menu_button;
            self.dom.style(mb).display = true;
        }
    }

    fn slot_num(&self, el: Id) -> Option<usize> {
        let mut cur = Some(el);
        while let Some(c) = cur {
            if let Some(n) = self.dom.node(c).attrs.get("data-num") {
                return n.parse().ok();
            }
            cur = self.dom.node(c).parent;
        }
        None
    }

    pub fn system_click_on(&mut self, el: Id, what: &str) -> Result<()> {
        if let Some(id) = what.strip_prefix("movie_skip:").and_then(|s| s.parse().ok()) {
            self.movie_skip(id);
            return Ok(());
        }
        match what {
            "slot:save" => {
                if let Some(n) = self.slot_num(el) {
                    let slot = self.do_save(n)?;
                    // Refresh the slot's date and title on the screen.
                    for d in self.dom.find_class(el, "save_list_item_date") {
                        let t = slot["save_date"].as_str().unwrap_or("").to_string();
                        self.set_ptext(d, &t);
                    }
                    for d in self.dom.find_class(el, "save_list_item_text") {
                        let t = slot["title"].as_str().unwrap_or("").to_string();
                        self.set_ptext(d, &t);
                    }
                    self.menu.snap = Some(self.snapshot_kept());
                }
            }
            "slot:load" => {
                if let Some(n) = self.slot_num(el) {
                    self.load_game(n)?;
                }
            }
            other => self.system_click(other)?,
        }
        Ok(())
    }

    /// The state the open menu was entered with (saving twice saves it twice).
    fn snapshot_kept(&mut self) -> Snapshot {
        self.snapshot()
    }

    pub fn system_click(&mut self, what: &str) -> Result<()> {
        if what.starts_with("modal:") {
            return self.modal_click(what);
        }
        if what.starts_with("three:") {
            return self.three_click(what);
        }
        match what {
            "menu" => self.show_menu()?,
            "menu:close" => {
                let menu = self.stage.menu;
                self.animate(menu, vec![(crate::anim::Prop::Opacity, 0.)], 300, crate::anim::Easing::Swing, vec![crate::anim::Done::Empty(menu), crate::anim::Done::Hide(menu)]);
                self.menu.open = false;
                self.menu.snap = None;
                if self.stat.visible_menu_button {
                    let mb = self.stage.menu_button;
                    self.dom.style(mb).display = true;
                }
            }
            "menu:save" if !self.menu.clicked => {
                self.menu.clicked = true;
                self.display_slots(true)?;
            }
            "menu:load" if !self.menu.clicked => {
                self.menu.clicked = true;
                self.display_slots(false)?;
            }
            "menu:window" => {
                self.close_menu();
                self.hide_message_layers();
                self.stage_show_event_layer();
            }
            "menu:skip" => {
                self.close_menu();
                self.stat.is_skip = true;
                if self.event_layer_shown() {
                    self.next();
                }
            }
            "menu:title" => self.ask_back_title(true),
            "menu:save" | "menu:load" => {}
            s => self.error(format!("system control {s} is not implemented")),
        }
        Ok(())
    }

    fn quick_save(&mut self) -> Result<()> {
        let snap = self.snapshot();
        let slot = self.slot_json(&snap)?;
        let key = self.project_key("_tyrano_quick_save");
        self.storage_set(&key, &slot)?;
        let menu = self.stage.menu;
        self.dom.style(menu).display = false;
        Ok(())
    }

    fn quick_load(&mut self) -> Result<()> {
        let key = self.project_key("_tyrano_quick_save");
        if let Some(slot) = self.storage_get(&key) {
            self.load_slot(&slot, "no")?;
        }
        Ok(())
    }

    pub fn role(&mut self, role: &str, pm: &Pm) -> Result<()> {
        match role {
            "save" => self.display_slots(true)?,
            "load" => self.display_slots(false)?,
            "menu" => self.show_menu()?,
            "backlog" => self.display_log()?,
            "title" => {
                if !self.modal_open() {
                    self.ask_back_title(false);
                }
            }
            "window" => self.hide_message_layers(),
            "quicksave" => self.quick_save()?,
            "quickload" => self.quick_load()?,
            "skip" => {
                if self.stat.is_skip {
                    self.stat.is_skip = false;
                } else {
                    if self.event_layer_shown() {
                        self.click_event_layer();
                    }
                    self.stat.is_skip = true;
                }
            }
            "auto" => {
                if self.stat.is_auto {
                    self.stat.is_auto = false;
                } else {
                    if self.event_layer_shown() {
                        self.click_event_layer();
                    }
                    self.stat.is_auto = true;
                }
            }
            "sleepgame" => {
                let mut p = pm.clone();
                p.insert("next".into(), "false".into());
                self.sleepgame(&p)?;
            }
            "fullscreen" => self.ui.toggle_fullscreen ^= true,
            r => self.error(format!("button role {r} is not implemented")),
        }
        Ok(())
    }

    fn sleepgame(&mut self, pm: &Pm) -> Result<()> {
        let snap = self.snapshot();
        let next = g(pm, "next") != "false";
        self.menu.sleep = Some((snap, next));
        let mut p = self.defaults("jump");
        p.insert("storage".into(), g(pm, "storage").into());
        p.insert("target".into(), g(pm, "target").into());
        self.start_tag("jump", p)
    }

    pub fn menu_request(&mut self, name: &str, args: &[J]) -> Result<()> {
        let n = args.first().and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0) as usize;
        match name {
            "doSave" => {
                self.do_save(n)?;
            }
            "loadGame" => self.load_game(n)?,
            "showMenu" => self.show_menu()?,
            "displaySave" => self.display_slots(true)?,
            "displayLoad" => self.display_slots(false)?,
            "displayLog" => self.display_log()?,
            "setQuickSave" => self.quick_save()?,
            "loadQuickSave" => self.quick_load()?,
            "hideMenu" => {}
            n => self.error(format!("TG.menu.{n} is not implemented")),
        }
        Ok(())
    }

    pub fn exec_menu(&mut self, name: &str, pm: Pm) -> Result<bool> {
        match name {
            "sleepgame" => self.sleepgame(&pm)?,
            "awakegame" => match self.menu.sleep.take() {
                None => self.next(),
                Some((snap, next)) => {
                    let keep_f = g(&pm, "variable_over") == "true";
                    let f = self.js.get_json("TYRANO.kag.stat.f");
                    self.restore(snap, if next { "yes" } else { "no" }, keep_f)?;
                    if keep_f {
                        self.js.set_json("TYRANO.kag.stat.f", &f)?;
                    }
                }
            },
            "breakgame" => {
                self.menu.sleep = None;
                self.next();
            }
            "showsave" => {
                self.display_slots(true)?;
                self.next();
            }
            "showload" => {
                self.display_slots(false)?;
                self.next();
            }
            "showmenu" => {
                self.show_menu()?;
                self.next();
            }
            "showlog" => {
                self.display_log()?;
                self.next();
            }
            "savesnap" => {
                self.menu.snap = Some(self.snapshot());
                self.next();
            }
            "autosave" => {
                let mut snap = self.snapshot();
                snap.index += 1;
                let slot = self.slot_json(&snap)?;
                let key = self.project_key("_tyrano_auto_save");
                self.storage_set(&key, &slot)?;
                self.eval_script("sf.system = sf.system || {}; sf.system.autosave = true;");
                self.next();
            }
            "autoload" => {
                let key = self.project_key("_tyrano_auto_save");
                match self.storage_get(&key) {
                    Some(slot) => self.load_slot(&slot, "yes")?,
                    None => self.next(),
                }
            }
            "checkpoint" => {
                let mut snap = self.snapshot();
                snap.index += 1;
                self.menu.checkpoints.insert(g(&pm, "name").to_string(), snap);
                self.next();
            }
            "rollback" => match self.menu.checkpoints.get(g(&pm, "checkpoint")).cloned() {
                Some(snap) => {
                    let keep = g(&pm, "variable_over") == "true";
                    let f = self.js.get_json("TYRANO.kag.stat.f");
                    let cps = self.menu.checkpoints.clone();
                    self.restore(snap, "yes", keep)?;
                    self.menu.checkpoints = cps;
                    if keep {
                        self.js.set_json("TYRANO.kag.stat.f", &f)?;
                    }
                }
                None => {
                    self.error(format!("checkpoint {} does not exist", g(&pm, "checkpoint")));
                    self.next();
                }
            },
            "clear_checkpoint" => {
                if g(&pm, "name").is_empty() {
                    self.menu.checkpoints.clear();
                } else {
                    self.menu.checkpoints.remove(g(&pm, "name"));
                }
                self.next();
            }
            "skipstart" => {
                self.stat.is_skip = true;
                self.next();
            }
            "skipstop" | "cancelskip" => {
                self.stat.is_skip = false;
                self.next();
            }
            "autostart" => {
                self.stat.is_auto = true;
                if g(&pm, "next") != "false" {
                    self.next();
                }
            }
            "autostop" => {
                self.stat.is_auto = false;
                self.text.is_wait_auto = false;
                if g(&pm, "next") != "false" {
                    self.next();
                }
            }
            "autoconfig" => {
                if !g(&pm, "speed").is_empty() {
                    let v = g(&pm, "speed").to_string();
                    self.set_cfg("autoSpeed", &v);
                    self.eval_script(&format!("sf._system_config_auto_speed = {v}"));
                }
                if !g(&pm, "clickstop").is_empty() {
                    let v = g(&pm, "clickstop").to_string();
                    self.set_cfg("autoClickStop", &v);
                }
                self.next();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
