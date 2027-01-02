// SPDX-License-Identifier: MPL-2.0
//! Message text (`[text]` and the message tags of `kag.tag.js`).
//!
//! The message box is `div.message_inner > p > span.current_span`, and
//! each `[text]` appends a span of characters to the current span; a new
//! current span starts when `[font]`, `[resetfont]`, `[link]` and others
//! change the style, carrying `stat.font` as its CSS. Characters appear
//! one every `ch_speed` ms (`[delay]`, `Config.tjs chSpeed`); a click
//! while they appear shows the rest at `ch_speed_in_click`; skip mode and
//! `[nowait]` show them at once. When the last character is shown the
//! next tag runs after one more `ch_speed`. `[p]` marks the page so the
//! next tag clears the box (`flag_ref_page`).
use crate::anim::Done;
use crate::dom::{Id, Kind, parse_color, parse_int};
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use serde_json::json;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FontStat {
    pub color: String,
    pub bold: String,
    pub size: String,
    pub face: String,
    pub italic: String,
    pub edge: String,
    pub shadow: String,
    pub effect: String,
    pub effect_speed: String,
    pub edge_method: String,
    pub gradient: String,
}

#[derive(Clone, Debug)]
pub struct Adding {
    pub run: Id,
    pub total: usize,
    pub ch_speed: u64,
    pub next_due: u64,
    /// All characters shown: the next tag runs at this time.
    pub finish_due: Option<u64>,
    pub clicked: bool,
}

#[derive(Debug, Default)]
pub struct TextState {
    pub vertical: bool,
    pub font: FontStat,
    pub default_font: FontStat,
    pub set_text_span: bool,
    pub adding: Option<Adding>,
    /// After a skip/nowait text, the next tag runs at this time.
    pub skip_due: Option<u64>,
    pub flag_glyph: bool,
    pub path_glyph: String,
    pub glyph_fix: Option<Pm>,
    pub already_read: bool,
    pub buff_label: String,
    pub is_wait: bool,
    pub is_quake: bool,
    pub wait_quake: bool,
    pub hidemessage_wait: bool,
    pub backlog: Vec<String>,
    pub chara_ptext: String,
    pub message_config: std::collections::BTreeMap<String, String>,
    pub is_wait_auto: bool,
}

/// `$.convertBold`.
fn bold(s: &str) -> String {
    if s == "true" { "bold".into() } else { s.into() }
}

fn italic(s: &str) -> String {
    if s == "true" { "italic".into() } else { s.into() }
}

/// `$.convertColor` as CSS text (0xRRGGBB → #RRGGBB).
pub fn css_color(s: &str) -> String {
    match s.strip_prefix("0x") {
        Some(h) => format!("#{h}"),
        None => s.to_string(),
    }
}

impl Vm {
    /// Fonts and glyph defaults from Config.tjs (`init_game`).
    pub fn init_text(&mut self) {
        let d = FontStat {
            color: css_color(&self.cfg("defaultChColor")),
            bold: if self.cfg("defaultBold") == "true" { "bold".into() } else { String::new() },
            size: self.cfg("defaultFontSize"),
            face: self.cfg("userFace"),
            effect: {
                let e = self.cfg("defaultChEffect");
                if e == "none" { String::new() } else { e }
            },
            effect_speed: {
                let e = self.cfg("defaultChEffectSpeed");
                if e.is_empty() { "0.2s".into() } else { e }
            },
            edge: if self.cfg("defaultEdge") == "true" { css_color(&self.cfg("defaultEdgeColor")) } else { String::new() },
            shadow: if self.cfg("defaultShadow") == "true" { css_color(&self.cfg("defaultShadowColor")) } else { String::new() },
            edge_method: "shadow".into(),
            ..FontStat::default()
        };
        self.text.default_font = d.clone();
        self.text.font = d;
        self.text.vertical = self.cfg("vertical") == "true";
        self.text.path_glyph = "nextpage.gif".into();
    }

    fn message_config(&self, key: &str) -> String {
        if let Some(v) = self.text.message_config.get(key).filter(|v| !v.is_empty()) {
            return v.clone();
        }
        match key {
            "ch_speed_in_click" => "1",
            "effect_speed_in_click" => "100ms",
            "line_spacing" | "letter_spacing" => "",
            _ => "",
        }
        .to_string()
    }

