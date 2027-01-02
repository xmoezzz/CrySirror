// SPDX-License-Identifier: MPL-2.0
//! Clickable elements and animations: `[button]`, `[glink]`,
//! `[clickable]`, `[link]` clicks, `[anim]`/`[wa]`, `[keyframe]`/`[kanim]`,
//! and pointer routing.
//!
//! A click goes to the topmost displayed element under the pointer that
//! has a handler (buttons and links) or to the click layer; jump buttons,
//! `[glink]` and `[clickable]` act only while the scenario is stopped by
//! `[s]` (`is_strong_stop`) and disable the free layer's other buttons
//! once used (`cancelAllFreeLayerButtonsEvents`).
use crate::anim::{Done, Easing, Prop};
use crate::dom::{Action, Id, Kind, parse_color, parse_int};
use crate::stage::opacity;
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Keyframe {
    pub frames: Vec<(f32, Pm)>,
}

#[derive(Debug, Default)]
pub struct Ui {
    /// An even number of fullscreen requests in one frame cancels out.
    pub(crate) toggle_fullscreen: bool,
    pub keyframes: BTreeMap<String, Keyframe>,
    pub current_keyframe: Option<String>,
    pub kanims: BTreeMap<u32, (Id, String, Pm, u32)>,
    pub next_kanim: u32,
    pub hovered: Option<Id>,
    /// The `[edit]` text box receiving typed text.
    pub focus: Option<Id>,
    pub modal: Option<crate::modal::Modal>,
    pub glink_config: Pm,
    pub auto_due: u64,
    pub auto_stops: usize,
    pub goto_done: bool,
    pub frames: BTreeMap<Id, crate::parts::FrameAnim>,
    pub seed: u64,
}

impl Vm {
    fn tag_button(&mut self, mut pm: Pm) {
        if !g(&pm, "role").is_empty() {
            pm.insert("fix".into(), "true".into());
        }
        let fix = g(&pm, "fix") != "false";
        let target = if fix {
            self.dom.root
        } else {
            let f = self.stage.free;
            self.dom.style(f).z_index = Some(999_999);
            f
        };
        let src = Self::image_path(g(&pm, "folder"), g(&pm, "graphic"));
        let b = self.dom.create(Kind::Img(src));
        {
            let (lx, ly) = self.stat.locate;
            let st = self.dom.style(b);
            st.position = Some(crate::dom::Position::Absolute);
            st.z_index = Some(99_999_999);
            st.display = g(&pm, "visible") == "true";
            st.left = match crate::dom::parse_float(g(&pm, "x")) {
                Some(v) => Some(v as f32),
                None if lx != 0. => Some(lx),
                None => None,
            };
            st.top = match crate::dom::parse_float(g(&pm, "y")) {
                Some(v) => Some(v as f32),
                None if ly != 0. => Some(ly),
                None => None,
            };
            if let Some(v) = crate::dom::parse_float(g(&pm, "width")) {
                st.width = Some(v as f32);
            }
            if let Some(v) = crate::dom::parse_float(g(&pm, "height")) {
                st.height = Some(v as f32);
            }
        }
        if fix {
            self.dom.add_class(b, "fixlayer");
        }
        self.set_name(b, g(&pm, "name"));
        if !g(&pm, "enterimg").is_empty() {
            self.dom.node_mut(b).hover = Some(Self::image_path(g(&pm, "folder"), g(&pm, "enterimg")));
        }
        self.register_key_focus(b, &pm);
        self.dom.add_class(b, "event-setting-element");
        self.dom.node_mut(b).action = Some(Action::Tag { tag: "button".into(), pm: pm.clone() });
        self.dom.append(target, b);
        if !fix {
            self.dom.style(target).display = true;
        }
        self.next();
    }

