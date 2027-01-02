// SPDX-License-Identifier: MPL-2.0
//! ADVScript2 image managers. The native operands address logical layer IDs,
//! independent of the host's image handles and of the order of scene nodes.
use super::*;
use crate::scene::{Layers, Scene, Sprite};
use serde_json::json;
#[path = "neko_scene_anime2.rs"]
mod anime2;
#[path = "neko_scene_entry.rs"]
mod entry;
#[cfg(test)]
#[path = "neko_scene_entry_tests.rs"]
mod entry_tests;
#[path = "neko_scene_portrait.rs"]
mod portrait;
pub(super) use anime2::AnimeCatalog;
#[path = "neko_scene_media.rs"]
mod media;
#[path = "neko_scene_motion.rs"]
mod motion;
use motion::Motion;

const BUST: i32 = 65536;
pub(super) fn is_bust_slot(slot: i32) -> bool {
    (BUST..70000).contains(&slot)
}
fn bust_slot(id: i32) -> Result<i32> {
    ensure!(
        (0..70000 - BUST).contains(&id),
        "invalid bust-up layer {id}"
    );
    Ok(BUST + id)
}
fn slot(id: i32) -> Result<i32> {
    ensure!((0..BUST).contains(&id), "invalid scene layer {id}");
    Ok(id)
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Actions {
    // A new picture suspends the interpreter while the worker reads its
    // dimensions. Snapshots are disabled until the worker publishes them.
    #[serde(skip)]
    placement: Option<(i32, i32, [i32; 2])>,
    scrolls: BTreeMap<i32, Scroll>,
    #[serde(default)]
    pub(super) sliders: slider::Bank,
    #[serde(default)]
    media: media::Media,
    #[serde(default)]
    anime2: BTreeMap<i32, anime2::Track>,
    #[serde(default)]
    sheets: BTreeMap<i32, Sheet>,
    #[serde(default)]
    motions: BTreeMap<i32, (Motion, String)>,
    #[serde(default)]
    frame_random: motion::FrameRandom,
    #[serde(default)]
    flash: BTreeMap<i32, [u8; 3]>,
    #[serde(default)]
    screen_flash: Option<([u8; 3], u32)>,
    #[serde(default)]
    wait_ticks: u32,
    #[serde(default)]
    bust: Option<BustUpdate>,
    #[serde(default)]
    entries: entry::Entries,
    #[serde(default)]
    blur: BTreeMap<i32, portrait::Blur>,
}

#[derive(Serialize, Deserialize)]
struct BustUpdate {
    old: BTreeMap<i32, (String, Sprite)>,
    #[serde(default)]
    old_blur: BTreeMap<i32, portrait::Blur>,
    #[serde(default)]
    old_entries: BTreeMap<i32, entry::Entry>,
    #[serde(default)]
    direct: std::collections::BTreeSet<i32>,
    duration: u32,
    elapsed: u32,
}

// CLoadSpriteAnime splits a horizontal sheet before placement.
// 50997B..509A54 discards the remainder. The two renderers differ
// in how much of the previous cell they keep during interpolation.
#[derive(Default, Serialize, Deserialize, PartialEq)]
enum SheetMix {
    #[default]
    None,
    CrossFade,
    Over,
}
#[derive(Serialize, Deserialize)]
struct Sheet {
    count: i32,
    stride: i32,
    frame: i32,
    #[serde(default)]
    mix: SheetMix,
    // Both constructors arm a one-tick counter before setting the stride.
    #[serde(default)]
    phase: Option<u32>,
}
impl Sheet {
    // 5B02D8 / 50A280. Only positive fast strides skip cells.
    fn advance(&mut self) -> bool {
        if self.stride <= 1 {
            if let Some(elapsed) = self.phase
                && elapsed + 1 < self.stride.unsigned_abs()
            {
                self.phase = Some(elapsed + 1);
                return self.mix != SheetMix::None;
            }
            self.phase = Some(0);
        }
        let last = self.frame;
        self.frame = (last + self.stride.max(1) % self.count) % self.count;
        last != self.frame || (self.mix != SheetMix::None && self.stride < -1)
    }

    fn draw(&self, sp: &Sprite, layer: &mut serde_json::Value) {
        if self.mix == SheetMix::None || self.stride > 1 {
            return;
        }
        let (Some([tw, _]), Some([_, _, w, h]), Some(alpha)) =
            (sp.size, sp.crop, layer["paint"]["tint"][3].as_u64())
        else {
            return;
        };
        let prev = (self.frame + self.count - 1) % self.count;
        let uv = json!([
            (prev * w) as f32 / tw as f32,
            0.,
            ((prev + 1) * w) as f32 / tw as f32,
            1.
        ]);
        let t = (self.phase.unwrap_or_default() as i32).wrapping_mul(255) / self.stride.abs();
        let t = t as u8 as u64;
        if t == 0 {
            layer["uv"] = uv;
            return;
        }
        // 2007 5B1FDE/5B2083 modulates both draws. 2017 50A8F8/50A913
        // submits opaque white for the first pass and the counter for the second.
        // A single snapshot keeps both draws in the same slot for screen wipes.
        let Some(current) = layer.as_object_mut().and_then(|v| v.remove("uv")) else {
            return;
        };
        let pass = |id: u32, uv: serde_json::Value, weight: u64| {
            let mut paint = layer["paint"].clone();
            paint["tint"][3] = json!(alpha * weight / 255);
            json!({"id":id,"parent":0,"order":[id,0],"rect":[0,0,w,h],"uv":uv,"paint":paint})
        };
        let under = if self.mix == SheetMix::CrossFade {
            255 - t
        } else {
            255
        };
        layer["paint"] = json!({"kind":"snapshot","size":[w,h],"layers":[
            {"id":0,"rect":[0,0,w,h],"paint":{"kind":"group"}},
            pass(1,uv,under),pass(2,current,t)
        ]});
    }

    fn crop(&self, sp: &mut Sprite) -> Result<i32> {
        let [width, height] = sp.size.context("unsized Neko sheet")?;
        ensure!(
            (1..=width).contains(&self.count),
            "invalid Neko sheet cell count"
        );
        let cell = width / self.count;
        sp.crop = Some([cell * self.frame, 0, cell, height]);
        Ok(cell)
    }
}

// 5A3C3A / 5A4E8D use the same texture draw entries as Anime2.
// Keep the normal path intact, including opacity from movement scripts.
#[derive(Default, Clone, Copy, Serialize, Deserialize)]
enum ScrollBlend {
    #[default]
    Normal,
    Add,
    Subtract,
}

// The host Add/Subtract stages weight RGB by alpha. White coverage
// preserves the fixed-function RGB result independently of source alpha.
const SQUARE: &str = "varying vec2 vTextureCoord; uniform sampler2D uSampler;
void main(){vec3 c=texture2D(uSampler,vTextureCoord).rgb; gl_FragColor=vec4(c*c,1.0);}";

pub(in crate::neko) fn apply_color_blend(layer: &mut serde_json::Value, subtract: bool) {
    // 5A29AE -> 4617AA/461906 -> CTextureMulti +7C/B4 ->
    // CD3DTexture +58/94 -> +90/CC. 4B1840 and 4B19DC use
    // (SRCCOLOR,ONE), not (SRCALPHA,ONE); 4B6527 inverts
    // destination before and after mode 2: 1-(1-D+S²).
    layer["blend"] = json!(if !subtract { "add" } else { "subtract" });
    layer["paint"]["tint"][3] = json!(255);
    layer["filter"] = json!({"program":{"glsl":SQUARE}});
}

#[derive(Serialize, Deserialize)]
struct Scroll {
    #[serde(default)]
    blend: ScrollBlend,
    vertical: bool,
    speed: f32,
    offset: f32,
}

impl Actions {
    pub(super) fn waiting(&self) -> bool {
        self.wait_ticks != 0
    }
    // 4E4D2E / 4E9E81 use the staging and immediate paths of the
    // bust-up manager. Keep only the previous portraits, never the BG.
    fn stage(&mut self, scene: &Scene) {
        if self.bust.as_ref().is_some_and(|b| b.duration == 0) {
            return;
        }
        let old = scene
            .pictures
            .range(BUST..70000)
            .filter_map(|(&id, path)| {
                let mut sprite = scene.sprites.get(&id)?.clone();
                sprite.pose[4] =
                    i32::from(self.entry_alpha(id, sprite.pose[4].clamp(0, 255) as u8));
                Some((id, (path.clone(), sprite)))
            })
            .collect();
        self.bust = Some(BustUpdate {
            old,
            old_blur: self.blur.clone(),
            old_entries: self.entries.portraits(),
            direct: Default::default(),
            duration: 0,
            elapsed: 0,
        });
    }
    fn draw_sheets(&self, scene: &Scene, layers: &mut Layers, base: u32) {
        for (&id, sheet) in &self.sheets {
            if let Some(sp) = scene.sprites.get(&id)
                && let Some(layer) = layers.get_mut(&(base + id as u32))
                && layer.get("uv").is_some()
            {
                sheet.draw(sp, layer);
            }
        }
    }
    pub(super) fn uses_custom_draw(&self, id: i32) -> bool {
        self.sheets.contains_key(&id)
            || self.scrolls.contains_key(&id)
            || self.flash.contains_key(&id)
            || self.sliders.contains(id)
            || self.media.contains(id)
            || self.anime2.contains_key(&id)
    }
    pub(super) fn forget(&mut self, id: i32) {
        self.entries.forget(id);
        self.blur.remove(&id);
        self.sliders.forget(id);
        self.media.forget(id);
        self.anime2.remove(&id);
        self.flash.remove(&id);
        self.sheets.remove(&id);
        self.scrolls.remove(&id);
        self.stop(id);
    }
    pub(super) fn stop(&mut self, id: i32) {
        self.motions.remove(&id);
    }
    pub(super) fn clear(&mut self, bust: bool) {
        self.entries.clear(bust);
        if bust {
            self.blur.clear();
        }
        if !bust {
            self.sliders = slider::Bank::default();
            self.media.clear();
            self.anime2.clear();
            self.flash.clear();
            self.sheets.clear();
        }
        self.scrolls.retain(|&id, _| is_bust_slot(id) != bust);
        self.motions.retain(|&id, _| is_bust_slot(id) != bust);
    }
    // 4E7874 is shared by ChangeSprite and animation channel 9.
    fn move_sprite(
        &mut self,
        scene: &mut Scene,
        fx: &mut fx::Effects,
        from: i32,
        to: i32,
        entry: Option<entry::Entry>,
    ) {
        let live = from != to && (scene.sprites.contains_key(&from) || self.media.contains(from));
        scene.remove(to);
        self.forget(to);
        fx.forget(to);
        if is_bust_slot(from) {
            self.entries.forget(from);
            if let Some(blur) = self.blur.remove(&from) {
                self.blur.insert(to, blur);
            }
        } else {
            self.entries.moved(from, to, live);
        }
        self.entries.set(to, entry);
        if let Some(sp) = scene.sprites.get(&from) {
            self.entries.sized(to, sp);
        }
        fx.rekey(from, to);
        self.sliders.rekey(from, to);
        self.media.rekey(from, to);
        if let Some(t) = self.anime2.remove(&from) {
            self.anime2.insert(to, t);
        }
        if let Some(image) = scene.pictures.remove(&from) {
            scene.pictures.insert(to, image);
        }
        if let Some(sprite) = scene.sprites.remove(&from) {
            scene.sprites.insert(to, sprite);
        }
        if let Some(sheet) = self.sheets.remove(&from) {
            self.sheets.insert(to, sheet);
        }
        if let Some(rgb) = self.flash.remove(&from) {
            self.flash.insert(to, rgb);
        }
        if let Some(program) = self.motions.remove(&from) {
            self.motions.insert(to, program);
        }
        if let Some(scroll) = self.scrolls.remove(&from) {
            self.scrolls.insert(to, scroll);
        }
    }

    #[cfg(test)]
    pub(super) fn advance(&mut self, scene: &mut Scene) {
        self.advance_with_fx(scene, &mut fx::Effects::default());
    }

    pub(super) fn advance_with_fx(&mut self, scene: &mut Scene, fx: &mut fx::Effects) {
        scene.dirty |= self.entries.advance();
        self.sliders.advance(scene);
        self.anime2.retain(|&id, t| t.advance(id, scene));
        self.wait_ticks = self.wait_ticks.saturating_sub(1);
        if let Some((_, frames)) = &mut self.screen_flash {
            *frames = frames.saturating_sub(1);
            if *frames == 0 {
                self.screen_flash = None;
            }
            scene.dirty = true;
        }
        if let Some(bust) = &mut self.bust
            && bust.duration != 0
        {
            bust.elapsed = bust.elapsed.saturating_add(1);
            if bust.elapsed >= bust.duration {
                self.bust = None;
            }
            scene.dirty = true;
        }
        for (&id, sheet) in &mut self.sheets {
            if let Some(sp) = scene.sprites.get_mut(&id)
                && let Some([x, _, w, _]) = sp.crop.as_mut()
            {
                scene.dirty |= sheet.advance();
                *x = sheet.frame * *w;
            }
        }
        // Gather only the moves fired on this tick. Rekeying in the
        // traversal would step a program again at its new layer.
        let mut moves = Vec::new();
        let mut displaced = std::collections::BTreeSet::new();
        self.motions.retain(|id, (motion, _)| {
            if displaced.contains(id) {
                return false;
            }
            let Some(sp) = scene.sprites.get_mut(id) else {
                return false;
            };
            let first = moves.len();
            scene.dirty |= motion.step(sp, &mut self.frame_random, *id, &mut moves);
            // A later program at an overwritten layer no longer exists.
            // In particular it cannot move its replacement a second time.
            displaced.extend(moves[first..].iter().map(|&(_, to)| to));
            true
        });
        for (from, to) in moves {
            self.move_sprite(scene, fx, from, to, None);
        }
        // CScrollX::Update 5A3940 / CScrollY::Update 5A4BC2: one
        // floating-point increment per scene tick, not per millisecond.
        for (&id, scroll) in &mut self.scrolls {
            let Some(size) = scene.sprites.get(&id).and_then(|s| s.size) else {
                continue;
            };
            let extent = size[scroll.vertical as usize];
            scroll.offset += scroll.speed;
            if scroll.speed > 0. {
                if scroll.offset as i32 >= extent {
                    scroll.offset -= extent as f32;
                }
            } else if scroll.offset as i32 <= 0 {
                scroll.offset += extent as f32;
            }
            scene.dirty = true;
        }
    }
}

impl BustUpdate {
    fn previous(&self) -> Scene {
        let mut prior = Scene::default();
        for (&slot, (path, sp)) in &self.old {
            prior.sprites.insert(slot, sp.clone());
            prior.pictures.insert(slot, path.clone());
        }
        prior
    }
}

impl ContextState {
    pub(crate) fn scene_valid(&self) -> bool {
        self.actions.sliders.valid()
            && self.actions.media.valid()
            && self.actions.entries.valid()
            && self
                .actions
                .motions
                .iter()
                .all(|(&id, (motion, source))| source.len() <= 65536 && motion.valid(id))
            && portrait::valid(&self.actions.blur)
            && self
                .actions
                .anime2
                .iter()
                .all(|(&id, t)| slot(id).is_ok() && t.valid())
            && self.voices.len() <= 20
            && self
                .voices
                .iter()
                .all(|(file, volume, pan)| valid_voice(file, *volume, *pan))
            && self.actions.sheets.iter().all(|(id, sheet)| {
                (0..BUST).contains(id)
                    && (1..=16384).contains(&sheet.count)
                    && (0..sheet.count).contains(&sheet.frame)
                    && !matches!(sheet.stride, 0 | i32::MIN)
                    && sheet
                        .phase
                        .is_none_or(|p| sheet.stride <= 1 && p < sheet.stride.unsigned_abs())
            })
            && self.actions.flash.keys().all(|id| (0..BUST).contains(id))
            && self.actions.bust.as_ref().is_none_or(|b| {
                b.elapsed <= b.duration
                    && b.old.keys().all(|&id| is_bust_slot(id))
                    && b.direct.iter().all(|&id| is_bust_slot(id))
                    && portrait::valid(&b.old_blur)
                    && b.old_entries
                        .iter()
                        .all(|(&id, e)| is_bust_slot(id) && e.valid())
                    && b.previous().valid()
            })
    }
    pub(crate) fn sized(&mut self, id: i32, sprite: &mut Sprite) -> Result<()> {
        self.fx.sized(id, sprite, self.canvas);
        if let Some(track) = self.actions.anime2.get(&id) {
            track.sized(sprite)?;
        }
        let cell = self
            .actions
            .sheets
            .get(&id)
            .map(|sheet| sheet.crop(sprite))
            .transpose()?;
        self.actions.entries.sized(id, sprite);
        if let Some((expected, mode, [cw, ch])) = self.actions.placement.take() {
            ensure!(id == expected, "unexpected Neko image completion");
            let [width, h] = sprite.size.context("Neko image not sized")?;
            let w = cell.unwrap_or(width);
            // 4E094C..4E09FD. LoadSprite2 uses the bottom edge of
            // the 1280x720 design canvas, unlike LoadSprite's centre.
            let mut pose = sprite.pose;
            pose[0] = pose[0]
                .checked_add((cw - w) / 2 + mode)
                .context("Neko horizontal placement")?;
            pose[1] = pose[1]
                .checked_add(ch - h)
                .context("Neko vertical placement")?;
            sprite.animate(pose, 0)?;
        }
        Ok(())
    }

    pub(crate) fn decorate(&self, scene: &Scene, layers: &mut Layers, canvas: [u32; 2]) {
        // The outgoing list already carries its frame offsets, cell UVs and
        // mesh. Reapplying a slider to that mesh would lose its texture.
        if let Some(behind) = scene.neko_incoming_behind() {
            let base = if behind { 400002 } else { 100002 };
            for (&id, &rgb) in &self.actions.flash {
                if let Some(layer) = layers.get_mut(&(base + id as u32)) {
                    for (i, c) in rgb.iter().enumerate() {
                        layer["paint"]["tint"][i] = json!(c);
                    }
                }
            }
            self.actions.sliders.draw(layers, canvas, base);
            for (&id, track) in &self.actions.anime2 {
                track.draw(base + id as u32, layers, canvas);
            }
        }
        if let Some(([r, g, b], _)) = self.actions.screen_flash {
            let id = 1_720_050;
            layers.insert(id,json!({"id":id,"order":[i32::MAX,0],"rect":[0,0,canvas[0],canvas[1]],"paint":{"kind":"solid","color":[r,g,b,255]}}));
        }
        self.actions.entries.draw_portraits(layers);
        self.actions.draw_portraits(layers);
        if let Some(bust) = &self.actions.bust {
            let mut previous = bust.previous().layers(canvas);
            for (&id, e) in &bust.old_entries {
                if let Some(layer) = previous.get_mut(&(100002 + id as u32)) {
                    e.apply(layer);
                }
            }
            portrait::apply(&bust.old_blur, &mut previous);
            if bust.duration == 0 {
                layers.retain(|&id, _| {
                    !(165538..170002).contains(&id) || bust.direct.contains(&(id as i32 - 100002))
                });
                layers.extend(previous);
            } else {
                let progress = bust.elapsed as u64 * 256 / bust.duration as u64;
                for (_, layer) in layers.range_mut(165538..170002) {
                    layer["opacity"] = json!(progress);
                }
                for (key, mut old) in previous {
                    let handle = 300000 + key;
                    old["id"] = json!(handle);
                    old["order"][1] = json!(0);
                    old["opacity"] = json!(255 - progress);
                    layers.insert(handle, old);
                }
            }
        }
        // 5A4023..5A415C and 5A51A9..5A529B submit four neighbouring
        // tiles. Their offsets rotate with the texture about one pivot.
        for (&slot, scroll) in &self.actions.scrolls {
            if !(0..BUST).contains(&slot) {
                continue;
            }
            let key = 100002 + slot as u32;
            let Some(mut original) = layers.get(&key).cloned() else {
                continue;
            };
            match scroll.blend {
                ScrollBlend::Normal => {}
                ScrollBlend::Add => apply_color_blend(&mut original, false),
                ScrollBlend::Subtract => apply_color_blend(&mut original, true),
            }
            let axis = scroll.vertical as usize;
            let span = original["rect"][axis + 2].as_f64().unwrap_or_default();
            let phase = scroll.offset as f64 * canvas[0] as f64 / 1280.;
            let theta = original["transform"]["rotate"].as_f64().unwrap_or_default();
            let (sin, cos) = theta.sin_cos();
            let direction = if scroll.vertical {
                [-sin, cos]
            } else {
                [cos, sin]
            };
            for (index, offset) in [1., 0., -1., -2.].into_iter().enumerate() {
                let mut layer = original.clone();
                let handle = if index == 1 {
                    key
                } else {
                    1_400_000 + slot as u32 * 4 + index as u32
                };
                layer["id"] = json!(handle);
                for i in 0..2 {
                    let base = original["rect"][i].as_f64().unwrap_or_default();
                    layer["rect"][i] =
                        json!((base + direction[i] * (phase + offset * span)).round() as i32);
                }
                layers.insert(handle, layer);
            }
        }
    }
}

pub(super) fn execute(script: &Script, node: &Node, s: &mut State) -> Result<Output> {
    let a = &node.args;
    let name = || sjis(&script.bytes[node.strings[1].clone()]);
    let scene = &mut s.scene;
    let actions = &mut s.neko.actions;
    match node.op {
        93 | 100 => return media::execute(script, node, s),
        97 => return anime2::execute(script, node, s),
        103..=109 => return slider::execute(script, node, s),
        19 | 134 | 136 => {
            let id = match node.op {
                19 => slot(a[0])?,
                134 => bust_slot(a[0])?,
                _ => bust_slot(a[2])?,
            };
            let Some(sp) = scene.sprites.get_mut(&id) else {
                return Ok(Output::Continue);
            };
            let (source, running, repeat) = if node.op == 136 {
                let prior = actions
                    .motions
                    .get(&id)
                    .filter(|(m, _)| a[27] == 0 && !m.running)
                    .map_or("", |(_, source)| source.as_str());
                (Motion::bust_commands(a, prior)?, a[28] != 0, false)
            } else {
                (name()?, true, a[1] != 0)
            };
            let mut motion = Motion::parse(id, sp, &source, script.weather_base == Some(101))?;
            motion.repeat = repeat;
            motion.running = running;
            sp.duration = 0;
            actions.motions.insert(id, (motion, source));
        }
        20 | 135 => {
            let id = if node.op == 20 {
                slot(a[0])?
            } else {
                bust_slot(a[0])?
            };
            if let Some((motion, _)) = actions.motions.get_mut(&id) {
                motion.repeat = false;
            }
        }
        // LoadSprite_Diff requires a live source. 4E8E25 returns null
        // on absence. 4E905A..4E9179 copy the active track, frame,
        // pivots, pose, opacity and transform to the new image.
        23 => {
            let id = slot(a[3])?;
            let replacement = name()?;
            if replacement.is_empty() || !scene.sprites.contains_key(&id) {
                return Ok(Output::Continue);
            }
            ensure!(!actions.uses_custom_draw(id), "invalid diff sprite type");
            // 4DF699..4DF717: the flag is inverted relative to 16.
            // Immediate replacement bypasses the effect arguments entirely.
            if a[4] == 1 {
                actions.start_entry(id, 0, 0, None)?;
            } else {
                let entry = entry::Entry::image(a[5], a[6], script.fps, false)?;
                actions.entries.stage(id, entry);
            }
            return Ok(Output::Picture(id, replacement));
        }
        // 4AB690 stores ARGB at 66D0CC. 5ABFF0 clears the whole target
        // with this colour. 40C8E0 and 40CBF0 have independent counters,
        // converted to ticks before applying the user's speed preference.
        50 if script.weather_base == Some(101) => {
            let fps = script.fps.context("Neko flash requires cfg/init.ini FPS")?;
            let length = u32::try_from(a[0]).context("negative Neko flash length")?;
            let ticks = |ms: u32| u32::try_from(u64::from(ms) * u64::from(fps) / 1000);
            let hold = ticks(length)?;
            actions.wait_ticks =
                ticks(length.checked_add(120).context("flash duration overflow")?)?;
            actions.screen_flash =
                (hold > 0).then_some(([a[1] as u8, a[2] as u8, a[3] as u8], hold));
            scene.dirty = true;
            return Ok(Output::Frame);
        }
        // 2017 FlushCmd 4E014E -> 4626ED emits two bright tracks
        // against bg/bg_w.bmp at a10, not the older global flash.
        50 => {
            ensure!(
                script.weather_base == Some(111),
                "unsupported or ambiguous Neko flash profile"
            );
            let id = slot(a[10])?;
            let [hold, rise, fall, custom] =
                [a[0], a[5], a[7], a[9]].map(|v| (v as f64 / 16.66666603088379) as i32);
            ensure!(
                [a[0], a[5], a[7], a[9]].iter().all(|&v| v >= 0),
                "negative Neko flash duration"
            );
            let wait = match a[8] {
                0 => 0,
                1 => rise,
                2 => rise + hold,
                3 => rise + hold + fall,
                4 => custom,
                other => anyhow::bail!("invalid Neko flash wait {other}"),
            };
            let source = format!(
                "bright,256,0,{rise},linear\nbright,0,{},{fall},linear",
                rise + hold
            );
            scene.set_sprite(id, 0, 0);
            let sp = scene.sprites.get_mut(&id).unwrap();
            sp.animate([0, 0, 1000, 1000, 0], 0)?;
            let mut motion = Motion::parse(id, sp, &source, script.weather_base == Some(101))?;
            motion.running = true;
            actions.forget(id);
            s.neko.fx.forget(id);
            actions.motions.insert(id, (motion, source));
            actions
                .flash
                .insert(id, [a[1] as u8, a[2] as u8, a[3] as u8]);
            actions.wait_ticks = wait as u32;
            return Ok(Output::Picture(id, "bg/bg_w.bmp".into()));
        }
        90 | 91 => {
            // 4E0721 / 4E07F0: position is on the stationary axis.
            let id = slot(a[0])?;
            // 4E07C4 / 4E0893 -> 4EA661 -> 5A4BB5 set sprite +10C.
            // 5A3C42 / 5A4E95 select +5C, +94 or +CC for all four tiles.
            let blend = match a[4] {
                0 => ScrollBlend::Normal,
                1 => ScrollBlend::Add,
                2 => ScrollBlend::Subtract,
                v => anyhow::bail!("unsupported scroll blend {v}"),
            };
            let path = name()?;
            let vertical = node.op == 91;
            let (x, y) = if vertical { (a[1], 0) } else { (0, a[2]) };
            scene.set_sprite(id, x, y);
            let sp = scene.sprites.get_mut(&id).unwrap();
            sp.animate([x, y, 1000, 1000, 255], 0)?;
            sp.rotate_anchor = [Some(a[11]), Some(a[12])];
            sp.turn((a[10] % 512) * 360 / 512);
            actions.forget(id);
            s.neko.fx.forget(id);
            actions.scrolls.insert(
                id,
                Scroll {
                    blend,
                    vertical,
                    speed: a[3] as f32 / 1000.,
                    offset: 0.,
                },
            );
            return Ok(Output::Picture(id, path));
        }
        16 | 92 => {
            let id = slot(a[3])?;
            // 4E0905..4E0920 sets +44 (blend) for LoadSprite2.
            // 4AACF6 and 4DF07C use that operand for queue selection.
            let blend = if node.op == 92 {
                match a[4] {
                    0 => ScrollBlend::Normal,
                    1 => ScrollBlend::Add,
                    2 => ScrollBlend::Subtract,
                    v => anyhow::bail!("unsupported LoadSprite2 blend {v}"),
                }
            } else {
                ensure!(matches!(a[4], 0 | 1), "invalid sprite entry mode {}", a[4]);
                if a[4] == 1 {
                    Actions::image_entry_ticks(
                        a[5],
                        a[6],
                        script.fps,
                        script.weather_base == Some(101),
                    )?;
                }
                ScrollBlend::Normal
            };
            // 4AAD8E / 4DF119 differ in the design canvas and anchor offset.
            let (canvas, shift) = if node.op == 16 {
                ensure!(
                    (0..=16384).contains(&a[7]) && a[8] != i32::MIN,
                    "invalid Neko sheet count or stride"
                );
                match script.weather_base {
                    Some(101) => {
                        let [w, h] = s.neko.canvas;
                        ensure!(
                            w > 0 && h > 0 && w <= 16384 && h <= 16384,
                            "invalid Neko canvas"
                        );
                        ([w as i32, h as i32], 170)
                    }
                    Some(111) => ([1280, 720], 256),
                    _ => anyhow::bail!("ambiguous Neko animated sprite profile"),
                }
            } else {
                ([1280, 720], 256)
            };
            let path = name()?;
            let offset = match a[0] {
                0 => None,
                1 => Some(0),
                2 => Some(-shift),
                3 => Some(shift),
                other => anyhow::bail!("invalid LoadSprite2 anchor {other}"),
            };
            actions.forget(id);
            s.neko.fx.forget(id);
            if node.op == 16 && a[4] == 1 {
                actions.start_image_entry(
                    id,
                    a[5],
                    a[6],
                    script.fps,
                    script.weather_base == Some(101),
                )?;
            }
            actions.entries.blend(id, blend);
            actions.placement = offset.map(|v| (id, v, canvas));
            if node.op == 16 {
                actions.sheets.insert(
                    id,
                    Sheet {
                        count: a[7].max(1),
                        stride: if a[8] == 0 { 1 } else { a[8] },
                        frame: 0,
                        phase: None,
                        mix: if a[9] == 0 || a[8] > 1 {
                            SheetMix::None
                        } else if script.weather_base == Some(101) {
                            SheetMix::CrossFade
                        } else {
                            SheetMix::Over
                        },
                    },
                );
            }
            scene.set_sprite(id, a[1], a[2]);
            return Ok(Output::Picture(id, path));
        }
        120 => {
            // 4E18F5 -> 4E7874 forcibly drops the destination BEFORE
            // looking up the source. This matters for missing/equal IDs.
            let from = slot(a[0])?;
            let to = slot(a[1])?;
            // 4E1908..4E1983 only invokes the migration for 0 and 1.
            if !matches!(a[4], 0 | 1) {
                return Ok(Output::Continue);
            }
            let live =
                from != to && (scene.sprites.contains_key(&from) || actions.media.contains(from));
            let entry = if a[4] == 1 && live {
                if actions.uses_custom_draw(from) && !actions.sheets.contains_key(&from) {
                    Actions::entry_ticks(a[5], a[6], script.fps)?;
                }
                entry::Entry::image(a[5], a[6], script.fps, false)?
            } else {
                None
            };
            actions.move_sprite(scene, &mut s.neko.fx, from, to, entry);
        }
        130 => {
            // CTransLoadBustUp 4E36C9..4E37C6. Default message-window
            // origin. Optional MsgWinSquareMovement is not modelled here.
            // 4E3747 selects the bank. As in LoadSprite_Diff, zero
            // enters the staged bank and consults the per-layer effect.
            ensure!(matches!(a[3], 0 | 1), "invalid bust-up entry mode {}", a[3]);
            let entry = if a[3] == 0 {
                entry::Entry::image(a[4], a[5], script.fps, false)?
            } else {
                None
            };
            let id = bust_slot(a[2])?;
            let path = name()?;
            let scale = s.neko.canvas[0] as f32 / 1280.;
            ensure!(scale > 0., "missing Neko design canvas");
            let x = ((a[0] as f32 * scale) as i32)
                .checked_sub(30)
                .context("bust-up X overflow")?;
            let y = ((a[1] as f32 * scale) as i32)
                .checked_add(440)
                .context("bust-up Y overflow")?;
            if a[3] == 0 {
                actions.stage(scene);
                if let Some(bust) = &mut actions.bust {
                    bust.direct.remove(&id);
                }
            } else if let Some(bust) = &mut actions.bust {
                bust.old.remove(&id);
                bust.old_blur.remove(&id);
                bust.old_entries.remove(&id);
                bust.direct.insert(id);
            }
            actions.forget(id);
            actions.entries.set(id, entry);
            s.neko.fx.forget(id);
            scene.set_sprite(id, x, y);
            return Ok(Output::Picture(id, path));
        }
        131 => {
            let id = bust_slot(a[0])?;
            ensure!(matches!(a[1], 0 | 1), "invalid bust-up deletion mode");
            if a[1] == 0 {
                actions.stage(scene);
            } else if let Some(bust) = &mut actions.bust {
                bust.old.remove(&id);
                bust.old_blur.remove(&id);
                bust.old_entries.remove(&id);
                bust.direct.remove(&id);
            }
            actions.forget(id);
            s.neko.fx.forget(id);
            scene.remove(id);
        }
        // 4E39B2 -> 465490 targets only the +F4 manager. The
        // standard speed profile converts milliseconds to scene ticks.
        132 => {
            ensure!(
                matches!(a[0], 0 | 1) && a[1] >= 0,
                "unsupported bust-up transition {}",
                a[0]
            );
            let frames = if a[0] == 0 {
                0
            } else {
                u32::try_from(a[1] as u64 * u64::from(script.fps.unwrap_or(60)) / 1000)?
            };
            if frames == 0 {
                actions.bust = None;
            } else if let Some(b) = &mut actions.bust {
                b.duration = frames;
                b.elapsed = 0;
                actions.wait_ticks = frames;
            }
            scene.dirty = true;
            return Ok(Output::Frame);
        }
        133 => {
            // 4E3BA7. Each toggle belongs to this manager, one argument
            // earlier than ChangeSpriteInfo's corresponding toggle.
            let id = bust_slot(a[2])?;
            let Some(sp) = scene.sprites.get_mut(&id) else {
                return Ok(Output::Continue);
            };
            let blur = if a[20] != 0 && a[19] > 0 {
                Some(portrait::Blur::new(sp, a[19])?)
            } else {
                None
            };
            let mut to = sp.pose;
            if a[15] != 0 {
                to[0] = a[0].checked_sub(30).context("bust-up X overflow")?;
                to[1] = a[1].checked_add(440).context("bust-up Y overflow")?;
            }
            if a[16] != 0 {
                to[2] = a[3];
                to[3] = a[4];
            }
            if a[18] != 0 {
                to[4] = a[14].clamp(0, 255);
            }
            sp.animate(to, 0)?;
            if a[20] != 0 {
                actions.blur.remove(&id);
                if let Some(b) = blur {
                    actions.blur.insert(id, b);
                }
            }
            actions.stop(id);
            if a[16] != 0 {
                sp.scale_anchor = std::array::from_fn(|i| (a[7 + i] == 0).then_some(a[5 + i]));
            }
            if a[17] != 0 {
                sp.rotate_anchor = std::array::from_fn(|i| (a[12 + i] == 0).then_some(a[10 + i]));
                // The shipped handler multiplies the X pivot field, not
                // the preceding field, by 100 before invoking +34.
                sp.turn((a[10] % 1024) * 360 / 1024);
            }
            scene.dirty = true;
        }
        137 => {
            let id = bust_slot(a[0])?;
            actions.stop(id);
            if let Some(sp) = scene.sprites.get_mut(&id) {
                sp.duration = 0;
            }
        }
        138 => {
            actions.stage(scene);
            scene.sprites.retain(|&k, _| !is_bust_slot(k));
            scene.pictures.retain(|&k, _| !is_bust_slot(k));
            actions.clear(true);
            scene.dirty = true;
        }
        _ => unreachable!(),
    }
    Ok(Output::Continue)
}