    fn paragraph(&mut self, inner: Id) -> Id {
        if let Some(p) = self.dom.node(inner).children.iter().copied().find(|c| self.dom.node(*c).attrs.get("tag").is_some_and(|t| t == "p")) {
            return p;
        }
        let p = self.dom.create(Kind::Span);
        self.dom.node_mut(p).attrs.insert("tag".into(), "p".into());
        self.dom.node_mut(p).attrs.insert("block".into(), "true".into());
        if self.text.vertical {
            self.dom.add_class(p, "vertical_text");
        }
        // `.message_inner p { padding-top: defaultLineSpacing }`.
        let ls = self.cfg_num("defaultLineSpacing", 0.);
        self.dom.style(p).padding[0] = ls;
        self.dom.append(inner, p);
        p
    }

    fn current_span(&mut self, inner: Id) -> Option<Id> {
        self.dom.find_first(inner, "current_span")
    }

    /// `kag.setMessageCurrentSpan`: a new current span.
    pub fn set_current_span(&mut self) -> Option<Id> {
        let inner = self.message_inner(None)?;
        let p = self.paragraph(inner);
        for s in self.dom.find_class(inner, "current_span") {
            self.dom.remove_class(s, "current_span");
            self.text.set_text_span = false;
        }
        let s = self.dom.create(Kind::Span);
        self.dom.add_class(s, "current_span");
        self.dom.append(p, s);
        Some(s)
    }

    /// `kag.checkMessage`.
    fn check_message(&mut self, inner: Id) -> Id {
        let p = self.paragraph(inner);
        if self.text.set_text_span {
            for s in self.dom.find_class(inner, "current_span") {
                self.dom.remove_class(s, "current_span");
            }
            self.text.set_text_span = false;
        }
        match self.current_span(inner) {
            Some(s) => s,
            None => {
                let s = self.dom.create(Kind::Span);
                self.dom.add_class(s, "current_span");
                self.dom.append(p, s);
                s
            }
        }
    }

    /// `setCurrentSpanStyle`.
    fn style_span(&mut self, span: Id) {
        let f = self.text.font.clone();
        let pitch = {
            let v = self.message_config("letter_spacing");
            if v.is_empty() { self.cfg("defaultPitch") } else { v }
        };
        let ls = {
            let v = self.message_config("line_spacing");
            if v.is_empty() { self.cfg("defaultLineSpacing") } else { v }
        };
        let size = parse_int(&f.size).unwrap_or(16) as f32;
        let st = self.dom.style(span);
        st.font.color = parse_color(&f.color);
        st.font.bold = Some(f.bold == "bold");
        st.font.size = Some(size);
        st.font.face = Some(f.face.clone());
        st.font.italic = Some(f.italic == "italic");
        st.letter_spacing = crate::dom::parse_float(&pitch).map(|v| v as f32);
        st.line_height = Some(size + parse_int(&ls).unwrap_or(0) as f32);
        if !f.edge.is_empty() {
            st.font.edge = parse_color(&f.edge.split(',').next().unwrap_or("").split_whitespace().next().unwrap_or("")).map(|c| (c, 1.));
            st.font.shadow = None;
        } else if !f.shadow.is_empty() {
            st.font.shadow = parse_color(&f.shadow);
            st.font.edge = None;
        } else {
            st.font.edge = None;
            st.font.shadow = None;
        }
    }

    /// Speaker name for the backlog (`chara.getCharaName`).
    fn speaker(&mut self) -> String {
        let name = self.charas.speaker.clone();
        match self.charas.defs.get(&name) {
            Some(c) if !c.jname.is_empty() => c.jname.clone(),
            _ => name,
        }
    }

