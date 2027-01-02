// SPDX-License-Identifier: MPL-2.0
//! Keep object focus and bindings separate from the drawing buffer. Each
//! visible window presents its controls above its own Canvas.
use super::*;
use memory::Slot;
#[derive(Serialize, Deserialize)]
pub enum Kind {
    Static,
    CommandButton,
    NativeButton {
        check: bool,
        auto: bool,
    },
    Button(u32, bool),
    Layer {
        target: u32,
        plane: i32,
        window: i32,
        count: i32,
    },
    Edit {
        slot: Slot,
        ty: i32,
        limit: usize,
        multi: bool,
        readonly: bool,
    },
    Check(Slot),
    List(Slot, bool),
}
#[derive(Serialize, Deserialize)]
struct Control {
    #[serde(default)]
    handle: i32,
    rect: [i32; 4],
    kind: Kind,
    image: Option<[i32; 7]>,
    text: String,
    value: i32,
    enabled: bool,
    tab: i32,
    font: i32,
    fg: [u8; 4],
    bg: [u8; 4],
    rows: i32,
}
pub enum Event {
    Jump(i32, u32, bool),
    Automation(u32, i32, i32, bool, bool),
    Change(Slot, i32),
    Text(Slot, V),
}
#[derive(Serialize, Deserialize)]
pub struct Controls {
    objects: Vec<Option<Control>>,
    focus: Option<usize>,
    opened: Option<usize>,
    mode: i32,
    image: Option<[i32; 7]>,
    hover: Option<usize>,
    pressed: bool,
    pub bg: [u8; 4],
    #[serde(default)]
    capture: Option<u32>,
    tab: bool,
    #[serde(skip)]
    pub dirty: bool,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            objects: vec![],
            focus: None,
            opened: None,
            mode: 1,
            image: None,
            hover: None,
            pressed: false,
            bg: [255; 4],
            capture: None,
            tab: true,
            dirty: false,
        }
    }
}
fn edit_value(ty: i32, text: &str) -> V {
    match ty {
        4 => V::I(text.trim().parse().unwrap_or(0)),
        3 => V::F(text.trim().parse().unwrap_or(0.)),
        _ => V::S(text.to_owned()),
    }
}
impl Controls {
    pub fn control_property(
        &mut self,
        h: u32,
        name: &str,
        value: Option<&V>,
    ) -> Result<Option<Option<V>>> {
        let Some(o) = self
            .objects
            .iter_mut()
            .flatten()
            .find(|o| o.handle as u32 == h)
        else {
            return Ok(None);
        };
        let result = match (name, value) {
            ("caption", None) => Some(V::S(o.text.clone())),
            ("enabled", None) => Some(V::I(-i32::from(o.enabled))),
            ("caption", Some(value)) => {
                let caption = value.text();
                ensure!(caption.len() <= 65536, "button caption limit");
                o.text = caption;
                self.dirty = true;
                None
            }
            ("enabled", Some(value)) => {
                o.enabled = value.int() != 0;
                self.dirty = true;
                None
            }
            _ => bail!("unsupported CommandButton property {name}"),
        };
        Ok(Some(result))
    }
    pub fn child(&mut self, id: i32) -> Result<&mut i32> {
        let o = self.get(id as usize)?;
        ensure!(
            !matches!(o.kind, Kind::Layer { .. }),
            "no child window for a layer"
        );
        Ok(&mut o.handle)
    }
    pub fn message(
        &mut self,
        handle: i32,
        msg: i32,
        wparam: i32,
        lparam: &V,
    ) -> Result<Option<(i32, Option<String>, Option<Event>)>> {
        let Some((id, o)) = self
            .objects
            .iter_mut()
            .enumerate()
            .find_map(|(id, o)| o.as_mut().filter(|o| o.handle == handle).map(|o| (id, o)))
        else {
            return Ok(None);
        };
        let mut event = None;
        let mut text = None;
        let result = match msg {
            0x0c => {
                ensure!(
                    !matches!(o.kind, Kind::List(..)),
                    "unsupported list caption"
                );
                let label = string(std::slice::from_ref(lparam), 0)?;
                ensure!(label.len() <= 65536, "object caption limit");
                o.text = label;
                if let Kind::Edit { slot, ty, .. } = o.kind {
                    event = Some(Event::Text(slot, edit_value(ty, &o.text)))
                }
                self.dirty = true;
                1
            }
            0x0d | 0x0e => {
                text = Some(o.text.clone());
                0
            }
            0xf0 if matches!(
                o.kind,
                Kind::Check(_) | Kind::NativeButton { check: true, .. }
            ) =>
            {
                o.value
            }
            0xf1 if matches!(
                o.kind,
                Kind::Check(_) | Kind::NativeButton { check: true, .. }
            ) =>
            {
                o.value = wparam.clamp(0, 1);
                self.dirty = true;
                0
            }
            0xf5 => {
                match o.kind {
                    Kind::Button(target, call) => {
                        event = Some(Event::Jump(id as i32, target, call))
                    }
                    Kind::Check(slot) => {
                        o.value ^= 1;
                        event = Some(Event::Change(slot, o.value))
                    }
                    Kind::NativeButton { auto: true, .. } => o.value ^= 1,
                    _ => bail!("unsupported button action"),
                }
                self.dirty = true;
                0
            }
            0xc5 => {
                let Kind::Edit { limit, .. } = &mut o.kind else {
                    bail!("expected edit control")
                };
                *limit = if wparam <= 0 {
                    65536
                } else {
                    wparam.min(65536) as usize
                };
                0
            }
            _ => bail!("unsupported control message {msg:#x}"),
        };
        Ok(Some((result, text, event)))
    }
    pub fn info(&mut self, id: i32, field: i32) -> Result<i32> {
        let o = self.get(id as usize)?;
        let button = matches!(o.kind, Kind::Button(..));
        let color = |[r, g, b, _]: [u8; 4]| i32::from_le_bytes([r, g, b, 0]);
        if let Kind::Layer { window, count, .. } = o.kind {
            let [x, y, w, h] = o.rect;
            return Ok(match field {
                3 => id,
                4 => window,
                5 => (x & 65535) | (y << 16),
                6 => (w & 65535) | (h << 16),
                15 => o.value,
                16 => count,
                _ => bail!("unsupported layer object field"),
            });
        }
        Ok(match field {
            3 if button => o.image.map_or(-1, |v| v[0]),
            4 if button => id,
            5 => match o.kind {
                Kind::Edit { ty, .. } => ty,
                Kind::Check(_) | Kind::List(..) => 4,
                _ => 0,
            },
            7 => match o.kind {
                Kind::Edit { slot, .. } | Kind::Check(slot) | Kind::List(slot, _) => slot.1 as i32,
                _ => 0,
            },
            13 => color(o.bg),
            14 => color(o.fg),
            _ => bail!("unsupported objinfo field {field}"),
        })
    }
    pub fn layer_targets(&self, plane: Option<i32>) -> Vec<(i32, u32, i32)> {
        self.objects
            .iter()
            .enumerate()
            .filter_map(|(id, o)| {
                let Kind::Layer {
                    target,
                    plane: layer,
                    count,
                    ..
                } = o.as_ref()?.kind
                else {
                    return None;
                };
                plane
                    .is_none_or(|n| n == layer)
                    .then_some((id as i32, target, count))
            })
            .collect()
    }
    pub fn drawn(&mut self, id: i32, target: u32) {
        if let Ok(o) = self.get(id as usize)
            && let Kind::Layer {
                target: current,
                ref mut count,
                ..
            } = o.kind
            && current == target
        {
            *count = count.wrapping_add(1);
        }
    }
    pub fn edit_rect(&self) -> Option<[i32; 4]> {
        let o = self.objects.get(self.focus?)?.as_ref()?;
        (o.enabled
            && matches!(
                o.kind,
                Kind::Edit {
                    readonly: false,
                    ..
                }
            ))
        .then_some(o.rect)
    }
    pub fn commit(&mut self, keys: u64, input: &str) -> Option<(Slot, V)> {
        let o = self.objects.get_mut(self.focus?)?.as_mut()?;
        let Kind::Edit {
            slot,
            ty,
            limit,
            multi,
            readonly: false,
        } = o.kind
        else {
            return None;
        };
        if !o.enabled {
            return None;
        }
        if keys & buttons::BACKSPACE != 0 && o.text.pop() == Some('\n') && o.text.ends_with('\r') {
            o.text.pop();
        }
        let mut used = o.text.encode_utf16().count();
        for c in input.chars().filter(|c| !c.is_control()) {
            used += c.len_utf16();
            if used > limit || o.text.len() + c.len_utf8() > 65536 {
                break;
            }
            o.text.push(c);
        }
        if multi && keys & buttons::ENTER != 0 && o.text.len() <= 65534 {
            o.text.push_str("\r\n");
        }
        self.dirty = true;
        Some((slot, edit_value(ty, &o.text)))
    }