    fn tag_glink(&mut self, mut pm: Pm) {
        let free = self.stage.free;
        self.dom.style(free).z_index = Some(999_999);
        let b = self.dom.create(Kind::Div);
        self.dom.add_class(b, "glink_button");
        let text = g(&pm, "text").to_string();
        self.append_html(b, &text);
        if g(&pm, "autopos") == "true" {
            pm.insert("x".into(), "auto".into());
            pm.insert("y".into(), String::new());
            pm.insert("height".into(), String::new());
        }
        {
            let st = self.dom.style(b);
            st.position = Some(crate::dom::Position::Absolute);
            st.z_index = Some(99_999_999);
            st.font.size = crate::dom::parse_float(g(&pm, "size")).map(|v| v as f32);
            if !g(&pm, "font_color").is_empty() {
                st.font.color = parse_color(g(&pm, "font_color"));
            }
            if let Some(v) = crate::dom::parse_float(g(&pm, "height")) {
                st.height = Some(v as f32);
            }
            if let Some(v) = crate::dom::parse_float(g(&pm, "width")) {
                st.width = Some(v as f32);
            }
            if !g(&pm, "opacity").is_empty() {
                st.opacity = opacity(g(&pm, "opacity"));
            }
            if g(&pm, "bold") == "true" {
                st.font.bold = Some(true);
            }
            if !g(&pm, "edge").is_empty() {
                st.font.edge = parse_color(g(&pm, "edge").split(',').next().unwrap_or("").split_whitespace().next().unwrap_or("")).map(|c| (c, 1.));
            } else if !g(&pm, "shadow").is_empty() {
                st.font.shadow = parse_color(g(&pm, "shadow"));
            }
        }
        if !g(&pm, "graphic").is_empty() {
            self.dom.remove_class(b, "glink_button");
            self.dom.add_class(b, "button_graphic");
            let st = self.dom.style(b);
            st.bg_image = Some(Self::image_path("image", g(&pm, "graphic")));
            st.bg_repeat = false;
            st.bg_size = crate::dom::BgSize::Stretch;
            if !g(&pm, "enterimg").is_empty() {
                let h = Self::image_path("image", g(&pm, "enterimg"));
                self.dom.node_mut(b).hover = Some(h);
            }
        } else {
            let c = g(&pm, "color").to_string();
            self.dom.add_class(b, &c);
        }
        let face = if !g(&pm, "face").is_empty() { g(&pm, "face").to_string() } else { self.text.font.face.clone() };
        if !face.is_empty() {
            self.dom.style(b).font.face = Some(face);
        }
        // `x=auto`: centred on the declared width (the computed width of
        // a detached element is its CSS width; none gives NaN, ignored).
        match g(&pm, "x") {
            "auto" => {
                if let Some(w) = self.dom.node(b).style.width {
                    let left = (self.size[0] / 2.).floor() - (w / 2.).floor();
                    self.dom.style(b).left = Some(left);
                } else {
                    // The style sheet's width decides; centre after layout.
                    self.dom.node_mut(b).attrs.insert("center_x".into(), "true".into());
                }
            }
            "" => self.dom.style(b).left = Some(self.stat.locate.0),
            x => self.dom.style(b).left = crate::dom::parse_float(x).map(|v| v as f32),
        }
        match g(&pm, "y") {
            "" => self.dom.style(b).top = Some(self.stat.locate.1),
            y => self.dom.style(b).top = crate::dom::parse_float(y).map(|v| v as f32),
        }
        self.set_name(b, g(&pm, "name"));
        self.register_key_focus(b, &pm);
        self.dom.add_class(b, "event-setting-element");
        self.dom.node_mut(b).action = Some(Action::Tag { tag: "glink".into(), pm: pm.clone() });
        // 5.x+ `glink_config auto_place`: placed at `[s]`.
        if self.profile.tag("glink_config").is_some() {
            let force = self.glink_cfg("auto_place_force") == "true";
            if force || (self.glink_cfg("auto_place") == "true" && g(&pm, "x") == "auto" && g(&pm, "y").is_empty()) {
                self.dom.add_class(b, "glink_button_auto_place");
                self.dom.style(b).display = false;
                self.dom.node_mut(b).attrs.remove("center_x");
            }
        }
        self.dom.append(free, b);
        self.dom.style(free).display = true;
        self.next();
    }

    fn tag_clickable(&mut self, pm: Pm) {
        let free = self.stage.free;
        self.dom.style(free).z_index = Some(9_999_999);
        let b = self.dom.create(Kind::Div);
        let (lx, ly) = self.stat.locate;
        {
            let st = self.dom.style(b);
            st.position = Some(crate::dom::Position::Absolute);
            st.top = Some(ly);
            st.left = Some(lx);
            st.width = crate::dom::parse_float(g(&pm, "width")).map(|v| v as f32);
            st.height = crate::dom::parse_float(g(&pm, "height")).map(|v| v as f32);
            st.opacity = opacity(g(&pm, "opacity"));
            st.bg_color = parse_color(g(&pm, "color"));
            if let Some(x) = parse_int(g(&pm, "x")) {
                st.left = Some(x as f32);
            }
            if let Some(y) = parse_int(g(&pm, "y")) {
                st.top = Some(y as f32);
            }
        }
        if g(&pm, "border") != "none" {
            let b2 = g(&pm, "border").replace(':', " ");
            self.dom.set_css(b, "border", &b2);
        }
        self.dom.add_class(b, "event-setting-element");
        self.dom.node_mut(b).action = Some(Action::Tag { tag: "clickable".into(), pm });
        self.dom.append(free, b);
        self.dom.style(free).display = true;
        self.next();
    }

    /// `layer.cancelAllFreeLayerButtonsEvents`.
    fn cancel_free_buttons(&mut self) {
        let free = self.stage.free;
        for b in self.dom.find_class(free, "event-setting-element") {
            for class in ["event-setting-element", "tyrano-focusable", "focus"] {
                self.dom.remove_class(b, class);
            }
            for key in ["data-event-target", "data-event-storage", "data-event-tag", "data-event-pm", "tabindex"] {
                self.dom.node_mut(b).attrs.remove(key);
            }
            let n = self.dom.node_mut(b);
            n.action = None;
            n.hover = None;
        }
    }

    fn play_click_se(&mut self, pm: &Pm, key: &str) {
        if !g(pm, key).is_empty() {
            let mut p = self.defaults("playse");
            p.insert("storage".into(), g(pm, key).into());
            p.insert("stop".into(), "true".into());
            let _ = self.exec_audio("playse", p);
        }
    }