    fn push_backlog(&mut self, chara: &str, msg: &str) {
        if self.stat.no_log {
            return;
        }
        if self.stat.log_clear {
            self.stat.log_join = false;
            self.stat.log_clear = false;
        }
        let join = self.stat.log_join;
        let entry = if (!chara.is_empty() && !join) || (!chara.is_empty() && self.stat.f_chara_ptext) {
            if self.stat.f_chara_ptext {
                self.stat.f_chara_ptext = false;
                self.stat.log_join = true;
            }
            Some(format!("<b class=\"backlog_chara_name {chara}\">{chara}</b>：<span class=\"backlog_text {chara}\">{msg}</span>"))
        } else {
            let s = format!("<span class=\"backlog_text {chara}\">{msg}</span>");
            if join && let Some(last) = self.text.backlog.last_mut() {
                last.push_str(&s);
                None
            } else {
                Some(s)
            }
        };
        if let Some(e) = entry {
            self.text.backlog.push(e);
            let max = parse_int(&self.cfg("maxBackLogNum")).unwrap_or(50).max(1) as usize;
            while self.text.backlog.len() > max {
                self.text.backlog.remove(0);
            }
        }
        let _ = self.js.set_json("TYRANO.kag.variable.tf.system.backlog", &json!(self.text.backlog));
    }

    /// `[text]`.
    fn tag_text(&mut self, pm: &Pm) -> Result<()> {
        let val = g(pm, "val").to_string();
        self.stat.current_message_str = val.clone();
        let Some(inner) = self.message_inner(None) else {
            self.error(format!("message layer {} does not exist", self.stat.current_layer));
            self.next();
            return Ok(());
        };
        // Auto page break: the paragraph grown past 80% of the frame.
        if self.cfg("defaultAutoReturn") != "false"
            && let Some(outer) = self.message_outer(None)
            && let Some(p) = self.dom.node(inner).children.first().copied()
        {
            let limit = self.dom.node(outer).style.height.unwrap_or(0.).trunc() * 0.8;
            let h = self.measure(p)[if self.text.vertical { 0 } else { 1 }];
            if h > limit && limit > 0. {
                self.dom.clear_children(inner);
            }
        }
        let chara = self.speaker();
        self.push_backlog(&chara, &val);
        if self.dom.node(inner).children.is_empty() {
            self.paragraph(inner);
        }
        let span = self.check_message(inner);
        self.style_span(span);
        if self.cfg("autoRecordLabel") == "true" {
            if self.text.already_read {
                let c = self.cfg("alreadyReadTextColor");
                if c != "default" {
                    self.dom.style(span).font.color = parse_color(&c);
                }
            } else if self.cfg("unReadTextSkip") == "false" {
                self.stat.is_skip = false;
            }
        }
        let run_span = self.dom.create(Kind::Span);
        self.dom.append(span, run_span);
        // `[mark]`: the characters carry the marker style.
        if self.stat.mark == 1 {
            let style = self.stat.style_mark.clone();
            for (p, v) in crate::css::declarations(&style) {
                self.dom.set_css(run_span, &p, &v);
            }
        } else if self.stat.mark == 2 {
            self.stat.mark = 0;
        }
        let mut text = val.clone();
        if !self.stat.ruby_str.is_empty() && !text.is_empty() {
            let first: String = text.chars().next().map(String::from).unwrap_or_default();
            let rt = std::mem::take(&mut self.stat.ruby_str);
            let ruby = self.dom.create(Kind::Ruby { base: first.clone(), rt });
            self.dom.append(run_span, ruby);
            text = text[first.len()..].to_string();
        }
        let run = self.dom.create(Kind::Text { text: text.clone(), shown: 0 });
        self.dom.append(run_span, run);
        if self.fuki.active {
            let speaker = self.speaker();
            self.adjust_fuki(&speaker);
        }
        let ch_speed = if !self.stat.ch_speed.is_empty() {
            parse_int(&self.stat.ch_speed).unwrap_or(30)
        } else {
            parse_int(&self.cfg("chSpeed")).unwrap_or(30)
        };
        let total = text.chars().count();
        if self.stat.is_skip || self.stat.is_nowait || ch_speed <= 3 {
            self.reveal_all(run_span);
            let skip_speed = parse_int(&self.cfg("skipSpeed")).unwrap_or(30).max(0) as u64;
            self.text.skip_due = Some(self.now + skip_speed);
            return Ok(());
        }
        // The ruby base shows with the first character.
        self.stat.is_adding_text = true;
        self.stage_show_event_layer();
        self.stat.is_strong_stop = false;
        self.stat.is_stop = false;
        let ch = ch_speed.max(0) as u64;
        if let Kind::Text { shown, .. } = &mut self.dom.node_mut(run).kind {
            *shown = 1.min(total);
        }
        let message = self.stat.current_message_str.clone();
        self.popopo_start(if message.is_empty() { &text } else { &message }, ch);
        if let Some(c) = text.chars().next() {
            self.popopo_char(c);
        }
        self.text.adding = Some(Adding { run, total, ch_speed: ch, next_due: self.now + ch, finish_due: if total <= 1 { Some(self.now + ch) } else { None }, clicked: false });
        Ok(())
    }

