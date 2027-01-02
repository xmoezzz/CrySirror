// SPDX-License-Identifier: MPL-2.0
//! GDL message-window state and CP932 runs. Text layout and painting go
//! through host layers rather than a VM-owned bitmap renderer.
use super::*;

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Windows {
    channels: BTreeMap<u8, Window>,
    history: Vec<String>,
    history_style: Vec<u8>,
    history_limit: u32,
    counter: Option<HistoryCounter>,
}
#[derive(Serialize, Deserialize)]
struct HistoryCounter {
    ink: [u8; 4],
    shadow: [u8; 4],
    size: u16,
    alternate: bool,
    at: [u16; 2],
}
#[derive(Serialize, Deserialize, Default)]
struct Window {
    rect: Option<[i32; 4]>,
    origin: [i32; 2],
    layout: u8,
    atlas: Option<(String, [i32; 2], i32)>,
    icons: BTreeMap<u8, (u8, [i32; 2])>,
    shown_icons: u32,
    choices: BTreeMap<u8, ([i32; 4], String)>,
    choice_count: u8,
    shown_choices: u32,
    focus: Option<u8>,
    selection: Option<(u16, u8)>,
    text_rect: Option<[i32; 4]>,
    name_rect: Option<[i32; 4]>,
    style: u8,
    font: u8,
    size: i32,
    palette: BTreeMap<u8, [u8; 4]>,
    names: BTreeMap<u8, String>,
    lines: BTreeMap<u8, String>,
    backgrounds: Vec<String>,
    text: String,
    visible: bool,
    marker: Option<(String, i32)>,
    marker_area: Option<(i32, i32, u8)>,
    hidden: bool,
    published: [bool; 3],
}
#[derive(Default)]
pub(crate) struct MessageInfo {
    pub voice: Option<String>,
    pub line: Option<usize>,
    color: Option<[u8; 4]>,
}
impl Windows {
    // Modern 21 supplies the skin, menu, hit plane, click marker, auto and
    // skip sheets in order. Classic 12/14 choice icons are independent.
    pub fn toolbar(&self) -> Option<&[String]> {
        let w = self.channels.get(&0)?;
        (w.visible
            && !w.hidden
            && w.style == 5
            && w.backgrounds.len() == 6
            && !w.text.is_empty()
            && !self.channels.values().any(|w| w.selection.is_some()))
        .then_some(&w.backgrounds)
    }
    pub fn history(&self) -> &[String] {
        &self.history[self.history.len().saturating_sub(100)..]
    }
    pub fn display(&mut self, id: ClientId, h: &mut dyn HostServices, show: bool) -> Result<()> {
        for (&key, w) in &mut self.channels {
            if w.visible && !w.hidden {
                w.publish(id, h, key, show)?;
            }
        }
        Ok(())
    }
    pub fn dialogue_visible(&self) -> bool {
        self.channels
            .values()
            .any(|w| w.visible && !w.hidden && !w.text.is_empty())
            && !self
                .channels
                .values()
                .any(|w| w.selection.is_some() || w.visible && w.choice_count != 0)
    }
    pub fn status(&self) -> u8 {
        let mut status = 0;
        for w in self.channels.values().filter(|w| w.visible) {
            if !w.hidden {
                return 1;
            }
            status = 2;
        }
        status
    }
    pub fn length(&self) -> i32 {
        self.channels
            .get(&0)
            .map_or(0, |w| w.text.chars().count() as i32)
    }

