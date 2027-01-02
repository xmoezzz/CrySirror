// SPDX-License-Identifier: MPL-2.0
//! CHANGE 42ea24 and HENSIN-PKP 42eb24 read MenuSystem / MenuSystemC.
//! 44cfa5 selects the system popup. 44210b/44216d copy Gra 103 and
//! 4427d7 samples Gra 105 in message-window coordinates.
use super::*;
mod dialog;
use crate::dialogue::{self, Window};
use crysirror_core::service::ClientStorage;
pub(super) use dialog::Dialog;
use serde_json::Value;
use std::collections::BTreeMap;

const FIRST: u32 = 5400;
type Rect = [i32; 4];
#[derive(Default)]
pub(crate) struct Skins {
    ready: bool,
    ini: BTreeMap<String, Vec<i32>>,
    cg: BTreeMap<String, String>,
}
impl Skins {
    fn read(store: &dyn ClientStorage) -> Result<Self> {
        let mut s = Self {
            ready: true,
            ..Default::default()
        };
        let roots = store.list(Mount::Asset, "")?;
        if let Some(name) = roots.iter().find(|s| s.eq_ignore_ascii_case("EAGLS.INI")) {
            let r = store.open_read(&VfsPath::new(Mount::Asset, name)?)?;
            let bytes = crysirror_resource::io::read_all(r.as_ref(), 256 * 1024)?;
            for line in encoding_rs::SHIFT_JIS.decode(&bytes).0.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    let key = k.trim().to_ascii_lowercase();
                    if ["menu", "save", "history"]
                        .iter()
                        .any(|p| key.starts_with(p))
                        && let Ok(fields) = v
                            .split(',')
                            .map(|a| a.trim().parse::<i32>())
                            .collect::<Result<Vec<_>, _>>()
                        && fields.iter().all(|n| (0..=8192).contains(n))
                    {
                        s.ini.insert(key, fields);
                    }
                }
            }
        }
        if let Some(folder) = roots.iter().find(|s| s.eq_ignore_ascii_case("CG")) {
            for f in store.list(Mount::Asset, folder)? {
                if let Some((stem, ext)) = f.rsplit_once('.')
                    && matches!(ext.to_ascii_lowercase().as_str(), "gr" | "bmp")
                {
                    let k = stem.to_ascii_lowercase();
                    if ["save", "load", "histmain", "option"]
                        .iter()
                        .any(|p| k.starts_with(p))
                    {
                        crate::file_name(&f)?;
                        if ext.eq_ignore_ascii_case("bmp") {
                            s.cg.insert(k, format!("{folder}/{f}"));
                        } else {
                            s.cg.entry(k).or_insert_with(|| format!("{folder}/{f}"));
                        }
                    }
                }
            }
        }
        Ok(s)
    }
    fn rect(&self, k: &str) -> Option<Rect> {
        let &[x, y, r, b] = self.ini.get(k)?.as_slice() else {
            return None;
        };
        (r > x && b > y).then_some([x, y, r - x, b - y])
    }
    fn popup(&self, focus: bool, size: [u32; 2]) -> Option<(Rect, [i32; 2])> {
        let &[x, y, w, h, u, v] = self
            .ini
            .get(if focus { "menusystemc" } else { "menusystem" })?
            .as_slice()
        else {
            return None;
        };
        (w > 0 && h > 0 && u + w <= size[0] as i32 && v + h <= size[1] as i32)
            .then_some(([x, y, w, h], [u, v]))
    }
    fn sheet<'a>(
        &'a self,
        scene: &'a crate::scene::Scene,
        canvas: [u32; 2],
        form: Form,
    ) -> Option<Sheet<'a>> {
        let full = [0, 0, canvas[0] as i32, canvas[1] as i32];
        let stem = match form {
            Form::Menu => {
                let (parts, size) = scene.source(103)?;
                let (mask, _) = scene.source(105)?;
                let (dst, src) = self.popup(false, size)?;
                let (highlight, over) = self.popup(true, size)?;
                if dst != highlight {
                    return None;
                }
                return Some(Sheet {
                    base: parts,
                    focus: parts,
                    mask,
                    parts: None,
                    size,
                    area: dialogue::frame(scene)?,
                    dst,
                    src,
                    over,
                });
            }
            Form::Options => "option",
            Form::History => "histmain",
            Form::Save => "save",
            Form::Load => "load",
            _ => return None,
        };
        if canvas != [1024, 768] {
            return None;
        }
        let parts = self.cg.get(&format!("{stem}p")).map(String::as_str);
        if matches!(form, Form::Save | Form::Load)
            && (parts.is_none() || self.rect("savedatano1").is_none())
        {
            return None;
        }
        if form == Form::History && self.rect("historymeswnd1").is_none() {
            return None;
        }
        Some(Sheet {
            base: self.cg.get(stem)?,
            focus: self.cg.get(&format!("{stem}c"))?,
            mask: self.cg.get(&format!("{stem}m"))?,
            parts,
            size: canvas,
            area: full,
            dst: full,
            src: [0, 0],
            over: [0, 0],
        })
    }
}
struct Sheet<'a> {
    base: &'a str,
    focus: &'a str,
    mask: &'a str,
    parts: Option<&'a str>,
    size: [u32; 2],
    area: Rect,
    dst: Rect,
    src: [i32; 2],
    over: [i32; 2],
}
impl Sheet<'_> {
    fn button(&self, map: &Window, label: u32) -> Option<Rect> {
        let [x, y, w, h] = map.bounds(label)?;
        Some([x + self.area[0], y + self.area[1], w, h])
    }
    fn highlight(&self, b: &mut Batch, map: &Window, label: u32) {
        if let Some([x, y, w, h]) = self.button(map, label) {
            let [l, t, width, height] = self.dst;
            let (r, d) = ((x + w).min(l + width), (y + h).min(t + height));
            let (x, y) = (x.max(l), y.max(t));
            if x < r && y < d {
                b.image(
                    self.focus,
                    self.size,
                    [x, y, r - x, d - y],
                    [self.over[0] + x - l, self.over[1] + y - t],
                    255,
                );
            }
        }
    }
}

