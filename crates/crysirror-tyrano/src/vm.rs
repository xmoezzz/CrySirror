// SPDX-License-Identifier: MPL-2.0
//! The scenario machine (`kag.ftag`: `nextOrder`, `convertEntity`,
//! `checkCond`, `checkVital`, the label/index jumps and the stacks).
//!
//! Upstream advances by calling `nextOrder()` from the end of each tag
//! (directly or from a timer, animation or click callback). Here a tag
//! calls [`Vm::next`] instead, which queues one advance; the frame loop
//! runs queued advances until a tag stops queueing (it waits for a click,
//! a timer, an animation, …), so the order of tags and their effects is
//! the same without recursion. `[jump]` defers by a timer upstream; it
//! runs at once here (nothing can observe the 1 ms).
use crate::dom::Dom;
use crate::files::Files;
use crate::js::{Js, Request};
use crate::profile::Profile;
use anyhow::{Result, bail};
use crysirror_kag::tyrano::{Parser, Scenario};
use crysirror_kag::{Attribute, Tag};
use serde_json::{Value as J, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

pub type Pm = BTreeMap<String, String>;

/// `pm[key]` with "" for a missing key (most upstream reads are `pm.x == ""`).
pub fn g<'a>(pm: &'a Pm, key: &str) -> &'a str {
    pm.get(key).map(String::as_str).unwrap_or("")
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CallFrame {
    pub index: i64,
    pub storage: String,
    pub auto_next: String,
    pub caller: Pm,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct MacroFrame {
    pub index: i64,
    pub storage: String,
    pub pm: Vec<(String, String)>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct IfFrame {
    pub bool: bool,
    pub deep: String,
}

/// What the machine waits for before the next advance.
#[derive(Clone, Debug, PartialEq)]
pub enum Wait {
    None,
    /// `[l]`/`[p]`: a click on the event layer (or auto mode's timer).
    Click,
    /// `[wait]` until the time; `[wait_cancel]`/clicks may cut it.
    Time(u64),
    /// `[wt]`: transitions running.
    Trans,
    /// `[wa]`: animations running.
    Anim,
    /// `[wq]`: a quake running.
    Quake,
    /// `[s]`.
    Stop,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Stat {
    pub current_layer: String,
    pub current_page: String,
    pub is_strong_stop: bool,
    pub is_stop: bool,
    pub is_script: bool,
    pub buff_script: String,
    pub is_html: bool,
    pub buff_html: String,
    pub buff_html_pm: Pm,
    pub is_adding_text: bool,
    pub is_click_text: bool,
    pub is_hide_message: bool,
    pub flag_ref_page: bool,
    pub is_skip: bool,
    pub is_auto: bool,
    pub is_nowait: bool,
    pub is_trans: bool,
    pub log_join: bool,
    pub log_clear: bool,
    pub ch_speed: String,
    pub current_message_str: String,
    pub checking_macro: bool,
    pub title: String,
    pub enable_keyconfig: bool,
    pub visible_menu_button: bool,
    pub display_link: bool,
    pub ruby_str: String,
    pub locate: (f32, f32),
    pub f_chara_ptext: bool,
    pub hold_glink: Option<(String, String)>,
    pub current_bgm: String,
    pub skip_link: bool,
    /// `stat.current_camera` per camera layer.
    pub camera: BTreeMap<String, crate::fx::Camera>,
    pub is_move_camera: bool,
    pub is_wait_camera: bool,
    /// `[mark]`: 1 marking, 2 ended.
    pub mark: u8,
    pub style_mark: String,
    pub mark_size: String,
    /// `[nolog]` (`log_write == false`).
    pub no_log: bool,
    pub save_img: String,
    pub current_bgmovie: String,
    /// `stat.map_vo`: voice buffers and per-character voice files.
    pub vobuf: std::collections::BTreeSet<String>,
    pub vochara: BTreeMap<String, (String, String, i64)>,
    pub vostart: bool,
}

pub struct Vm {
    pub profile: Profile,
    pub files: Arc<Files>,
    pub images: crate::images::Images,
    pub fonts: Option<Arc<dyn crysirror_core::service::FontLibrary>>,
    pub font_cache: std::cell::RefCell<HashMap<String, String>>,
    /// `@font-face` families of the game's sheets → engine aliases.
    pub font_faces: BTreeMap<String, String>,
    /// `@font-face` families that could not load (the next family applies).
    pub fonts_failed: std::collections::BTreeSet<String>,
    pub styles: std::cell::RefCell<crate::render::Styles>,
    pub hits: std::cell::RefCell<Vec<crysirror_html::layout::HitBox>>,
    pub css_reported: std::cell::RefCell<std::collections::BTreeSet<String>>,
    pub ui: crate::ui::Ui,
    pub popopo: crate::popopo::PopopoState,
    pub fuki: crate::fuki::Fuki,
    /// `<style>` sheets the engine rewrites (`#tmp_style`), over the page's.
    pub tmp_style: String,
    pub keys: crate::keys::Keys,
    /// `tmp.three` (`[3d_init]` and the 3D tags).
    pub three: crate::three::Three,
    /// `backTitle`: the adapter restarts the game.
    pub restart: bool,
    /// Tags scripts defined (`tyrano.plugin.kag.tag.x`).
    pub js_tags: std::collections::BTreeSet<String>,
    /// What `sync_stat` last gave to the scripts.
    shown_stat: (J, J),
    /// `setTimeout`/`setInterval` ids → (callback, repeat ms).
    pub js_timers: BTreeMap<u64, (u64, Option<u64>)>,
    pub local_storage: Option<J>,
    pub js: Js,
    pub config: BTreeMap<String, String>,
    pub parser: Parser,
    pub scenarios: HashMap<String, Arc<Scenario>>,
    pub current: String,
    pub scenario: Arc<Scenario>,
    pub index: i64,
    pub call_stack: Vec<CallFrame>,
    pub macro_stack: Vec<MacroFrame>,
    pub if_stack: Vec<IfFrame>,
    pub macros: BTreeMap<String, (String, i64)>,
    pub stat: Stat,
    pub wait: Wait,
    /// Queued `nextOrder` calls.
    pub pending: u32,
    pub now: u64,
    pub dom: Dom,
    pub stage: crate::stage::Stage,
    pub text: crate::text::TextState,
    pub anim: crate::anim::Anims,
    pub charas: crate::chara::Charas,
    pub audio: crate::audio::Audio,
    pub movies: crate::movie::Movies,
    pub menu: crate::menu::Menu,
    /// Diagnostics (errors and warnings upstream shows as alerts).
    pub log: Vec<String>,
    pub errors: u32,
    pub halted: Option<String>,
    pub saves: Vec<(String, Vec<u8>)>,
    pub sf_dirty: bool,
    pub size: [f32; 2],
    unknown_reported: std::collections::BTreeSet<String>,
}

const TAG_BUDGET: u32 = 20_000;

impl Vm {
    pub fn new(profile: Profile, files: Arc<Files>, config: BTreeMap<String, String>) -> Result<Self> {
        let keep = config.get("KeepSpaceInParameterValue").cloned();
        let parser = Parser::new(profile.parser(keep));
        let size = [num(&config, "scWidth", 640.), num(&config, "scHeight", 480.)];
        let mut vm = Vm {
            profile,
            images: crate::images::Images::new(None, files.clone()),
            files,
            fonts: None,
            font_cache: Default::default(),
            font_faces: BTreeMap::new(),
            fonts_failed: Default::default(),
            styles: Default::default(),
            hits: Default::default(),
            css_reported: Default::default(),
            ui: Default::default(),
            keys: Default::default(),
            three: Default::default(),
            popopo: Default::default(),
            fuki: Default::default(),
            tmp_style: String::new(),
            restart: false,
            js_tags: Default::default(),
            shown_stat: Default::default(),
            js_timers: BTreeMap::new(),
            local_storage: None,
            js: Js::new()?,
            config,
            parser,
            scenarios: HashMap::new(),
            current: String::new(),
            scenario: Arc::new(Scenario::default()),
            index: -1,
            call_stack: Vec::new(),
            macro_stack: Vec::new(),
            if_stack: Vec::new(),
            macros: BTreeMap::new(),
            stat: Stat { current_layer: "message0".into(), current_page: "fore".into(), enable_keyconfig: true, skip_link: true, ..Stat::default() },
            wait: Wait::None,
            pending: 0,
            now: 0,
            dom: Dom::new(),
            stage: Default::default(),
            text: Default::default(),
            anim: Default::default(),
            charas: Default::default(),
            audio: Default::default(),
            movies: Default::default(),
            menu: Default::default(),
            log: Vec::new(),
            errors: 0,
            halted: None,
            saves: Vec::new(),
            sf_dirty: false,
            size,
            unknown_reported: Default::default(),
        };
        let cfg: serde_json::Map<String, J> = vm.config.iter().map(|(k, v)| (k.clone(), J::String(v.clone()))).collect();
        vm.js.set_json("TYRANO.kag.config", &J::Object(cfg))?;
        let defs: serde_json::Map<String, J> = vm
            .profile
            .tags
            .iter()
            .map(|(n, d)| {
                let pm: serde_json::Map<String, J> = d.pm.iter().filter_map(|(k, v)| v.as_ref().filter(|v| !v.starts_with('=')).map(|v| (k.clone(), J::String(v.clone())))).collect();
                (n.clone(), json!({"pm": pm, "vital": d.vital}))
            })
            .collect();
        vm.js.register_builtins(&J::Object(defs)).map_err(|e| anyhow::anyhow!("tag table: {e}"))?;
        Ok(vm)
    }

    pub fn note(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        if std::env::var_os("CRYSIRROR_TYRANO_TRACE").is_some() {
            eprintln!("tyrano: {m}");
        }
        if self.log.len() >= 512 {
            self.log.remove(0);
        }
        self.log.push(m);
    }

    /// `kag.error`: upstream alerts and carries on.
    pub fn error(&mut self, msg: impl Into<String>) {
        let m = format!("ERROR {}:{}: {}", self.current, self.line(), msg.into());
        self.errors += 1;
        // `note` prints too when tracing.
        if std::env::var_os("CRYSIRROR_TYRANO_TRACE").is_none() {
            eprintln!("tyrano: {m}");
        }
        self.note(m);
    }

    pub fn line(&self) -> usize {
        usize::try_from(self.index).ok().and_then(|i| self.scenario.tags.get(i)).map_or(0, |t| t.location.line + 1)
    }

    /// A config value (scripts may have changed it).
    pub fn cfg(&mut self, key: &str) -> String {
        self.js.config(key).or_else(|| self.config.get(key).cloned()).unwrap_or_default()
    }

    pub fn cfg_num(&mut self, key: &str, default: f32) -> f32 {
        crate::dom::parse_float(&self.cfg(key)).map_or(default, |v| v as f32)
    }

    pub fn set_cfg(&mut self, key: &str, value: &str) {
        self.config.insert(key.to_string(), value.to_string());
        let _ = self.js.set_str("TYRANO.kag.config", key, value);
    }

    /// Run script code with the element tree lent to the page natives;
    /// the scenario position is visible as `ftag.current_order_index`
    /// and a script may move it.
    pub fn lend<R>(&mut self, f: impl FnOnce(&mut Js) -> R) -> R {
        let dom = std::mem::take(&mut self.dom);
        crate::jq::lend(dom, self.files.clone());
        let index = self.index;
        self.js.stat_set("current_layer", json!(self.stat.current_layer));
        self.js.stat_set("current_page", json!(self.stat.current_page));
        self.js.stat_set("is_strong_stop", json!(self.stat.is_strong_stop));
        self.js.stat_set("is_skip", json!(self.stat.is_skip));
        self.js.stat_set("is_auto", json!(self.stat.is_auto));
        let _ = self.js.set_json("TYRANO.kag.ftag.current_order_index", &json!(index));
        let r = f(&mut self.js);
        self.dom = crate::jq::reclaim();
        if let Some(i) = self.js.get_json("TYRANO.kag.ftag.current_order_index").as_i64()
            && i != index
        {
            self.index = i;
        }
        self.js_tags = self.js.js_tags().into_iter().collect();
        r
    }

    pub fn emb(&mut self, s: &str) -> boa_engine::JsValue {
        self.lend(|js| js.emb(s))
    }

    pub fn emb_string(&mut self, s: &str) -> String {
        self.lend(|js| js.emb_string(s))
    }

    pub fn truthy(&mut self, s: &str) -> bool {
        self.lend(|js| js.truthy(s))
    }

    pub fn loosely_true(&mut self, s: &str) -> bool {
        self.lend(|js| js.loosely_true(s))
    }

    pub fn eval_global(&mut self, src: &str, path: &str) -> std::result::Result<(), String> {
        self.lend(|js| js.eval_global(src, path))
    }

    /// The scenario's tags as `ftag.array_tag` (`{name, pm, line}`).
    /// Show scripts the state of the engine (`kag.stat`) before they run.
    pub(crate) fn sync_stat(&mut self) {
        let stat = &self.stat;
        let state = json!({
            "is_strong_stop": stat.is_strong_stop, "is_stop": stat.is_stop, "is_skip": stat.is_skip, "is_auto": stat.is_auto,
            "is_hide_message": stat.is_hide_message, "enable_keyconfig": stat.enable_keyconfig,
            "skip_link": stat.skip_link.to_string(), "current_layer": stat.current_layer, "current_page": stat.current_page,
            "locate": {"x": stat.locate.0, "y": stat.locate.1},
        });
        let font = json!({"face": self.text.font.face});
        if self.shown_stat != (state.clone(), font.clone()) {
            let _ = self.js.merge_stat(&state, &font);
            self.shown_stat = (state, font);
        }
    }

    fn sync_array_tag(&mut self) {
        let tags: Vec<J> = self
            .scenario
            .tags
            .iter()
            .map(|t| {
                let pm: serde_json::Map<String, J> = Self::tag_pm(t).into_iter().map(|(k, v)| (k, J::String(v))).collect();
                json!({"name": t.tagname, "pm": pm, "line": t.location.line})
            })
            .collect();
        let _ = self.js.set_json("TYRANO.kag.ftag.array_tag", &J::Array(tags));
    }

    /// Queue one `nextOrder`.
    pub fn next(&mut self) {
        self.pending += 1;
    }

    // ---------------------------------------------------------------
    // Scenarios.

    /// `kag.loadScenario`: parsed once and cached (`cache_scenario`).
    pub fn load_scenario(&mut self, name: &str) -> Result<Arc<Scenario>> {
        if let Some(s) = self.scenarios.get(name) {
            return Ok(s.clone());
        }
        let path = Files::data_path("scenario", name);
        let text = match self.files.read_text(&path) {
            Ok(t) => t,
            Err(e) => bail!("scenario {name}: {e}"),
        };
        let s = self.parser.parse(&text);
        for d in &s.duplicate_labels {
            self.note(format!("warning: duplicate label {d} in {name}"));
        }
        if s.unbalanced_if {
            self.error(format!("[if] and [endif] do not match in {name}"));
        }
        let s = Arc::new(s);
        self.scenarios.insert(name.to_string(), s.clone());
        Ok(s)
    }

    fn enter(&mut self, name: &str) -> Result<()> {
        let s = self.load_scenario(name)?;
        self.note(format!("scenario {name}"));
        self.scenario = s;
        self.current = name.to_string();
        self.js.stat_set("current_scenario", json!(name));
        if !self.js_tags.is_empty() {
            self.sync_array_tag();
        }
        Ok(())
    }

    /// `nextOrderWithLabel(label, storage)`.
    pub fn jump_label(&mut self, label: &str, storage: Option<&str>) -> Result<()> {
        self.stat.is_strong_stop = false;
        self.wait = Wait::None;
        let mut label = label.to_string();
        if let Some(p) = label.find('*') {
            label = label[p + 1..].to_string();
        }
        if !label.is_empty() {
            self.tag_label_record(&label);
        }
        let label = label.replacen('*', "", 1);
        if let Some(s) = storage.filter(|s| !s.is_empty() && **s != self.current) {
            if let Err(e) = self.enter(s) {
                self.error(format!("{e:#}"));
                return Ok(());
            }
        }
        if label.is_empty() {
            self.index = -1;
            self.next();
        } else if let Some(&i) = self.scenario.labels.get(&label) {
            self.index = i as i64;
            self.next();
        } else {
            self.error(format!("label *{label} is not defined"));
            self.next();
        }
        Ok(())
    }

    /// `nextOrderWithIndex(index, storage, flag, insert, auto_next)`.
    pub fn jump_index(&mut self, index: i64, storage: &str, reload: bool, auto_next: &str) -> Result<()> {
        self.stat.is_strong_stop = false;
        self.wait = Wait::None;
        if storage != self.current || reload {
            if let Err(e) = self.enter(storage) {
                self.error(format!("{e:#}"));
                return Ok(());
            }
        }
        self.index = index;
        match auto_next {
            "stop" => {
                self.stat.is_strong_stop = true;
                self.wait = Wait::Stop;
            }
            "snap" => {}
            _ => self.next(),
        }
        Ok(())
    }

    /// The first scenario (`first.ks`).
    pub fn start(&mut self, first: &str) -> Result<()> {
        self.enter(first)?;
        self.index = -1;
        self.next();
        Ok(())
    }

    // ---------------------------------------------------------------
    // The advance.

    /// Run queued advances (bounded per frame).
    pub fn run(&mut self) -> Result<()> {
        let mut budget = TAG_BUDGET;
        while self.pending > 0 && self.halted.is_none() {
            self.pending -= 1;
            self.next_order()?;
            self.requests()?;
            budget -= 1;
            if budget == 0 {
                self.note("tag budget exhausted this frame (continuing next frame)");
                break;
            }
        }
        Ok(())
    }

    /// Engine calls scripts queued.
    pub fn requests(&mut self) -> Result<()> {
        for r in Js::take_requests() {
            match r {
                Request::Log(s) => self.note(format!("console: {s}")),
                Request::NextOrder => self.next(),
                Request::Tag(name, pm) => {
                    // A script tag from a script; the native tag from a
                    // native `start` stub (which carries `_tag`).
                    if self.js_tags.contains(&name) && !pm.iter().any(|(k, _)| k == "_tag") {
                        if let Err(e) = self.lend(|js| js.run_tag(&name, &pm)) {
                            self.error(format!("[{name}] (script tag): {e}"));
                        }
                    } else {
                        let pm: Pm = pm.into_iter().filter(|(k, _)| k != "_tag").collect();
                        self.start_tag(&name, pm)?;
                    }
                }
                Request::Menu(name, args) => self.menu_request(&name, &args)?,
                Request::Script(src) => {
                    if let Err(e) = self.eval_global(&src, "fragment") {
                        self.error(format!("script in HTML: {e}"));
                    }
                }
                Request::Page(kind, data) => self.page_request(&kind, &data)?,
            }
        }
        Ok(())
    }

    /// `ftag.startTag`: run a tag directly (defaults merged).
    pub fn start_tag(&mut self, name: &str, pm: Pm) -> Result<()> {
        let mut full = self.defaults(name);
        full.extend(pm);
        full.insert("_tag".into(), name.into());
        self.exec(name, full)
    }

    pub fn defaults(&mut self, name: &str) -> Pm {
        let Some(def) = self.profile.tag(name) else { return Pm::new() };
        let defs = def.pm.clone();
        let mut out = Pm::new();
        for (k, v) in defs {
            match v {
                Some(v) if v.starts_with('=') => {
                    // An expression default (`TYRANO.kag.config.x`).
                    let expr = v[1..].replace("this.kag", "TYRANO.kag");
                    let val = self.emb_string(&expr);
                    out.insert(k, val);
                }
                Some(v) => {
                    out.insert(k, v);
                }
                None => {}
            }
        }
        out
    }

    fn tag_pm(tag: &Tag) -> Vec<(String, String)> {
        tag.attributes
            .iter()
            .map(|a| match a {
                Attribute::Named { name, value } => (name.clone(), value.raw().to_string()),
                Attribute::Spread => ("*".into(), String::new()),
            })
            .collect()
    }

    /// `convertEntity`: `*` takes the macro's parameters, `&expr` the
    /// expression's value, `%key|default` the macro parameter.
    fn convert_entity(&mut self, pm: Vec<(String, String)>) -> Vec<(String, String)> {
        let mut pm = pm;
        if pm.iter().any(|(k, v)| k == "*" && v.is_empty()) {
            let mut merged = self.js.mp();
            for (k, v) in pm {
                if let Some(e) = merged.iter_mut().find(|(mk, _)| *mk == k) {
                    e.1 = v;
                } else {
                    merged.push((k, v));
                }
            }
            pm = merged;
        }
        let keep3 = self.cfg("KeepSpaceInParameterValue") == "3";
        for (_, v) in pm.iter_mut() {
            if let Some(expr) = v.strip_prefix('&') {
                let expr = expr.to_string();
                *v = self.emb_string(&expr);
            } else if let Some(rest) = v.strip_prefix('%') {
                let rest = rest.to_string();
                let mut parts = rest.splitn(2, '|');
                let mut key = parts.next().unwrap_or("").to_string();
                let mut def = parts.next().unwrap_or("").to_string();
                // `split("|")[1]`: the default ends at a second bar.
                if let Some(p) = def.find('|') {
                    def.truncate(p);
                }
                if !keep3 {
                    key = key.trim().to_string();
                    def = def.trim().to_string();
                }
                *v = self.js.mp_get(&key).unwrap_or(def);
            }
        }
        pm
    }

    /// One `nextOrder`.
    fn next_order(&mut self) -> Result<()> {
        if self.stat.is_strong_stop || self.stat.is_adding_text {
            return Ok(());
        }
        self.stage_hide_event_layer();
        self.index += 1;
        let Some(tag) = usize::try_from(self.index).ok().and_then(|i| self.scenario.tags.get(i)).cloned() else {
            return self.end_storage();
        };
        if std::env::var_os("CRYSIRROR_TYRANO_TRACE").is_some_and(|v| v == "2") {
            eprintln!("tyrano: {}:{} [{}] {:?}", self.current, tag.location.line + 1, tag.tagname, Self::tag_pm(&tag));
        }
        let name = tag.tagname.clone();
        if self.stat.flag_ref_page {
            self.stat.flag_ref_page = false;
            self.stat.log_clear = true;
            self.text_hide_next_img();
            let inner = self.message_inner(None);
            if let Some(i) = inner {
                self.dom.clear_children(i);
            }
        }
        let raw = Self::tag_pm(&tag);
        if let Some((_, cond)) = raw.iter().find(|(k, _)| k == "cond")
            && !cond.is_empty()
            && !self.loosely_true(cond)
        {
            self.next();
            return Ok(());
        }
        if self.stat.is_hide_message && !self.fuki.active {
            self.show_message_layers();
            self.stat.is_hide_message = false;
        }
        if self.js_tags.contains(&name) {
            let pm = self.convert_entity(raw);
            self.sync_array_tag();
            self.sync_stat();
            if let Err(e) = self.lend(|js| js.run_tag(&name, &pm)) {
                self.error(format!("[{name}] (script tag): {e}"));
                self.next();
            }
        } else if self.profile.tag(&name).is_some() {
            let entity = !self.stat.is_script && !(name == "text" && self.profile.at_least(5, 15));
            let pm = if entity { self.convert_entity(raw) } else { raw };
            let def = self.profile.tag(&name).cloned().expect("tag");
            for v in &def.vital {
                if pm.iter().find(|(k, _)| k == v).is_none_or(|(_, val)| val.is_empty()) {
                    self.error(format!("[{name}] requires {v}"));
                    return Ok(());
                }
            }
            if LOG_JOIN.contains(&name.as_str()) {
                self.stat.log_join = true;
            } else if name != "text" {
                self.stat.log_join = false;
            }
            if CW.contains(&name.as_str()) && !self.stat.is_script && !self.stat.is_html && !self.stat.checking_macro {
                self.stage_show_event_layer();
            }
            let mut full = self.defaults(&name);
            full.extend(pm);
            full.insert("_tag".into(), name.clone());
            self.exec(&name, full)?;
        } else if let Some((storage, index)) = self.macros.get(&name).cloned() {
            if let Some(top) = self.macro_stack.last_mut() {
                top.pm = Vec::new();
            }
            let cur_mp = self.js.mp();
            if let Some(top) = self.macro_stack.last_mut() {
                top.pm = cur_mp;
            }
            let pm = self.convert_entity(raw);
            self.macro_stack.push(MacroFrame { index: self.index, storage: self.current.clone(), pm: pm.clone() });
            self.js.set_mp(&pm)?;
            self.jump_index(index, &storage, false, "yes")?;
        } else if self.stat.is_script || self.stat.is_html {
            // Text inside [iscript] is a `text` tag; any other tag name
            // there is still dispatched upstream.
            self.error(format!("tag [{name}] does not exist"));
            self.next();
        } else {
            self.error(format!("tag [{name}] does not exist"));
            self.next();
        }
        Ok(())
    }

    /// `endStorage`: back to the caller at the end of a file.
    fn end_storage(&mut self) -> Result<()> {
        let Some(frame) = self.call_stack.pop() else {
            self.note(format!("end of {}", self.current));
            return Ok(());
        };
        self.jump_index(frame.index, &frame.storage, false, "yes")
    }

    /// `nextOrderWithTagSearch`: advance to the next of `targets` (at
    /// the open `if`'s depth for elsif/else/endif) and run it.
    pub fn search_tags(&mut self, targets: &[&str]) -> Result<bool> {
        let last = self.scenario.tags.len() as i64 - 1;
        for _ in 0..2000 {
            if self.index >= last {
                break;
            }
            self.index += 1;
            let tag = self.scenario.tags[self.index as usize].clone();
            let name = tag.tagname.as_str();
            if !targets.contains(&name) || self.profile.tag(name).is_none() {
                continue;
            }
            let raw = Self::tag_pm(&tag);
            if matches!(name, "elsif" | "else" | "endif") {
                let deep = raw.iter().find(|(k, _)| k == "deep_if").map(|(_, v)| v.clone()).unwrap_or_default();
                match self.if_stack.last() {
                    Some(root) if root.deep == deep => {}
                    _ => continue,
                }
            }
            let pm = self.convert_entity(raw);
            let mut full = self.defaults(name);
            full.extend(pm);
            let name = name.to_string();
            full.insert("_tag".into(), name.clone());
            self.exec(&name, full)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Report a tag of the profile this port does not implement.
    pub fn unimplemented(&mut self, name: &str) {
        if self.unknown_reported.insert(name.to_string()) {
            self.error(format!("[{name}] ({}) is not implemented by the TyranoScript adapter", self.profile.tag(name).map_or("?", |d| d.file.as_str()).to_string()));
        }
    }

    // ---------------------------------------------------------------
    // Frame.

    /// Advance time, run timers/animations and queued tags.
    pub fn tick(&mut self, now: u64) -> Result<()> {
        let dt = now.saturating_sub(self.now);
        self.now = now;
        self.anim_step(dt)?;
        self.three_step(dt)?;
        self.text_step()?;
        if let Wait::Time(until) = self.wait
            && self.now >= until
        {
            self.wait = Wait::None;
            self.stat.is_stop = false;
            self.next();
        }
        self.auto_step()?;
        self.run()?;
        self.prune_movies();
        self.mode_glyphs();
        self.frame_step();
        Ok(())
    }

    /// The style sheets the game's page links (`index.html`
    /// `<link rel="stylesheet">` in order, each after its `@import`s);
    /// `tyrano/tyrano.css` when the game has no page.
    pub fn load_sheets(&mut self) {
        let mut links = Vec::new();
        if let Ok(html) = self.files.read_text("index.html") {
            let mut clean = String::new();
            let mut rest = html.as_str();
            while let Some(p) = rest.find("<!--") {
                clean.push_str(&rest[..p]);
                rest = rest[p..].find("-->").map_or("", |e| &rest[p + e + 3..]);
            }
            clean.push_str(rest);
            let mut at = 0;
            while let Some(p) = clean[at..].find("<link") {
                let start = at + p;
                let end = clean[start..].find('>').map_or(clean.len(), |e| start + e);
                let tag = &clean[start..end];
                at = end;
                if !tag.contains("stylesheet") {
                    continue;
                }
                if let Some(h) = tag.find("href=") {
                    let v = tag[h + 5..].trim_start_matches(['"', '\'']);
                    let v: String = v.chars().take_while(|c| *c != '"' && *c != '\'' && !c.is_whitespace()).collect();
                    if !crate::files::is_http(&v) {
                        links.push(crate::files::normalize(&v));
                    }
                }
            }
        }
        if links.is_empty() {
            links.push("tyrano/tyrano.css".into());
        }
        let mut sheet = crate::css::Sheet::default();
        let mut seen = std::collections::BTreeSet::new();
        for l in links {
            self.load_sheet(&l, &mut sheet, &mut seen, 0);
        }
        *self.styles.borrow_mut() = crate::render::Styles::new(&sheet);
        self.anim.sheet = sheet;
    }

    /// The game's own page scripts (`index.html` `<script src>` outside
    /// the engine, and the engine's string table `tyrano/lang.js`). The
    /// engine's sources and the page's inline bootstrap are replaced by
    /// this VM and not run.
    pub fn load_page_scripts(&mut self) {
        let Ok(html) = self.files.read_text("index.html") else { return };
        let mut clean = String::new();
        let mut rest = html.as_str();
        while let Some(p) = rest.find("<!--") {
            clean.push_str(&rest[..p]);
            rest = rest[p..].find("-->").map_or("", |e| &rest[p + e + 3..]);
        }
        clean.push_str(rest);
        let mut at = 0;
        while let Some(p) = clean[at..].find("<script") {
            let start = at + p;
            let end = clean[start..].find('>').map_or(clean.len(), |e| start + e);
            let tag = clean[start..end].to_string();
            at = end;
            let Some(h) = tag.find("src=") else { continue };
            let v = tag[h + 4..].trim_start_matches(['"', '\'']);
            let src: String = v.chars().take_while(|c| *c != '"' && *c != '\'' && !c.is_whitespace()).collect();
            let path = crate::files::normalize(&src);
            if crate::files::is_http(&src) || (path.starts_with("tyrano/") && path != "tyrano/lang.js") {
                continue;
            }
            match self.files.read_text(&path) {
                Ok(code) => {
                    if let Err(e) = self.eval_global(&code, &path) {
                        self.error(format!("page script {path}: {e}"));
                    }
                }
                Err(e) => self.note(format!("page script {path}: {e}")),
            }
        }
    }

    fn load_sheet(&mut self, path: &str, sheet: &mut crate::css::Sheet, seen: &mut std::collections::BTreeSet<String>, depth: usize) {
        if depth > 8 || !seen.insert(path.to_string()) {
            return;
        }
        let Ok(text) = self.files.read_text(path) else {
            self.note(format!("style sheet {path} is not in the game"));
            return;
        };
        let dir = path.rsplit_once('/').map_or("", |(d, _)| d).to_string();
        for line in text.lines() {
            let l = line.trim();
            if let Some(rest) = l.strip_prefix("@import") {
                let url = rest.trim().trim_start_matches("url(").trim_end_matches(';').trim_end_matches(')').trim_matches(['"', '\'', ' ']);
                let full = crate::files::normalize(&format!("{dir}/{url}"));
                self.load_sheet(&full, sheet, seen, depth + 1);
            }
        }
        // The page fills the game frame: media queries see its size.
        sheet.merge(crate::css::Sheet::parse_in(&text, &dir, Some(self.size)));
    }

    /// `#tmp_style`'s text: its rules apply after every page sheet.
    pub fn set_tmp_style(&mut self, css: &str) {
        if self.tmp_style == css {
            return;
        }
        self.tmp_style = css.to_string();
        self.rebuild_styles();
    }

    /// The cascade from the page sheets, then `#tmp_style`.
    pub fn rebuild_styles(&mut self) {
        if self.tmp_style.is_empty() {
            *self.styles.borrow_mut() = crate::render::Styles::new(&self.anim.sheet);
            return;
        }
        let mut sheet = self.anim.sheet.clone();
        sheet.merge(crate::css::Sheet::parse(&self.tmp_style));
        *self.styles.borrow_mut() = crate::render::Styles::new(&sheet);
    }

    /// `[loadcss]`: a sheet added to the page (rules, keyframes, fonts).
    pub fn add_sheet(&mut self, path: &str) {
        let mut sheet = std::mem::take(&mut self.anim.sheet);
        let mut seen = std::collections::BTreeSet::new();
        self.load_sheet(path, &mut sheet, &mut seen, 0);
        self.anim.sheet = sheet;
        self.rebuild_styles();
        self.load_fonts();
    }

    /// Register the sheets' `@font-face` files with the font service
    /// (TrueType/OpenType first, then WOFF).
    pub fn load_fonts(&mut self) {
        use crysirror_core::service::{FontLoadSource, FontLoadSpec, FontLoadState};
        let Some(lib) = self.fonts.clone() else { return };
        let faces = self.anim.sheet.font_faces.clone();
        for f in faces {
            if self.font_faces.contains_key(&f.family) || !self.fonts_failed.insert(f.family.clone()) {
                continue;
            }
            let rank = |s: &String| {
                let l = s.to_ascii_lowercase();
                if l.ends_with(".ttf") || l.ends_with(".otf") || l.ends_with(".ttc") { 0 } else if l.ends_with(".woff") || l.ends_with(".woff2") { 1 } else { 2 }
            };
            let mut srcs: Vec<String> = f.sources.iter().filter(|s| rank(s) < 2).filter_map(|s| self.files.resolve(&crate::files::normalize(s))).collect();
            srcs.sort_by_key(rank);
            let Some(rel) = srcs.first().cloned() else {
                // Browsers fall back to the next family as well.
                self.note(format!("@font-face {}: no TrueType/OpenType/WOFF file in the game (the next family applies)", f.family));
                continue;
            };
            let Ok(path) = crysirror_core::path::VfsPath::new(crysirror_core::path::Mount::Asset, &rel) else { continue };
            let job = match lib.begin(FontLoadSpec { name: format!("tyrano:{rel}"), source: FontLoadSource::Storage(path), face_index: 0 }) {
                Ok(j) => j,
                Err(e) => {
                    self.error(format!("@font-face {} ({rel}): {e}", f.family));
                    continue;
                }
            };
            let start = std::time::Instant::now();
            let r = loop {
                match lib.status(job) {
                    Ok(FontLoadState::Ready(info)) => break Ok(info.alias),
                    Ok(FontLoadState::Failed(e)) => break Err(e.to_string()),
                    Ok(FontLoadState::Pending) if start.elapsed().as_secs() < 20 => std::thread::sleep(std::time::Duration::from_millis(2)),
                    Ok(FontLoadState::Pending) => break Err("timed out".into()),
                    Err(e) => break Err(e.to_string()),
                }
            };
            match r {
                Ok(alias) => {
                    self.font_faces.insert(f.family.clone(), alias);
                    self.font_cache.borrow_mut().clear();
                }
                Err(e) => self.error(format!("@font-face {} ({rel}): {e}", f.family)),
            }
        }
    }

    /// Page work scripts queued.
    fn page_request(&mut self, kind: &str, d: &J) -> Result<()> {
        let id = d["id"].as_u64().map(|v| v as usize);
        match kind {
            "modal" => self.page_modal(d),
            "animate" => {
                let Some(id) = id.filter(|i| self.dom.alive(*i)) else { return Ok(()) };
                let mut props = Vec::new();
                if let Some(o) = d["props"].as_object() {
                    for (k, v) in o {
                        let v = v.as_str().unwrap_or("");
                        let p = match k.as_str() {
                            "left" => crate::anim::Prop::Left,
                            "top" => crate::anim::Prop::Top,
                            "width" => crate::anim::Prop::Width,
                            "height" => crate::anim::Prop::Height,
                            "opacity" => crate::anim::Prop::Opacity,
                            "font-size" => crate::anim::Prop::FontSize,
                            "scroll-top" => continue,
                            other => {
                                self.note(format!("jQuery animate of {other} is not interpolated"));
                                self.dom.set_css(id, other, v);
                                continue;
                            }
                        };
                        if let Some(x) = self.relative_value(id, p, v) {
                            props.push((p, x));
                        }
                    }
                }
                let mut done = Vec::new();
                if d["hide"].as_bool() == Some(true) {
                    done.push(crate::anim::Done::Hide(id));
                    // jQuery restores the faded property of the hidden
                    // element, so that a later show() is visible.
                    done.push(crate::anim::Done::Opacity(id, self.dom.node(id).style.opacity));
                }
                if let Some(cb) = d["cb"].as_u64().filter(|c| *c > 0) {
                    done.push(crate::anim::Done::Js(cb));
                }
                let ms = d["ms"].as_f64().unwrap_or(400.).max(0.) as u64;
                let easing = crate::anim::Easing::parse(d["easing"].as_str().unwrap_or("swing"));
                self.animate(id, props, ms, easing, done);
            }
            "stop" => {
                if let Some(id) = id {
                    let jump = d["jump"].as_bool() == Some(true);
                    self.stop_anim(id, jump);
                }
            }
            "timer" => {
                let (Some(tid), Some(cb)) = (d["id"].as_u64(), d["cb"].as_u64()) else { return Ok(()) };
                let ms = d["ms"].as_f64().unwrap_or(0.).max(0.) as u64;
                let repeat = d["repeat"].as_bool() == Some(true);
                self.js_timers.insert(tid, (cb, repeat.then_some(ms)));
                self.timer(ms, "js", vec![crate::anim::Done::JsTimer(tid)]);
            }
            "cleartimer" => {
                if let Some(tid) = d["id"].as_u64() {
                    self.js_timers.remove(&tid);
                }
            }
            "storage" => {
                self.local_storage = Some(d.clone());
                self.saves.push((crate::adapter::LOCAL_STORAGE.into(), serde_json::to_vec(d)?));
            }
            "event_layer" => {
                if d["on"].as_bool() == Some(true) {
                    self.stage_show_event_layer();
                } else {
                    self.stage_hide_event_layer();
                }
            }
            "message_layers" => {
                if d["on"].as_bool() == Some(true) {
                    self.show_message_layers();
                } else {
                    self.hide_message_layers();
                }
            }
            "back_title" => self.restart = true,
            "push_log" => self.push_log(d["text"].as_str().unwrap_or(""), d["join"].as_bool() == Some(true)),
            "stop_flag" => {
                let on = d["on"].as_bool() == Some(true);
                if d["weak"].as_bool() == Some(true) {
                    self.stat.is_stop = on;
                } else {
                    self.stat.is_strong_stop = on;
                }
            }
            k => self.error(format!("page request {k} is not implemented")),
        }
        Ok(())
    }

    /// `+=`/`-=` jQuery values against the current one.
    pub fn relative_value(&self, id: crate::dom::Id, p: crate::anim::Prop, v: &str) -> Option<f32> {
        let st = &self.dom.node(id).style;
        let cur = match p {
            crate::anim::Prop::Left => st.left.unwrap_or(0.),
            crate::anim::Prop::Top => st.top.unwrap_or(0.),
            crate::anim::Prop::Width => st.width.unwrap_or_else(|| self.natural_size(id)[0]),
            crate::anim::Prop::Height => st.height.unwrap_or_else(|| self.natural_size(id)[1]),
            crate::anim::Prop::Opacity => st.opacity,
            _ => 0.,
        };
        let v = v.trim();
        if let Some(r) = v.strip_prefix("+=") {
            return crate::dom::parse_float(r).map(|d| cur + d as f32);
        }
        if let Some(r) = v.strip_prefix("-=") {
            return crate::dom::parse_float(r).map(|d| cur - d as f32);
        }
        if v == "show" {
            return Some(1.);
        }
        if v == "hide" {
            return Some(0.);
        }
        crate::dom::parse_float(v).map(|d| d as f32)
    }

    pub fn sf_json(&mut self) -> J {
        self.js.get_json("TYRANO.kag.variable.sf")
    }
}

/// Tags with `log_join` (backlog joins across them).
const LOG_JOIN: &[&str] = &["r", "emb", "if", "elsif", "else", "endif", "macro", "endmacro", "font", "resetfont", "delay", "resetdelay", "ruby", "nowait", "endnowait", "graph", "mark", "endmark", "chara_ptext", "speak_on", "speak_off"];
/// Tags with `cw` (they show the event layer: clicks may continue).
const CW: &[&str] = &["l", "p"];

pub fn num(map: &BTreeMap<String, String>, key: &str, default: f32) -> f32 {
    map.get(key).and_then(|v| crate::dom::parse_float(v)).map_or(default, |v| v as f32)
}

impl Vm {
    /// The tag table.
    pub fn exec(&mut self, name: &str, mut pm: Pm) -> Result<()> {
        if self.stat.is_script && name == "text" {
            let v = g(&pm, "val").to_string();
            self.stat.buff_script.push_str(&v);
            self.stat.buff_script.push('\n');
            self.next();
            return Ok(());
        }
        if self.stat.is_html && name == "text" {
            let v = g(&pm, "val").to_string();
            self.stat.buff_html.push_str(&v);
            self.next();
            return Ok(());
        }
        match name {
            // Control (kag.tag.js / kag.tag_system.js).
            "label" => {
                let l = g(&pm, "label_name").to_string();
                self.tag_label_record(&l);
                if g(&pm, "nextorder") != "false" {
                    self.next();
                }
            }
            "jump" => {
                if let Some((s, t)) = self.stat.hold_glink.take()
                    && g(&pm, "storage").is_empty()
                    && g(&pm, "target").is_empty()
                {
                    pm.insert("storage".into(), s);
                    pm.insert("target".into(), t);
                }
                let storage = pm.get("storage").cloned().filter(|s| !s.is_empty());
                self.jump_label(g(&pm, "target"), storage.as_deref())?;
            }
            "call" => {
                self.call_stack.push(CallFrame { index: self.index, storage: self.current.clone(), auto_next: g(&pm, "auto_next").to_string(), caller: pm.clone() });
                let storage = pm.get("storage").cloned().filter(|s| !s.is_empty());
                if g(&pm, "target").is_empty() && let Some(s) = storage {
                    self.jump_index(-1, &s, false, "yes")?;
                } else {
                    self.jump_label(g(&pm, "target"), storage.as_deref())?;
                }
            }
            "return" => {
                let Some(frame) = self.call_stack.pop() else {
                    self.error("[return] without [call]");
                    return Ok(());
                };
                let auto = if frame.auto_next.is_empty() { "yes".to_string() } else { frame.auto_next.clone() };
                self.jump_index(frame.index, &frame.storage, false, &auto)?;
            }
            "s" => {
                self.stat.is_strong_stop = true;
                // 5.15 on: also `weaklyStop`.
                if self.profile.at_least(5, 15) {
                    self.stat.is_stop = true;
                }
                self.wait = Wait::Stop;
                if self.profile.tag("glink_config").is_some() && self.glink_cfg("auto_place") == "true" {
                    self.show_glinks();
                }
            }
            "_s" => {
                self.stat.is_strong_stop = true;
                self.wait = Wait::Stop;
            }
            "macro" => {
                let n = g(&pm, "name").to_string();
                self.macros.insert(n, (self.current.clone(), self.index));
                self.stat.checking_macro = true;
                if !self.search_tags(&["endmacro"])? {
                    self.error("[macro] without [endmacro]");
                }
            }
            "endmacro" => {
                if self.stat.checking_macro {
                    self.stat.checking_macro = false;
                    self.next();
                    return Ok(());
                }
                if let Some(frame) = self.macro_stack.pop() {
                    let mp = self.macro_stack.last().map(|m| m.pm.clone()).unwrap_or_default();
                    self.js.set_mp(&mp)?;
                    self.jump_index(frame.index, &frame.storage, true, "yes")?;
                }
            }
            "erasemacro" => {
                self.macros.remove(g(&pm, "name"));
                self.next();
            }
            "if" => {
                let deep = g(&pm, "deep_if").to_string();
                if self.truthy(g(&pm, "exp")) {
                    self.if_stack.push(IfFrame { bool: true, deep });
                    self.next();
                } else {
                    self.if_stack.push(IfFrame { bool: false, deep });
                    if !self.search_tags(&["else", "elsif", "endif"])? {
                        self.error("[if] without [endif]");
                    }
                }
            }
            "elsif" => {
                let open = self.if_stack.last().is_some_and(|f| !f.bool);
                if open && self.truthy(g(&pm, "exp")) {
                    if let Some(top) = self.if_stack.last_mut() {
                        *top = IfFrame { bool: true, deep: g(&pm, "deep_if").to_string() };
                    }
                    self.next();
                } else if !self.search_tags(&["else", "elsif", "endif"])? {
                    self.error("[elsif] without [endif]");
                }
            }
            "else" => {
                if self.if_stack.last().is_some_and(|f| !f.bool) {
                    if let Some(top) = self.if_stack.last_mut() {
                        *top = IfFrame { bool: true, deep: g(&pm, "deep_if").to_string() };
                    }
                    self.next();
                } else if !self.search_tags(&["endif"])? {
                    self.error("[else] without [endif]");
                }
            }
            "endif" => {
                self.if_stack.pop();
                self.next();
            }
            "ignore" => {
                if self.truthy(g(&pm, "exp")) {
                    if !self.search_tags(&["endignore"])? {
                        self.error("[ignore] without [endignore]");
                    }
                } else {
                    self.next();
                }
            }
            "endignore" => self.next(),
            "iscript" => {
                self.stat.is_script = true;
                self.stat.buff_script.clear();
                self.next();
            }
            "endscript" => {
                self.stat.is_script = false;
                let src = std::mem::take(&mut self.stat.buff_script);
                self.eval_script(&src);
                if g(&pm, "stop") != "true" {
                    self.next();
                }
            }
            "eval" => {
                let e = g(&pm, "exp").to_string();
                self.eval_script(&e);
                if g(&pm, "next") != "false" {
                    self.next();
                }
            }
            "clearvar" => {
                if g(&pm, "exp").is_empty() {
                    self.js.set_json("TYRANO.kag.stat.f", &json!({}))?;
                    self.js.set_json("TYRANO.kag.variable.sf", &json!({}))?;
                    self.js.eval_script("var s = TYRANO.kag.variable.tf.system; TYRANO.kag.variable.tf = {system: s};").ok();
                    self.sf_dirty = true;
                } else {
                    let e = format!("delete {}", g(&pm, "exp"));
                    self.eval_script(&e);
                }
                self.next();
            }
            "clearsysvar" => {
                self.js.set_json("TYRANO.kag.variable.sf", &json!({}))?;
                self.sf_dirty = true;
                self.next();
            }
            "clearstack" => {
                match g(&pm, "stack") {
                    "" => {
                        self.if_stack.clear();
                        self.call_stack.clear();
                        self.macro_stack.clear();
                    }
                    "if" => self.if_stack.clear(),
                    "call" => self.call_stack.clear(),
                    "macro" => self.macro_stack.clear(),
                    "anim" => self.anim.count = 0,
                    _ => {}
                }
                self.next();
            }
            "trace" => {
                let v = self.emb_string(g(&pm, "exp"));
                self.note(format!("trace: {v}"));
                self.next();
            }
            "title" => {
                if !g(&pm, "name").is_empty() {
                    self.stat.title = g(&pm, "name").to_string();
                    self.next();
                }
            }
            "html" => {
                self.stat.is_html = true;
                self.stat.buff_html.clear();
                self.stat.buff_html_pm = pm.clone();
                self.next();
            }
            "endhtml" => {
                self.stat.is_html = false;
                let html = std::mem::take(&mut self.stat.buff_html);
                let p = std::mem::take(&mut self.stat.buff_html_pm);
                self.html_layer(&p, &html);
                self.next();
            }
            "emb" => {
                let v = self.emb_string(g(&pm, "exp"));
                let mut p = self.defaults("text");
                p.insert("val".into(), v);
                p.insert("backlog".into(), "join".into());
                self.exec("text", p)?;
            }
            "start_keyconfig" => {
                self.stat.enable_keyconfig = true;
                self.next();
            }
            "stop_keyconfig" => {
                self.stat.enable_keyconfig = false;
                self.next();
            }
            "plugin" => self.tag_plugin(&pm)?,
            "loadjs" => self.tag_loadjs(&pm)?,
            "loadcss" => {
                let f = crate::files::normalize(g(&pm, "file").trim_start_matches("./"));
                self.add_sheet(&f);
                self.next();
            }
            "preload" | "unload" | "wait_preload" => self.next(),
            "closeconfirm_on" | "closeconfirm_off" | "cursor" | "screen_full" | "apply_local_patch" | "check_web_patch" | "set_resizecall" | "loading_log" | "dialog_config" | "dialog_config_ok" | "dialog_config_ng" | "dialog_config_filter" | "mode_effect" | "lang_set" | "body" | "sysview" => {
                self.host_only(name, &pm);
                self.next();
            }
            _ if crate::three::owns(name) => self.exec_three(name, pm)?,
            _ => {
                if !self.exec_fx(name, pm.clone())? {
                    self.exec_stage(name, pm)?;
                }
            }
        }
        Ok(())
    }

    /// Tags that configure the browser page or the desktop window only.
    fn host_only(&mut self, name: &str, pm: &Pm) {
        if name == "sysview" {
            self.menu.sysview.insert(g(pm, "type").to_string(), g(pm, "storage").to_string());
        }
        self.note(format!("[{name}] configures the browser host (recorded, no screen effect)"));
    }

    pub fn eval_script(&mut self, src: &str) {
        if let Err(e) = self.lend(|js| js.eval_script(src)) {
            self.error(format!("script: {e}"));
        }
        self.sf_dirty = true;
    }

    fn tag_label_record(&mut self, label: &str) {
        if self.cfg("autoRecordLabel") != "true" {
            return;
        }
        let file = self.current.replace(".ks", "").replace(['/', ':', '.'], "");
        let key = format!("trail_{file}_{label}");
        if !self.text.buff_label.is_empty() {
            let b = self.text.buff_label.clone();
            self.js.eval_script(&format!("if(!sf.record) sf.record = {{}}; sf.record.{b} = sf.record.{b} || 0; sf.record.{b}++;")).ok();
            self.sf_dirty = true;
        }
        let read = self.truthy(&format!("sf.record && sf.record.{key}"));
        self.text.already_read = read;
        self.text.buff_label = key;
    }

    fn tag_plugin(&mut self, pm: &Pm) -> Result<()> {
        // `[plugin name=x]` calls data/others/plugin/x/init.ks.
        let name = g(pm, "name").to_string();
        let storage = if g(pm, "storage").is_empty() { "init.ks".to_string() } else { g(pm, "storage").to_string() };
        let mp: Vec<(String, String)> = pm.iter().filter(|(k, _)| !k.starts_with('_')).map(|(k, v)| (k.clone(), v.clone())).collect();
        self.js.set_mp(&mp)?;
        let file = format!("../others/plugin/{name}/{storage}");
        self.call_stack.push(CallFrame { index: self.index, storage: self.current.clone(), auto_next: "yes".into(), caller: pm.clone() });
        self.jump_index(-1, &file, false, "yes")
    }

    fn tag_loadjs(&mut self, pm: &Pm) -> Result<()> {
        let file = g(pm, "storage").to_string();
        let path = Files::data_path("others", &file);
        match self.files.read_text(&path) {
            Ok(src) => {
                if let Err(e) = self.eval_global(&src, &path) {
                    self.error(format!("[loadjs] {file}: {e}"));
                }
            }
            Err(e) => self.error(format!("[loadjs] {e:#}")),
        }
        self.requests()?;
        self.next();
        Ok(())
    }
}