    /// A click on an element with a handler.
    fn activate(&mut self, el: Id, action: Action) -> Result<()> {
        match action {
            Action::System(s) => self.system_click_on(el, &s)?,
            Action::Tag { tag, pm } => match tag.as_str() {
                "button" => {
                    let fix = g(&pm, "fix") == "true";
                    let role = g(&pm, "role").to_string();
                    if !self.stat.is_strong_stop && !fix {
                        return Ok(());
                    }
                    if !self.stat.is_strong_stop && !self.event_layer_shown() {
                        return Ok(());
                    }
                    if g(&pm, "savesnap") == "true" && self.stat.is_stop {
                        return Ok(());
                    }
                    let save_role = matches!(role.as_str(), "save" | "menu" | "quicksave" | "sleepgame");
                    if save_role && (self.stat.is_adding_text || self.text.is_wait) {
                        return Ok(());
                    }
                    if role.is_empty() && g(&pm, "storage").is_empty() && g(&pm, "target").is_empty() {
                        return Ok(());
                    }
                    let call = role.is_empty() && fix;
                    if call && !self.call_stack.is_empty() {
                        return Ok(());
                    }
                    if !fix {
                        self.stat.is_strong_stop = false;
                        self.cancel_free_buttons();
                        self.dom.add_class(el, "clicked_button");
                    }
                    if !g(&pm, "clickimg").is_empty() {
                        self.dom.node_mut(el).kind = Kind::Img(Self::image_path(g(&pm, "folder"), g(&pm, "clickimg")));
                    }
                    self.play_click_se(&pm, "clickse");
                    if !g(&pm, "exp").is_empty() {
                        let e = g(&pm, "exp").to_string();
                        self.emb(&e);
                        self.sf_dirty = true;
                    }
                    if role.is_empty() && !fix {
                        let mut p = self.defaults("jump");
                        p.extend(pm.clone());
                        self.start_tag("jump", p)?;
                    } else if call {
                        let mut p = self.defaults("call");
                        p.insert("storage".into(), g(&pm, "storage").into());
                        p.insert("target".into(), g(&pm, "target").into());
                        p.insert("auto_next".into(), if self.stat.is_strong_stop { "stop".into() } else { g(&pm, "auto_next").to_string() });
                        self.start_tag("call", p)?;
                    } else {
                        self.stat.is_skip = false;
                        if role != "auto" {
                            self.stat.is_auto = false;
                        }
                        self.role(&role, &pm)?;
                    }
                }
                "glink" => {
                    if !self.stat.is_strong_stop {
                        return Ok(());
                    }
                    self.stat.is_strong_stop = false;
                    self.dom.add_class(el, "glink_button_clicked");
                    if !g(&pm, "clickimg").is_empty() {
                        self.dom.style(el).bg_image = Some(Self::image_path("image", g(&pm, "clickimg")));
                    }
                    self.play_click_se(&pm, "clickse");
                    if !g(&pm, "exp").is_empty() {
                        let e = g(&pm, "exp").to_string();
                        self.emb(&e);
                        self.sf_dirty = true;
                    }
                    self.cancel_free_buttons();
                    if g(&pm, "cm") != "false" {
                        let mut p = self.defaults("cm");
                        p.insert("next".into(), "false".into());
                        self.start_tag("cm", p)?;
                    }
                    if g(&pm, "hold") == "true" {
                        self.stat.hold_glink = Some((g(&pm, "storage").into(), g(&pm, "target").into()));
                        self.stat.is_strong_stop = false;
                        self.stat.is_stop = false;
                        self.next();
                    } else {
                        let mut p = self.defaults("jump");
                        p.extend(pm.clone());
                        self.start_tag("jump", p)?;
                    }
                }
                "clickable" => {
                    if !self.stat.is_strong_stop {
                        return Ok(());
                    }
                    self.stat.is_strong_stop = false;
                    self.dom.node_mut(el).action = None;
                    let mut p = self.defaults("cm");
                    p.insert("next".into(), "false".into());
                    self.start_tag("cm", p)?;
                    let mut p = self.defaults("jump");
                    p.extend(pm.clone());
                    self.start_tag("jump", p)?;
                }
                "link" => {
                    for l in self.dom.descendants(self.dom.root) {
                        if let Some(Action::Tag { tag, pm }) = &self.dom.node(l).action
                            && tag == "link"
                            && g(pm, "once") != "false"
                        {
                            self.dom.node_mut(l).action = None;
                        }
                    }
                    self.stat.display_link = false;
                    let storage = pm.get("storage").cloned().filter(|s| !s.is_empty());
                    self.jump_label(g(&pm, "target"), storage.as_deref())?;
                    self.stat.is_stop = false;
                }
                t => self.error(format!("click handler for [{t}] is not implemented")),
            },
        }
        Ok(())
    }

