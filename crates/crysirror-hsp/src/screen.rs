// SPDX-License-Identifier: MPL-2.0
//! Map HSP's active drawing state to shared ordered layer operations.
use super::*;
mod controls;
pub use controls::{Event, Kind};
#[derive(Serialize, Deserialize)]
pub struct Screen {
    #[serde(default)]
    image: Option<String>,
    pub size: [i32; 2],
    pos: [i32; 2],
    rgb: [u8; 4],
    font: i32,
    #[serde(default)]
    stock_width: i32,
    style: i32,
    #[serde(default = "default_effect")]
    effect_size: i32,
    dish: bool,
    clear_color: Option<i32>,
    content_bytes: usize,
    pub object: [i32; 3],
    last: [i32; 2],
    pub(super) controls: controls::Controls,
    count: u32,
    published: u32,
    pub redraw: bool,
    #[serde(skip)]
    pending: Vec<Value>,
    #[serde(skip)]
    dirty: bool,
    #[serde(skip)]
    reset: bool,
}
fn default_effect() -> i32 {
    1
}
impl Screen {
    pub fn new(size: [i32; 2]) -> Self {
        Self {
            image: None,
            size,
            pos: [0; 2],
            rgb: [0, 0, 0, 255],
            font: 18,
            stock_width: 0,
            style: 0,
            effect_size: 1,
            dish: false,
            clear_color: Some(0),
            content_bytes: 0,
            object: [64, 24, 0],
            last: [0; 2],
            controls: Default::default(),
            count: 0,
            published: 0,
            redraw: true,
            pending: vec![],
            dirty: false,
            reset: false,
        }
    }
    pub fn info(&self, id: i32, f: InputFrame) -> Result<i32> {
        Ok(match id {
            0 => f.pointer_x,
            1 => f.pointer_y,
            2 | 3 | 8 | 9 | 19 => 0,
            10 | 12 | 26 => self.size[0],
            11 | 13 | 27 => self.size[1],
            14 | 15 => self.last[id as usize - 14],
            16..=18 => self.rgb[id as usize - 16] as i32,
            22 | 23 => self.pos[id as usize - 22],
            _ => bail!("unsupported ginfo({id})"),
        })
    }
    pub(super) fn layer(&mut self, rect: [i32; 4], paint: Value) -> Result<()> {
        ensure!(
            self.count < 2048 && self.pending.len() < 4096,
            "HSP layer limit"
        );
        ensure!(
            rect.iter().all(|x| (-65536..=65536).contains(x)) && rect[2] > 0 && rect[3] > 0,
            "bad HSP draw bounds"
        );
        self.content_bytes = self
            .content_bytes
            .saturating_add(serde_json::to_vec(&paint)?.len());
        ensure!(self.content_bytes <= 8 << 20, "HSP drawing byte limit");
        self.image = None;
        self.count += 1;
        let id = self.count;
        self.pending
            .push(json!({"op":"put","layer":{"id":id,"rect":rect,"order":[id,0],"paint":paint}}));
        self.dirty = true;
        Ok(())
    }
    pub fn initialize(&mut self, dish: bool) -> Result<()> {
        self.dish = dish;
        self.clear(if dish { 4 } else { 0 })?;
        if dish {
            self.rgb = [255; 4];
        }
        Ok(())
    }
    pub fn clear(&mut self, n: i32) -> Result<()> {
        let c = match n {
            0 => 255,
            1 => 192,
            2 => 128,
            3 => 64,
            4 => 0,
            _ => bail!("unsupported cls palette {n}"),
        };
        let old = self.published;
        let redraw = self.redraw;
        let had_controls = !self.controls.empty();
        let dish = self.dish;
        *self = Self::new(self.size);
        self.controls.dirty = had_controls;
        self.dish = dish;
        if dish {
            self.controls.bg = [0, 0, 0, 255];
        }
        self.redraw = redraw;
        self.published = old;
        self.reset = true;
        self.layer(
            [0, 0, self.size[0], self.size[1]],
            json!({"kind":"solid","color":[c,c,c,255]}),
        )
    }
    pub fn valid(&self, size: [i32; 2]) -> bool {
        self.size == size
            && self.published <= 2048
            && self.count == self.published
            && (1..=256).contains(&self.font)
            && (0..=256).contains(&self.stock_width)
            && (0..=64).contains(&self.effect_size)
            && self.controls.valid()
    }
    pub fn busy(&self) -> bool {
        self.dirty || self.controls.dirty
    }
    pub fn draw(&mut self, k: i32, v: &[V], _root: &str) -> Result<()> {
        let a = |i, d| arg(v, i, d);
        let [x, y] = self.pos;
        let [w, h] = self.size;
        match k {
            0x0c => self.layer(
                [a(0, x), a(1, y), 1, 1],
                json!({"kind":"solid","color":self.rgb}),
            )?,
            0x0e if !self.dish => {
                let color = crysirror_win32::user32::metrics::sys_color(a(0, 0) as u32);
                let [r, g, b, _] = color.to_le_bytes();
                self.rgb = [r, g, b, 255];
            }
            0x0f => {
                let text = string(v, 0)?;
                let mode = a(1, 0);
                ensure!(
                    mode & !(if self.dish { 31 } else { 1 }) == 0,
                    "unsupported mes style {mode}"
                );
                if mode & 6 != 0 && self.effect_size > 0 {
                    let color = self.rgb;
                    self.rgb = self.controls.bg;
                    let size = self.effect_size;
                    let light = mode & 8 != 0 || size == 1;
                    let mut draw = |dx: i32, dy: i32| -> Result<()> {
                        self.pos = [x.saturating_add(dx), y.saturating_add(dy)];
                        self.draw(0x0f, &v[..1], _root)
                    };
                    if mode & 2 != 0 {
                        if light {
                            draw(size, size)?
                        } else {
                            for j in 0..size {
                                draw(j, size - j)?;
                                draw(size - j, -j)?;
                            }
                        }
                    }
                    if mode & 4 != 0 {
                        for j in 0..if light { 1 } else { size } {
                            draw(-j, j - size)?;
                            draw(j - size, j)?;
                            draw(j, size - j)?;
                            draw(size - j, -j)?;
                        }
                    }
                    self.rgb = color;
                    self.pos = [x, y];
                }
                let mut top = y;
                let mut width = 0;
                for row in text.split('\n') {
                    let row = row.trim_end_matches('\r');
                    width = 0;
                    let mut glyphs = Vec::new();
                    let position_glyphs = self.style != 0 || self.stock_width != 0;
                    for c in row.chars() {
                        if position_glyphs {
                            ensure!(glyphs.len() < 4096, "HSP text run limit");
                            glyphs.push(json!({"character":c,"color":self.rgb,"baseline":[width,self.font],"style":{"bold":self.style&1!=0,"italic":self.style&2!=0,"underline":self.style&4!=0,"strikeout":self.style&8!=0}}));
                        }
                        width += if c.is_ascii() && self.stock_width > 0 {
                            self.stock_width
                        } else if c.is_ascii() {
                            (self.font + 1) / 2
                        } else {
                            self.font
                        };
                    }
                    if !row.is_empty() {
                        let paint = if position_glyphs {
                            json!({"kind":"glyph_run","font":"default","size":self.font,"glyphs":glyphs})
                        } else {
                            json!({"kind":"text","text":row,"font":"default","size":self.font,"color":self.rgb})
                        };
                        self.layer([x, top, w, self.font + 6], paint)?;
                    }
                    top = top.saturating_add(self.font);
                }
                self.last = [width, top.saturating_sub(y)];
                if mode & 1 == 0 {
                    self.pos[1] = top
                } else {
                    self.pos[0] = x.saturating_add(width)
                }
            }
            0x11 => self.pos = [a(0, x), a(1, y)],
            0x13 => self.clear(a(0, 0))?,
            0x14 => {
                // The host rasterizer already uses grayscale coverage for
                // antialiased text. The other bits select glyph decorations.
                let allowed = if self.dish { 3 } else { 31 };
                ensure!(a(2, 0) & !allowed == 0, "unsupported font style");
                self.effect_size = a(3, 1).max(0);
                ensure!(self.effect_size <= 64, "font effect size limit");
                self.style = a(2, 0);
                self.font = a(1, 12).clamp(1, 256);
                self.stock_width = 0;
            }
            0x15 if !self.dish => {
                use crysirror_win32::gdi::{Gdi, Object};
                // Keep metrics in VM state. Stock object handles only
                // exist during selection and never enter a saved screen.
                let gdi = Gdi::default();
                let index = a(0, 0) as u32;
                match gdi.stock(index).ok().and_then(|handle| gdi.get(handle)) {
                    Some(Object::Font(font)) => {
                        self.font = font.height.abs().max(1);
                        self.stock_width = font.width.abs();
                        self.style =
                            i32::from(font.weight >= 700) | (i32::from(font.italic != 0) << 1);
                    }
                    Some(_) if index != 0 => bail!("stock object is not a font"),
                    _ => {
                        // HSP's default and unknown stock indices select FixedSys 14.
                        self.font = 14;
                        self.stock_width = 0;
                        self.style = 0;
                    }
                }
            }
            0x16 => self.object = [a(0, 64), a(1, 24), a(2, 0)],
            0x18 => self.rgb = [a(0, 0) as u8, a(1, 0) as u8, a(2, 0) as u8, 255],
            0x1b => {
                ensure!(
                    v.len() <= 1 && (0..=1).contains(&a(0, 1)),
                    "unsupported partial redraw"
                );
                self.redraw = a(0, 1) != 0;
                if self.dish
                    && !self.redraw
                    && let Some(c) = self.clear_color
                {
                    self.pending.clear();
                    self.reset = true;
                    self.count = 0;
                    self.content_bytes = 0;
                    self.layer(
                        [0, 0, w, h],
                        json!({"kind":"solid","color":[(c>>16)&255,(c>>8)&255,c&255,255]}),
                    )?;
                }
            }
            0x2f => {
                let (x0, y0, x1, y1) = (a(2, x), a(3, y), a(0, 0), a(1, 0));
                let dx = x1 as f32 - x0 as f32;
                let dy = y1 as f32 - y0 as f32;
                self.layer(
                    [x0, y0, dx.hypot(dy).round().max(1.) as i32, 1],
                    json!({"kind":"solid","color":self.rgb}),
                )?;
                self.pending.last_mut().unwrap()["layer"]["transform"] =
                    json!({"rotate":dy.atan2(dx),"pivot_x":0.,"pivot_y":0.});
                self.pos = [x1, y1];
            }
            0x31 => {
                let x1 = a(0, 0);
                let y1 = a(1, 0);
                let x2 = a(2, w - 1);
                let y2 = a(3, h - 1);
                let rect = [
                    x1.min(x2),
                    y1.min(y2),
                    x1.abs_diff(x2).saturating_add(1) as i32,
                    y1.abs_diff(y2).saturating_add(1) as i32,
                ];
                self.layer(rect, json!({"kind":"solid","color":self.rgb}))?;
            }
            0x4e => {
                let c = a(0, 0);
                let rgb = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255];
                if a(1, 0) == 1 {
                    self.controls.bg = rgb
                } else {
                    self.rgb = rgb
                }
            }
            _ => bail!("unsupported HSP external command 0x{k:x}"),
        }
        Ok(())
    }
}

mod windows;
pub use windows::Windows;