    fn reveal_all(&mut self, under: Id) {
        for n in self.dom.descendants(under) {
            if let Kind::Text { text, shown } = &mut self.dom.node_mut(n).kind {
                *shown = text.chars().count();
            }
        }
    }

    /// Characters appear; the end of a text runs the next tag.
    pub fn text_step(&mut self) -> Result<()> {
        if let Some(due) = self.text.skip_due
            && self.now >= due
        {
            self.text.skip_due = None;
            if !self.stat.is_hide_message {
                self.next();
            }
        }
        let Some(mut a) = self.text.adding.clone() else { return Ok(()) };
        if !self.dom.alive(a.run) {
            self.text.adding = None;
            self.stat.is_adding_text = false;
            self.next();
            return Ok(());
        }
        if (self.stat.is_click_text || self.stat.is_skip) && !a.clicked {
            a.clicked = true;
            let v = if self.stat.is_skip { "0".to_string() } else { self.message_config("ch_speed_in_click") };
            if v != "default" {
                a.ch_speed = parse_int(&v).unwrap_or(1).max(0) as u64;
                a.next_due = a.next_due.min(self.now + a.ch_speed);
            }
        }
        while a.finish_due.is_none() && self.now >= a.next_due {
            let (shown, ch) = match &mut self.dom.node_mut(a.run).kind {
                Kind::Text { shown, text } => {
                    *shown += 1;
                    (*shown, text.chars().nth(*shown - 1))
                }
                _ => (a.total, None),
            };
            if let Some(c) = ch {
                self.popopo_char(c);
            }
            if shown >= a.total {
                self.popopo_stop();
                a.finish_due = Some(a.next_due + a.ch_speed);
            } else {
                a.next_due += a.ch_speed.max(1);
                if a.ch_speed == 0 {
                    continue;
                }
            }
        }
        if let Some(f) = a.finish_due
            && self.now >= f
        {
            self.text.adding = None;
            self.stat.is_adding_text = false;
            self.stat.is_click_text = false;
            if self.stat.is_hide_message {
                self.text.hidemessage_wait = false;
            }
            self.next();
            return Ok(());
        }
        self.text.adding = Some(a);
        Ok(())
    }

    /// `ftag.hideNextImg`.
    pub fn text_hide_next_img(&mut self) {
        for n in self.dom.select("img_next") {
            self.dom.remove(n);
        }
        for n in self.dom.select("glyph_image") {
            self.dom.style(n).display = false;
        }
    }

    /// `ftag.showNextImg`.
    fn show_next_img(&mut self) {
        if !self.text.flag_glyph {
            for n in self.dom.select("img_next") {
                self.dom.remove(n);
            }
            let Some(inner) = self.message_inner(None) else { return };
            let p = self.paragraph(inner);
            let src = match &self.text.glyph_fix {
                Some(pm) if !g(pm, "line").is_empty() => crate::files::Files::data_path(if g(pm, "folder").is_empty() { "../tyrano/images/system" } else { g(pm, "folder") }, g(pm, "line")),
                _ => format!("tyrano/images/system/{}", self.text.path_glyph),
            };
            let img = self.dom.create(Kind::Img(src));
            self.dom.add_class(img, "img_next");
            self.dom.node_mut(img).attrs.insert("inline".into(), "true".into());
            self.dom.style(img).padding[3] = 3.;
            self.dom.append(p, img);
        } else {
            for n in self.dom.select("glyph_image") {
                self.dom.style(n).display = true;
            }
        }
    }