    /// The pointer of one host frame: hover changes and a click on release.
    pub fn pointer(&mut self, x: f32, y: f32, down: bool, was_down: bool) -> Result<()> {
        if self.ui.hovered.is_some_and(|h| !self.dom.alive(h)) {
            self.ui.hovered = None;
        }
        let hit = self.hit_test(x, y);
        let hover = hit.filter(|h| self.dom.get(*h).is_some_and(|n| n.action.is_some()));
        if hover != self.ui.hovered {
            if let Some(old) = self.ui.hovered
                && self.dom.alive(old)
                && self.dom.node(old).attrs.contains_key("js-mouseleave")
            {
                self.js_event(old, "mouseleave", x, y);
            }
            if let Some(h) = hover
                && self.dom.node(h).attrs.contains_key("js-mouseenter")
            {
                self.js_event(h, "mouseenter", x, y);
            }
            if let Some(old) = self.ui.hovered.take()
                && self.dom.alive(old)
                && let Some(src) = self.dom.get(old).and_then(|n| n.attrs.get("hover_src").cloned())
            {
                self.set_src(old, src);
            }
            if let Some(h) = hover
                && let Some(img) = self.dom.node(h).hover.clone()
            {
                let cur = self.cur_src(h);
                self.dom.node_mut(h).attrs.insert("hover_src".into(), cur);
                self.set_src(h, img);
                if let Some(Action::Tag { pm, .. }) = self.dom.node(h).action.clone() {
                    self.play_click_se(&pm, "enterse");
                }
            }
            self.ui.hovered = hover;
        }
        if was_down && !down {
            if std::env::var_os("CRYSIRROR_TYRANO_TRACE").is_some_and(|v| v == "2") {
                let desc = hit.map(|h| format!("{h} {:?} {:?}", self.dom.node(h).classes, self.dom.node(h).action));
                eprintln!("tyrano: click at {x},{y} -> {desc:?}");
                let mb = self.stage.menu_button;
                eprintln!("tyrano:   menu button hits: {:?}", self.hits.borrow().iter().filter(|h| h.node == mb || self.dom.get(h.node).is_some_and(|n| n.parent == Some(mb))).map(|h| (h.node, h.rect)).collect::<Vec<_>>());
                for h in self.hits.borrow().iter().rev().filter(|h| x >= h.rect[0] && y >= h.rect[1] && x < h.rect[0] + h.rect[2] && y < h.rect[1] + h.rect[3]).take(4) {
                    eprintln!("tyrano:   box {} {:?} {:?} pointer={}", h.node, self.dom.get(h.node).map(|n| n.classes.clone()), h.rect, h.pointer);
                }
            }
            // A text box takes the keyboard while focused (`j_text.focus()`).
            self.ui.focus = hit.and_then(|h| std::iter::once(h).chain(self.dom.ancestors(h)).find(|c| crysirror_html::style::tag_of(self.dom.node(*c)) == "input"));
            match hit {
                Some(h) if h == self.stage.event => self.click_event_layer(),
                Some(h) => self.click_element(h, x, y)?,
                None => {}
            }
        }
        Ok(())
    }

    /// Keyboard confirmation and pointer clicks share bubbling and cancellation.
    pub(crate) fn click_element(&mut self, id: Id, x: f32, y: f32) -> Result<()> {
        let listens = std::iter::once(id).chain(self.dom.ancestors(id))
            .any(|c| self.dom.node(c).attrs.contains_key("js-click"));
        if listens && self.js_event(id, "click", x, y) {
            return Ok(());
        }
        if let Some(action) = self.dom.get(id).and_then(|n| n.action.clone())
            && action != Action::System("js".into())
        {
            self.activate(id, action)?;
        }
        Ok(())
    }

    fn cur_src(&self, id: Id) -> String {
        match &self.dom.node(id).kind {
            Kind::Img(s) => s.clone(),
            _ => self.dom.node(id).style.bg_image.clone().unwrap_or_default(),
        }
    }

    fn set_src(&mut self, id: Id, src: String) {
        let n = self.dom.node_mut(id);
        match &mut n.kind {
            Kind::Img(s) => *s = src,
            _ => n.style.bg_image = Some(src),
        }
    }

    /// Relative jQuery values (`+=10`) against the current value.
    fn anim_value(&self, id: Id, p: Prop, v: &str) -> Option<f32> {
        let cur = match p {
            Prop::Left => self.dom.node(id).style.left.unwrap_or(0.),
            Prop::Top => self.dom.node(id).style.top.unwrap_or(0.),
            Prop::Width => self.dom.node(id).style.width.unwrap_or_else(|| self.natural_size(id)[0]),
            Prop::Height => self.dom.node(id).style.height.unwrap_or_else(|| self.natural_size(id)[1]),
            _ => 0.,
        };
        if let Some(r) = v.strip_prefix("+=") {
            return crate::dom::parse_float(r).map(|d| cur + d as f32);
        }
        if let Some(r) = v.strip_prefix("-=") {
            return crate::dom::parse_float(r).map(|d| cur - d as f32);
        }
        crate::dom::parse_float(v).map(|d| d as f32)
    }

    fn tag_anim(&mut self, pm: Pm) {
        let targets: Vec<Id> = if !g(&pm, "name").is_empty() {
            self.dom.select(g(&pm, "name"))
        } else if !g(&pm, "layer").is_empty() {
            let cls = if g(&pm, "layer") == "free" { "layer_free".to_string() } else { format!("{}_fore", g(&pm, "layer")) };
            self.dom.select(&cls).into_iter().flat_map(|l| self.dom.node(l).children.clone()).collect()
        } else {
            Vec::new()
        };
        let time = parse_int(g(&pm, "time")).unwrap_or(2000).max(0) as u64;
        let easing = Easing::parse(g(&pm, "effect"));
        for t in targets {
            let mut props = Vec::new();
            for (k, p) in [("left", Prop::Left), ("top", Prop::Top), ("width", Prop::Width), ("height", Prop::Height)] {
                if !g(&pm, k).is_empty()
                    && let Some(v) = self.anim_value(t, p, g(&pm, k))
                {
                    props.push((p, v));
                }
            }
            if !g(&pm, "opacity").is_empty() {
                props.push((Prop::Opacity, opacity(g(&pm, "opacity"))));
            }
            self.anim.count += 1;
            self.stop_anim(t, true);
            self.animate(t, props, time, easing, vec![Done::PopAnim]);
        }
        self.next();
    }