    pub fn valid(&self) -> bool {
        self.objects.len() <= 1024
            && self.objects.iter().flatten().all(|o| {
                o.rect.iter().all(|n| (-65536..=65536).contains(n))
                    && o.image.is_none_or(|v| {
                        (0..=255).contains(&v[0])
                            && v[1..].iter().all(|&n| i16::try_from(n).is_ok())
                    })
                    && o.text.len() <= 65536
                    && o.rect[2] > 0
                    && o.rect[3] > 0
                    && (1..=256).contains(&o.font)
                    && (1..=256).contains(&o.rows)
            })
            && [self.focus, self.opened]
                .into_iter()
                .flatten()
                .all(|i| self.objects.get(i).is_some_and(Option::is_some))
    }
    pub fn empty(&self) -> bool {
        self.objects.iter().all(Option::is_none)
    }
    fn get(&mut self, i: usize) -> Result<&mut Control> {
        self.objects
            .get_mut(i)
            .and_then(Option::as_mut)
            .context("invalid object")
    }
    pub fn edit(&mut self, k: i32, args: &[V], stat: &mut i32) -> Result<Option<Event>> {
        let x = arg(args, 0, if k == 0x4d { 255 } else { 0 });
        let i = x as usize;
        let mut event = None;
        self.dirty = true;
        match k {
            0x39 => {
                let src = arg(args, 0, -1);
                ensure!(src <= 255, "invalid button image buffer");
                let short = |i, d| i32::from(arg(args, i, d) as i16);
                let (sx, sy) = (short(1, 0), short(2, 0));
                self.image = (src >= 0).then_some([
                    src,
                    sx,
                    sy,
                    short(3, 0),
                    short(4, 0),
                    short(5, sx),
                    short(6, sy),
                ]);
            }
            0x2d => {
                if x < 0 {
                    *stat = self.focus.map_or(-1, |i| i as i32)
                } else {
                    if self.get(i)?.enabled {
                        self.focus = Some(i)
                    }
                    *stat = 0
                }
            }
            0x30 => {
                let last = arg(args, 1, -1);
                ensure!(
                    x >= 0 && last < self.objects.len() as i32,
                    "invalid clrobj range"
                );
                for j in i..self.objects.len() {
                    if last >= 0 && j > last as usize {
                        break;
                    }
                    self.objects[j] = None;
                    if self.focus == Some(j) {
                        self.focus = None
                    }
                    if self.opened == Some(j) {
                        self.opened = None
                    }
                }
            }
            0x32 => {
                let v = args.get(1).context("missing objprm value")?;
                let o = self.get(i)?;
                match o.kind {
                    Kind::Layer { .. } => bail!("layer parameter requires callback"),
                    Kind::Button(..) => o.text = v.text(),
                    Kind::Static | Kind::CommandButton | Kind::NativeButton { .. } => {
                        bail!("winobj requires sendmsg")
                    }
                    Kind::Edit { slot, ty, .. } => {
                        o.text = v.text();
                        ensure!(o.text.len() <= 65536, "edit text limit");
                        event = Some(Event::Text(slot, edit_value(ty, &o.text)));
                    }
                    Kind::Check(slot) | Kind::List(slot, _) => {
                        if let V::S(text) = v {
                            ensure!(matches!(o.kind, Kind::List(..)), "expected checkbox state");
                            o.text = text.clone();
                        } else {
                            o.value = v.int();
                            event = Some(Event::Change(slot, o.value))
                        }
                    }
                }
            }
            0x33 => {
                ensure!((0..=6).contains(&x) && x & 3 != 3, "unsupported objmode");
                self.mode = x;
                self.tab = arg(args, 1, self.tab as i32) != 0;
            }
            0x3a => {
                let tab = arg(args, 1, 2);
                ensure!((1..=3).contains(&tab), "unsupported objskip mode");
                self.get(i)?.tab = tab;
            }
            0x3b => {
                let on = arg(args, 1, 1) != 0;
                self.get(i)?.enabled = on;
                if !on && self.focus == Some(i) {
                    self.focus = None;
                    self.opened = None;
                }
            }
            0x4d => {
                self.bg = [
                    x as u8,
                    arg(args, 1, 255) as u8,
                    arg(args, 2, 255) as u8,
                    255,
                ]
            }
            _ => bail!("unsupported object change"),
        }
        Ok(event)
    }
    pub fn input(&mut self, f: InputFrame) -> Option<Event> {
        use buttons::*;
        let keys = f.buttons_pressed;
        let hover = self.objects.iter().rposition(|o| {
            o.as_ref().is_some_and(|o| {
                let [x, y, w, h] = o.rect;
                o.enabled
                    && o.image.is_some()
                    && (x..x + w).contains(&f.pointer_x)
                    && (y..y + h).contains(&f.pointer_y)
            })
        });
        let pressed = hover.is_some() && (keys | f.buttons_down) & MOUSE_LEFT != 0;
        if self.hover != hover || self.pressed != pressed {
            self.dirty = true;
            self.hover = hover;
            self.pressed = pressed;
        }
        if f.buttons_down & MOUSE_LEFT == 0
            && let Some(handle) = self.capture.take()
            && let Some(o) = self
                .objects
                .iter()
                .flatten()
                .find(|o| o.handle as u32 == handle && o.enabled)
        {
            let [x, y, w, h] = o.rect;
            let dx = f.pointer_x.saturating_sub(x);
            let dy = f.pointer_y.saturating_sub(y);
            return Some(Event::Automation(
                handle,
                dx,
                dy,
                false,
                (0..w).contains(&dx) && (0..h).contains(&dy),
            ));
        }
        if keys == 0 || self.empty() {
            return None;
        }
        let count = self.objects.len();
        let mouse = keys & MOUSE_LEFT != 0;
        let opened = self.opened;
        if mouse {
            self.opened = None;
            self.dirty = true;
            self.focus = opened.into_iter().chain((0..count).rev()).find(|&i| {
                let Some(o) = self.objects[i].as_ref() else {
                    return false;
                };
                let [x, y, w, h] = o.rect;
                let height = h + if opened == Some(i) {
                    o.rows * o.font
                } else {
                    0
                };
                o.enabled
                    && !matches!(o.kind, Kind::Layer { .. } | Kind::Static)
                    && (x..x + w).contains(&f.pointer_x)
                    && (y..y + height).contains(&f.pointer_y)
            });
        } else if keys & TAB != 0 && self.tab {
            let backward = f.buttons_down & SHIFT != 0;
            let start = self.focus.unwrap_or(if backward { 0 } else { count - 1 });
            if self.focus.is_some() && self.objects[start].as_ref()?.tab == 2 {
                return None;
            }
            for step in 1..=count {
                let i = if backward {
                    (start + count - step) % count
                } else {
                    (start + step) % count
                };
                if self.objects[i]
                    .as_ref()
                    .is_some_and(|o| o.enabled && o.tab != 3)
                {
                    self.focus = Some(i);
                    self.dirty = true;
                    self.opened = None;
                    break;
                }
            }
            return None;
        }
        let i = self.focus?;
        let o = self.objects[i].as_mut()?;
        if !o.enabled {
            return None;
        }
        let hit = mouse || keys & (ENTER | SPACE) != 0;
        match o.kind {
            Kind::CommandButton if mouse => {
                self.capture = Some(o.handle as u32);
                Some(Event::Automation(
                    o.handle as u32,
                    f.pointer_x - o.rect[0],
                    f.pointer_y - o.rect[1],
                    true,
                    false,
                ))
            }
            Kind::Button(target, call) if hit => Some(Event::Jump(i as i32, target, call)),
            Kind::NativeButton { auto: true, .. } if hit => {
                o.value ^= 1;
                self.dirty = true;
                None
            }
            Kind::Check(slot) if hit => {
                o.value = i32::from(o.value == 0);
                self.dirty = true;
                Some(Event::Change(slot, o.value))
            }
            Kind::List(slot, combo) => {
                let n = o.text.lines().count() as i32;
                if n == 0 {
                    return None;
                }
                let next = if mouse {
                    let y = f.pointer_y - o.rect[1];
                    if combo && y < o.rect[3] {
                        if opened != Some(i) {
                            self.opened = Some(i)
                        }
                        return None;
                    }
                    (y - if combo { o.rect[3] } else { 0 }) / o.font
                } else if keys & DOWN != 0 {
                    o.value.saturating_add(1).min(n - 1)
                } else if keys & UP != 0 {
                    o.value.saturating_sub(1).max(0)
                } else {
                    return None;
                };
                if !(0..n).contains(&next) {
                    return None;
                }
                o.value = next;
                self.dirty = true;
                Some(Event::Change(slot, next))
            }
            _ => None,
        }
    }
    pub fn paint(&mut self, batch: &mut Vec<Value>, canvas: i32) -> Result<()> {
        self.dirty = false;
        let mut order = 0;
        let mut put = |batch: &mut Vec<Value>, rect: [i32; 4], paint: Value| -> Result<()> {
            order += 1;
            ensure!(order <= 2048, "HSP widget layer budget");
            batch.push(json!({"op":"draw","id":canvas,"layer":{"id":order,"order":[order,0],"rect":rect,"paint":paint}}));
            Ok(())
        };
        for i in (0..self.objects.len())
            .filter(|i| Some(*i) != self.opened)
            .chain(self.opened)
        {
            let Some(o) = &self.objects[i] else { continue };
            if matches!(o.kind, Kind::Layer { .. }) {
                continue;
            }
            let [x, y, w, h] = o.rect;
            let fg = if o.enabled {
                o.fg
            } else {
                [128, 128, 128, 255]
            };
            let text =
                |s: &str| json!({"kind":"text","text":s,"font":"default","size":o.font,"color":fg});
            let solid = |color: [u8; 4]| json!({"kind":"solid","color":color});
            if let Some(image) = o.image {
                let index = if self.hover != Some(i) {
                    1
                } else if self.pressed {
                    3
                } else {
                    5
                };
                let (sx, sy) = (image[index], image[index + 1]);
                batch.push(json!({"op":"transform_copy","source":image[0]+1,"destination":canvas,"rect":[sx,sy,w,h],"matrix":[1,0,0,1,x-sx,y-sy],"opacity":255,"replace":true}));
                if o.text.is_empty() {
                    continue;
                }
            } else {
                put(batch, o.rect, solid(o.bg))?;
            }
            if self.focus == Some(i) {
                put(batch, [x, y + h - 2, w, 2], solid([0, 105, 200, 255]))?
            }
            match o.kind {
                Kind::Layer { .. } => unreachable!(),
                Kind::Edit { .. } => put(
                    batch,
                    [x + 2, y + 1, (w - 4).max(1), (h - 2).max(1)],
                    text(&o.text),
                )?,
                Kind::Static
                | Kind::CommandButton
                | Kind::NativeButton { check: false, .. }
                | Kind::Button(..) => put(batch, [x + 3, y + 2, w, h], text(&o.text))?,
                Kind::NativeButton { check: true, .. } | Kind::Check(_) => put(
                    batch,
                    [x + 2, y + 1, w, h],
                    text(&format!(
                        "[{}] {}",
                        if o.value != 0 { "x" } else { " " },
                        o.text
                    )),
                )?,
                Kind::List(_, combo) => {
                    if combo {
                        let line = o.text.lines().nth(o.value as usize).unwrap_or("");
                        put(batch, [x + 2, y + 1, w, h], text(&format!("{line}  v")))?;
                        if self.opened != Some(i) {
                            continue;
                        }
                    }
                    for (j, line) in o.text.lines().take(o.rows as usize).enumerate() {
                        let top = y + if combo { h } else { 0 } + j as i32 * o.font;
                        put(
                            batch,
                            [x, top, w, o.font],
                            solid(if o.value == j as i32 {
                                [155, 208, 247, 255]
                            } else {
                                o.bg
                            }),
                        )?;
                        put(batch, [x + 2, top, w, o.font], text(line))?;
                    }
                }
            }
        }
        Ok(())
    }
}
impl Screen {
    pub fn winobj(&mut self, v: &[V]) -> Result<i32> {
        let class = string(v, 0)?.to_ascii_lowercase();
        let name = string(v, 1)?;
        let style = arg(v, 3, 0) as u32;
        ensure!(
            arg(v, 2, 0) == 0
                && style & 0x50000000 == 0x50000000
                && style & !0x5801000f == 0
                && v.get(7).is_none_or(|x| x.wide() == 0),
            "unsupported winobj creation flags"
        );
        let kind = match (class.as_str(), style & 15) {
            ("static", 0) => Kind::Static,
            ("button", n @ (0 | 2 | 3)) => Kind::NativeButton {
                check: n != 0,
                auto: n == 3,
            },
            _ => bail!("unsupported winobj class or style {class} {style:#x}"),
        };
        let old = self.object;
        for i in 0..2 {
            let n = arg(v, 4 + i, 0);
            if n > 0 {
                self.object[i] = n;
            }
        }
        let result = self.add_control(kind, name, 0, 0);
        self.object = old;
        let id = result?;
        self.controls.get(id as usize)?.enabled = style & 0x8000000 == 0;
        Ok(id)
    }
    pub fn add_control(&mut self, kind: Kind, text: String, value: i32, extra: i32) -> Result<i32> {
        let c = &mut self.controls;
        let i = c
            .objects
            .iter()
            .position(Option::is_none)
            .unwrap_or(c.objects.len());
        let [x, y] = self.pos;
        let [w, h, gap] = self.object;
        ensure!(
            i < 1024
                && (1..=8192).contains(&h)
                && (1..=8192).contains(&w)
                && (0..=8192).contains(&extra)
                && text.len() <= 65536,
            "invalid object"
        );
        let height = h + if matches!(kind, Kind::List(_, false)) {
            extra
        } else {
            0
        };
        let font = (match c.mode & 3 {
            2 => self.font,
            1 => 14,
            _ => 18,
        })
        .min(h);
        let bg = if c.mode & 4 != 0 {
            c.bg
        } else if matches!(kind, Kind::Button(..)) {
            [222, 222, 222, 255]
        } else {
            [246, 246, 246, 255]
        };
        let fg = if c.mode & 4 != 0 {
            self.rgb
        } else {
            [0, 0, 0, 255]
        };
        let rows = ((if matches!(kind, Kind::List(_, true)) {
            extra
        } else {
            height
        }) / font)
            .clamp(1, 256);
        let image = if matches!(kind, Kind::Button(..)) {
            c.image
        } else {
            None
        };
        let tab = match kind {
            Kind::Layer { .. } | Kind::Static | Kind::CommandButton | Kind::NativeButton { .. } => {
                3
            }
            Kind::Edit { readonly: true, .. } => 3,
            Kind::Edit { multi: true, .. } => 2,
            _ => 1,
        };
        let (fg, bg) = if matches!(kind, Kind::Edit { .. } | Kind::List(..)) && c.mode & 4 != 0 {
            (c.bg, self.rgb)
        } else {
            (fg, bg)
        };
        let o = Control {
            handle: 0,
            image,
            rect: [x, y, w, height],
            kind,
            text,
            value,
            enabled: true,
            tab,
            font,
            fg,
            bg,
            rows,
        };
        if i == c.objects.len() {
            c.objects.push(Some(o))
        } else {
            c.objects[i] = Some(o)
        }
        c.dirty = true;
        self.pos[1] = y.saturating_add(height.max(gap));
        Ok(i as i32)
    }
}