    pub fn poll(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        vm: &mut Machine,
        input: InputFrame,
        keys: u64,
    ) -> Result<bool> {
        let mut waiting = false;
        for (&key, w) in &mut self.channels {
            let Some((target, mode)) = w.selection else {
                continue;
            };
            let saved = w.focus;
            let origin = w.rect.unwrap_or_default();
            let pointer = w.choices.iter().find_map(|(&i, (r, _))| {
                let point = [
                    i64::from(input.pointer_x) - i64::from(origin[0]),
                    i64::from(input.pointer_y) - i64::from(origin[1]),
                ];
                (i < w.choice_count
                    && crysirror_core::region_map::contains_rect(r.map(i64::from), point))
                .then_some(i)
            });
            if keys & (buttons::UP | buttons::DOWN | buttons::TAB) != 0 && w.choice_count > 0 {
                let delta = if keys & buttons::UP != 0 {
                    w.choice_count - 1
                } else {
                    1
                };
                w.focus = Some(
                    w.focus
                        .map_or(0, |i| i.wrapping_add(delta) % w.choice_count),
                );
            } else if pointer.is_some() {
                w.focus = pointer;
            }
            let selected = if keys & buttons::MOUSE_LEFT != 0 {
                pointer
            } else if keys & buttons::ENTER != 0 {
                w.focus
            } else {
                None
            };
            if let Some(index) = selected {
                vm.set(target, index.into());
                if mode & 3 == 0 {
                    w.selection = None;
                }
            } else if mode & 4 == 0 && keys & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0 {
                vm.set(target, -1);
                if mode & 3 == 0 {
                    w.selection = None;
                }
            } else {
                waiting |= mode & 3 == 0;
            }
            if saved != w.focus && w.visible {
                w.publish(id, h, key, !w.hidden)?;
            }
        }
        Ok(waiting)
    }
    pub fn execute(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        vm: &mut Machine,
        op: u8,
        a: &mut Args<'_>,
        meta: &mut MessageInfo,
    ) -> Result<Option<VmYield>> {
        match op {
            0x2d | 0x2e => {
                let index = vm.value(a)?;
                if (0..=if op == 0x2e { 4 } else { 7 }).contains(&index)
                    && let Some(w) = self.channels.get_mut(&(index as u8))
                    && w.visible
                {
                    w.hidden = op == 0x2d;
                    w.publish(id, h, index as u8, !w.hidden)?;
                }
                return Ok(None);
            }
            0xa0 => {
                self.history.clear();
                return Ok(None);
            }
            0xa1 => {
                self.history_style = a.take(6)?.to_vec();
                return Ok(None);
            }
            0xa2 => {
                self.counter = Some(HistoryCounter {
                    ink: drawing::color(a)?,
                    shadow: drawing::color(a)?,
                    size: a.word()?,
                    alternate: a.byte()? != 0,
                    at: [a.word()?, a.word()?],
                });
                return Ok(None);
            }
            0xa5 => {
                self.history_limit = a.dword()?.min(1 << 20);
                return Ok(None);
            }
            0x1a | 0x1b => {
                for (&key, win) in &mut self.channels {
                    if win.visible {
                        win.publish(id, h, key, op == 0x1a)?;
                    }
                }
                return Ok(None);
            }
            _ => {}
        }
        let key = a.byte()?;
        let key = if op <= 0x18 { key.min(5) } else { key };
        let w = self.channels.entry(key).or_default();
        match op {
            0x10 => {
                let [x, y, width, height] = drawing::rect(vm, a)?;
                let flags = a.byte()?;
                let r = w.rect.get_or_insert([0; 4]);
                let initial = w.layout & 1 == 0;
                w.layout = flags;
                if flags & 2 != 0 {
                    w.origin = [x, y];
                    if initial || flags & 9 != 9 {
                        r[..2].copy_from_slice(&[x, y]);
                    }
                }
                if flags & 4 != 0 {
                    ensure!(
                        (0..=65536).contains(&width) && (0..=65536).contains(&height),
                        "invalid ISF window size"
                    );
                    r[2..].copy_from_slice(&[width, height]);
                }
                if w.visible {
                    w.publish(id, h, key, !w.hidden)?;
                }
            }
            0x11 => {
                let style = a.byte()?;
                let path = drawing::graphic(vm, &a.name()?);
                if !w.visible {
                    let size = drawing::size(id, h, &path)?;
                    let r = w.rect.get_or_insert([0; 4]);
                    if style == 0 {
                        r[2..].copy_from_slice(&size);
                    } else {
                        r[2] = (r[2] / 16 * 16).max(48);
                        r[3] = (r[3] / 20 * 20).max(40);
                    }
                    w.style = style;
                    w.backgrounds = vec![path];
                }
            }
            0x12 => {
                let side = i32::from(a.byte()?);
                let path = drawing::graphic(vm, &a.name()?);
                let size = drawing::size(id, h, &path)?;
                ensure!(
                    side > 0 && side <= size[1] && side * 3 <= size[0],
                    "invalid window icon sheet"
                );
                w.atlas = Some((path, size, side));
            }
            0x14 => {
                let index = a.byte()?;
                ensure!(index < 32, "invalid window option");
                let row = vm.value(a)? as u8;
                w.icons.insert(index, (row, [vm.value(a)?, vm.value(a)?]));
                if w.visible {
                    w.publish(id, h, key, !w.hidden)?;
                }
            }
            0x13 => {
                let colors = a.take(18)?;
                for (index, rgb) in colors.chunks_exact(3).enumerate() {
                    w.palette.insert(index as u8, [rgb[0], rgb[1], rgb[2], 255]);
                }
            }
            0x15 => {
                let index = a.byte()?;
                ensure!(index < 32, "invalid ISF option index");
                let area = drawing::rect(vm, a)?;
                let label = sjis(a.0.split(|b| *b == 0).next().unwrap_or_default())?;
                w.choices.insert(index, (area, label));
            }
            0x16 => {
                w.choice_count = u8::try_from(vm.value(a)?)?;
                ensure!(w.choice_count <= 32, "too many ISF choices");
                w.focus = None;
                w.style = a.byte()?;
                w.visible = true;
                w.publish(id, h, key, !w.hidden)?;
            }
            0x17 | 0x2a => {
                if op == 0x17 {
                    w.selection = None;
                    w.choice_count = 0;
                    w.choices.clear();
                    w.focus = None;
                }
                w.visible = false;
                w.publish(id, h, key, false)?;
            }
            0x18 => {
                let target = a.word()?;
                let mode = a.byte()?;
                match mode & 3 {
                    0 | 1 => {
                        w.selection = Some((target, mode));
                        if mode & 3 == 0 {
                            return Ok(Some(VmYield::BudgetExhausted));
                        }
                        w.focus = None;
                    }
                    2 => {
                        w.selection = None;
                        w.focus = None;
                        w.publish(id, h, key, w.visible && !w.hidden)?;
                    }
                    _ => vm.set(target, w.focus.map_or(-2, i32::from)),
                }
            }
            0x20 => {
                w.rect = Some(drawing::rect(vm, a)?);
                w.style = a.byte()?;
            }
            0x21 => {
                let slot = a.byte()? as usize;
                if slot == 0 {
                    w.backgrounds.clear();
                }
                while !a.0.is_empty() {
                    let mut name = a.name()?;
                    name.make_ascii_uppercase();
                    ensure!(w.backgrounds.len() < 32, "too many message-window bitmaps");
                    w.backgrounds.push(drawing::graphic(vm, &name));
                }
            }
            0x22 => {
                let asset = drawing::graphic(vm, &a.name()?);
                let [wpx, hpx] = drawing::size(id, h, &asset)?;
                ensure!(wpx >= 16 && hpx >= 16, "short ISF indicator");
                w.marker = Some((asset, wpx));
            }
            0x23 => {
                let x = vm.value(a)?;
                let y = vm.value(a)?;
                let rate = a.byte()?;
                if rate == 0 {
                    w.marker = None;
                }
                w.marker_area = Some((x, y, rate));
                if w.visible {
                    w.publish(id, h, key, true)?;
                }
            }
            0x25 => {
                let i = a.byte()?;
                w.names
                    .insert(i, sjis(a.0)?.trim_end_matches('\0').to_owned());
            }
            0x26 => w.font = vm.value(a)? as u8,
            0x27 => w.size = vm.value(a)?,
            0x28 => w.style = a.byte()?,
            0x29 => {
                w.visible = true;
                w.publish(id, h, key, true)?;
            }
            0x2b | 0x2c | 0xd6 => {
                let (text, wait) = if op == 0xd6 {
                    let index = a.byte()?;
                    ensure!(index < 32, "invalid ISF text line");
                    if index != 0 {
                        let (text, _) = message(a, vm, &w.names, meta)?;
                        w.lines.insert(index, text.replace('\n', " "));
                        return Ok(None);
                    }
                    ensure!(a.0 == [3, 17, 0], "unsupported ISF multi-line commands");
                    let lines = std::mem::take(&mut w.lines);
                    (lines.into_values().collect::<Vec<_>>().join("\n"), false)
                } else {
                    message(a, vm, &w.names, meta)?
                };
                if let Some(bg) = w.backgrounds.first() {
                    let r = w.rect.get_or_insert([0; 4]);
                    if r[2] == 0 || r[3] == 0 {
                        let [width, height] = drawing::size(id, h, bg)?;
                        r[2] = width;
                        r[3] = height;
                    }
                }
                if let Some(color) = meta.color {
                    w.palette.insert(0, color);
                }
                w.visible = true;
                w.text = text;
                self.history.push(w.text.clone());
                let max = self.history_limit.min(1 << 20) as usize;
                let mut used = 0;
                let keep = self
                    .history
                    .iter()
                    .rev()
                    .take(4096)
                    .take_while(|s| {
                        used += s.len();
                        used <= max
                    })
                    .count();
                self.history.drain(..self.history.len() - keep);
                w.publish(id, h, key, true)?;
                return Ok(Some(if wait {
                    VmYield::WaitForInput
                } else {
                    VmYield::BudgetExhausted
                }));
            }
            0xae => w.name_rect = Some(drawing::rect(vm, a)?),
            0xaf => w.text_rect = Some(drawing::rect(vm, a)?),
            0xf8 => w.style = a.byte()?,
            0xf9 => {
                let index = a.byte()?;
                w.palette.insert(index, drawing::color(a)?);
            }
            _ => bail!("unsupported window command {op:#x}"),
        }
        Ok(None)
    }
}
impl Window {
    fn publish(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        key: u8,
        show: bool,
    ) -> Result<()> {
        let base = 2000 + u32::from(key) * 2;
        let r = self.rect.unwrap_or([0, 0, 640, 480]);
        let mut t = self.text_rect.unwrap_or([0, 0, r[2], r[3]]);
        t[0] = t[0].saturating_add(r[0]);
        t[1] = t[1].saturating_add(r[1]);
        let mut ops = vec![];
        let mut next = [false; 3];
        let background = self
            .backgrounds
            .first()
            .map(|n| json!({"kind":"image","asset":n}));
        let text=(!self.text.is_empty()).then(||json!({"kind":"text","text":self.text,"font":"default","size":self.size.clamp(1,128),"color":self.palette.get(&0).copied().unwrap_or([255;4])}));
        for (n, rect, paint) in [(base, r, background), (base + 1, t, text)] {
            if let Some(paint) = paint.filter(|_| show && rect[2] > 0 && rect[3] > 0) {
                next[(n - base) as usize] = true;
                ops.push(
                    json!({"op":"put","layer":{"id":n,"order":[100,n],"rect":rect,"paint":paint}}),
                );
            } else if self.published[(n - base) as usize] {
                ops.push(json!({"op":"remove","id":n}));
            }
        }
        let mut labels = 0;
        for (&i, (area, label)) in &self.choices {
            if !show || i >= self.choice_count || i >= 32 || label.is_empty() {
                continue;
            }
            let k = 20000 + u32::from(key) * 32 + u32::from(i);
            let mut rect = *area;
            rect[0] = rect[0].saturating_add(r[0]);
            rect[1] = rect[1].saturating_add(r[1]);
            let color = self
                .palette
                .get(&u8::from(self.focus == Some(i)))
                .copied()
                .unwrap_or(if self.focus == Some(i) {
                    [255, 223, 128, 255]
                } else {
                    [255; 4]
                });
            let size = if self.size > 0 {
                self.size.min(128)
            } else {
                20
            };
            ops.push(json!({"op":"put","layer":{"id":k,"order":[103,k],"rect":rect,"paint":{"kind":"text","text":label,"font":"default","size":size,"color":color}}}));
            labels |= 1 << i;
        }
        for i in 0..32 {
            if self.shown_choices & !labels & (1 << i) != 0 {
                ops.push(json!({"op":"remove","id":20000+u32::from(key)*32+i}));
            }
        }
        self.shown_choices = labels;
        let mut icons = 0;
        if show && let Some((path, [width, height], side)) = &self.atlas {
            for (&index, &(row, [x, y])) in &self.icons {
                ensure!(index < 32, "invalid icon index");
                // 0040B620 maps resting/pressed/focused to columns 2/0/1.
                let left = if self.focus == Some(index) {
                    *side
                } else {
                    side * 2
                };
                let top = i32::from(row) * side;
                ensure!(top + side <= *height, "icon outside atlas");
                let k = 11000 + u32::from(key) * 32 + u32::from(index);
                let x = r[0].saturating_add(x).saturating_sub(left);
                let y = r[1].saturating_add(y).saturating_sub(top);
                ops.push(json!({"op":"put","layer":{"id":k,"order":[102,k],"rect":[x,y,width,height],"paint":{"kind":"image","asset":path},"source_crop":[left,top,side,side]}}));
                icons |= 1 << index;
            }
        }
        for i in 0..32 {
            if self.shown_icons & !icons & (1 << i) != 0 {
                ops.push(json!({"op":"remove","id":11000+u32::from(key)*32+i}));
            }
        }
        self.shown_icons = icons;
        let marker_id = 8000 + u32::from(key);
        if show
            && let (Some((asset, width)), Some((x, y, rate))) = (&self.marker, self.marker_area)
            && rate > 0
            && r[2] >= 16
            && r[3] >= 16
        {
            let x = r[0].saturating_add(x.clamp(0, r[2] - 16));
            let y = r[1].saturating_add(y.clamp(0, r[3] - 16));
            next[2] = true;
            ops.push(json!({"op":"put","layer":{"id":marker_id,"order":[101,marker_id],"rect":[x,y,width,16],"source_crop":[0,0,16,16],"paint":{"kind":"image","asset":asset}}}));
        } else if self.published[2] {
            ops.push(json!({"op":"remove","id":marker_id}));
        }
        if !ops.is_empty() {
            h.submit_engine(id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        self.published = next;
        Ok(())
    }
}

// The byte stream alternates commands and zero-ended text runs. In a run
// a low byte denotes a kana or punctuation code, not an ASCII character.
// The two-byte forms use Windows-31J. See 00407BED and 00407E25.
fn message(
    a: &mut Args<'_>,
    vm: &mut Machine,
    names: &BTreeMap<u8, String>,
    meta: &mut MessageInfo,
) -> Result<(String, bool)> {
    let mut text = String::new();
    let mut wait = false;
    while !a.0.is_empty() {
        match a.byte()? {
            0 | 6 => {
                if !text.is_empty() && !a.0.iter().all(|&b| b == 0) {
                    text.push('\n')
                }
            }
            1 => {
                ensure!(
                    a.byte()? == 0 && text.is_empty(),
                    "unsupported inline font mode"
                );
                meta.color = Some(drawing::color(a)?);
            }
            2 => wait = true,
            3 => text.clear(),
            4 => {
                if let Some(name) = names.get(&a.byte()?) {
                    text.push_str(name);
                    text.push('\n')
                }
            }
            5 => break,
            8 => {
                let line = vm.value(a)?;
                ensure!((0..8 * 1024 * 1024).contains(&line), "invalid message line");
                meta.line = Some(line as usize);
            }
            0x11 => {
                let key = u8::try_from(vm.value(a)?).context("invalid speaker index")?;
                let name = names.get(&key).context("undefined speaker")?;
                if !name.trim().is_empty() {
                    text.push_str(name.trim());
                    text.push('\n');
                }
            }
            0x13 => {
                ensure!(
                    meta.voice.is_none()
                        && a.0.first().is_some_and(|b| *b > 0x1f)
                        && a.0.contains(&0),
                    "unsupported message voice operand"
                );
                meta.voice = Some(a.name()?);
            }
            10 => {
                let n = vm.get(a.word()?);
                let _style = a.byte()?;
                let width = usize::from(a.byte()?).min(16);
                text.push_str(&format!("{n:width$}"));
            }
            255 => text.push_str(&run(a)?),
            code => bail!("unsupported GDL message control {code:#x}"),
        }
    }
    Ok((text, wait))
}

pub fn run(a: &mut Args<'_>) -> Result<String> {
    const SYMBOLS: &str = "　　、。・？！（）「」０１２３４５６７８９";
    const HIRA: &str = "あいうえおかがきぎくぐ　げこごさざしじすずせぜそぞただちぢっつづてでとどなにぬねのはばひびふぶへべほぼまみむめもゃやゅゆょよらりるれろわをん";
    const KATA: &str = "アイウエオカキクケコサシスセソタチッツテトナニけネノハヒフヘホマミムメモヤ";
    let mut text = String::new();
    loop {
        let c = a.byte()?;
        match c {
            0 => break,
            0x20 => continue,
            0x81..=0xff => text.push_str(&sjis(&[c, a.byte()?])?),
            _ => {
                let ch = match c {
                    0..=0x14 => SYMBOLS.chars().nth(c as usize),
                    0x15..=0x5a => HIRA.chars().nth(usize::from(c - 0x15)),
                    _ => KATA.chars().nth(usize::from(c - 0x5b)),
                }
                .context("invalid GDL text symbol")?;
                text.push(ch)
            }
        }
    }
    Ok(text)
}