    fn tag_keyframe_frame(&mut self, pm: Pm) {
        let Some(name) = self.ui.current_keyframe.clone() else {
            self.error("[frame] outside [keyframe]");
            self.next();
            return;
        };
        let p = crate::dom::parse_float(g(&pm, "p").trim_end_matches('%')).unwrap_or(0.) as f32 / 100.;
        self.ui.keyframes.entry(name).or_default().frames.push((p, pm));
        self.next();
    }

    /// `[kanim]`: CSS keyframes from `[keyframe]` frames.
    fn tag_kanim(&mut self, pm: Pm) {
        let kf = g(&pm, "keyframe").to_string();
        let Some(def) = self.ui.keyframes.get(&kf).cloned() else {
            self.error(format!("keyframe {kf} is not defined"));
            self.next();
            return;
        };
        let targets = self.anim_targets(&pm);
        let frames = std::sync::Arc::new(Self::keyframe_frames(&def));
        let time = parse_int(g(&pm, "time")).unwrap_or(1000).max(1) as u64;
        let count = match g(&pm, "count") {
            "infinite" => None,
            c => Some(crate::dom::parse_float(c).unwrap_or(1.) as f32),
        };
        let timing = crate::css::Timing::parse(g(&pm, "easing")).unwrap_or(crate::css::Timing::EASE);
        let delay = parse_int(g(&pm, "delay")).unwrap_or(0).max(0) as u64;
        for t in targets {
            self.anim.css.retain(|a| a.node != t || a.name != "kanim");
            if count.is_some() {
                self.anim.count += 1;
            }
            self.anim.css.push(crate::anim::CssAnim {
                node: t,
                frames: frames.clone(),
                start: self.now,
                duration: time,
                delay,
                iterations: count,
                alternate: g(&pm, "direction") == "alternate",
                forwards: g(&pm, "mode") != "none" && g(&pm, "mode") != "backwards",
                timing,
                done: if count.is_some() { vec![Done::PopAnim] } else { vec![] },
                name: "kanim".into(),
            });
        }
        self.next();
    }

    /// `$.findAnimTargets`: elements named `name`, else every element of
    /// the fore `layer`.
    fn anim_targets(&self, pm: &Pm) -> Vec<Id> {
        if !g(pm, "name").is_empty() {
            self.dom.select(g(pm, "name"))
        } else if !g(pm, "layer").is_empty() {
            let cls = format!("{}_fore", g(pm, "layer"));
            self.dom.select(&cls).into_iter().flat_map(|l| self.dom.node(l).children.clone()).collect()
        } else {
            Vec::new()
        }
    }

    /// A `[keyframe]` definition as CSS keyframes.
    fn keyframe_frames(def: &Keyframe) -> Vec<crate::css::Frame> {
        def
            .frames
            .iter()
            .map(|(p, f)| {
                let mut tr = crate::css::FrameTransform::default();
                let mut any = false;
                let num = |k: &str| crate::dom::parse_float(g(f, k)).map(|v| v as f32);
                if num("x").is_some() || num("y").is_some() {
                    tr.translate = Some((crate::css::Len::Px(num("x").unwrap_or(0.)), crate::css::Len::Px(num("y").unwrap_or(0.))));
                    any = true;
                }
                if let Some(s) = num("scale") {
                    tr.scale = Some((s, s));
                    any = true;
                }
                if num("scalex").is_some() || num("scaley").is_some() {
                    tr.scale = Some((num("scalex").unwrap_or(1.), num("scaley").unwrap_or(1.)));
                    any = true;
                }
                if let Some(r) = num("rotate") {
                    tr.rotate = Some(r);
                    any = true;
                }
                crate::css::Frame {
                    offset: *p,
                    opacity: if g(f, "opacity").is_empty() { None } else { Some(opacity(g(f, "opacity"))) },
                    transform: any.then_some(tr),
                    visible: None,
                    timing: None,
                }
            })
            .collect()
    }

    pub fn kanim_step(&mut self, _id: u32) {}