#[derive(Default)]
struct Batch(Vec<Value>);
impl Batch {
    fn put(&mut self, rect: Rect, paint: Value, opacity: u32, uv: [f32; 4]) {
        let i = self.0.len() as u32;
        self.0.push(json!({"op":"put","layer":{"id":FIRST+i,"order":[31,i],"rect":rect,"paint":paint,"opacity":opacity,"uv":uv}}))
    }
    fn image(&mut self, path: &str, size: [u32; 2], dst: Rect, [u, v]: [i32; 2], opacity: u32) {
        let x = |a: i32| a as f32 / size[0] as f32;
        let y = |a: i32| a as f32 / size[1] as f32;
        self.put(
            dst,
            json!({"kind":"image","asset":path}),
            opacity,
            [x(u), y(v), x(u + dst[2]), y(v + dst[3])],
        )
    }
    fn text(&mut self, rect: Rect, s: &str, size: i32, rgb: [u8; 3]) {
        if !s.is_empty() {
            self.put(rect,json!({"kind":"text","font":"default","size":size,"text":s,"color":[rgb[0],rgb[1],rgb[2],255]}),255,[0.,0.,1.,1.]);
        }
    }
    fn block(&mut self, rect: Rect, color: [u8; 4]) {
        self.put(
            rect,
            json!({"kind":"solid","color":color}),
            255,
            [0., 0., 1., 1.],
        )
    }
}
#[derive(Default)]
pub(super) struct View {
    pub(super) map: Window,
    pub(super) slots: Option<Vec<Option<Summary>>>,
    pub(super) delete: bool,
    confirm: bool,
    prompt: Option<usize>,
    page: usize,
    layers: u32,
    start: Option<u64>,
    last: Option<(u32, u32)>,
    pointer: Option<[i32; 2]>,
    key: Option<u32>,
    click: Option<(u64, [i32; 2])>,
}
impl View {
    pub(super) fn clear(&mut self, ops: &mut Vec<Value>) {
        for id in FIRST..FIRST + self.layers {
            ops.push(json!({"op":"remove","id":id}));
        }
        self.layers = 0;
        self.last = None;
    }
    pub(super) fn latch(&mut self, form: Form, edge: u64, input: InputFrame) {
        if edge != 0
            && matches!(
                form,
                Form::Menu | Form::History | Form::Options | Form::Save | Form::Load
            )
        {
            self.click
                .get_or_insert((edge, [input.pointer_x, input.pointer_y]));
        }
    }
    fn choice(
        &mut self,
        client: u32,
        sheet: &Sheet,
        at: [i32; 2],
        edge: u64,
        keys: &[u32],
    ) -> Result<(u32, u32)> {
        if self.pointer != Some(at) {
            self.key = None;
            self.pointer = Some(at)
        }
        let hit = self.map.hit(client, sheet.area, at)?;
        let mut focus = self.key.unwrap_or(hit);
        let prev = edge & (buttons::UP | buttons::LEFT) != 0;
        if !keys.is_empty() && (prev || edge & (buttons::DOWN | buttons::RIGHT) != 0) {
            let n = keys.len();
            let i = keys.iter().position(|&v| v == focus);
            focus = keys[if prev {
                i.map_or(n - 1, |k| (k + n - 1) % n)
            } else {
                i.map_or(0, |k| (k + 1) % n)
            }];
            self.key = Some(focus);
        }
        let picked = if edge & buttons::MOUSE_LEFT != 0 {
            hit
        } else if edge & (buttons::ENTER | buttons::SPACE) != 0 {
            if keys.contains(&focus) {
                focus
            } else {
                keys.first().copied().unwrap_or(0)
            }
        } else {
            0
        };
        Ok((focus, picked))
    }
}
fn menu_target(label: u32) -> Option<Form> {
    match label {
        215 => Some(Form::Quit),
        225 => Some(Form::Config),
        235 => Some(Form::Title),
        245 => Some(Form::Options),
        _ => None,
    }
}
fn menu_keys(map: &Window) -> Vec<u32> {
    let mut keys = [215, 225, 235, 245]
        .into_iter()
        .filter(|&k| map.bounds(k).is_some())
        .collect::<Vec<_>>();
    keys.sort_by_key(|&k| map.bounds(k).map(|[x, y, ..]| (y, x)));
    keys
}
fn slot_keys(map: &Window) -> Vec<u32> {
    (35..=50).filter(|&k| map.bounds(k).is_some()).collect()
}
pub(super) fn slot_path(n: usize) -> Result<VfsPath> {
    ensure!(n < 90, "invalid EAGLS slot");
    Ok(VfsPath::new(
        Mount::Save,
        &format!("eagls-slot-{:02}.json", n + 1),
    )?)
}
#[derive(Default)]
pub(crate) struct Summary {
    text: String,
    date: Option<String>,
    latest: bool,
    thumbnail: Option<Value>,
}
impl Summary {
    // Rebuild the saved Gra composition using the shared snapshot painter.
    // Never replay a script, publish generated mask handles or bind live movies.
    fn read(
        bytes: &[u8],
        canvas: [u32; 2],
        latest: bool,
        store: &dyn ClientStorage,
    ) -> Result<Self> {
        let s: State = serde_json::from_slice(bytes)?;
        s.validate()?;
        s.scene.validate(canvas)?;
        let text = crate::lettering::plain(&s.message, &s.regs)?
            .chars()
            .take(96)
            .collect();
        let date = s.system.saved_at.filter(|v| v.len() <= 16 && v.is_ascii());
        let thumbnail = s
            .layers
            .operations(&s.scene, 0)
            .ok()
            .and_then(|(ops, count)| {
                if count == 0 || count > 128 {
                    return None;
                }
                let layers = ops
                    .into_iter()
                    .filter(|v| v["op"] == "put")
                    .map(|mut v| v["layer"].take())
                    .collect::<Vec<_>>();
                let paint = json!({"kind":"snapshot","size":canvas,"layers":layers});
                if !available(&paint, store) || serde_json::to_vec(&paint).ok()?.len() > 128 * 1024
                {
                    return None;
                }
                Some(paint)
            });
        Ok(Self {
            text,
            date,
            latest,
            thumbnail,
        })
    }
}
fn available(v: &Value, store: &dyn ClientStorage) -> bool {
    match v {
        Value::Object(fields) => fields.iter().all(|(k, v)| {
            if k == "asset" {
                v.as_str().is_some_and(|p| {
                    !p.starts_with(crate::selection_mask::PREFIX)
                        && VfsPath::new(Mount::Asset, p).is_ok_and(|path| store.exists(&path))
                })
            } else {
                available(v, store)
            }
        }),
        Value::Array(values) => values.iter().all(|v| available(v, store)),
        _ => true,
    }
}
impl Player {
    pub(super) fn change_form(
        &mut self,
        host: &mut dyn HostServices,
        form: Form,
        held: u64,
    ) -> Result<VmYield> {
        self.system_hide(host)?;
        self.state.open_system(form)?;
        self.state.previous = held;
        self.system_step(
            host,
            InputFrame {
                buttons_down: held,
                ..Default::default()
            },
        )
    }
    fn read_page(&mut self, host: &mut dyn HostServices, first: usize, count: usize) -> Result<()> {
        let store = host.storage(self.client)?;
        let canvas = self.config.canvas;
        self.system_job = Some(self.pool.spawn(move |cancel| {
            let mut latest = None;
            for n in 0..count * 10 {
                cancel.check()?;
                if let Ok(Some(meta)) = store.metadata(Mount::Save, slot_path(n)?.relative())
                    && let Some(ms) = meta.modified_ms
                {
                    latest = latest.max(Some((ms, n)));
                }
            }
            let mut rows = vec![];
            for n in first..first + count {
                cancel.check()?;
                let path = slot_path(n)?;
                rows.push(if store.exists(&path) {
                    let r = store.open_read(&path)?;
                    let bytes = crysirror_resource::io::read_all_checked(
                        r.as_ref(),
                        LIMIT as u64,
                        &|| cancel.check(),
                    )?;
                    let line = Summary::read(
                        &bytes,
                        canvas,
                        latest.is_some_and(|(_, i)| i == n),
                        store.as_ref(),
                    )
                    .unwrap_or_else(|_| Summary {
                        text: "読み込みエラー".into(),
                        ..Default::default()
                    });
                    Some(line)
                } else {
                    None
                });
            }
            Ok(Receipt::Slots(rows))
        })?);
        Ok(())
    }
}
enum Intent {
    Draw(Batch),
    Idle,
    Close,
    Page(usize, usize),
    Switch(Form),
    Shortcut(u32),
    Option(i32),
    Voice(String),
    Slot(usize),
    Delete(usize),
}
impl Player {
    fn publish_panel(&mut self, host: &mut dyn HostServices, mut b: Batch) -> Result<()> {
        let v = &mut self
            .state
            .system
            .panel
            .as_mut()
            .context("missing EAGLS system panel")?
            .view;
        let n = b.0.len() as u32;
        for id in FIRST + n..FIRST + v.layers {
            b.0.push(json!({"op":"remove","id":id}));
        }
        host.submit_engine(self.client, 1, &serde_json::to_vec(&json!({"layers":b.0}))?)?;
        v.layers = n;
        self.system_shown = true;

        Ok(())
    }
    pub(super) fn skin_step(
        &mut self,
        host: &mut dyn HostServices,
        form: Form,
        input: InputFrame,
    ) -> Result<Option<VmYield>> {
        use VmYield::*;
        let wait = Some(BudgetExhausted);
        if !matches!(
            form,
            Form::Menu | Form::History | Form::Options | Form::Save | Form::Load
        ) {
            return Ok(None);
        }
        if !self.skins.ready {
            let storage = host.storage(self.client)?;
            self.system_job = Some(self.pool.spawn(move |cancel| {
                cancel.check()?;
                Ok(Receipt::Skins(Skins::read(storage.as_ref())?))
            })?);
            return Ok(wait);
        }
        if form == Form::Menu && self.window.hover != 0 {
            self.focus_message(host, 0)?;
        }
        let Some(sheet) = self
            .skins
            .sheet(&self.state.scene, self.config.canvas, form)
        else {
            return Ok(None);
        };
        let panel = self.state.system.panel.as_mut().unwrap();
        if !panel
            .view
            .map
            .prepare(host, self.client, &self.pool, sheet.mask)?
        {
            return Ok(wait);
        }
        let mut v = std::mem::take(&mut panel.view);
        let action = v.update(
            form,
            &self.skins,
            &sheet,
            &self.state,
            self.client.0,
            host.now_ms(),
            input,
        )?;
        let panel = self.state.system.panel.as_mut().unwrap();
        panel.view = v;
        let v = &mut panel.view;
        match action {
            Intent::Idle => {}
            Intent::Draw(b) => self.publish_panel(host, b)?,
            Intent::Page(first, count) => self.read_page(host, first, count)?,
            Intent::Switch(next) => {
                return self.change_form(host, next, input.buttons_down).map(Some);
            }
            Intent::Close => self.system_hide(host)?,
            Intent::Shortcut(k) => {
                self.system_hide(host)?;
                if k == 80 && self.state.line.is_some() {
                    self.state.line.as_mut().unwrap().hidden = true;
                    self.hide_message(host)?;
                } else {
                    self.state
                        .dialogue_button(k, host.now_ms(), self.config.canvas)?;
                }
            }
            Intent::Slot(n) => self.slot(host, form == Form::Save, n)?,
            Intent::Delete(n) => {
                let path = slot_path(n)?;
                let store = host.storage(self.client)?;
                self.system_job = Some(self.pool.spawn(move |cancel| {
                    cancel.check()?;
                    store.remove(&path)?;
                    Ok(Receipt::Deleted)
                })?);
            }
            Intent::Voice(name) => {
                crate::wave::Wave::Play {
                    channel: 6,
                    name,
                    repeat: false,
                    fade: false,
                }
                .submit(
                    host,
                    &mut self.audio,
                    self.waves
                        .as_ref()
                        .context("missing EAGLS sound directory")?,
                    0,
                )?;
            }
            Intent::Option(n) => {
                self.state.regs.put(":OptionNum1", n)?;
                v.last = None;
            }
        }
        Ok(wait)
    }
}
impl View {
    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        form: Form,
        skins: &Skins,
        sheet: &Sheet,
        s: &State,
        client: u32,
        now: u64,
        input: InputFrame,
    ) -> Result<Intent> {
        let (edge, at) = self
            .click
            .take()
            .unwrap_or((0, [input.pointer_x, input.pointer_y]));
        if edge & (buttons::MOUSE_RIGHT | buttons::ESCAPE) != 0 {
            if self.prompt.take().is_none() {
                return Ok(Intent::Close);
            }
            self.last = None;
            return Ok(Intent::Idle);
        }
        let keys = match form {
            Form::Menu => menu_keys(&self.map),
            Form::Options => {
                if self.map.bounds(100).is_some() {
                    vec![100, 190]
                } else {
                    vec![10, 20, 190]
                }
            }
            Form::History => vec![100],
            _ => slot_keys(&self.map),
        };
        if matches!(form, Form::Save | Form::Load) {
            ensure!(matches!(keys.len(), 4 | 9), "unsupported EAGLS slot layout");
            if self.slots.is_none() {
                self.click = (edge != 0).then_some((edge, at));
                return Ok(Intent::Page(self.page * keys.len(), keys.len()));
            }
        }
        let moved = self.pointer != Some(at);
        let (focus, k) = self.choice(client, sheet, at, edge, &keys)?;
        let mut b = Batch::default();
        // 442625..442723 starts at 15, adds 16 per 20 ms, then presents the final plane.
        let opacity = if form == Form::Menu {
            let elapsed = now.saturating_sub(*self.start.get_or_insert(now));
            (15 + 16 * (elapsed / 20).min(15)) as u32
        } else {
            255
        };
        let stamp = (focus, opacity);
        if self.last == Some(stamp)
            && !(self.prompt.is_some() && moved)
            && edge == 0
            && !(form == Form::History && input.buttons_down & buttons::MOUSE_LEFT != 0)
        {
            return Ok(Intent::Idle);
        }
        self.last = Some(stamp);
        b.image(sheet.base, sheet.size, sheet.dst, sheet.src, opacity);
        match form {
            Form::Menu => {
                if let Some(next) = menu_target(k) {
                    return Ok(Intent::Switch(next));
                }
                if matches!(k, 80 | 100 | 110 | 120 | 130 | 160 | 170 | 180) {
                    return Ok(Intent::Shortcut(k));
                }
                if edge & buttons::MOUSE_LEFT != 0 {
                    return Ok(Intent::Close);
                }
                if opacity == 255 && keys.contains(&focus) {
                    sheet.highlight(&mut b, &self.map, focus);
                }
            }
            Form::History => {
                if k == 100 {
                    return Ok(Intent::Close);
                }
                if matches!(k, 10 | 20 | 30 | 40) {
                    let end = s.system.lines.len().saturating_sub(self.page);
                    let i = end.saturating_sub(4) + k as usize / 10 - 1;
                    if i < end
                        && let Some(voice) = s.system.details.get(i).and_then(|d| d.voice.clone())
                    {
                        return Ok(Intent::Voice(voice));
                    }
                }
                self.history(&mut b, skins, sheet, s, k, at, input, edge);
            }
            Form::Options => {
                let enabled = s.regs.int(":OptionNum1")? != 0;
                match k {
                    190 => return Ok(Intent::Close),
                    10 | 20 => return Ok(Intent::Option(i32::from(k == 10))),
                    100 => return Ok(Intent::Option(i32::from(!enabled))),
                    _ => {}
                }
                sheet.highlight(&mut b, &self.map, focus);
                if let Some(path) = sheet.parts
                    && let Some(dst) = self.map.bounds(100)
                {
                    b.image(
                        path,
                        sheet.size,
                        dst,
                        [
                            if enabled { 95 } else { 0 },
                            if focus == 100 { 31 } else { 0 },
                        ],
                        255,
                    );
                } else {
                    sheet.highlight(&mut b, &self.map, if enabled { 10 } else { 20 });
                }
            }
            Form::Save | Form::Load => {
                return self.slots_step(form, skins, sheet, &keys, k, focus, edge, at, b);
            }
            _ => unreachable!(),
        }
        Ok(Intent::Draw(b))
    }
    #[allow(clippy::too_many_arguments)]
    fn history(
        &mut self,
        b: &mut Batch,
        skins: &Skins,
        sheet: &Sheet,
        s: &State,
        k: u32,
        at: [i32; 2],
        input: InputFrame,
        edge: u64,
    ) {
        let len = s.system.lines.len();
        let max = len.saturating_sub(4);
        if k == 50 || edge & (buttons::WHEEL_UP | buttons::UP) != 0 {
            self.page = (self.page + 1).min(max);
        }
        if k == 60 || edge & (buttons::WHEEL_DOWN | buttons::DOWN) != 0 {
            self.page = self.page.saturating_sub(1);
        }
        if let Some([x, y, w, h]) = skins.rect("historyscrollbarstate")
            && let Some([u, v, tw, th]) = skins.rect("historyscrolltip")
            && let Some(parts) = sheet.parts
        {
            let span = (h - th).max(1);
            if k == 90
                || input.buttons_down & buttons::MOUSE_LEFT != 0
                    && self.map.bounds(90).is_some_and(|r| inside(r, at))
            {
                self.page = ((y + h - th / 2 - at[1].clamp(y, y + h)).clamp(0, span) as usize
                    * max)
                    / span as usize;
            }
            let pos = y + span - (span as usize * self.page / max.max(1)) as i32;
            b.image(
                parts,
                sheet.size,
                [x + (w - tw) / 2, pos, tw, th],
                [u, v],
                255,
            );
        }
        let end = len.saturating_sub(self.page);
        let light = skins.rect("historynametip").is_some_and(|r| r[2] == 254);
        let color = if light { [32, 54, 92] } else { [255, 255, 255] };
        for (i, line) in s
            .system
            .lines
            .iter()
            .take(end)
            .skip(end.saturating_sub(4))
            .enumerate()
        {
            let n = i + 1;
            let Some(body) = skins.rect(&format!("historymeswnd{n}")) else {
                continue;
            };
            let detail = s.system.details.get(end.saturating_sub(4) + i);
            if detail.is_some_and(|d| d.voice.is_some())
                && let Some(dst) = skins.rect(&format!("historysndbtn{n}"))
                && let Some(parts) = sheet.parts
            {
                let over = self.last.is_some_and(|(focus, _)| focus == n as u32 * 10);
                if let Some([u, v, ..]) = skins.rect(if over {
                    "historysndbtnoversrc"
                } else {
                    "historysndbtnsrc"
                }) {
                    b.image(parts, sheet.size, dst, [u, v], 255);
                }
            }
            let mut text = line.as_str();
            if detail.is_none_or(|d| d.speaker)
                && let Some((who, rest)) = text.split_once('\n')
                && let Some(area) = skins.rect(&format!("historymesnamechar{n}"))
                && let Some(dst) = skins.rect(&format!("historynamewnd{n}"))
                && let Some([u, v, ..]) = skins.rect("historynametip")
                && let Some(parts) = sheet.parts
            {
                b.image(parts, sheet.size, dst, [u, v], 255);
                b.text(area, who, 17, [255, 255, 255]);
                text = rest;
            }
            b.text(body, text, 18, color);
        }
        if let Some((focus, _)) = self.last
            && matches!(focus, 50 | 60 | 100)
        {
            sheet.highlight(b, &self.map, focus)
        }
    }
}
fn inside([x, y, w, h]: Rect, [u, v]: [i32; 2]) -> bool {
    (x..x + w).contains(&u) && (y..y + h).contains(&v)
}
impl View {
    #[allow(clippy::too_many_arguments)]
    fn slots_step(
        &mut self,
        form: Form,
        skins: &Skins,
        sheet: &Sheet,
        keys: &[u32],
        k: u32,
        focus: u32,
        edge: u64,
        at: [i32; 2],
        mut b: Batch,
    ) -> Result<Intent> {
        let count = keys.len();
        let parts = sheet.parts.context("missing EAGLS slot parts")?;
        let yes = [354, 404, 140, 44];
        let no = [530, 404, 140, 44];
        if let Some(row) = self.prompt {
            if edge & buttons::ENTER != 0 || edge & buttons::MOUSE_LEFT != 0 && inside(yes, at) {
                self.prompt = None;
                self.last = None;
                return Ok(if self.delete {
                    Intent::Delete(row)
                } else {
                    Intent::Slot(row)
                });
            }
            if edge & buttons::MOUSE_LEFT != 0 && inside(no, at) {
                self.prompt = None;
            }
        } else {
            let page = match k {
                30 => return Ok(Intent::Close),
                20 => return Ok(Intent::Switch(Form::Save)),
                25 => return Ok(Intent::Switch(Form::Load)),
                75 => {
                    self.confirm = !self.confirm;
                    self.page
                }
                130 => {
                    self.delete = !self.delete;
                    self.page
                }
                80..=125 if k % 5 == 0 => (k as usize - 80) / 5,
                _ if edge & buttons::WHEEL_UP != 0 => self.page.saturating_sub(1),
                _ if edge & buttons::WHEEL_DOWN != 0 => (self.page + 1).min(9),
                _ => self.page,
            };
            if self.page != page {
                self.page = page;
                self.slots = None;
                self.last = None;
                return Ok(Intent::Page(page * count, count));
            }
            if let Some(i) = keys.iter().position(|&key| key == k) {
                let row = page * count + i;
                let occupied = self.slots.as_ref().unwrap()[i].is_some();
                if occupied || form == Form::Save && !self.delete {
                    if self.delete || self.confirm || form == Form::Save && occupied {
                        self.prompt = Some(row);
                    } else {
                        return Ok(Intent::Slot(row));
                    }
                }
            }
        }
        let hover = if self.prompt.is_none() { focus } else { 0 };
        if !keys.contains(&hover) {
            sheet.highlight(&mut b, &self.map, hover)
        }
        sheet.highlight(&mut b, &self.map, 80 + self.page as u32 * 5);
        if self.confirm {
            sheet.highlight(&mut b, &self.map, 75)
        }
        if self.delete {
            sheet.highlight(&mut b, &self.map, 130)
        }
        let rows = self.slots.as_ref().unwrap();
        for (i, &key) in keys.iter().enumerate() {
            let dst = self.map.bounds(key).unwrap();
            let [w, h] = [dst[2], dst[3]];
            ensure!(
                matches!((count, w, h), (9, 303, 175) | (4, 448, 224)),
                "unknown EAGLS slot dimensions"
            );
            let src = [
                if hover == key { w } else { 0 },
                768 - h * if rows[i].is_some() { 2 } else { 1 },
            ];
            b.image(parts, sheet.size, dst, src, 255);
            if let Some(r) = skins.rect(&format!("savedatano{}", i + 1)) {
                b.text(
                    r,
                    &format!("{:02}", self.page * count + i + 1),
                    16,
                    [28, 46, 72],
                );
            }
            if let Some(item) = &rows[i] {
                let n = i + 1;
                if let Some(r) = skins.rect(&format!("savedataput{n}")) {
                    let text = item
                        .text
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take((r[2] / 15) as usize)
                        .collect::<String>();
                    b.text(r, &text, 15, [25, 36, 58]);
                }
                if let (Some(date), Some(r)) = (&item.date, skins.rect(&format!("savedatadate{n}")))
                {
                    b.text(r, date, 12, [25, 36, 58]);
                }
                if let (Some(paint), Some(r)) =
                    (&item.thumbnail, skins.rect(&format!("savethumbput{n}")))
                {
                    b.put(r, paint.clone(), 255, [0., 0., 1., 1.]);
                }
                if item.latest
                    && let Some([u, v, w, h]) = skins.rect("savenewdatatip")
                    && let Some([x, y]) = skins
                        .ini
                        .get(&format!("savenewdatamarkput{n}"))
                        .map(Vec::as_slice)
                {
                    b.image(parts, sheet.size, [*x, *y, w, h], [u, v], 255)
                }
            }
        }
        if let Some(row) = self.prompt {
            let action = if self.delete {
                "削除"
            } else if form == Form::Load {
                "ロード"
            } else {
                "セーブ"
            };
            b.block([0, 0, 1024, 768], [0, 0, 0, 100]);
            b.block([288, 308, 448, 164], [249, 250, 253, 255]);
            b.text(
                [326, 340, 398, 38],
                &format!("No.{:02} に{}しますか？", row + 1, action),
                20,
                [27, 40, 62],
            );
            for (rect, text) in [(yes, "はい"), (no, "いいえ")] {
                b.block(
                    rect,
                    if inside(rect, at) {
                        [23, 116, 220, 255]
                    } else {
                        [62, 89, 128, 255]
                    },
                );
                b.text(
                    [rect[0] + 45, rect[1] + 10, 88, 30],
                    text,
                    18,
                    [255, 255, 255],
                );
            }
        }
        Ok(Intent::Draw(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn popup_uses_configured_crops_and_mask_order_even_when_buttons_are_reversed() -> Result<()> {
        for (x, y, h, offset, w, pitch, first) in [
            (813, 502, 266, 0, 100, 27, 215),
            (16, 576, 192, 16, 112, 32, 225),
        ] {
            let mut skins = Skins::default();
            let dh = if offset == 0 { 108 } else { 160 };
            skins
                .ini
                .insert("menusystem".into(), vec![x, y + offset, w, dh, 0, 0]);
            skins
                .ini
                .insert("menusystemc".into(), vec![x, y + offset, w, dh, w, 0]);
            let mut s = State::with_canvas("a".into(), [1024, 768]);
            s.scene.dialogue = Some([0, y, 1024, 768, 0, 0, 0, 0, 0, 0, 0, 0]);
            s.scene.message_modes[1] = 1;
            s.scene
                .picture(103, "art".into(), "CG/art.gr".into(), [1024, 768])?;
            s.scene
                .picture(105, "sys".into(), "CG/sys.gr".into(), [1024, h])?;
            let sheet = skins.sheet(&s.scene, [1024, 768], Form::Menu).unwrap();
            let y0 = if offset == 0 { 0 } else { 32 };
            let other = if first == 215 { 225 } else { 215 };
            let mut view = View {
                map: Window::with_labels(
                    [1024, h],
                    &[
                        (first, [x as u32, y0, 96, pitch]),
                        (other, [x as u32, y0 + 3 * pitch, 96, pitch]),
                    ],
                )?,
                ..Default::default()
            };
            assert_eq!(menu_keys(&view.map), [first, other]);
            let input = InputFrame {
                pointer_x: x + 20,
                pointer_y: y + y0 as i32 + 5,
                ..Default::default()
            };
            let Intent::Draw(a) = view.update(Form::Menu, &skins, &sheet, &s, 1, 100, input)?
            else {
                panic!()
            };
            assert_eq!(a.0[0]["layer"]["opacity"], 15);
            let Intent::Draw(b) = view.update(Form::Menu, &skins, &sheet, &s, 1, 400, input)?
            else {
                panic!()
            };
            assert_eq!(b.0[0]["layer"]["rect"], json!([x, y + offset, w, dh]));
            assert_eq!(
                b.0[1]["layer"]["rect"],
                json!([x, y + y0 as i32, 96, pitch])
            );
            assert_eq!(b.0[1]["layer"]["uv"][0], json!(w as f32 / 1024.));
            view.latch(Form::Menu, buttons::MOUSE_LEFT, input);
            let Intent::Switch(result) = view.update(
                Form::Menu,
                &skins,
                &sheet,
                &s,
                1,
                450,
                InputFrame::default(),
            )?
            else {
                panic!()
            };
            assert_eq!(
                result,
                if first == 215 {
                    Form::Quit
                } else {
                    Form::Config
                }
            );
        }
        Ok(())
    }
    #[test]
    fn history_preserves_the_speaker_flag_and_voice_across_snapshots() -> Result<()> {
        let mut s = State::new("a".into());
        s.system.cue = Some("line1".into());
        s.system.record_line("Name\nLine", true);
        s.system.record_line("Multi\nLine", false);
        let restored: State = serde_json::from_slice(&s.selection_snapshot()?)?;
        assert_eq!(restored.system.details[0].voice.as_deref(), Some("line1"));
        assert!(restored.system.details[0].speaker);
        assert!(restored.system.details[1].voice.is_none() && !restored.system.details[1].speaker);
        s.system.clear_history();
        assert!(s.system.details.is_empty());
        Ok(())
    }
    #[test]
    fn slot_layouts_are_ordered_and_bounded() -> Result<()> {
        for (count, step) in [(4, 5), (9, 1)] {
            let rows = (0..count)
                .map(|i| (35 + i * step, [i, 0, 1, 1]))
                .collect::<Vec<_>>();
            let map = Window::with_labels([20, 1], &rows)?;
            let keys = slot_keys(&map);
            assert_eq!(keys.len(), count as usize);
            assert_eq!(keys.last().copied(), Some(if count == 4 { 50 } else { 43 }));
        }
        assert_eq!(slot_path(89)?.relative(), "eagls-slot-90.json");
        assert!(slot_path(90).is_err());
        Ok(())
    }

    #[test]
    fn artwork_close_only_removes_layers_the_view_published() {
        let mut view = View {
            layers: 3,
            ..Default::default()
        };
        let mut ops = vec![];
        view.clear(&mut ops);
        view.clear(&mut ops);
        assert_eq!(
            ops,
            (FIRST..FIRST + 3)
                .map(|id| json!({"op":"remove","id":id}))
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn slots_require_explicit_confirmation_before_overwrite_and_delete() -> Result<()> {
        let mut skins = Skins::default();
        skins.ini.insert("savedatano1".into(), vec![20, 20, 40, 40]);
        for k in ["save", "savec", "savem", "savep"] {
            skins.cg.insert(k.into(), format!("CG/{k}.gr"));
        }
        let state = State::with_canvas("boot".into(), [1024, 768]);
        let sheet = skins.sheet(&state.scene, [1024, 768], Form::Save).unwrap();
        let mut view = View {
            map: Window::with_labels(
                [1024, 768],
                &[
                    (35, [0, 0, 448, 224]),
                    (40, [500, 0, 448, 224]),
                    (45, [0, 250, 448, 224]),
                    (50, [500, 250, 448, 224]),
                ],
            )?,
            slots: Some(vec![Some(Summary::default()), None, None, None]),
            page: 1,
            ..Default::default()
        };
        for deletion in [false, true] {
            view.delete = deletion;
            let mut click = |at| {
                view.slots_step(
                    Form::Save,
                    &skins,
                    &sheet,
                    &[35, 40, 45, 50],
                    35,
                    35,
                    buttons::MOUSE_LEFT,
                    at,
                    Batch::default(),
                )
            };
            assert!(matches!(click([50, 50])?, Intent::Draw(_)));
            assert!(matches!(click([560, 420])?, Intent::Draw(_)));
            assert!(matches!(click([50, 50])?, Intent::Draw(_)));
            match click([400, 420])? {
                Intent::Slot(4) => assert!(!deletion),
                Intent::Delete(4) => assert!(deletion),
                _ => panic!("wrong slot operation"),
            }
        }
        Ok(())
    }
}
