// SPDX-License-Identifier: MPL-2.0
//! ADVScript2 scene effects. These are presentation ticks, independent of
//! the scenario wait timer. Slot IDs are logical IDs (native IDs are doubled).
use super::*;
use crate::scene::{Layers, Scene};
use crysirror_core::random::Mt19937;
use serde_json::json;

#[path = "neko_fx_anime.rs"]
mod anime;
pub(super) use anime::Sequences;
#[path = "neko_fx_aura.rs"]
mod aura;
#[path = "neko_fx_blinds.rs"]
mod blinds;
#[path = "neko_fx_blur.rs"]
mod blur;
#[path = "neko_fx_feedback.rs"]
mod feedback;
#[path = "neko_fx_particle1.rs"]
mod particle1;
#[path = "neko_fx_particles.rs"]
mod particles;
#[path = "neko_fx_screen.rs"]
mod screen;
#[path = "neko_fx_slides.rs"]
mod slides;
#[derive(Serialize, Deserialize)]
struct Aura {
    placement: Option<(i32, bool)>,
    outline: Option<String>,
    #[serde(default)]
    outline_size: Option<[i32; 2]>,
    #[serde(default)]
    heat: aura::Heat,
    phase: u16,
    tint: u8,
}

#[path = "neko_fx_rain.rs"]
mod rain;
#[path = "neko_fx_wave.rs"]
mod wave;
const NOISE: i32 = 10000;
const SLASH: i32 = 100001;
fn layer(slot: i32) -> u32 {
    100002 + slot as u32
}

// Draw emitters into the same image-list slot as their source. This
// makes node 9 capture them once and keeps old and new instances separate
// when node 96 deletes a slot and node 95/150 reuses it before presentation.
struct MeshSlot {
    id: u32,
    z: i32,
}
impl MeshSlot {
    fn new(slot: i32, behind: bool) -> Self {
        Self {
            id: layer(slot) + if behind { 300000 } else { 0 },
            z: slot - if behind { 100000 } else { 0 },
        }
    }
}