    /// `[xanim]` (5.15+): a `[keyframe]` animation or a direct transition
    /// to the given properties, run by anime.js upstream. `x`/`y`/`z`
    /// translate, `rotate`/`scale` transform, `opacity`, and the box
    /// properties `left`/`top`/`width`/`height` animate; a direct
    /// transform starts from the identity. Waits only with `wait=true` and a
    /// finite `count`; `[wa]` waits for finite ones.
    fn tag_xanim(&mut self, pm: Pm) {
        const OWN: &[&str] = &["name", "layer", "keyframe", "easing", "count", "delay", "direction", "mode", "reset", "time", "svg", "svg_x", "svg_y", "svg_rotate", "next", "wait"];
        let count = match g(&pm, "count") {
            "infinite" => None,
            c => Some(parse_int(c).filter(|n| *n != 0).unwrap_or(1) as f32),
        };
        let should_wait = g(&pm, "wait") == "true" && count.is_some();
        let should_next = g(&pm, "next") != "false";
        if !g(&pm, "svg").is_empty() {
            self.error(format!("[xanim svg={}]: motion along an SVG path is not implemented", g(&pm, "svg")));
        }
        let targets = self.anim_targets(&pm);
        if targets.is_empty() {
            if should_next {
                self.next();
            }
            return;
        }
        let delay = parse_int(g(&pm, "delay")).unwrap_or(0).max(0) as u64;
        let Some(timing) = xanim_easing(g(&pm, "easing")) else {
            // anime.js throws on an easing it does not know.
            self.error(format!("[xanim] easing {} is not an anime.js easing", g(&pm, "easing")));
            return;
        };
        let duration = parse_int(g(&pm, "time")).filter(|t| *t > 0).unwrap_or(1000) as f64;
        let duration = match timing {
            crate::css::Timing::Anime(a) => a.duration(duration),
            _ => duration,
        } as u64;
        let mut frames = Vec::new();
        let mut tweens = Vec::new();
        if !g(&pm, "keyframe").is_empty() {
            let Some(def) = self.ui.keyframes.get(g(&pm, "keyframe")).cloned() else {
                self.error(format!("keyframe {} is not defined", g(&pm, "keyframe")));
                if should_next {
                    self.next();
                }
                return;
            };
            frames = Self::keyframe_frames(&def);
        } else {
            let mut end = Pm::new();
            for (k, v) in &pm {
                if OWN.contains(&k.as_str()) || k.starts_with('_') {
                    continue;
                }
                match k.as_str() {
                    "x" | "y" | "rotate" | "rotateZ" | "scale" | "scalex" | "scaley" | "scaleX" | "scaleY" | "opacity" => {
                        end.insert(k.to_lowercase().replace("rotatez", "rotate"), v.trim_end_matches("deg").trim_end_matches("px").to_string());
                    }
                    "left" => tweens.push((Prop::Left, v.clone())),
                    "top" => tweens.push((Prop::Top, v.clone())),
                    "width" => tweens.push((Prop::Width, v.clone())),
                    "height" => tweens.push((Prop::Height, v.clone())),
                    other => self.note(format!("[xanim] {other} is not animated")),
                }
            }
            if !end.is_empty() {
                let start = Pm::new();
                frames = Self::keyframe_frames(&Keyframe { frames: vec![(0., start), (1., end)] });
            }
        }
        let frames = std::sync::Arc::new(frames);
        let mut wait_done = should_wait.then_some(Done::Next);
        for t in targets {
            if !frames.is_empty() {
                self.anim.css.retain(|a| a.node != t || a.name != "xanim");
                if count.is_some() {
                    self.anim.count += 1;
                }
                let mut done = if count.is_some() { vec![Done::PopAnim] } else { vec![] };
                done.extend(wait_done.take());
                self.anim.css.push(crate::anim::CssAnim {
                    node: t,
                    frames: frames.clone(),
                    start: self.now,
                    duration,
                    delay,
                    iterations: count,
                    alternate: g(&pm, "direction") == "alternate",
                    forwards: g(&pm, "mode") != "none",
                    timing,
                    done,
                    name: "xanim".into(),
                });
            }
            if !tweens.is_empty() {
                let props: Vec<(Prop, f32)> = tweens.iter().filter_map(|(p, v)| self.anim_value(t, *p, v).map(|x| (*p, x))).collect();
                self.anim.count += 1;
                let mut done = vec![Done::PopAnim];
                done.extend(wait_done.take());
                self.animate(t, props, duration, crate::anim::Easing::Css(timing), done);
            }
        }
        if let Some(d) = wait_done {
            // Nothing animated after all.
            if d == Done::Next && should_next {
                self.next();
            }
        } else if !should_wait && should_next {
            self.next();
        }
    }

    /// `[stop_xanim]`: finish (`complete=true`) or end in place.
    fn tag_stop_xanim(&mut self, pm: Pm) {
        let targets = self.anim_targets(&pm);
        let complete = g(&pm, "complete") == "true";
        let mut ended = Vec::new();
        let mut frozen = Vec::new();
        for t in targets {
            let mut j = 0;
            while j < self.anim.css.len() {
                let a = &self.anim.css[j];
                if a.node != t || a.name != "xanim" {
                    j += 1;
                    continue;
                }
                let mut a = self.anim.css.remove(j);
                let p = if complete {
                    1.
                } else {
                    let e = self.now.saturating_sub(a.start + a.delay) as f32 / a.duration.max(1) as f32;
                    let k = e.floor();
                    if a.alternate && (k as i64) % 2 == 1 { 1. - (e - k) } else { e - k }
                };
                let size = self.natural_size(t);
                let s = crate::css::sample(&a.frames, p, size, 1., a.timing);
                let tr = crate::css::FrameTransform { translate: s.translate.map(|(x, y)| (crate::css::Len::Px(x), crate::css::Len::Px(y))), scale: s.scale, rotate: s.rotate, ..Default::default() };
                let f = crate::css::Frame { offset: 0., opacity: s.opacity, transform: Some(tr), visible: None, timing: None };
                let mut g2 = f.clone();
                g2.offset = 1.;
                ended.extend(std::mem::take(&mut a.done));
                // The element stays where the animation left it.
                frozen.push(crate::anim::CssAnim { frames: std::sync::Arc::new(vec![f, g2]), iterations: Some(1.), start: 0, delay: 0, duration: 1, forwards: true, done: vec![], ..a });
            }
        }
        self.anim.css.extend(frozen);
        for d in ended {
            self.done(d);
        }
        self.next();
    }

    /// `glink_config.getConfig(name)` over the defaults.
    pub fn glink_cfg(&self, key: &str) -> String {
        if let Some(v) = self.ui.glink_config.get(key) {
            return v.clone();
        }
        match key {
            "auto_place" => "true",
            "auto_place_force" => "false",
            "margin_y" => "20",
            "margin_x" => "0",
            "padding_y" | "padding_x" | "width" | "height" => "default",
            "direction" => "column",
            "wrap" => "nowrap",
            "dx" | "dy" => "0",
            "vertical" | "horizontal" => "center",
            "place_area" => "auto",
            _ => "",
        }
        .to_string()
    }