    /// `[l]` and `[p]`.
    fn click_wait(&mut self, page: bool) {
        if page {
            self.stat.flag_ref_page = true;
        }
        self.stat.is_click_text = false;
        self.show_next_img();
        if self.stat.is_skip {
            self.next();
            return;
        }
        if self.stat.is_auto {
            self.text.is_wait_auto = true;
            let mut speed = parse_int(&self.cfg("autoSpeed")).unwrap_or(1300);
            let with = parse_int(&self.cfg("autoSpeedWithText")).unwrap_or(0);
            if with != 0 {
                speed += with * self.stat.current_message_str.chars().count() as i64;
            }
            self.timer(speed.max(0) as u64, "auto", vec![Done::AutoNext]);
        }
        // `waitClick`.
        self.stage_show_event_layer();
        self.stat.is_strong_stop = false;
        self.stat.is_stop = false;
    }

    pub fn auto_next(&mut self) {
        if self.text.is_wait_auto && self.stat.is_auto {
            self.text.is_wait_auto = false;
            self.text_hide_next_img();
            self.next();
        }
    }

    pub fn auto_step(&mut self) -> Result<()> {
        Ok(())
    }

    /// A click on the event layer (`key_mouse` click handler).
    pub fn click_event_layer(&mut self) {
        if !self.event_layer_shown() || self.menu.open {
            return;
        }
        if self.stat.is_skip {
            self.stat.is_skip = false;
        }
        if self.stat.is_auto && self.cfg("autoClickStop") == "true" {
            self.stat.is_auto = false;
            self.text.is_wait_auto = false;
        }
        if self.stat.is_hide_message {
            self.show_message_layers();
            if self.text.hidemessage_wait {
                self.text.hidemessage_wait = false;
                self.next();
            }
            return;
        }
        if self.stat.is_adding_text {
            self.stat.is_click_text = true;
            return;
        }
        if self.stat.is_click_text || self.stat.is_stop {
            return;
        }
        // A bubble hides until the next text.
        if self.fuki.active {
            self.hide_message_layers();
        }
        self.text_hide_next_img();
        self.text.is_wait_auto = false;
        self.anim.timers.retain(|t| t.tag != "auto");
        self.next();
    }

    fn clear_message_all(&mut self) {
        for n in self.stage.names.clone() {
            if n.contains("message")
                && let Some(i) = self.dom.find_first(self.stage.fore[&n], "message_inner")
            {
                self.dom.clear_children(i);
            }
        }
    }

    fn resetfont(&mut self) {
        self.set_current_span();
        self.text.font = self.text.default_font.clone();
    }

    fn set_font(target: &mut FontStat, pm: &Pm) {
        if !g(pm, "size").is_empty() {
            target.size = g(pm, "size").into();
        }
        if !g(pm, "color").is_empty() {
            target.color = css_color(g(pm, "color"));
        }
        if !g(pm, "gradient").is_empty() {
            target.gradient = g(pm, "gradient").into();
        }
        if !g(pm, "bold").is_empty() {
            target.bold = bold(g(pm, "bold"));
        }
        if !g(pm, "face").is_empty() {
            target.face = g(pm, "face").into();
        }
        if !g(pm, "italic").is_empty() {
            target.italic = italic(g(pm, "italic"));
        }
        match g(pm, "effect") {
            "" => {}
            "none" => target.effect.clear(),
            e => target.effect = e.into(),
        }
        if !g(pm, "effect_speed").is_empty() {
            target.effect_speed = g(pm, "effect_speed").into();
        }
        match g(pm, "edge") {
            "" => {}
            "none" => target.edge.clear(),
            e => target.edge = css_color(e),
        }
        if !g(pm, "edge_method").is_empty() {
            target.edge_method = g(pm, "edge_method").into();
        }
        match g(pm, "shadow") {
            "" => {}
            "none" => target.shadow.clear(),
            e => target.shadow = css_color(e),
        }
    }

    /// `updatePText`: an element's text (HTML markup allowed).
    pub fn set_ptext(&mut self, el: Id, text: &str) {
        self.dom.clear_children(el);
        self.append_html(el, text);
    }