// 4A895C / 4A8AB5: two successive high halves per word, then ordinary
// MT19937. Keep a reproducible session seed instead of the Win32 clock.
pub(super) struct Random(pub(super) Box<Mt19937>);
impl Default for Random {
    fn default() -> Self {
        Self::seeded(1)
    }
}
impl Random {
    pub(super) fn seeded(mut seed: u32) -> Self {
        let mut half = || {
            let high = seed >> 16;
            seed = seed.wrapping_mul(69069).wrapping_add(1);
            high
        };
        let words = std::array::from_fn(|_| (half() << 16) | half());
        Self(Box::new(Mt19937::from_state(words, 624).unwrap()))
    }
}
impl Serialize for Random {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let (words, cursor) = self.0.state();
        (words.as_slice(), cursor).serialize(s)
    }
}
impl<'de> Deserialize<'de> for Random {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error;
        let (words, cursor) = <(Vec<u32>, usize)>::deserialize(d)?;
        let words = words
            .try_into()
            .map_err(|_| D::Error::custom("invalid Neko effect random state"))?;
        Mt19937::from_state(words, cursor)
            .map(|rng| Self(Box::new(rng)))
            .map_err(D::Error::custom)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Noise {
    modern: bool,
    tick: u8,
    origin: [u32; 2],
    rng: Random,
}

impl Noise {
    // 5B3D40 / 5A3444 pick Y first. The crop is half the bitmap in
    // each dimension, doubled for display (5B3DC0 / 5A34B2).
    fn step(&mut self, size: [i32; 2]) -> bool {
        self.tick = (self.tick + 1) & 3;
        if self.tick != 0 {
            return false;
        }
        for i in [1, 0] {
            self.origin[i] = self.rng.0.signed_remainder(size[i] / 2) as u32;
        }
        true
    }
    fn draw(&self, out: &mut Layers, canvas: [u32; 2], behind: bool) {
        let Some(v) = out.get_mut(&MeshSlot::new(NOISE, behind).id) else {
            return;
        };
        let size = [2, 3].map(|i| v["rect"][i].as_u64().unwrap_or(0) as u32);
        let half = size.map(|n| n / 2);
        if half.contains(&0) {
            return;
        }
        let scale = if self.modern {
            canvas[0] as f64 / 1280.
        } else {
            1.
        };
        let mut uv = [0.; 4];
        for i in 0..2 {
            let start = self.origin[i] % half[i];
            uv[i] = start as f64 / size[i] as f64;
            uv[i + 2] = (start + half[i]) as f64 / size[i] as f64;
            v["rect"][i + 2] = json!(2. * scale * half[i] as f64);
        }
        v["uv"] = json!(uv);
    }
}

// 4E030D -> 4EC26A (type 9) and 4E32FD / 4E41E5 -> 4EC303
// (type 10). Both use a 512-sample sine table, but the phase and
// end counters are different. The latter alternates two 2D strokes.
#[derive(Serialize, Deserialize)]
enum Extended {
    Handheld {
        amp: [i32; 2],
        period: [i32; 2],
        jitter: [bool; 2],
        current: [f32; 2],
        phase: [i32; 2],
        initialized: bool,
        rng: Random,
    },
    Alternate {
        amp: [[f32; 2]; 2],
        speed: [i32; 2],
        pause: [i32; 2],
        state: u8,
        counter: i32,
    },
}
#[derive(Serialize, Deserialize)]
struct Motion {
    kind: Extended,
    decay: Option<[[f32; 2]; 2]>,
}

fn sine(phase: i32) -> f32 {
    let angle = (phase & 511) as f64 * std::f64::consts::TAU / 512.;
    (angle.sin() * 65536.).trunc() as f32
}

impl Motion {
    fn new(a: &[i32; 32], handheld: bool) -> Result<Self> {
        let kind = if handheld {
            // 4E0352 writes the first divisor again if the second is
            // zero. Reject the invalid divisor instead of dividing by it.
            let period = [if a[2] == 0 { 1 } else { a[2] }, a[4]];
            ensure!(
                period.iter().all(|v| *v > 0),
                "invalid handheld shake period"
            );
            Extended::Handheld {
                amp: [a[1], a[3]],
                period,
                jitter: [a[5] != 0, a[6] != 0],
                current: [0.; 2],
                phase: [0; 2],
                initialized: false,
                rng: Random::default(),
            }
        } else {
            Extended::Alternate {
                amp: [[a[7] as f32, a[1] as f32], [a[8] as f32, a[4] as f32]],
                speed: [a[2], a[5]],
                pause: [a[3], a[6]],
                state: 0,
                counter: 0,
            }
        };
        let m = Self { kind, decay: None };
        ensure!(m.valid(), "invalid extended shake");
        Ok(m)
    }
    fn valid(&self) -> bool {
        self.decay
            .as_ref()
            .is_none_or(|v| v.iter().flatten().all(|x| (0.0..=16384.).contains(x)))
            && match &self.kind {
                Extended::Handheld {
                    amp,
                    period,
                    phase,
                    current,
                    ..
                } => {
                    period.iter().all(|v| *v > 0)
                        && amp.iter().all(|v| (0..=16384).contains(v))
                        && phase.iter().all(|v| (0..512).contains(v))
                        && current.iter().all(|v| v.abs() <= 16384.)
                }
                Extended::Alternate {
                    amp,
                    state,
                    counter,
                    speed,
                    ..
                } => {
                    *state <= 3
                        && *counter >= 0
                        && speed.iter().all(|v| (0..=i32::MAX - 360).contains(v))
                        && amp.iter().flatten().all(|v| v.abs() <= 16384.)
                }
            }
    }
    fn fade(&mut self, n: i32) {
        let initial = match &mut self.kind {
            Extended::Handheld {
                current, jitter, ..
            } => {
                *jitter = [false; 2];
                [*current, [0.; 2]]
            }
            Extended::Alternate { amp, .. } => *amp,
        };
        self.decay =
            Some(initial.map(|v| v.map(|a| if a == 0. { 0. } else { (a / n as f32).max(1.) })));
    }
    fn step(&mut self) -> Option<[i32; 2]> {
        match &mut self.kind {
            Extended::Handheld {
                amp,
                period,
                jitter,
                current,
                phase,
                initialized,
                rng,
            } => {
                // 4ECD70 fades the current random amplitudes, not the
                // configured upper bounds. The initial tick only seeds.
                if let Some(rate) = self.decay {
                    for i in 0..2 {
                        current[i] = (current[i] - rate[0][i]).max(0.);
                    }
                    if *current == [0.; 2] {
                        return None;
                    }
                }
                let mut out = [0; 2];
                for i in 0..2 {
                    if *initialized {
                        out[i] = (current[i] * sine(phase[i]) / 65536.) as i32;
                    }
                    if jitter[i] && phase[i] == 0 {
                        current[i] = (rng.0.signed_remainder(2 * amp[i]) - amp[i]) as f32;
                    } else if !*initialized {
                        current[i] = amp[i] as f32;
                    }
                    if *initialized {
                        phase[i] += 512 / period[i];
                        if phase[i] >= 512 {
                            phase[i] = 0;
                        }
                    }
                }
                *initialized = true;
                Some(out)
            }
            Extended::Alternate {
                amp,
                speed,
                pause,
                state,
                counter,
            } => {
                // 4ED34D: pause completion resets then *increments* the
                // counter, so each subsequent stroke starts at one degree.
                let mut out = [0; 2];
                let index = usize::from(*state / 2);
                if *state & 1 == 0 {
                    let sin = sine(counter.wrapping_mul(512) / 360);
                    out = amp[index].map(|v| (v * sin) as i32 >> 16);
                    *counter = counter.wrapping_add(speed[index]);
                    if *counter >= 360 {
                        *state += 1;
                        *counter = 0;
                    }
                } else {
                    if *counter >= pause[index] {
                        *state = (*state + 1) & 3;
                        *counter = 0;
                    }
                    *counter = counter.saturating_add(1);
                }
                if let Some(rate) = self.decay {
                    for (pair, delta) in amp.iter_mut().zip(rate) {
                        for (v, d) in pair.iter_mut().zip(delta) {
                            *v -= d;
                        }
                    }
                    if amp.iter().flatten().all(|v| *v <= 0.) {
                        return None;
                    }
                }
                Some(out)
            }
        }
    }
}

#[path = "neko_fx_zangeki.rs"]
mod zangeki;
use zangeki::Slash;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Effects {
    #[serde(default)]
    tracks: BTreeMap<i32, anime::Track>,
    #[serde(skip)]
    sequence_cues: Vec<Output>,
    #[serde(skip)]
    feedback: feedback::Feedback,
    #[serde(skip)]
    screen: screen::Buffer,
    #[serde(skip)]
    screen_back: screen::Buffer,
    #[serde(default)]
    streak_rng: [Option<Random>; 2],
    #[serde(default)]
    pub(super) full_width_streaks: bool,
    #[serde(default)]
    dissolve_rng: Option<Random>,
    #[serde(default)]
    auras: BTreeMap<i32, Aura>,
    #[serde(default)]
    heat_tick: bool,
    #[serde(skip)]
    heat_leases: BTreeMap<(i32, usize), String>,
    #[serde(skip)]
    frozen_aura: aura::Frozen,
    #[serde(default)]
    waves: BTreeMap<i32, wave::Wave>,
    #[serde(default)]
    fields: BTreeMap<i32, particles::Field>,
    #[serde(default)]
    bursts: BTreeMap<i32, particle1::Burst>,
    #[serde(default)]
    slash: Option<Slash>,
    #[serde(default)]
    pub(crate) slash_path: Option<String>,
    rain: [Option<rain::Rain>; 2],
    noise: Option<Noise>,
    motion: Option<Motion>,
    bust_motion: Option<Motion>,
    bust: shake::Shake,
    bust_offset: [i32; 2],
    // Scene::layers has already applied the main shake to its eligible
    // slots. Only the portrait manager needs a different offset.
    main_offset: [i32; 2],
}

fn step_shake(advanced: &mut Option<Motion>, ordinary: &mut shake::Shake, dt: u32) -> [i32; 2] {
    if let Some(motion) = advanced {
        if let Some(offset) = motion.step() {
            return offset;
        }
        *advanced = None;
    }
    ordinary.step(dt)
}
impl Effects {
    pub(crate) fn wants_outline(&self, slot: i32) -> bool {
        self.auras.contains_key(&slot)
    }
    pub(crate) fn outline(&mut self, slot: i32, path: String, size: Option<[i32; 2]>) {
        if let Some(a) = self.auras.get_mut(&slot) {
            a.outline = Some(path);
            a.outline_size = size;
        }
    }
    // 4AAC15 and 4DEF0D. In both releases the lateral displacement
    // remains 170, even though the design canvas changed.
    pub(super) fn sized(&mut self, slot: i32, sprite: &mut crate::scene::Sprite, canvas: [u32; 2]) {
        if let Some(size) = sprite.size
            && let Some(wave) = self.waves.get_mut(&slot)
        {
            wave.resize(size);
        }
        if let Some([w, h]) = sprite.size
            && let Some((shift, modern)) =
                self.auras.get_mut(&slot).and_then(|a| a.placement.take())
        {
            let [cw, ch] = if modern {
                [1280, 720]
            } else {
                canvas.map(|x| x.min(16384) as i32)
            };
            sprite.pose[0] += (cw - w) / 2 + shift;
            sprite.pose[1] += ch - h;
        }
    }
    pub(crate) fn blocked(&self) -> bool {
        self.slash.as_ref().is_some_and(|z| z.waiting && z.active())
    }
    pub(crate) fn valid(&self) -> bool {
        self.bursts.len() <= 16
            && self
                .bursts
                .iter()
                .all(|(slot, b)| (0..=65535).contains(slot) && b.valid())
            && self.tracks.len() <= 128
            && self
                .tracks
                .iter()
                .all(|(slot, track)| (0..70000).contains(slot) && track.valid())
            && self.waves.len() <= 16
            && self
                .waves
                .iter()
                .all(|(slot, w)| (0..=65535).contains(slot) && w.valid())
            && self.auras.len() <= 128
            && self.valid_heat()
            && self.auras.iter().all(|(slot, a)| {
                (0..=65535).contains(slot)
                    && a.phase < 1024
                    && a.outline_size.is_none_or(|size| {
                        a.outline.is_some() && size.into_iter().all(|v| (1..=16384).contains(&v))
                    })
                    && a.placement.is_none_or(|(x, _)| matches!(x, 0 | -170 | 170))
                    && a.outline
                        .as_deref()
                        .is_none_or(|p| VfsPath::new(Mount::Asset, p).is_ok())
            })
            && self.fields.len() <= 128
            && self
                .fields
                .values()
                .map(particles::Field::count)
                .sum::<usize>()
                <= 16384
            && self
                .fields
                .iter()
                .all(|(k, f)| (0..=65535).contains(k) && f.valid())
            && self.slash.is_some() == self.slash_path.is_some()
            && self
                .slash_path
                .as_deref()
                .is_none_or(|p| VfsPath::new(Mount::Asset, p).is_ok())
            && self.slash.as_ref().is_none_or(|z| z.valid())
            && self.rain.iter().flatten().all(rain::Rain::valid)
            && self
                .noise
                .as_ref()
                .is_none_or(|n| n.tick < 4 && n.origin.iter().all(|v| *v < 8192))
            && [&self.motion, &self.bust_motion]
                .into_iter()
                .all(|m| m.as_ref().is_none_or(Motion::valid))
    }
    pub(super) fn rekey(&mut self, from: i32, to: i32) {
        if let Some(b) = self.bursts.remove(&from) {
            self.bursts.insert(to, b);
        }
        if let Some(track) = self.tracks.remove(&from) {
            self.tracks.insert(to, track);
        }
        if let Some(w) = self.waves.remove(&from) {
            self.waves.insert(to, w);
        }
        if let Some(mut a) = self.auras.remove(&from) {
            a.heat.invalidate();
            self.auras.insert(to, a);
        }
        if let Some(p) = self.fields.remove(&from) {
            self.fields.insert(to, p);
        }
    }
    pub(super) fn forget(&mut self, slot: i32) {
        self.bursts.remove(&slot);
        self.tracks.remove(&slot);
        self.waves.remove(&slot);
        self.auras.remove(&slot);
        self.fields.remove(&slot);
        match slot {
            SLASH => {
                self.slash = None;
                self.slash_path = None;
            }
            NOISE => self.end_noise(),
            9996 | 9997 => self.rain[(9997 - slot) as usize] = None,
            _ => (),
        }
    }
    pub(super) fn clear_scene(&mut self) {
        self.tracks.retain(|slot, _| is_bust_slot(*slot));
        self.bursts.clear();
        self.waves.clear();
        self.auras.clear();
        self.fields.clear();
        self.forget(SLASH);
        self.noise = None;
        self.rain = [None, None];
    }
    pub(super) fn end_noise(&mut self) {
        self.noise = None;
    }
    pub(super) fn advance(&mut self, scene: &mut Scene, dt: u32, ordinary: &mut shake::Shake) {
        for b in self.bursts.values_mut() {
            scene.dirty |= b.step();
        }
        self.advance_tracks(scene, dt);
        scene.dirty |= self.feedback.tick();
        for w in self.waves.values_mut() {
            scene.dirty |= w.step();
        }
        // 5B77A9 / 5A9484: only advance while the companion image exists.
        for a in self.auras.values_mut() {
            a.heat.next_frame();
            if a.outline.is_none() {
                continue;
            }
            a.phase = (a.phase + 4) & 1023;
            a.tint = (192 + ((sine(i32::from(a.phase)) as i32 * 64) >> 16)).clamp(0, 255) as u8;
            scene.dirty = true;
        }
        for (&slot, field) in &mut self.fields {
            if let Some(size) = scene.sprites.get(&slot).and_then(|s| s.size) {
                field.step(size);
                scene.dirty = true;
            }
        }
        if let Some(z) = &mut self.slash {
            scene.dirty |= z.advance(&mut self.sequence_cues);
        }
        for (index, r) in self.rain.iter_mut().enumerate() {
            if !scene.sprites.contains_key(&(9997 - index as i32)) {
                *r = None;
            }
            if let Some(effect) = r {
                effect.step();
                scene.dirty = true;
            }
        }
        if let Some(noise) = &mut self.noise {
            if let Some(sprite) = scene.sprites.get(&NOISE) {
                if let Some(size) = sprite.size {
                    scene.dirty |= noise.step(size);
                }
            } else {
                self.noise = None;
            }
        }
        let main = step_shake(&mut self.motion, ordinary, dt);
        let bust = step_shake(&mut self.bust_motion, &mut self.bust, dt);
        self.main_offset = if scene.shake_targets.is_empty() {
            main
        } else {
            [0; 2]
        };
        if main != scene.image_offset || bust != self.bust_offset {
            scene.image_offset = main;
            self.bust_offset = bust;
            scene.dirty = true;
        }
    }
    pub(crate) fn draw(&self, scene: &Scene, out: &mut Layers, canvas: [u32; 2]) {
        if let Some(behind) = scene.neko_incoming_behind() {
            for (&slot, a) in &self.auras {
                if let (Some(asset), Some(base)) =
                    (&a.outline, out.get(&MeshSlot::new(slot, behind).id))
                {
                    // 5B7800 / 5A9085 submit the companion at the sprite
                    // origin, using its own texture, without the entry matrix.
                    let mut v = base.clone();
                    if let Some(object) = v.as_object_mut() {
                        object.remove("transform");
                        object.remove("filter");
                    }
                    if let Some([w, h]) = a.outline_size {
                        v["rect"][2] = json!(w);
                        v["rect"][3] = json!(h);
                    }
                    let id = aura::plane(750000 + slot as u32, behind);
                    v["id"] = json!(id);
                    v["order"][1] = json!(id);
                    v["paint"] =
                        json!({"kind":"image","asset":asset,"tint":[a.tint,a.tint,a.tint,a.tint]});
                    out.insert(id, v);
                }
            }
            // Aura calls the base renderer for the main picture but
            // submits its outline separately, without the wave (5A94EF).
            let target = |slot| MeshSlot::new(slot, behind);
            for (&slot, b) in &self.bursts {
                b.draw(out, target(slot), canvas);
            }
            for (&slot, w) in &self.waves {
                w.draw(out, target(slot), canvas);
            }
            for (&slot, field) in &self.fields {
                field.draw(out, target(slot), canvas);
            }
            for (index, r) in self.rain.iter().enumerate() {
                if let Some(effect) = r {
                    effect.draw(out, target(9997 - index as i32), canvas);
                }
            }
        }
        if let (Some(effect), Some(path)) = (&self.slash, &self.slash_path) {
            effect.draw(out, path);
        }
        if let Some(noise) = &self.noise
            && let Some(behind) = scene.neko_incoming_behind()
        {
            noise.draw(out, canvas, behind);
        }
        if self.main_offset != self.bust_offset {
            for (key, v) in out.range_mut(100002..=170001) {
                if is_bust_slot((*key - 100002) as i32) {
                    for i in 0..2 {
                        if let Some(x) = v["rect"][i].as_f64() {
                            v["rect"][i] =
                                json!(x - self.main_offset[i] as f64 + self.bust_offset[i] as f64);
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn execute(script: &Script, node: &Node, s: &mut State) -> Result<Output> {
    let a = &node.args;
    let fx = &mut s.neko.fx;
    match node.op {
        117 | 118 | 121 | 139 => return anime::begin(script, node, s),
        98 | 99 => {
            let slot = a[0];
            ensure!((0..=65535).contains(&slot), "invalid Neko wave slot {slot}");
            if node.op == 99 {
                // 4E1128 disables only this live image, even if a different
                // layer also has a running wave.
                s.scene.dirty |= fx.waves.remove(&slot).is_some();
                return Ok(Output::Continue);
            }
            // 4EA0C6 returns null for an absent layer. The sprite sheet,
            // scroll, sand, rain and noise setters point at 4F76EC (ret 4).
            if s.neko.actions.uses_custom_draw(slot)
                || fx.fields.contains_key(&slot)
                || (slot == NOISE && fx.noise.is_some())
                || ((9996..=9997).contains(&slot) && fx.rain[(9997 - slot) as usize].is_some())
                || (slot == 9998 && s.neko.sand.is_some())
                || (!s.scene.sprites.contains_key(&slot) && !s.scene.pictures.contains_key(&slot))
            {
                return Ok(Output::Continue);
            }
            let size = s
                .scene
                .sprites
                .get(&slot)
                .and_then(|sp| sp.size)
                .context("unsized Neko wave texture")?;
            let wave = wave::Wave::new(a, size);
            ensure!(wave.valid(), "invalid Neko wave dimensions");
            ensure!(
                fx.waves.len() < 16 || fx.waves.contains_key(&slot),
                "Neko wave mesh budget"
            );
            fx.waves.insert(slot, wave);
            s.scene.dirty = true;
        }
        74 => {
            ensure!(
                (0..=256).contains(&a[0]),
                "invalid Neko motion blur intensity"
            );
            fx.feedback.begin(a[0]);
            s.scene.dirty = true;
        }
        75 => {
            fx.feedback.end(a[0]);
            s.scene.dirty = true;
        }
        88 => {
            let slot = a[3];
            ensure!(
                (0..=65535).contains(&slot)
                    && (0..=3).contains(&a[0])
                    && a[1..=2].iter().all(|x| x.unsigned_abs() <= 32000),
                "invalid Neko aura placement"
            );
            // 4AAB76..4AABEB / 4DEE7A..4DEEF6: the flag selects the
            // sprite queue. The queued branch starts the ordinary entry
            // effect, in scene ticks. The outline has its own clock.
            ensure!(
                matches!(a[4], 0 | 1),
                "invalid Neko aura entry mode {}",
                a[4]
            );
            ensure!(
                fx.auras.len() < 128 || fx.auras.contains_key(&slot),
                "too many Neko auras"
            );
            let name = sjis(&script.bytes[node.strings[1].clone()])?;
            ensure!(!name.is_empty(), "empty Neko aura image");
            let modern = script.weather_base.context("unknown Neko aura edition")? == 111;
            if a[4] == 1 {
                actions::Actions::image_entry_ticks(a[5], a[6], script.fps, !modern)?;
            }
            let placement = match a[0] {
                0 => None,
                1 => Some((0, modern)),
                2 => Some((-170, modern)),
                _ => Some((170, modern)),
            };
            fx.forget(slot);
            s.neko.actions.forget(slot);
            if a[4] == 1 {
                s.neko
                    .actions
                    .start_image_entry(slot, a[5], a[6], script.fps, !modern)?;
            }
            s.scene.set_sprite(slot, a[1], a[2]);
            fx.auras.insert(
                slot,
                Aura {
                    placement,
                    outline: None,
                    outline_size: None,
                    heat: aura::Heat::new(a[7]),
                    phase: 0,
                    tint: 0,
                },
            );
            return Ok(Output::Picture(slot, name));
        }
        51 | 94 => {
            let name = if node.op == 51 {
                "sys/noise2_small.bmp".to_string()
            } else {
                sjis(&script.bytes[node.strings[1].clone()])?
            };
            ensure!(!name.is_empty(), "empty noise image");
            let modern = node.op == 94
                || script
                    .weather_base
                    .context("unknown NekoSDK noise edition")?
                    == 111;
            fx.forget(NOISE);
            s.neko.actions.forget(NOISE);
            s.scene.set_sprite(NOISE, 0, 0);
            fx.noise = Some(Noise {
                modern,
                ..Default::default()
            });
            return Ok(Output::Picture(NOISE, name));
        }
        53 | 54 | 55 | 115 | 145..=147 => {
            let portrait = node.op >= 145;
            let (motion, ordinary) = if portrait {
                (&mut fx.bust_motion, &mut fx.bust)
            } else {
                (&mut fx.motion, &mut s.neko.shake)
            };
            match node.op {
                53 | 145 => {
                    ordinary.begin(a[0], a[1])?;
                    *motion = None;
                }
                54 | 147 => {
                    ensure!(a[0] >= 0, "negative shake fade");
                    if a[0] == 0 {
                        *motion = None;
                        ordinary.end(0);
                    } else if let Some(m) = motion {
                        m.fade(a[0]);
                        return Ok(Output::Continue);
                    } else {
                        ordinary.end(a[0] as u32);
                        return Ok(Output::Continue);
                    }
                }
                _ => {
                    *motion = Some(Motion::new(a, node.op == 55)?);
                    ordinary.end(0);
                }
            }
            let offset = step_shake(motion, ordinary, 0);
            if portrait {
                fx.bust_offset = offset;
            } else {
                s.scene.image_offset = offset;
                fx.main_offset = if s.scene.shake_targets.is_empty() {
                    offset
                } else {
                    [0; 2]
                };
            }
            s.scene.dirty = true;
        }
        71 => {
            let (effect, output) = Slash::new(a)?;
            fx.slash = Some(effect);
            fx.slash_path = None;
            s.scene.dirty = true;
            return Ok(output);
        }
        72 => {
            s.scene.remove(SLASH);
            fx.forget(SLASH);
        }
        73 => {
            // 463DDE waits only while 100001 exists and its vfunc +2c
            // reports unfinished. Return code 1 ends the current tick.
            if let Some(effect) = &mut fx.slash {
                effect.waiting = effect.active();
            }
            ensure!(
                !s.scene.pictures.contains_key(&SLASH),
                "unsupported active Zangeki wait"
            );
            return Ok(Output::Present);
        }
        84 | 86 => {
            let ex = node.op == 86;
            let modern = script
                .weather_base
                .context("unknown NekoSDK rain edition")?
                == 111;
            let width = s.neko.canvas[0];
            ensure!(
                !modern || !ex || (1..=16384).contains(&width),
                "missing rain design canvas"
            );
            let r = rain::Rain::new(a, ex, modern, width)?;
            let slot = 9997 - i32::from(ex);
            s.scene.set_sprite(slot, 0, 0);
            s.neko.actions.forget(slot);
            fx.forget(slot);
            fx.rain[usize::from(ex)] = Some(r);
            return Ok(Output::Picture(slot, "sys/rain.bmp".into()));
        }
        95 => {
            let slot = a[0];
            ensure!(
                (0..=65535).contains(&slot)
                    && (fx.bursts.len() < 16 || fx.bursts.contains_key(&slot)),
                "invalid BeginParticle1 slot"
            );
            let mut names = Vec::new();
            let mut images = [None; 5];
            for (image, range) in images.iter_mut().zip(&node.strings[1..]) {
                let name = sjis(&script.bytes[range.clone()])?;
                if !name.is_empty() {
                    *image = Some(names.len());
                    names.push(name);
                }
            }
            let b = particle1::Burst::new(a, images)?;
            fx.forget(slot);
            s.neko.actions.forget(slot);
            s.scene.remove(slot);
            s.scene.dirty = true;
            fx.bursts.insert(slot, b);
            return Ok(Output::NekoParticles(slot, names));
        }
        150 => {
            let name = sjis(&script.bytes[node.strings[1].clone()])?;
            let slot = a[0];
            ensure!(
                !name.is_empty() && (0..=65535).contains(&slot),
                "invalid NekoSDK particle image"
            );
            let field = particles::Field::new(a)?;
            let retained = fx
                .fields
                .iter()
                .filter(|(k, _)| **k != slot)
                .map(|(_, f)| f.count())
                .sum::<usize>();
            ensure!(
                retained + field.count() <= 16384
                    && (fx.fields.len() < 128 || fx.fields.contains_key(&slot)),
                "NekoSDK particle budget"
            );
            fx.forget(slot);
            s.neko.actions.forget(slot);
            s.scene.set_sprite(slot, 0, 0);
            fx.fields.insert(slot, field);
            return Ok(Output::Picture(slot, name));
        }
        96 => {
            // 4E0EEF dispatches the ordinary logical layer delete.
            ensure!(!is_bust_slot(a[0]), "invalid particle layer");
            s.scene.remove(a[0]);
            s.neko.actions.forget(a[0]);
            fx.forget(a[0]);
        }
        _ => anyhow::bail!(
            "unsupported NekoSDK scene effect {} {:?}",
            node.op,
            &a[..10]
        ),
    }
    Ok(Output::Continue)
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn run(s: &mut State, op: u32, args: &[i32], modern: bool) -> Result<Output> {
        let mut raw = crate::tests::node(1, 2, op, b"");
        for (i, arg) in args.iter().enumerate() {
            raw[16 + i * 4..20 + i * 4].copy_from_slice(&arg.to_le_bytes());
        }
        let mut script =
            Script::new([NEKO_HEADER.to_vec(), 1u32.to_le_bytes().to_vec(), raw].concat())?;
        script.weather_base = Some(if modern { 111 } else { 101 });
        if op == 88 {
            script.fps = Some(60);
        }
        s.pc = 1;
        script.step(s)
    }
    fn draw(s: &State) -> Layers {
        let mut layers = s.scene.layers([640, 360]);
        s.neko.fx.draw(&s.scene, &mut layers, [640, 360]);
        layers
    }
    fn wave_sprite(s: &mut State, slot: i32) {
        s.scene.set_sprite(slot, 10, 11);
        s.scene.sprites.get_mut(&slot).unwrap().size = Some([6, 5]);
        s.scene.pictures.insert(slot, "wave.bmp".into());
    }

    #[test]
    fn wave_strips_signed_phase_retrigger_and_end() {
        let mut s = State::default();
        wave_sprite(&mut s, 5);
        let original = draw(&s);
        let start = [5, -64, 64, 5];
        run(&mut s, 98, &start, true).unwrap();
        let first = draw(&s);
        let paint = &first[&layer(5)]["paint"];
        assert_eq!(paint["kind"], "mesh");
        assert_eq!(paint["frame"]["textures"], json!(["wave.bmp"]));
        let part = &paint["frame"]["parts"][0];
        let xy = |n: usize| &part["positions"][n];
        assert_eq!(part["indices"].as_array().unwrap().len(), 18);
        assert_eq!(xy(0), &json!([10., 11.]));
        assert_eq!(xy(4), &json!([15., 13.]));
        assert_eq!(xy(11), &json!([16., 16.]));
        assert_eq!(part["uvs"][11], json!([1., 1.]));
        s.scene.dirty = false;
        s.neko.advance(&mut s.scene, 1);
        assert!(s.scene.dirty);
        let second = draw(&s);
        // At -64 the first x offset is -3, not -4; the next
        // strip at +64 moves independently in the other direction.
        let pts = &second[&layer(5)]["paint"]["frame"]["parts"][0]["positions"];
        assert_eq!(pts[0], json!([7., 11.]));
        assert_eq!(pts[4], json!([13., 13.]));
        let mut copy: State = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(draw(&copy), second);
        for dt in 1..=7 {
            copy.neko.advance(&mut copy.scene, dt * 41);
        }
        assert_eq!(draw(&copy), first);
        run(&mut s, 98, &start, true).unwrap();
        assert_eq!(draw(&s), first);
        run(&mut s, 99, &[5], true).unwrap();
        assert_eq!(draw(&s), original);
    }

    #[test]
    fn wave_transform_live_alpha_isolation_and_replacement() {
        let mut s = State::default();
        run(&mut s, 98, &[6, 128, 64, 4], true).unwrap();
        assert!(s.neko.fx.waves.is_empty());
        wave_sprite(&mut s, 6);
        wave_sprite(&mut s, 7);
        for id in [6, 7] {
            run(&mut s, 98, &[id, 128, 64, 4], true).unwrap();
        }
        s.neko.advance(&mut s.scene, 12);
        run(&mut s, 99, &[7], true).unwrap();
        let sprite = s.scene.sprites.get_mut(&6).unwrap();
        sprite.animate([10, 11, 2000, 1000, 128], 0).unwrap();
        sprite.turn(90);
        let out = draw(&s);
        let p = &out[&layer(6)]["paint"]["frame"]["parts"][0];
        assert_eq!(out[&layer(7)]["paint"]["kind"], "image");
        assert!(out[&layer(6)].get("transform").is_none());
        let xy = &p["positions"][0];
        assert!((xy[0].as_f64().unwrap() - 10.).abs() < 1e-5);
        assert!((xy[1].as_f64().unwrap() - 19.).abs() < 1e-5);
        assert!((p["colors"][0][3].as_f64().unwrap() - 128. / 255.).abs() < 1e-6);
        run(&mut s, 120, &[6, 9], true).unwrap();
        assert_eq!(draw(&s)[&layer(9)]["paint"]["kind"], "mesh");
        run(&mut s, 15, &[0, 0, 0, 9], true).unwrap();
        assert!(s.neko.fx.waves.is_empty());
        assert!(run(&mut s, 98, &[9, 1, 2, 3], true).is_err());
        assert!(run(&mut s, 98, &[65536], true).is_err());
        assert!(run(&mut s, 99, &[-2], true).is_err());
    }

    #[test]
    fn wave_does_not_distort_scroll_or_sheet_classes() {
        for op in [90, 16] {
            let mut s = State::default();
            let args = if op == 90 { [7, 0, 0, 2] } else { [0, 0, 0, 7] };
            run(&mut s, op, &args, true).unwrap();
            let sprite = s.scene.sprites.get_mut(&7).unwrap();
            sprite.size = Some([6, 5]);
            s.neko.sized(7, sprite).unwrap();
            s.scene.pictures.insert(7, "tile.bmp".into());
            let before = draw(&s);
            run(&mut s, 98, &[7, 128, 64, 2], true).unwrap();
            assert!(s.neko.fx.waves.is_empty());
            assert_eq!(draw(&s), before);
        }
    }

    #[test]
    fn queued_aura_fades_body_while_outline_ticks_independently() -> Result<()> {
        let frame = |s: &State| {
            let mut layers = s.scene.layers(s.neko.canvas);
            s.neko.draw_media(&s.scene, &mut layers, s.neko.canvas);
            s.neko.decorate(&s.scene, &mut layers, s.neko.canvas);
            s.neko.fx.draw(&s.scene, &mut layers, s.neko.canvas);
            layers
        };
        for modern in [false, true] {
            let mut s = State::default();
            s.neko.canvas = [640, 360];
            assert!(matches!(
                run(&mut s, 88, &[0, 12, 7, 4, 1, 1, 100], modern)?,
                Output::Picture(4, _)
            ));
            s.scene.sprites.get_mut(&4).unwrap().size = Some([120, 320]);
            s.scene.pictures.insert(4, "a.bmp".into());
            s.neko.fx.outline(4, "a_ol.bmp".into(), Some([116, 316]));
            assert_eq!(frame(&s)[&layer(4)]["paint"]["tint"][3], 0);
            for _ in 0..3 {
                s.neko.advance(&mut s.scene, 17);
            }
            s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko)?)?;
            assert!(run(&mut s, 88, &[0, 0, 0, 4, 1, 999, 100], modern).is_err());
            let mid = frame(&s);
            assert_eq!(mid[&layer(4)]["rect"], json!([12, 7, 120, 320]));
            assert_eq!(mid[&layer(4)]["paint"]["tint"][3], 127);
            assert_eq!(mid[&750004]["rect"], json!([12, 7, 116, 316]));
            assert!(mid[&750004]["paint"]["tint"][3].as_u64().unwrap() > 192);
            for _ in 0..3 {
                s.neko.advance(&mut s.scene, 17);
            }
            assert_eq!(frame(&s)[&layer(4)]["paint"]["tint"][3], 255);
            run(&mut s, 88, &[0, 0, 0, 4, 1, 2, 100], modern)?;
            let sp = s.scene.sprites.get_mut(&4).unwrap();
            sp.size = Some([120, 320]);
            s.neko.sized(4, sp)?;
            s.neko.fx.outline(4, "a_ol.bmp".into(), Some([116, 316]));
            s.neko.advance(&mut s.scene, 17);
            let zoom = frame(&s);
            assert!(zoom[&layer(4)]["transform"]["local_matrix"].is_array());
            assert!(zoom[&750004].get("transform").is_none());
            run(&mut s, 88, &[0, 0, 0, 4, 0, 999, 100], modern)?;
            assert!(!frame(&s).contains_key(&750004));
        }
        Ok(())
    }
    #[test]
    fn aura_placement_optional_outline_and_pulse() {
        for modern in [false, true] {
            let mut s = State::default();
            s.neko.canvas = [640, 360];
            assert!(
                matches!(run(&mut s,88,&[2,3,-2,4],modern).unwrap(),Output::Picture(4,p) if p=="N")
            );
            let sp = s.scene.sprites.get_mut(&4).unwrap();
            sp.size = Some([120, 320]);
            s.neko.sized(4, sp).unwrap();
            assert_eq!(&sp.pose[..2], if modern { &[413, 398] } else { &[93, 38] });
            s.scene.pictures.insert(4, "a.bmp".into());
            assert!(!draw(&s).contains_key(&750004));
            s.neko.fx.outline(4, "a_ol.bmp".into(), None);
            for _ in 0..32 {
                s.neko.advance(&mut s.scene, 17);
            }
            let out = draw(&s);
            assert_eq!(out[&750004]["rect"], out[&layer(4)]["rect"]);
            assert_eq!(out[&750004]["paint"]["tint"], json!([255, 255, 255, 255]));
            for _ in 0..64 {
                s.neko.advance(&mut s.scene, 17);
            }
            assert_eq!(draw(&s)[&750004]["paint"]["tint"][0], 128);
            run(&mut s, 96, &[4], modern).unwrap();
            assert!(!s.neko.fx.wants_outline(4));
        }
    }
    #[test]
    fn motion_blur_dispatch() {
        for modern in [false, true] {
            let mut s = State::default();
            run(&mut s, 74, &[225], modern).unwrap();
            assert!(s.neko.fx.blurring());
            run(&mut s, 75, &[2], modern).unwrap();
            s.neko.advance(&mut s.scene, 17);
            assert!(s.neko.fx.blurring());
            s.neko.advance(&mut s.scene, 17);
            assert!(!s.neko.fx.blurring());
            assert!(run(&mut s, 74, &[257], modern).is_err());
        }
    }
    #[test]
    fn noise_half_crop_ticks_and_restores_both_editions() {
        for modern in [false, true] {
            let mut s = State::default();
            assert!(
                matches!(run(&mut s,51,&[],modern).unwrap(),Output::Picture(10000,p) if p=="sys/noise2_small.bmp")
            );
            s.scene.sprites.get_mut(&NOISE).unwrap().size = Some([640, 360]);
            s.scene.pictures.insert(NOISE, "noise.bmp".into());
            let first = draw(&s)[&layer(NOISE)].clone();
            assert_eq!(first["uv"], json!([0., 0., 0.5, 0.5]));
            assert_eq!(
                first["rect"][2].as_f64(),
                Some(if modern { 320. } else { 640. })
            );
            for _ in 0..3 {
                s.neko.advance(&mut s.scene, 17);
                assert_eq!(draw(&s)[&layer(NOISE)], first);
            }
            let mut copy: State = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
            for state in [&mut s, &mut copy] {
                state.neko.advance(&mut state.scene, 17);
                assert_ne!(draw(state)[&layer(NOISE)]["uv"], first["uv"]);
            }
            assert_eq!(draw(&s), draw(&copy));
            run(&mut s, 52, &[], modern).unwrap();
            assert!(!draw(&s).contains_key(&layer(NOISE)));
            assert!(s.neko.fx.noise.is_none());
            assert!(matches!(run(&mut s,94,&[],true).unwrap(),Output::Picture(10000,p) if p=="N"));
        }
    }

    #[test]
    fn handheld_shake_phase_and_fade_are_frame_based() {
        let mut s = State::default();
        assert!(run(&mut s, 55, &[0, 4, 4, 2, 0], true).is_err());
        run(&mut s, 55, &[0, 4, 4, 2, 4], true).unwrap();
        for offset in [[0, 0], [4, 2], [0, 0], [-4, -2]] {
            s.neko.advance(&mut s.scene, 30);
            assert_eq!(s.scene.image_offset, offset);
        }
        run(&mut s, 54, &[2], true).unwrap();
        for _ in 0..2 {
            s.neko.advance(&mut s.scene, 1);
        }
        assert!(s.neko.fx.motion.is_none());
        assert_eq!(s.scene.image_offset, [0, 0]);
    }

    #[test]
    fn alternating_shake_and_bust_use_separate_managers() {
        let mut s = State::default();
        for slot in [1, 65537] {
            s.scene.pictures.insert(slot, "x.bmp".into());
        }
        let alternating = [0, 4, 90, 0, 7, 90, 0, 8, 10];
        run(&mut s, 115, &alternating, true).unwrap();
        s.neko.advance(&mut s.scene, 17);
        assert_eq!(s.scene.image_offset, [8, 4]);
        let layers = draw(&s);
        assert_eq!(layers[&layer(1)]["rect"][0], 8);
        assert_eq!(layers[&layer(65537)]["rect"][0].as_f64(), Some(0.));
        run(&mut s, 54, &[0], true).unwrap();
        run(&mut s, 145, &[1, 6], true).unwrap();
        assert_eq!(draw(&s)[&layer(65537)]["rect"][1].as_f64(), Some(6.));
        run(&mut s, 146, &alternating, true).unwrap();
        s.neko.advance(&mut s.scene, 17);
        assert_eq!(draw(&s)[&layer(65537)]["rect"][0].as_f64(), Some(8.));
        assert_eq!(s.scene.image_offset, [0, 0]);
        run(&mut s, 147, &[0], true).unwrap();
        assert_eq!(s.neko.fx.bust_offset, [0, 0]);
    }

    #[test]
    fn rain_and_point_emission_own_separate_animated_meshes() {
        for modern in [false, true] {
            let mut s = State::default();
            s.neko.canvas = [640, 360];
            assert!(run(&mut s, 84, &[0, 300, 4097], modern).is_err());
            for (op, id) in [(84, 9997), (86, 9996)] {
                let args = [8, 384, 128, 400, 300];
                assert!(
                    matches!(run(&mut s,op,&args,modern).unwrap(),Output::Picture(slot,p) if slot==id && p=="sys/rain.bmp")
                );
                s.scene.sprites.get_mut(&id).unwrap().size = Some([404, 6]);
                s.scene.pictures.insert(id, "sys/rain.bmp".into());
            }
            let first = draw(&s);
            assert!(s.neko.fx.valid());
            let m = &first[&layer(9997)]["paint"];
            assert_eq!(m["kind"], "mesh");
            assert_eq!(m["frame"]["textures"][0], "sys/rain.bmp");
            let p = &m["frame"]["parts"][0];
            let n = p["positions"].as_array().unwrap().len();
            assert!(n > 0);
            assert_eq!(n * 3, p["indices"].as_array().unwrap().len() * 2);
            assert_eq!(
                p["colors"][0],
                json!([200f32 / 255., 200f32 / 255., 200f32 / 255., 128f32 / 255.])
            );
            let c = first[&layer(9996)]["paint"]["frame"]["parts"][0]["colors"]
                .as_array()
                .unwrap();
            assert!(c.chunks_exact(4).any(|v| v[0][3] != v[1][3]));
            s.neko.advance(&mut s.scene, 16);
            let next = draw(&s);
            for id in [layer(9996), layer(9997)] {
                assert_ne!(
                    first[&id]["paint"]["frame"]["parts"][0]["positions"],
                    next[&id]["paint"]["frame"]["parts"][0]["positions"]
                );
            }
            run(&mut s, 85, &[], modern).unwrap();
            let layers = draw(&s);
            assert!(!layers.contains_key(&layer(9997)));
            assert!(layers.contains_key(&layer(9996)));
            run(&mut s, 87, &[], modern).unwrap();
            assert!(!draw(&s).contains_key(&layer(9996)));
            assert!(s.neko.fx.rain.iter().all(Option::is_none));
        }
    }

    #[test]
    fn slash_triple_switches_textures_and_waits_through_zoom() -> Result<()> {
        for modern in [false, true] {
            let mut s = State::default();
            // This class ignores the selected variant and has its own sequence.
            let Output::NekoSlash(path, sound) = run(&mut s, 71, &[2, 1, 0, 0, 77], modern)? else {
                panic!()
            };
            assert_eq!(path, "zan/zan000-003.bmp");
            assert_eq!(sound, "se/se_nuke25.ogg");
            let fx = &mut s.neko.fx;
            fx.slash_path = Some(path);
            assert_eq!(
                fx.slash_assets(),
                ["zan/zan000-004.bmp", "zan/zan000-002.bmp"]
            );
            assert!(fx.bind_slash_assets(vec![]).is_err());
            fx.bind_slash_assets(vec!["second.bmp".into(), "third.bmp".into()])?;
            assert!(fx.valid());
            run(&mut s, 73, &[], modern)?;
            for t in 1..=101 {
                assert!(s.neko.fx.blocked());
                s.neko.advance(&mut s.scene, 16);
                let sounds = s.neko.fx.take_sounds();
                if matches!(t, 24 | 47) {
                    assert!(
                        matches!(sounds.as_slice(),[Output::Sound(1024,s,false,100,0,0)] if s=="se/se_nuke25.ogg")
                    );
                } else {
                    assert!(sounds.is_empty());
                }
                let frames = draw(&s);
                match t {
                    11 | 34 | 57 => {
                        assert_eq!(
                            frames[&240001]["paint"]["color"],
                            json!([255, 255, 255, 255])
                        );
                        assert!(!frames.contains_key(&240002));
                    }
                    24 => {
                        assert_eq!(frames[&240002]["paint"]["asset"], "second.bmp");
                        assert_eq!(frames[&240002]["uv"], json!([0., 0.9f32, 1., 1.]));
                    }
                    47 => {
                        assert_eq!(frames[&240002]["paint"]["asset"], "third.bmp");
                        assert_eq!(frames[&240002]["uv"], json!([0., 0., 1., 0.1f32]));
                    }
                    85 => {
                        assert_eq!(frames[&240002]["paint"]["tint"][3], 128);
                        assert_eq!(frames[&240002]["rect"][2], 1200);
                        assert_eq!(frames[&240002]["rect"][3], 900);
                    }
                    100 | 101 => {
                        assert!(!frames.contains_key(&240002));
                        assert_eq!(frames[&240001]["paint"]["color"], json!([0, 0, 0, 255]));
                    }
                    _ => {}
                }
                if t == 30 {
                    s.neko.fx = serde_json::from_slice(&serde_json::to_vec(&s.neko.fx)?)?;
                    assert!(s.neko.fx.valid());
                }
            }
            assert!(!s.neko.fx.blocked());
            run(&mut s, 73, &[], modern)?;
            assert!(!s.neko.fx.blocked());
            run(&mut s, 72, &[], modern)?;
            assert!(!draw(&s).contains_key(&240001));
        }
        Ok(())
    }
    #[test]
    fn slash_break_hides_the_stroke_plays_delayed_sound_and_restores_alpha() -> Result<()> {
        for modern in [false, true] {
            let mut s = State::default();
            assert!(run(&mut s, 71, &[4, 1, 0, 0, 12], modern).is_err());
            let Output::NekoSlash(path, sound) = run(&mut s, 71, &[4, 1, 0, 0, 11], modern)? else {
                panic!()
            };
            assert_eq!(path, "zan/zan004-001.bmp");
            assert_eq!(sound, "se/se_bun01.ogg");
            s.neko.fx.slash_path = Some(path);
            s.neko.fx.bind_slash_assets(vec![])?;
            run(&mut s, 73, &[], modern)?;
            for t in 1..=57 {
                assert!(s.neko.fx.blocked());
                s.neko.advance(&mut s.scene, 16);
                let sounds = s.neko.fx.take_sounds();
                if t == 18 {
                    assert!(
                        matches!(sounds.as_slice(),[Output::Sound(1026,s,false,100,0,0)] if s=="se/se_bakin.ogg")
                    );
                } else {
                    assert!(sounds.is_empty());
                }
                let frames = draw(&s);
                match t {
                    1 => assert_eq!(frames[&240002]["rect"], json!([720, 0, 80, 600])),
                    11..=35 => {
                        assert!(!frames.contains_key(&240002));
                        let bg = if (14..25).contains(&t) { 0 } else { 255 };
                        assert_eq!(frames[&240001]["paint"]["color"][0], bg);
                    }
                    36 => {
                        assert_eq!(frames[&240002]["paint"]["tint"][3], 170);
                        assert_eq!(frames[&240002]["rect"], json!([-133, -100, 1066, 800]));
                    }
                    56 | 57 => assert!(!frames.contains_key(&240002)),
                    _ => {}
                }
            }
            assert!(!s.neko.fx.blocked());
        }
        Ok(())
    }

    #[test]
    fn slash_split_exchanges_two_sprites_and_zooms_about_bottom_edge() -> Result<()> {
        for modern in [false, true] {
            let mut s = State::default();
            let Output::NekoSlash(path, sound) = run(&mut s, 71, &[3], modern)? else {
                panic!()
            };
            assert_eq!(path, "zanobj/zan007-000.bmp");
            assert_eq!(sound, "se/se_bun02.ogg");
            s.neko.fx.slash_path = Some(path);
            s.neko.fx.bind_slash_assets(s.neko.fx.slash_assets())?;
            run(&mut s, 73, &[], modern)?;
            for t in 1..=169 {
                assert!(s.neko.fx.blocked());
                s.neko.advance(&mut s.scene, 16);
                let sounds = s.neko.fx.take_sounds();
                if t == 30 {
                    assert!(
                        matches!(sounds.as_slice(),[Output::Sound(1025,s,false,100,0,0)] if s=="se/se_gusya.ogg")
                    );
                } else {
                    assert!(sounds.is_empty());
                }
                let frames = draw(&s);
                match t {
                    1 => assert_eq!(frames[&240002]["rect"], json!([0, 0, 800, 60])),
                    11..=29 => assert!(!frames.contains_key(&240002)),
                    30 | 41 | 52 => assert_eq!(
                        frames[&240002]["paint"]["asset"],
                        format!("zanobj/zan002-{:03}.bmp", (t - 30) / 11)
                    ),
                    63 => {
                        assert_eq!(frames[&240002]["paint"]["asset"], "zanobj/zan002-003.bmp");
                        assert_eq!(frames[&240003]["paint"]["asset"], "zanobj/zan001-003.bmp");
                    }
                    64 => assert!(!frames.contains_key(&240003)),
                    148 => assert_eq!(frames[&240002]["rect"], json!([-50, -75, 900, 675])),
                    158 => {
                        assert!(!frames.contains_key(&240002));
                        assert_eq!(frames[&240003]["rect"], json!([-130, -137, 1060, 737]));
                        assert_eq!(frames[&240003]["paint"]["tint"][3], 128);
                    }
                    168 | 169 => assert!(!frames.contains_key(&240003)),
                    _ => {}
                }
            }
            assert!(!s.neko.fx.blocked());
        }
        Ok(())
    }
    #[test]
    fn slash_clash_uses_asset_sizes_and_does_not_cover_the_scene_between_hits() -> Result<()> {
        struct Sprites;
        impl ClientStorage for Sprites {
            fn read(&self, path: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
                let w: i32 = if path.relative().ends_with("002.bmp") {
                    320
                } else {
                    288
                };
                let mut bmp = vec![0; 26];
                bmp[..2].copy_from_slice(b"BM");
                bmp[18..22].copy_from_slice(&w.to_le_bytes());
                bmp[22..26].copy_from_slice(&322i32.to_le_bytes());
                Ok(bmp)
            }
            fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> crysirror_core::Result<()> {
                unreachable!()
            }
            fn remove(&self, _: &VfsPath) -> crysirror_core::Result<()> {
                unreachable!()
            }
            fn list(&self, _: Mount, _: &str) -> crysirror_core::Result<Vec<String>> {
                unreachable!()
            }
        }
        for modern in [false, true] {
            let mut s = State::default();
            let Output::NekoSlash(path, sound) = run(&mut s, 71, &[0], modern)? else {
                panic!()
            };
            assert!(sound.is_empty());
            let fx = &mut s.neko.fx;
            let paths = fx.slash_assets();
            assert_eq!(paths[4], "zanobj/zan006-000.bmp");
            fx.slash_sizes(&Sprites, &path, &paths)?;
            assert!(fx.slash_flare_size([[0, 10]; 2]).is_err());
            fx.slash_flare_size([[80, 60]; 2])?;
            fx.bind_slash_assets(paths)?;
            fx.slash_path = Some(path);
            assert!(fx.valid());
            run(&mut s, 73, &[], modern)?;
            for t in 1..=140 {
                assert!(s.neko.fx.blocked());
                s.neko.advance(&mut s.scene, 16);
                let sounds = s.neko.fx.take_sounds();
                match t {
                    9 | 32 | 53 => assert!(
                        matches!(sounds.as_slice(),[Output::Sound(1024,s,false,50,0,0)] if s=="se/se_kin01.ogg")
                    ),
                    68 => assert!(
                        matches!(sounds.as_slice(),[Output::Sound(1026,s,false,100,0,0)] if s=="se/se_bun01.ogg")
                    ),
                    96 => assert!(
                        matches!(sounds.as_slice(),[Output::Sound(1025,s,false,100,0,0)] if s=="se/se_kin02.ogg")
                    ),
                    _ => assert!(sounds.is_empty()),
                }
                let frame = draw(&s);
                match t {
                    1 => {
                        assert!(!frame.contains_key(&240001));
                        assert_eq!(frame[&240002]["rect"], json!([39, -11, 320, 322]));
                    }
                    2 | 25 | 46 | 83 | 96 => assert_eq!(
                        frame[&240001]["paint"]["color"],
                        json!([255, 255, 255, 255])
                    ),
                    9 => {
                        assert_eq!(frame[&240003]["rect"], json!([160, 120, 80, 60]));
                        assert_eq!(frame[&240003]["paint"]["tint"][3], 248);
                    }
                    24 => assert_eq!(frame[&240002]["paint"]["asset"], "zanobj/zan005-000.bmp"),
                    45 => assert_eq!(frame[&240002]["paint"]["asset"], "zanobj/zan005-001.bmp"),
                    109 => assert_eq!(frame[&240006]["rect"], json!([0, 0, 800, 600])),
                    124 => {
                        assert_eq!(frame[&240006]["rect"][3], 1400);
                        assert_eq!(frame[&240006]["paint"]["tint"][3], 128);
                    }
                    140 => assert!(!frame.contains_key(&240001)),
                    _ => {}
                }
            }
            assert!(!s.neko.fx.blocked());
        }
        Ok(())
    }
    #[test]
    fn slash_reveal_flash_wait_and_retained_final_image() {
        for modern in [false, true] {
            let mut s = State::default();
            assert!(run(&mut s, 71, &[5], modern).is_err());
            assert!(run(&mut s, 71, &[1, 0, 0, 0, 12], modern).is_err());
            for (variant, rect) in [
                (0, [0, 0, 800, 60]),
                (4, [0, 540, 800, 60]),
                (10, [0, 0, 80, 600]),
                (11, [720, 0, 80, 600]),
            ] {
                let Output::NekoSlash(path, sound) =
                    run(&mut s, 71, &[1, 0, 0, 0, variant], modern).unwrap()
                else {
                    panic!()
                };
                assert_eq!(sound, "se/se_bun02.ogg");
                if variant == 11 {
                    assert_eq!(path, "zan/zan004-001.bmp");
                }
                s.neko.fx.slash_path = Some(path);
                assert!(matches!(
                    run(&mut s, 73, &[], modern).unwrap(),
                    Output::Present
                ));
                for tick in 1..=18 {
                    assert!(s.neko.fx.blocked());
                    s.neko.advance(&mut s.scene, 16);
                    let frames = draw(&s);
                    if tick == 1 {
                        assert_eq!(frames[&240002]["rect"], json!(rect));
                    }
                    if (11..14).contains(&tick) {
                        assert_eq!(
                            frames[&240001]["paint"]["color"],
                            json!([255, 255, 255, 255])
                        );
                        assert!(!frames.contains_key(&240002));
                    }
                }
                assert!(!s.neko.fx.blocked());
                assert_eq!(draw(&s)[&240002]["uv"], json!([0., 0., 1., 1.]));
                run(&mut s, 72, &[], modern).unwrap();
                assert!(!draw(&s).contains_key(&240001));
                assert!(!draw(&s).contains_key(&240002));
            }
        }
    }

    #[test]
    fn particle1_uses_center_and_rgb_on_real_ticks() {
        let mut s = State::default();
        assert!(
            matches!(run(&mut s,95,&[3,0,1000,34,640,360],true).unwrap(),Output::NekoParticles(3,names) if names==["N"])
        );
        assert!(s.neko.fx.bind_particles(3, vec![], vec![]).is_err());
        s.neko
            .fx
            .bind_particles(3, vec!["dust.bmp".into()], vec![[21, 11]])
            .unwrap();
        assert!(s.neko.fx.valid());
        let start = draw(&s);
        assert_eq!(
            start[&layer(3)]["paint"]["frame"]["parts"][0]["positions"][0],
            json!([315., 177.5])
        );
        s.neko.advance(&mut s.scene, 33);
        let moved = draw(&s);
        let p = &moved[&layer(3)]["paint"]["frame"]["parts"][0];
        assert_eq!(p["positions"][0], json!([319., 177.5]));
        assert_eq!(
            p["colors"][0],
            json!([252f32 / 255., 252f32 / 255., 252f32 / 255., 1.])
        );
        assert!(run(&mut s, 95, &[3, 6], true).is_err());
        assert_eq!(draw(&s), moved);
        run(&mut s, 96, &[3], true).unwrap();
        assert!(!draw(&s).contains_key(&layer(3)));
    }

    #[test]
    fn replacing_particles_keeps_both_composites_distinct_and_restorable() -> Result<()> {
        fn emit(s: &mut State, name: &str) -> Result<()> {
            run(s, 95, &[3, 0, 1000, 34, 640, 360], true)?;
            s.neko
                .fx
                .bind_particles(3, vec![name.into()], vec![[10, 10]])
        }
        for kind in 1..=55 {
            let mut s = State::default();
            emit(&mut s, "old.bmp")?;
            let shown = draw(&s);
            run(&mut s, 96, &[3], true)?;
            emit(&mut s, "new.bmp")?;
            s.neko.media_transition(&mut s.scene, kind, 1024, &shown);
            s.scene.animate(256);
            let mut loaded: Scene = serde_json::from_slice(&serde_json::to_vec(&s.scene)?)?;
            assert!(loaded.valid());
            let image = draw(&s);
            let texture = |id| {
                image[&id]["paint"]["frame"]["textures"][0]
                    .as_str()
                    .unwrap()
            };
            let front = layer(3);
            let back = 300000 + front;
            if Scene::neko_paired(kind) {
                let (old, new) = if Scene::neko_outgoing(kind) {
                    (front, back)
                } else {
                    (back, front)
                };
                assert_eq!(texture(old), "old.bmp");
                assert_eq!(texture(new), "new.bmp");
                assert_eq!(image[&back]["order"][0], -99997);
            } else {
                assert_eq!(texture(front), "old.bmp");
                assert!(!image.contains_key(&back));
                loaded.animate(256);
                s.scene = loaded;
                assert_eq!(draw(&s)[&front]["paint"]["frame"]["textures"][0], "new.bmp");
            }
        }
        Ok(())
    }

    #[test]
    fn particle_ex_enters_from_below_and_is_deleted() {
        let mut s = State::default();
        assert!(run(&mut s, 150, &[7, 0, 4097], true).is_err());
        assert!(matches!(
            run(&mut s, 150, &[7, 0, 64, 20000, 270, 0, 0, 0], true).unwrap(),
            Output::Picture(7, _)
        ));
        s.scene.sprites.get_mut(&7).unwrap().size = Some([20, 20]);
        s.scene.pictures.insert(7, "dust.bmp".into());
        assert!(!draw(&s).contains_key(&layer(7)));
        for _ in 0..24 {
            s.neko.advance(&mut s.scene, 17);
        }
        let first = draw(&s);
        assert_eq!(
            first[&layer(7)]["paint"]["frame"]["textures"][0],
            "dust.bmp"
        );
        s.neko.advance(&mut s.scene, 17);
        assert_ne!(first[&layer(7)], draw(&s)[&layer(7)]);
        run(&mut s, 96, &[7], true).unwrap();
        assert!(s.neko.fx.fields.is_empty());
        assert!(!draw(&s).contains_key(&layer(7)));
    }

    #[test]
    fn logical_deletes_and_empty_slash_wait() {
        let mut s = State::default();
        for slot in [5, 6, SLASH] {
            s.scene.pictures.insert(slot, "asset.bmp".into());
        }
        run(&mut s, 96, &[5], true).unwrap();
        assert!(!s.scene.pictures.contains_key(&5));
        assert!(s.scene.pictures.contains_key(&6));
        assert!(run(&mut s, 73, &[], true).is_err());
        run(&mut s, 72, &[], true).unwrap();
        assert!(!s.scene.pictures.contains_key(&SLASH));
        assert!(matches!(
            run(&mut s, 73, &[], true).unwrap(),
            Output::Present
        ));
    }
}