    /// `[s]` `showGLinks`: the auto-placed glinks as a centred flex
    /// column (or row) in the area beside the message window.
    pub fn show_glinks(&mut self) {
        let free = self.stage.free;
        let links = self.dom.find_class(free, "glink_button_auto_place");
        if links.is_empty() {
            return;
        }
        let num = |s: String| crate::dom::parse_float(&s).map(|v| v as f32);
        for l in &links {
            self.dom.remove_class(*l, "glink_button_auto_place");
            let st = self.dom.style(*l);
            st.display = true;
            st.left = Some(0.);
            st.top = Some(0.);
        }
        for (k, i) in [("padding_y", [0usize, 2]), ("padding_x", [1, 3])] {
            if let Some(v) = num(self.glink_cfg(k)) {
                for l in &links {
                    for j in i {
                        self.dom.style(*l).padding[j] = v;
                    }
                }
            }
        }
        let sizes: Vec<[f32; 2]> = links.iter().map(|l| self.measure(*l)).collect();
        match self.glink_cfg("width").as_str() {
            "default" => {}
            "max" => {
                let w = sizes.iter().map(|s| s[0]).fold(0., f32::max);
                for l in &links {
                    self.dom.style(*l).width = Some(w);
                    self.dom.style(*l).extra.insert("box-sizing".into(), "border-box".into());
                }
            }
            v => {
                if let Some(w) = num(v.to_string()) {
                    for l in &links {
                        self.dom.style(*l).width = Some(w);
                        self.dom.style(*l).extra.insert("box-sizing".into(), "border-box".into());
                    }
                }
            }
        }
        let sizes: Vec<[f32; 2]> = links.iter().map(|l| self.measure(*l)).collect();
        let my = num(self.glink_cfg("margin_y")).unwrap_or(0.);
        let mx = num(self.glink_cfg("margin_x")).unwrap_or(0.);
        // The area (`calcFlexPosition`).
        let [w, h] = self.size;
        let area = match self.glink_cfg("place_area").as_str() {
            "cover" => [0., 0., w, h],
            "auto" => {
                let layer = self.layer(&self.stat.current_layer.clone(), &self.stat.current_page.clone());
                match layer.filter(|l| self.dom.node(*l).style.display).and_then(|l| self.dom.find_first(l, "message_outer")) {
                    None => [0., 0., w, h],
                    Some(o) => {
                        let st = &self.dom.node(o).style;
                        let top = st.top.unwrap_or(0.);
                        let height = st.height.unwrap_or(h);
                        let bottom = top + height;
                        if height / h > 0.8 {
                            [0., 0., w, h]
                        } else if top > h - bottom {
                            [0., 0., w, top]
                        } else {
                            [0., bottom, w, h - bottom]
                        }
                    }
                }
            }
            a => {
                let v: Vec<f32> = a.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if v.len() == 4 { [v[0], v[1], v[2], v[3]] } else { [0., 0., w, h] }
            }
        };
        let (dx, dy) = (num(self.glink_cfg("dx")).unwrap_or(0.), num(self.glink_cfg("dy")).unwrap_or(0.));
        let column = self.glink_cfg("direction").starts_with("column");
        let (main_len, cross_len) = if column { (area[3], area[2]) } else { (area[2], area[3]) };
        let item_main = |s: &[f32; 2]| if column { s[1] + 2. * my } else { s[0] + 2. * mx };
        let item_cross = |s: &[f32; 2]| if column { s[0] + 2. * mx } else { s[1] + 2. * my };
        let total: f32 = sizes.iter().map(item_main).sum();
        let justify = self.glink_cfg("vertical");
        let align = self.glink_cfg("horizontal");
        let start_main = match justify.as_str() {
            "start" | "flex-start" => 0.,
            "end" | "flex-end" => main_len - total,
            _ => (main_len - total) / 2.,
        };
        let mut pos = start_main;
        for (l, s) in links.iter().zip(&sizes) {
            let cross = match align.as_str() {
                "flex-start" | "start" => 0.,
                "flex-end" | "end" => cross_len - item_cross(s),
                _ => (cross_len - item_cross(s)) / 2.,
            };
            let (x, y) = if column { (area[0] + cross + mx, area[1] + pos + my) } else { (area[0] + pos + mx, area[1] + cross + my) };
            let st = self.dom.style(*l);
            st.left = Some((x + dx).floor());
            st.top = Some((y + dy).floor());
            pos += item_main(s);
        }
    }

    /// Dispatch a DOM event to the page's jQuery handlers.
    fn js_event(&mut self, id: Id, ev: &str, x: f32, y: f32) -> bool {
        let r = self.lend(|js| js.fire(id, ev, x, y));
        let _ = self.requests();
        match r {
            Ok(stopped) => stopped,
            Err(e) => {
                self.error(format!("{ev} handler: {e}"));
                true
            }
        }
    }