    fn tag_ptext(&mut self, mut pm: Pm) {
        let name = g(&pm, "name").to_string();
        if g(&pm, "overwrite") == "true" && !name.is_empty() {
            let els = self.dom.select(&name);
            if !els.is_empty() {
                for el in els {
                    let t = g(&pm, "text").to_string();
                    self.set_ptext(el, &t);
                    if g(&pm, "x") != "0" && let Some(v) = parse_int(g(&pm, "x")) {
                        self.dom.style(el).left = Some(v as f32);
                    }
                    if g(&pm, "y") != "0" && let Some(v) = parse_int(g(&pm, "y")) {
                        self.dom.style(el).top = Some(v as f32);
                    }
                    if !g(&pm, "color").is_empty() {
                        self.dom.style(el).font.color = parse_color(g(&pm, "color"));
                    }
                    if let Some(v) = parse_int(g(&pm, "size")) {
                        self.dom.style(el).font.size = Some(v as f32);
                    }
                }
                self.next();
                return;
            }
        }
        let font = self.text.font.clone();
        if g(&pm, "face").is_empty() {
            pm.insert("face".into(), font.face.clone());
        }
        let color = if g(&pm, "color").is_empty() { css_color(&font.color) } else { css_color(g(&pm, "color")) };
        let layer = g(&pm, "layer").to_string();
        let Some(l) = self.layer(&layer, g(&pm, "page")) else {
            self.error(format!("[ptext] layer {layer} does not exist"));
            self.next();
            return;
        };
        let p = self.dom.create(Kind::Div);
        self.dom.node_mut(p).attrs.insert("tag".into(), "p".into());
        {
            let st = self.dom.style(p);
            st.position = Some(crate::dom::Position::Absolute);
            st.top = crate::dom::parse_float(g(&pm, "y")).map(|v| v as f32);
            st.left = crate::dom::parse_float(g(&pm, "x")).map(|v| v as f32);
            st.width = crate::dom::parse_float(g(&pm, "width")).map(|v| v as f32);
            st.text_align = Some(match g(&pm, "align") {
                "center" => crate::dom::Align::Center,
                "right" => crate::dom::Align::Right,
                _ => crate::dom::Align::Left,
            });
            st.font.color = parse_color(&color);
            st.font.bold = Some(g(&pm, "bold") == "true" || g(&pm, "bold") == "bold");
            st.font.size = crate::dom::parse_float(g(&pm, "size")).map(|v| v as f32);
            st.font.face = Some(g(&pm, "face").to_string());
            st.z_index = Some(999);
            if !g(&pm, "edge").is_empty() {
                st.font.edge = parse_color(g(&pm, "edge").split(',').next().unwrap_or("").split_whitespace().next().unwrap_or("")).map(|c| (c, 1.));
            } else if !g(&pm, "shadow").is_empty() {
                st.font.shadow = parse_color(g(&pm, "shadow"));
            }
        }
        if g(&pm, "vertical") == "true" {
            self.dom.add_class(p, "vertical_text");
        }
        if layer == "fix" {
            self.dom.add_class(p, "fixlayer");
        }
        self.set_name(p, &name);
        let t = g(&pm, "text").to_string();
        self.set_ptext(p, &t);
        self.dom.append(l, p);
        if !g(&pm, "time").is_empty() {
            self.dom.style(p).opacity = 0.;
            let t = parse_int(g(&pm, "time")).unwrap_or(0).max(0) as u64;
            self.animate(p, vec![(crate::anim::Prop::Opacity, 1.)], t, crate::anim::Easing::Swing, vec![Done::Next]);
        } else {
            self.next();
        }
    }

