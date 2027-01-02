// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_core::service::{InputFrame, buttons as b};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Ruby {
    pub text: String,
    pub size: i32,
    pub font: Option<String>,
    pub shift: i32,
    pub legacy: bool,
}
pub(crate) fn cell_width(c: char, size: i32) -> i32 {
    if c.is_ascii() || ('\u{ff61}'..='\u{ff9f}').contains(&c) {
        size / 2
    } else {
        size
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Run {
    #[serde(default)]
    pub ruby: Option<Ruby>,
    #[serde(default)]
    pub ticks_before: usize,
    #[serde(default)]
    pub style: RunStyle,
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub bold: bool,
    pub text: String,
    pub at: [i32; 2],
    pub size: i32,
    pub color: [u8; 4],
    pub visible: usize,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct RunStyle {
    #[serde(default)]
    pub(crate) surface: bool,
    #[serde(default)]
    pub(crate) fade_ms: u32,
    #[serde(default)]
    pub(crate) fade_clock: Option<(u32, u32)>,
    #[serde(default, rename = "translate_x")]
    pub(crate) advance_offset: i32,
    #[serde(default)]
    pub(crate) vertical: bool,
    #[serde(default)]
    pub(crate) padding: [i32; 4],
    pub(crate) mode: i32,
    pub(crate) offset: [i32; 2],
    pub(crate) color: [u8; 4],
}
impl RunStyle {
    pub(crate) fn new(mode: i32, offset: [i32; 2], effect: u32) -> Self {
        let [_, r, g, b] = effect.to_be_bytes();
        Self {
            surface: false,
            fade_ms: 0,
            fade_clock: None,
            advance_offset: 0,
            vertical: false,
            padding: [0; 4],
            mode,
            offset,
            color: [r, g, b, 255],
        }
    }
    fn decorate(&self, glyph: &mut Value, bold: bool) {
        match self.mode {
            1 => {
                let delta = self.offset.map(|v| v.clamp(-1024, 1024));
                glyph["style"] = json!({"bold":bold,"shadow":{"offset":delta,"color":self.color}});
            }
            3 => {
                // The renderer supports a circular coverage mask. A
                // nonuniform ellipse still needs separate X and Y radii.
                let radius = self
                    .offset
                    .map(i32::unsigned_abs)
                    .into_iter()
                    .max()
                    .unwrap()
                    .min(16);
                if radius != 0 {
                    glyph["style"] = json!({"bold":bold,"outline":{"radius":radius,"color":self.color,"kernel":"disk"}});
                }
            }
            _ => {}
        }
    }
}
fn age_private(c: char) -> bool {
    ('\u{e000}'..='\u{e757}').contains(&c)
}
impl Run {
    pub(crate) fn bytes(&self) -> usize {
        self.text.len() + self.ruby.as_ref().map_or(0, |r| r.text.len())
    }
    pub(crate) fn ticks(&self) -> usize {
        self.text.chars().count()
            + self
                .ruby
                .as_ref()
                .filter(|r| r.legacy)
                .map_or(0, |r| r.text.chars().take(2).count())
    }
    // Per-glyph tints share the run's reveal clock. It continues ticking
    // after the final character is published, including at an input wait.
    fn fade_glyphs(&self, glyphs: &mut [Value]) {
        let Some((elapsed, step)) = self.style.fade_clock else {
            return;
        };
        if self.style.fade_ms == 0 {
            return;
        }
        let ticks = self.ticks();
        for (i, glyph) in glyphs.iter_mut().enumerate() {
            let tick = self.ticks_before.saturating_add((i + 1).min(ticks));
            let start = (tick as u64).saturating_mul(u64::from(step));
            let age = u64::from(elapsed).saturating_sub(start);
            let opacity = (age * 255 / u64::from(self.style.fade_ms)).min(255);
            let mut color = self.color;
            color[3] = (u64::from(color[3]) * opacity / 255) as u8;
            glyph["color"] = json!(color);
            for effect in ["shadow", "outline"] {
                if let Some(alpha) = glyph["style"][effect]["color"][3].as_u64() {
                    glyph["style"][effect]["color"][3] = json!(alpha * opacity / 255);
                }
            }
        }
    }
    fn annotation(&self) -> Option<(&Ruby, usize)> {
        let r = self.ruby.as_ref()?;
        let n = self.text.chars().count();
        if self.visible < n {
            return None;
        }
        let visible = if r.legacy && self.visible - n < 2 {
            self.visible - n
        } else {
            r.text.chars().count()
        };
        (visible > 0).then_some((r, visible))
    }
    fn annotate(&self, glyphs: &mut Vec<Value>, width: i32) {
        let Some((r, count)) = self.annotation() else {
            return;
        };
        let units = r.text.chars().map(|c| cell_width(c, 2)).sum::<i32>();
        let difference = width - r.text.chars().map(|c| cell_width(c, r.size)).sum::<i32>();
        let gaps = if r.legacy {
            units / 2 + 1
        } else {
            (units + 3) / 2
        };
        let gap = difference.max(0) / gaps;
        let mut x = difference.min(0) / 2 + gap;
        for c in r.text.chars().take(count) {
            let ch = if c.is_control() { ' ' } else { c };
            glyphs.push(json!({"character":ch,"baseline":[x,r.shift],"size":r.size,
                "font":r.font.as_deref().unwrap_or("default"),"bold":false}));
            x += cell_width(ch, r.size)
                + if !r.legacy && cell_width(ch, 2) == 1 {
                    gap / 2
                } else {
                    gap
                };
        }
    }
    pub(crate) fn valid(&self) -> bool {
        self.at.iter().all(|x| x.abs_diff(0) <= 100_000_000)
            && (1..=512).contains(&self.size)
            && self.bytes() <= 65536
            && self.ticks_before <= 65536
            && self
                .ruby
                .as_ref()
                .is_none_or(|r| (1..=512).contains(&r.size) && r.shift.abs_diff(0) <= 1024)
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Layout {
    pub rect: [i32; 4],
    pub reset: [i32; 2],
    pub cursor: [i32; 2],
    pub runs: Vec<Run>,
    // A history redraw replaces the published prefix only. The live runs,
    // including their reveal positions, are still needed on the next append.
    #[serde(default)]
    pub redraw: Option<(usize, Vec<Run>)>,
}
impl Layout {
    pub(crate) fn next_line(&self, at: [i32; 2], pitch: i32, vertical: bool) -> [i32; 2] {
        if vertical {
            [at[0].saturating_sub(pitch), self.reset[1]]
        } else {
            [self.reset[0], at[1].saturating_add(pitch)]
        }
    }
    pub(crate) fn clear_text(&mut self) {
        self.runs.clear();
        self.redraw = None;
    }
    pub(crate) fn published(&self) -> impl Iterator<Item = &Run> {
        let (skip, prefix) = self
            .redraw
            .as_ref()
            .map_or((0, &[][..]), |(n, runs)| (*n, runs.as_slice()));
        prefix.iter().chain(self.runs.iter().skip(skip))
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Sprite {
    pub pose: [i32; 5],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solid: Option<[u8; 3]>,
    from: [i32; 5],
    to: [i32; 5],
    elapsed: u32,
    pub duration: u32,
    pub centered: bool,
    #[serde(default)]
    pub scale_anchor: [Option<i32>; 2],
    #[serde(default)]
    pub rotate_anchor: [Option<i32>; 2],
    #[serde(default)]
    pub angle: i32,
    #[serde(default)]
    angles: [i32; 2],
    #[serde(default)]
    pub size: Option<[i32; 2]>,
    #[serde(default)]
    pub crop: Option<[i32; 4]>,
}
impl Sprite {
    fn valid(v: [i32; 5]) -> bool {
        v[0].unsigned_abs() <= 65536
            && v[1].unsigned_abs() <= 65536
            && (1..=16000).contains(&v[2])
            && (1..=16000).contains(&v[3])
            && (0..=256).contains(&v[4])
    }
    pub fn animate(&mut self, to: [i32; 5], ms: u32) -> Result<()> {
        ensure!(Self::valid(to), "invalid sprite transform");
        self.angles = [self.angle; 2];
        self.from = self.pose;
        self.to = to;
        self.duration = ms;
        self.elapsed = 0;
        if ms == 0 {
            self.pose = to;
        }
        Ok(())
    }
    pub fn turn(&mut self, degrees: i32) {
        self.angles = [self.angle, degrees];
        if self.duration == 0 {
            self.angle = degrees;
        }
    }
    fn advance(&mut self, dt: u32) {
        self.elapsed = self.elapsed.saturating_add(dt).min(self.duration);
        let [a, b] = self.angles.map(i128::from);
        self.angle = (a + (b - a) * i128::from(self.elapsed) / i128::from(self.duration)) as i32;
        for i in 0..5 {
            self.pose[i] = self.from[i]
                + ((self.to[i] as i64 - self.from[i] as i64) * self.elapsed as i64
                    / self.duration as i64) as i32;
        }
        if self.elapsed == self.duration {
            self.duration = 0;
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Scene {
    #[serde(default)]
    pub image_offset: [i32; 2],
    #[serde(default)]
    pub shake_targets: std::collections::BTreeSet<i32>,
    #[serde(default)]
    pub show_box: bool,
    #[serde(default)]
    transition: Option<(i32, Layers)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    neko_transition_fps: Option<u32>,
    // Only meaningful relative to the player's last submitted layer set.
    #[serde(skip)]
    pub(crate) neko_removed_before_capture: std::collections::BTreeSet<u32>,
    #[serde(default)]
    pub backdrop: Option<[u8; 4]>,
    pub speaker: String,
    pub message: String,
    #[serde(default)]
    pub ranges: BTreeMap<u32, [u32; 2]>,
    pub layouts: BTreeMap<u32, Layout>,
    #[serde(skip)]
    pub extended_face: Option<String>,
    #[serde(default)]
    pub sprites: BTreeMap<i32, Sprite>,
    #[serde(default)]
    pub skippable: bool,
    #[serde(default)]
    fade: u32,
    #[serde(default)]
    pub mask: Option<String>,
    #[serde(default)]
    fade_duration: u32,
    pub pictures: BTreeMap<i32, String>,
    pub choices: Vec<(String, u32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pj_choice_size: Option<[i32; 2]>,
    pub selected: usize,
    pub choosing: bool,
    pub waiting: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pj_timeout: Option<u32>,
    pub delay: u32,
    pub glyph_ms: u32,
    pub revealing: Option<(u32, u32)>,
    #[serde(skip)]
    pub dirty: bool,
}
pub(crate) type Layers = BTreeMap<u32, Value>;

impl Scene {
    pub fn set_sprite(&mut self, slot: i32, x: i32, y: i32) {
        let pose = [x, y, 1000, 1000, 256];
        self.sprites.insert(
            slot,
            Sprite {
                pose,
                solid: None,
                from: pose,
                to: pose,
                elapsed: 0,
                duration: 0,
                centered: false,
                scale_anchor: [Some(0); 2],
                rotate_anchor: [Some(0); 2],
                angle: 0,
                angles: [0; 2],
                size: None,
                crop: None,
            },
        );
    }
    pub fn remove(&mut self, slot: i32) {
        self.sprites.remove(&slot);
        self.pictures.remove(&slot);
        self.dirty = true;
    }
    // PJADV also uses 20 and 21, for unrelated slides. Keep their save
    // representation intact and tag only the ADVScript2 screen modes.
    const NEKO_SCREEN: i32 = 0x4e00_0000;
    pub(crate) fn neko_paired(mode: i32) -> bool {
        matches!(mode, 1..=5 | 7 | 9 | 11..=53)
    }
    pub(crate) fn neko_outgoing(mode: i32) -> bool {
        matches!(mode, 1 | 3..=5 | 12 | 15 | 20 | 21 | 24 | 25 | 28..=31 | 34 | 35)
    }
    // 4AA63A / 4DE4CB truncate the duration to whole script frames.
    // Keep the shared delay on the host millisecond clock, including at
    // frame rates which do not divide 1000.
    pub(crate) fn neko_duration(&mut self, ms: u32, fps: Option<u32>) -> Result<u32> {
        let Some(fps) = fps else {
            self.neko_transition_fps = None;
            return Ok(ms);
        };
        ensure!((1..=1000).contains(&fps), "invalid Neko transition FPS");
        let product = ms
            .checked_mul(fps)
            .filter(|&v| v <= i32::MAX as u32)
            .context("Neko transition duration overflow")?;
        let frames = product / 1000;
        self.neko_transition_fps = (frames != 0).then_some(fps);
        Ok((frames * 1000).div_ceil(fps))
    }
    pub(crate) fn neko_transition(&mut self, kind: i32, ms: u32, shown: &Layers) {
        if ms == 0 {
            self.neko_transition_fps = None;
        }
        self.transition(
            if matches!(kind, 1..=53) {
                Self::NEKO_SCREEN | kind
            } else {
                kind
            },
            ms,
            shown,
        );
        if let Some((_, old)) = &mut self.transition {
            for key in &self.neko_removed_before_capture {
                old.remove(key);
            }
        }
        self.neko_removed_before_capture.clear();
    }
    // Only the incoming plane runs the live layer generators. The outgoing
    // plane already contains the last resolved sprites and meshes.
    pub(crate) fn neko_incoming_behind(&self) -> Option<bool> {
        match self.neko_screen_phase() {
            Some((mode, _)) if Self::neko_paired(mode) => Some(Self::neko_outgoing(mode)),
            Some((_, step)) if step < 512 => None,
            _ => Some(false),
        }
    }
    pub(crate) fn neko_screen_phase(&self) -> Option<(i32, u32)> {
        let &(kind, _) = self.transition.as_ref()?;
        let kind = match kind {
            54 | 55 => kind,
            _ if matches!(kind ^ Self::NEKO_SCREEN, 1..=53) => kind ^ Self::NEKO_SCREEN,
            _ => return None,
        };
        let ticks = |ms: u32| {
            self.neko_transition_fps
                .map_or(u64::from(ms), |fps| u64::from(ms) * u64::from(fps) / 1000)
        };
        let step = ticks(self.fade_duration - self.fade) * 1024 / ticks(self.fade_duration).max(1);
        Some((kind, step as u32))
    }
    pub fn transition(&mut self, kind: i32, ms: u32, shown: &Layers) {
        self.reveal(ms);
        if ms != 0 {
            let old = shown
                .range(100001..=165537)
                .map(|(&k, v)| (k, v.clone()))
                .collect();
            self.transition = Some((kind, old));
        }
    }
    pub fn reveal(&mut self, ms: u32) {
        self.transition = None;
        self.mask = None;
        self.fade_duration = ms;
        self.fade = ms;
        self.delay = ms;
        self.skippable = false;
        self.dirty = true;
    }
    pub fn animate(&mut self, dt: u32) {
        if self.fade > 0 {
            self.fade = self.fade.saturating_sub(dt);
            if self.fade == 0 {
                self.neko_transition_fps = None;
                self.transition = None;
            }
            self.dirty = true;
        }
        for run in self.layouts.values_mut().flat_map(|l| &mut l.runs) {
            if let Some((elapsed, step)) = run.style.fade_clock {
                let elapsed = elapsed.saturating_add(dt);
                let end = (run.ticks_before.saturating_add(run.ticks()) as u32)
                    .saturating_mul(step)
                    .saturating_add(run.style.fade_ms);
                run.style.fade_clock = (elapsed < end).then_some((elapsed, step));
                self.dirty = true;
            }
        }
        for sp in self.sprites.values_mut() {
            if sp.duration > 0 {
                sp.advance(dt);
                self.dirty = true;
            }
        }
    }
    pub fn say(&mut self, name: String, text: String, continued: bool, wait: bool) -> Result<()> {
        if !continued {
            self.message.clear();
        }
        if !continued || !name.is_empty() {
            self.speaker = name;
        }
        ensure!(self.message.len() + text.len() <= 65536, "message too long");
        self.message.push_str(&text);
        self.waiting = wait;
        self.pj_timeout = None;
        self.dirty = true;
        Ok(())
    }
    pub(crate) const LYRS_CHOICES: usize = 254;

    // Preserve IDs of the original twelve buttons. A contiguous extension
    // would overwrite the first layout run (ID 2000) at choice index 200.
    pub(crate) fn choice_layer(i: usize) -> u32 {
        if i < 12 {
            1600 + 2 * i as u32
        } else {
            50_000 + 2 * (i - 12) as u32
        }
    }
    pub(crate) fn choice_label(id: u32) -> bool {
        id % 2 == 1
            && ((1601..1625).contains(&id)
                || (50_001..Self::choice_layer(Self::LYRS_CHOICES)).contains(&id))
    }
    pub fn choose(&mut self) -> Result<()> {
        self.start_choices(None)
    }
    pub(crate) fn choose_lyrs(&mut self, size: [i32; 2]) -> Result<()> {
        ensure!(
            Self::valid_choice_size(size),
            "invalid PJADV choice template size"
        );
        self.start_choices(Some(size))
    }
    fn valid_choice_size([w, h]: [i32; 2]) -> bool {
        (1..=16384).contains(&w) && (19..=16384).contains(&h)
    }
    fn start_choices(&mut self, size: Option<[i32; 2]>) -> Result<()> {
        let limit = if size.is_some() {
            Self::LYRS_CHOICES
        } else {
            12
        };
        ensure!(
            (1..=limit).contains(&self.choices.len()),
            "unsupported number of choices"
        );
        self.pj_choice_size = size;
        self.selected = 0;
        self.choosing = true;
        self.dirty = true;
        Ok(())
    }
    pub(crate) fn row(&self, canvas: [u32; 2], i: usize) -> [i32; 4] {
        let mut rect = self.draw_row(canvas, i);
        // 426465 trims only the hit target, after positioning both
        // background images and the text object at their full height.
        if self.pj_choice_size.is_some() {
            rect[1] += 9;
            rect[3] -= 18;
        }
        rect
    }
    fn draw_row(&self, [w, h]: [u32; 2], i: usize) -> [i32; 4] {
        if let Some([width, height]) = self.pj_choice_size {
            // 422AA9 sets a 1280-wide choice area. 4263D0 and
            // 426488 use a fixed baseline and pitch, even for large lists.
            return [(1280 - width) / 2, 206 + i as i32 * 48, width, height];
        }
        let height = (h as i32 / (self.choices.len() as i32 + 2)).min(44);
        [
            w as i32 / 8,
            (h as i32 - height * self.choices.len() as i32) / 2 + height * i as i32,
            w as i32 * 3 / 4,
            height - 2,
        ]
    }
    // Return false while blocked. A press releases at most one wait.
    pub fn resume(
        &mut self,
        dt: u32,
        frame: &InputFrame,
        keys: u64,
        canvas: [u32; 2],
        pc: &mut u32,
    ) -> Result<bool> {
        let press = keys & (b::ENTER | b::SPACE | b::MOUSE_LEFT) != 0;
        if let Some((slot, elapsed)) = self.revealing {
            let runs = &mut self
                .layouts
                .get_mut(&slot)
                .context("missing text layout")?
                .runs;
            let last = runs.last().context("missing text run")?;
            let total = last.ticks_before.saturating_add(last.ticks());
            let elapsed = elapsed.saturating_add(dt);
            let count = if press {
                total
            } else {
                (elapsed / self.glyph_ms.max(1)) as usize
            };
            for run in runs.iter_mut().rev() {
                let n = count.saturating_sub(run.ticks_before).min(run.ticks());
                self.dirty |= run.visible != n;
                if press {
                    run.style.fade_clock = None;
                } else if n > run.visible && run.style.fade_ms != 0 {
                    run.style.fade_clock = Some((elapsed, self.glyph_ms.max(1)));
                }
                run.visible = n;
                if run.ticks_before == 0 {
                    break;
                }
            }
            self.revealing = (count < total).then_some((slot, elapsed));
            return Ok(self.revealing.is_none());
        }
        if self.delay != 0 && self.skippable && press {
            self.delay = 0;
        }
        self.delay = self.delay.saturating_sub(dt);
        if self.delay == 0 {
            self.skippable = false;
        }
        if self.delay != 0 {
            return Ok(false);
        }
        if self.choosing {
            let n = self.choices.len();
            ensure!(n > 0 && self.selected < n, "invalid selection");
            if keys & b::UP != 0 {
                self.selected = (self.selected + n - 1) % n;
                self.dirty = true
            }
            if keys & b::DOWN != 0 {
                self.selected = (self.selected + 1) % n;
                self.dirty = true
            }
            if keys & b::MOUSE_LEFT != 0 {
                let Some(hit) = (0..n).find(|&i| {
                    let [x, y, w, h] = self.row(canvas, i);
                    (x..x + w).contains(&frame.pointer_x) && (y..y + h).contains(&frame.pointer_y)
                }) else {
                    return Ok(false);
                };
                self.selected = hit;
            }
            if !press {
                return Ok(false);
            }
            *pc = self.choices[self.selected].1;
            self.choices.clear();
            self.pj_choice_size = None;
            self.choosing = false;
            self.dirty = true;
        }
        if self.waiting && !press {
            let Some(left) = &mut self.pj_timeout else {
                return Ok(false);
            };
            // LYRSADV 419751: elapsed == limit is still a wait.
            if dt <= *left {
                *left -= dt;
                return Ok(false);
            }
        }
        self.pj_timeout = None;
        self.waiting = false;
        Ok(true)
    }
    pub fn blocked(&self) -> bool {
        self.choosing || self.waiting || self.delay != 0 || self.revealing.is_some()
    }
    pub fn layers(&self, canvas: [u32; 2]) -> Layers {
        let [w, h] = canvas.map(|v| v as i32);
        let mut out = Layers::new();
        let mut add = |id: u32, z: i32, rect: [i32; 4], paint: Value| {
            out.insert(
                id,
                json!({"id":id,"order":[z,id],"rect":rect,"paint":paint}),
            );
        };
        let text = |s: &str, size: i32, color: [u8; 4]| json!({"kind":"text","text":s,"size":size,"font":"default","color":color});
        let solid = |color: [u8; 4]| json!({"kind":"solid","color":color});
        let white = [255; 4];
        if let Some(color) = self.backdrop {
            add(89999, -2, [0, 0, w, h], solid(color));
        }
        let sources =
            self.pictures
                .iter()
                .map(|(&k, p)| (k, Some(p)))
                .chain(self.sprites.iter().filter_map(|(&k, sp)| {
                    (sp.solid.is_some() && !self.pictures.contains_key(&k)).then_some((k, None))
                }));
        for (slot, path) in sources {
            let mut rect = [0, 0, w, h];
            let mut alpha = 255;
            if let Some(sp) = self.sprites.get(&slot) {
                let [x, y, sx, sy, a] = sp.pose;
                let [nw, nh] = sp
                    .crop
                    .map(|[_, _, w, h]| [w, h])
                    .or(sp.size)
                    .unwrap_or([w, h]);
                let (rw, rh) = (
                    nw.clamp(1, 16384) * sx / 1000,
                    nh.clamp(1, 16384) * sy / 1000,
                );
                rect = [
                    x + if sp.centered { (w - rw) / 2 } else { 0 },
                    y + if sp.centered { (h - rh) / 2 } else { 0 },
                    rw.max(1),
                    rh.max(1),
                ];
                for i in 0..2 {
                    let dimension = [nw, nh][i];
                    let anchor = sp.scale_anchor[i].unwrap_or(dimension / 2);
                    let shift = i64::from(anchor) * (1000 - i64::from([sx, sy][i])) / 1000;
                    rect[i] = rect[i]
                        .saturating_add(shift.clamp(i32::MIN as i64, i32::MAX as i64) as i32);
                }
                alpha = a.min(255);
            }
            if self.shake_targets.is_empty() || self.shake_targets.contains(&slot) {
                rect[0] = rect[0].saturating_add(self.image_offset[0]);
                rect[1] = rect[1].saturating_add(self.image_offset[1]);
            }
            add(
                100000 + (slot + 2) as u32,
                slot,
                rect,
                if let Some(path) = path {
                    json!({"kind":"image","asset":path,"tint":[255,255,255,alpha]})
                } else {
                    let [r, g, b] = self.sprites[&slot].solid.unwrap();
                    solid([r, g, b, alpha as u8])
                },
            );
        }
        if self.fade > 0 && self.mask.is_none() && self.transition.is_none() {
            add(
                90000,
                70000,
                [0, 0, w, h],
                solid([
                    0,
                    0,
                    0,
                    (255 * self.fade as u64 / self.fade_duration.max(1) as u64) as u8,
                ]),
            );
        }
        let mut columns = Vec::new();
        let mut id = 2000;
        for (&slot, layout) in &self.layouts {
            let mut retained = self.ranges.get(&slot).copied();
            let [x, y, width, height] = layout.rect;
            for run in layout.published() {
                if run.style.surface {
                    continue;
                }
                let vertical = run.style.vertical;
                let axis = usize::from(vertical);
                let mut offset = run.at;
                offset[axis] = offset[axis]
                    .saturating_add(run.style.advance_offset.clamp(-100_000_000, 100_000_000));
                let [dx, dy] = offset;
                let part: String = run.text.chars().take(run.visible).collect();
                if !part.is_empty() && dx < width && dy < height {
                    let handle = if let Some([next, left]) = &mut retained {
                        if *left == 0 {
                            break;
                        }
                        let key = *next;
                        let used = ((part.chars().count() + run.annotation().map_or(0, |(_, n)| n))
                            as u32)
                            .min(*left);
                        *left -= used;
                        *next = next.saturating_add(used);
                        key
                    } else {
                        id
                    };
                    let [left, right, top, bottom] =
                        run.style.padding.map(|v| v.clamp(-16384, 16384));
                    let mut paint = text(&part, run.size, run.color);
                    if vertical
                        || run.bold
                        || run.style.fade_ms != 0
                        || run.style.padding != [0; 4]
                        || run.ruby.is_some()
                        || matches!(run.style.mode, 1 | 3)
                        || self.extended_face.is_some() && part.chars().any(age_private)
                    {
                        // Use per-character font bindings for AGE Extend
                        // with no character replacement. Keep positioned glyphs
                        // with the same cell advances as the SYS4 text cursor.
                        let mut x = 0i32;
                        let mut glyphs: Vec<_> = part
                            .chars()
                            .map(|c| {
                                let mut glyph = json!({"character":c,"baseline":[x,run.size]});
                                if age_private(c)
                                    && let Some(face) = &self.extended_face
                                {
                                    glyph["font"] = json!(face);
                                }
                                run.style.decorate(&mut glyph, run.bold);
                                x = x.saturating_add(cell_width(c, run.size));
                                glyph
                            })
                            .collect();
                        run.annotate(&mut glyphs, x);
                        if vertical {
                            // Apply the host's upright CJK policy to both base
                            // glyphs and readings. Latin keeps the line turn.
                            for glyph in &mut glyphs {
                                glyph["style"]["upright_in_clockwise_line"] = json!(true);
                                if glyph["bold"].is_null() {
                                    glyph["style"]["bold"] = json!(run.bold);
                                }
                            }
                        }
                        run.fade_glyphs(&mut glyphs);
                        if left != 0 || top != 0 {
                            for g in &mut glyphs {
                                let pt = &mut g["baseline"];
                                pt[0] = json!(pt[0].as_i64().unwrap_or(0) + i64::from(left));
                                pt[1] = json!(pt[1].as_i64().unwrap_or(0) + i64::from(top));
                            }
                        }
                        paint = json!({"kind":"glyph_run","glyphs":glyphs,"size":run.size,
                            "font":"default","color":run.color,"bold":run.bold});
                    }
                    if let Some(font) = &run.font {
                        paint["font"] = json!(font);
                    }
                    let rect = if vertical {
                        // Rotate local +X down the column about its top right.
                        // A reading above the baseline lands to the right.
                        columns.push(handle);
                        [
                            x + dx + run.size + top,
                            y + dy - left,
                            (height - dy + left + right).max(1),
                            (dx + run.size + top + bottom).max(1),
                        ]
                    } else {
                        [
                            x + dx - left,
                            y + dy - top,
                            (width - dx + left + right).max(1),
                            (height - dy + top + bottom).max(1),
                        ]
                    };
                    add(handle, 2000, rect, paint);
                    id += 1;
                }
            }
        }
        let font = (h / 24).clamp(14, 36);
        if self.show_box || !self.message.is_empty() || !self.speaker.is_empty() {
            add(
                1500,
                1500,
                [0, h * 2 / 3, w, h - h * 2 / 3],
                solid([10, 15, 28, 218]),
            );
            if !self.speaker.is_empty() {
                add(
                    1501,
                    1501,
                    [w / 20, h * 2 / 3 + 8, w * 9 / 10, font + 6],
                    text(&self.speaker, font, [255, 220, 150, 255]),
                );
            }
            add(
                1502,
                1502,
                [w / 20, h * 2 / 3 + font + 16, w * 9 / 10, h / 3 - font - 16],
                text(&self.message, font, white),
            );
        }
        if self.choosing {
            for (i, (label, _)) in self.choices.iter().enumerate() {
                let [x, y, rw, rh] = self.draw_row(canvas, i);
                let id = Self::choice_layer(i);
                add(
                    id,
                    3000,
                    [x, y, rw, rh],
                    solid(if i == self.selected {
                        [32, 115, 164, 245]
                    } else {
                        [16, 22, 39, 235]
                    }),
                );
                add(
                    id + 1,
                    3001,
                    [x + 10, y + 3, (rw - 20).max(1), rh - 3],
                    text(label, font.min(rh - 5), white),
                );
            }
        }
        for handle in columns {
            if let Some(layer) = out.get_mut(&handle) {
                layer["transform"] = json!({"pivot_x":0,"pivot_y":0,
                    "rotate":std::f32::consts::FRAC_PI_2,"scale_x":1.0,"scale_y":1.0});
            }
        }
        for (&slot, sp) in &self.sprites {
            if sp.angle % 360 != 0
                && let Some(layer) = out.get_mut(&(100000 + (slot + 2) as u32))
            {
                let dimensions = sp.size.unwrap_or([w, h]);
                let pivot = |i: usize| {
                    sp.rotate_anchor[i].unwrap_or(dimensions[i] / 2) as f32 * sp.pose[2 + i] as f32
                        / 1000.
                };
                layer["transform"] = json!({"pivot_x":pivot(0),"pivot_y":pivot(1),"rotate":((sp.angle%360)as f32).to_radians(),"scale_x":1.0,"scale_y":1.0});
            }
            if let (Some([x, y, rw, rh]), Some([tw, th])) = (sp.crop, sp.size)
                && let Some(layer) = out.get_mut(&(100000 + (slot + 2) as u32))
            {
                layer["uv"] = json!([
                    x as f32 / tw as f32,
                    y as f32 / th as f32,
                    (x + rw) as f32 / tw as f32,
                    (y + rh) as f32 / th as f32
                ]);
            }
        }
        if self.fade > 0
            && !matches!(self.neko_screen_phase(), Some((2, _)))
            && let Some(asset) = &self.mask
        {
            let progress = 1.0 - self.fade as f32 / self.fade_duration.max(1) as f32;
            for &slot in self.pictures.keys() {
                if self.transition.is_none() && !self.sprites.contains_key(&slot) {
                    continue;
                }
                if let Some(l) = out.get_mut(&(100000 + (slot + 2) as u32)) {
                    l["filter"] = json!({"mask":{"asset":asset,"channel":"red","preserve_source_alpha":true,"coverage":{"progress":progress,"feather":0.03,"canvas":canvas}}});
                }
            }
        }
        if let Some((kind, old)) = &self.transition
            && self.fade > 0
        {
            if let Some((mode, step)) = self.neko_screen_phase() {
                // Keep the moving composite in the picture range for capture.
                // The second source has an independent range and capture.
                let paired = Self::neko_paired(mode);
                let from_old = if paired {
                    Self::neko_outgoing(mode)
                } else {
                    step < 512
                };
                let mut moving = if from_old { old.clone() } else { Layers::new() };
                if paired {
                    let back = if from_old { &out } else { old };
                    let fixed: Layers = back
                        .range(100001..=165537)
                        .map(|(&id, v)| {
                            let mut v = v.clone();
                            let key = 300000 + id;
                            v["id"] = json!(key);
                            v["order"][0] =
                                json!(v["order"][0].as_i64().unwrap_or_default() - 100000);
                            (key, v)
                        })
                        .collect();
                    out.extend(fixed);
                }
                if from_old {
                    out.retain(|id, _| !(100001..=165537).contains(id));
                    out.append(&mut moving);
                }
                return out;
            }
            if crate::pj_transition::draw(
                *kind,
                old,
                &mut out,
                canvas,
                self.fade_duration,
                self.fade,
            ) {
                return out;
            }
            // CTrans3DZoom3: 10-bit progress and a quarter turn of the
            // 512-entry sine table. Scale both pictures around canvas centre.
            let step = ((self.fade_duration - self.fade) as u64 * 1024
                / self.fade_duration.max(1) as u64) as u32;
            let zoom = |i: u32| {
                if *kind == 53 {
                    0.5 * ((i / 8) as f64 * std::f64::consts::TAU / 512.).sin()
                } else {
                    0.
                }
            };
            let transform = |layer: &mut Value, scale: f64| {
                for (i, center) in [w as f64 / 2., h as f64 / 2., 0., 0.]
                    .into_iter()
                    .enumerate()
                {
                    let v = layer["rect"][i].as_f64().unwrap_or_default();
                    layer["rect"][i] = json!((v - center) * scale + center);
                }
            };
            for (id, prev) in old {
                let mut layer = prev.clone();
                let key = 300000 + id;
                layer["id"] = json!(key);
                layer["order"][0] = json!(layer["order"][0].as_i64().unwrap_or_default() - 100000);
                transform(&mut layer, 1. + zoom(step));
                out.insert(key, layer);
            }
            for (_, next) in out.range_mut(100001..=165537) {
                // The mask itself covers the new picture over the old one.
                // A simultaneous opacity fade would attenuate it twice.
                if self.mask.is_none() {
                    next["opacity"] = json!(step >> 2);
                }
                transform(
                    next,
                    if *kind == 53 {
                        1.5 - zoom(2048 - step)
                    } else {
                        1.
                    },
                );
            }
        }
        out
    }
}
impl Scene {
    pub fn valid(&self) -> bool {
        self.pj_choice_size.is_none() && self.valid_choices(12)
    }
    pub(crate) fn valid_lyrs(&self) -> bool {
        self.pj_choice_size.is_none_or(Self::valid_choice_size)
            && (!self.choosing || self.choices.len() <= 12 || self.pj_choice_size.is_some())
            && self.valid_choices(Self::LYRS_CHOICES)
    }
    fn valid_choices(&self, limit: usize) -> bool {
        self.fade <= self.fade_duration
            && self
                .neko_transition_fps
                .is_none_or(|v| (1..=1000).contains(&v))
            && self.transition.as_ref().is_none_or(|(kind, old)| {
                (matches!(kind, 1 | 53)
                    || self.neko_screen_phase().is_some()
                    || crate::pj_transition::supports(*kind))
                    && old.iter().all(|(k, v)| {
                        (100001..=165537).contains(k)
                            && match v["paint"]["kind"].as_str() {
                                Some("image") => v["paint"]["asset"]
                                    .as_str()
                                    .is_some_and(|a| VfsPath::new(Mount::Asset, a).is_ok()),
                                Some("mesh") if self.neko_screen_phase().is_some() => {
                                    serde_json::from_value::<crysirror_scene::layer::Paint>(
                                        v["paint"].clone(),
                                    )
                                    .is_ok_and(|paint| paint.validate().is_ok())
                                }
                                Some("solid") => v["paint"]["color"].as_array().is_some_and(|a| {
                                    a.len() == 4
                                        && a.iter().all(|v| v.as_u64().is_some_and(|n| n <= 255))
                                }),
                                _ => false,
                            }
                            && v["rect"].as_array().is_some_and(|r| r.len() == 4)
                            && v["order"].as_array().is_some_and(|r| r.len() == 2)
                    })
            })
            && self.sprites.iter().all(|(k, sp)| {
                (0..=69999).contains(k)
                    && sp
                        .size
                        .is_none_or(|size| size.iter().all(|n| (1..=16384).contains(n)))
                    && sp.crop.is_none_or(|[x, y, w, h]| {
                        x >= 0
                            && y >= 0
                            && w > 0
                            && h > 0
                            && x as i64 + w as i64 <= 16384
                            && y as i64 + h as i64 <= 16384
                    })
                    && Sprite::valid(sp.pose)
                    && Sprite::valid(sp.from)
                    && Sprite::valid(sp.to)
            })
            && self.choices.len() <= limit
            && (!self.choosing || self.selected < self.choices.len())
            && self
                .pictures
                .iter()
                .all(|(k, v)| (-1..=69999).contains(k) && VfsPath::new(Mount::Asset, v).is_ok())
            && self.layouts.iter().all(|(&k, v)| {
                k < 10
                    && v.rect.iter().all(|x| x.abs_diff(0) <= 16384)
                    && v.runs.len() <= 256
                    && v.runs.iter().all(Run::valid)
                    && v.redraw.as_ref().is_none_or(|(n, runs)| {
                        *n <= v.runs.len()
                            && runs.len() <= 256
                            && runs.iter().all(Run::valid)
                            && runs.iter().map(Run::bytes).sum::<usize>() <= 65536
                    })
            })
    }
}