    /// Test driver (`CRYSIRROR_TYRANO_AUTOPLAY=<ms>`): clicks the click
    /// layer while the scenario waits for one, and at `[s]` activates the
    /// choices in turn (the n-th stop picks choice n mod count), so long
    /// headless runs cover a game. Not part of the engine's behaviour.
    pub fn autoplay(&mut self, every: u64) -> Result<()> {
        if self.now < self.ui.auto_due || (self.ui.goto_done && std::env::var("CRYSIRROR_TYRANO_AUTOPLAY_FOR").is_ok_and(|v| v == "goto")) {
            return Ok(());
        }
        self.ui.auto_due = self.now + every;
        if self.stat.is_adding_text || (self.stat.is_stop && !self.stat.is_strong_stop) || self.text.is_wait {
            return Ok(());
        }
        if self.event_layer_shown() && !self.stat.is_strong_stop {
            self.click_event_layer();
            return Ok(());
        }
        if self.stat.is_strong_stop
            && let Ok(target) = std::env::var("CRYSIRROR_TYRANO_GOTO")
            && !self.ui.goto_done
        {
            // Test aid: at the first stop, jump to a scenario (`file.ks` or `file.ks*label`).
            self.ui.goto_done = true;
            let (file, label) = target.split_once('*').map_or((target.as_str(), ""), |(f, l)| (f, l));
            self.note(format!("autoplay: jump to {target}"));
            let (file, label) = (file.to_string(), label.to_string());
            self.jump_label(&label, Some(&file))?;
            return Ok(());
        }
        if self.stat.is_strong_stop {
            let mut choices: Vec<Id> = self.dom.descendants(self.dom.root).into_iter().filter(|n| self.dom.shown(*n) && matches!(&self.dom.node(*n).action, Some(Action::Tag { tag, pm }) if tag != "button" || g(pm, "fix") != "true")).collect();
            choices.retain(|n| !matches!(&self.dom.node(*n).action, Some(Action::Tag { tag, pm }) if tag == "button" && !g(pm, "role").is_empty()));
            if choices.is_empty() {
                return Ok(());
            }
            let pick = choices[self.ui.auto_stops % choices.len()];
            self.ui.auto_stops += 1;
            let a = self.dom.node(pick).action.clone().expect("action");
            self.note(format!("autoplay: choice {} of {} at {}:{}", self.ui.auto_stops, choices.len(), self.current, self.line()));
            self.activate(pick, a)?;
        }
        Ok(())
    }

    pub fn exec_ui(&mut self, name: &str, pm: Pm) -> Result<()> {
        match name {
            "button" => self.tag_button(pm),
            "glink" => self.tag_glink(pm),
            "glink_config" => {
                for (k, mut v) in pm {
                    if k.starts_with('_') || v.is_empty() {
                        continue;
                    }
                    match (k.as_str(), v.as_str()) {
                        ("horizontal", "left") => v = "flex-start".into(),
                        ("horizontal", "right") => v = "flex-end".into(),
                        ("vertical", "top") => v = "start".into(),
                        ("vertical", "bottom") => v = "end".into(),
                        _ => {}
                    }
                    self.ui.glink_config.insert(k, v);
                }
                self.next();
            }
            "clickable" => self.tag_clickable(pm),
            "anim" => self.tag_anim(pm),
            "wa" => {
                if self.anim.count > 0 {
                    self.anim.wait_anim = true;
                    self.stat.is_stop = true;
                } else {
                    self.next();
                }
            }
            "stopanim" => {
                for t in self.dom.select(g(&pm, "name")) {
                    self.anim.tweens.retain(|x| x.node != t);
                }
                self.anim.count = (self.anim.count - 1).max(0);
                self.next();
            }
            "keyframe" => {
                let n = g(&pm, "name").to_string();
                self.ui.keyframes.insert(n.clone(), Keyframe::default());
                self.ui.current_keyframe = Some(n);
                self.next();
            }
            "endkeyframe" => {
                self.ui.current_keyframe = None;
                self.next();
            }
            "frame" => self.tag_keyframe_frame(pm),
            "kanim" => self.tag_kanim(pm),
            "xanim" => self.tag_xanim(pm),
            "stop_xanim" => self.tag_stop_xanim(pm),
            "stop_kanim" => {
                let targets: Vec<Id> = if !g(&pm, "name").is_empty() { self.dom.select(g(&pm, "name")) } else { Vec::new() };
                for t in targets {
                    self.anim.css.retain(|a| a.node != t || a.name != "kanim");
                }
                self.next();
            }
            _ => {
                if self.exec_chara(name, pm.clone())? || self.exec_audio(name, pm.clone())? || self.exec_menu(name, pm.clone())? || self.exec_movie(name, pm.clone())? || self.exec_fuki(name, pm.clone()) {
                    return Ok(());
                }
                self.unimplemented(name);
                self.next();
            }
        }
        Ok(())
    }
}

/// anime.js easing names, after `[xanim]`'s mapping of the a3d names
/// (`ease-out` and `ease-in-out` keep upstream's curves).
fn xanim_easing(e: &str) -> Option<crate::css::Timing> {
    use crate::css::Timing;
    let e = match e.trim() {
        "ease" => "cubicBezier(0.25, 0.1, 0.25, 1.0)",
        "ease-in" => "cubicBezier(0.42, 0.0, 1.0, 1.0)",
        "ease-out" => "cubicBezier(0.42, 0.0, 0.58, 1.0)",
        "ease-in-out" => "cubicBezier(0.0, 0.0, 0.58, 1.0)",
        "swing" | "jswing" | "def" => "easeOutQuad",
        e => e,
    };
    if e.is_empty() {
        return Some(Timing::EASE);
    }
    crate::css::anime_easing(&e.replace("cubic-bezier", "cubicBezier"))
}