    pub fn exec_text(&mut self, name: &str, pm: Pm) -> Result<()> {
        match name {
            "text" => self.tag_text(&pm)?,
            "l" => self.click_wait(false),
            "p" => self.click_wait(true),
            "r" => {
                if let Some(inner) = self.message_inner(None) {
                    let span = self.check_message(inner);
                    let br = self.dom.create(Kind::Br);
                    self.dom.append(span, br);
                }
                self.next();
            }
            "er" => {
                self.text_hide_next_img();
                if let Some(i) = self.message_inner(None) {
                    self.dom.clear_children(i);
                }
                self.resetfont();
                self.next();
            }
            "cm" => {
                self.text_hide_next_img();
                self.clear_message_all();
                self.stat.log_clear = true;
                let free = self.stage.free;
                self.dom.clear_children(free);
                self.dom.style(free).display = false;
                self.resetfont();
                if g(&pm, "next") != "false" {
                    self.next();
                }
            }
            "ct" => {
                self.text_hide_next_img();
                self.clear_message_all();
                let free = self.stage.free;
                self.dom.clear_children(free);
                self.dom.style(free).display = false;
                self.stat.current_layer = "message0".into();
                self.stat.current_page = "fore".into();
                self.resetfont();
                self.next();
            }
            "current" => {
                let layer = if g(&pm, "layer").is_empty() { self.stat.current_layer.clone() } else { g(&pm, "layer").to_string() };
                self.stat.current_layer = layer;
                self.stat.current_page = g(&pm, "page").to_string();
                self.next();
            }
            "font" => {
                self.set_current_span();
                let mut f = self.text.font.clone();
                Self::set_font(&mut f, &pm);
                self.text.font = f;
                self.next();
            }
            "deffont" => {
                let mut f = self.text.default_font.clone();
                Self::set_font(&mut f, &pm);
                self.text.default_font = f;
                self.next();
            }
            "resetfont" => {
                self.resetfont();
                if g(&pm, "next") != "false" {
                    self.next();
                }
            }
            "delay" => {
                if !g(&pm, "speed").is_empty() {
                    self.stat.ch_speed = parse_int(g(&pm, "speed")).unwrap_or(30).to_string();
                }
                self.next();
            }
            "resetdelay" => {
                self.stat.ch_speed.clear();
                self.next();
            }
            "configdelay" => {
                if !g(&pm, "speed").is_empty() {
                    self.stat.ch_speed.clear();
                    let s = g(&pm, "speed").to_string();
                    self.set_cfg("chSpeed", &s);
                    self.eval_script(&format!("sf._config_ch_speed = {s}"));
                }
                self.next();
            }
            "nowait" => {
                self.stat.is_nowait = true;
                self.next();
            }
            "endnowait" => {
                self.stat.is_nowait = false;
                self.next();
            }
            "message_config" => {
                for (k, v) in &pm {
                    if !k.starts_with('_') && !v.is_empty() {
                        self.text.message_config.insert(k.clone(), v.clone());
                    }
                }
                self.next();
            }
            "ruby" => {
                self.stat.ruby_str = g(&pm, "text").to_string();
                self.next();
            }
            "ptext" => self.tag_ptext(pm),
            "link" => {
                if let Some(span) = self.set_current_span() {
                    self.stat.display_link = true;
                    self.register_key_focus(span, &pm);
                    self.dom.node_mut(span).action = Some(crate::dom::Action::Tag { tag: "link".into(), pm: pm.clone() });
                }
                self.next();
            }
            "endlink" => {
                self.set_current_span();
                self.next();
            }
            "graph" => {
                if let Some(inner) = self.message_inner(None) {
                    let span = self.check_message(inner);
                    let img = self.dom.create(Kind::Img(Self::image_path("image", g(&pm, "storage"))));
                    self.dom.node_mut(img).attrs.insert("inline".into(), "true".into());
                    self.dom.append(span, img);
                }
                self.next();
            }
            "glyph" => {
                self.text.flag_glyph = g(&pm, "fix") == "true";
                if !g(&pm, "line").is_empty() {
                    self.text.path_glyph = g(&pm, "line").to_string();
                }
                self.text.glyph_fix = Some(pm.clone());
                if self.text.flag_glyph {
                    for n in self.dom.select("glyph_image") {
                        self.dom.remove(n);
                    }
                    let folder = if g(&pm, "folder").is_empty() { "../tyrano/images/system" } else { g(&pm, "folder") };
                    let img = self.dom.create(Kind::Img(crate::files::Files::data_path(folder, g(&pm, "line"))));
                    self.dom.add_class(img, "glyph_image");
                    let st = self.dom.style(img);
                    st.position = Some(crate::dom::Position::Absolute);
                    st.left = crate::dom::parse_float(g(&pm, "left")).map(|v| v as f32);
                    st.top = crate::dom::parse_float(g(&pm, "top")).map(|v| v as f32);
                    st.z_index = Some(999_999_999);
                    st.display = false;
                    let root = self.dom.root;
                    self.dom.append(root, img);
                }
                if g(&pm, "next") != "false" {
                    self.next();
                }
            }
            "chara_ptext" => self.tag_chara_ptext(pm)?,
            _ => self.exec_ui(name, pm)?,
        }
        Ok(())
    }
}
