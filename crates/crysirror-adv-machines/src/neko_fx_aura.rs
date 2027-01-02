// SPDX-License-Identifier: MPL-2.0
//! The optional #aura_pos heat surfaces behind an ADVScript2 aura sprite.
//! 2007 5B8E94..5B914A / 2017 5A88BA..5A8AA4.
use super::*;
use crysirror_core::service::HostServices;

// One address per (16-bit sprite ID, 7-bit band). Keep the range
// disjoint from the 42/43 displacement maps starting at 0x54600000.
const HEAT_LEASES: u32 = 0x54800000;
const BANDS: usize = 128;
const PIXELS: usize = 1 << 20;
const PREHEAT_CELLS: usize = 128 << 20;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Heat {
    mode: i32,
    bands: Vec<Band>,
    drawn: bool,
}

#[derive(Serialize, Deserialize)]
struct Band {
    left: i32,
    w: usize,
    h: usize,
    phase: i32,
    power: i32,
    pixels: Vec<u8>,
    rng: Random,
    #[serde(skip)]
    dirty: bool,
}

impl Band {
    fn valid(&self) -> bool {
        self.left.unsigned_abs() <= 32768
            && (1..=4096).contains(&self.w)
            && (3..=4096).contains(&self.h)
            && self.pixels.len() == 4 * self.w * self.h
            && (0..1024).contains(&self.phase)
            && (1..=128).contains(&self.power)
    }

    fn tick(&mut self, mode: i32, limit: i32, update: bool) {
        self.phase = (self.phase + 1) & 1023;
        self.power = (self.power + 1).min(limit);
        if !update {
            return;
        }
        // 5B794B / 5A95B2. The three formats describe colours in BGR
        // memory order. Keep the simulation in host RGBA order instead.
        let (main, dim, clear, core, spark) = match mode {
            0 => (0, 1, 2, [128, 128, 0], [255, 255, 0]),
            1 => (2, 1, 0, [0, 128, 128], [0, 128, 255]),
            2 => (1, 2, 0, [0, 128, 128], [0, 255, 255]),
            // Both native switches fall through without modifying pixels.
            _ => return,
        };
        self.dirty = true;
        let q = self.w as i32 >> 2;
        let start = q + ((sine(self.phase + 128) as i32 * q) >> 16);
        let end = start + ((self.w as i32 - 2 * q) * self.power >> 7);
        let stride = self.w * 4;
        let src = stride * (self.h - 2);
        for (x, p) in self.pixels[src..src + stride]
            .chunks_exact_mut(4)
            .enumerate()
        {
            if (start..end).contains(&(x as i32)) {
                p[..3].copy_from_slice(&core);
            } else if self.rng.0.signed_remainder(3) == 0 {
                p[..3].copy_from_slice(&spark);
            } else {
                // 5B7AB0 / 5A96C7 zero only the low (blue) byte.
                p[2] = 0;
            }
        }
        // 5B7AD1..5B7E33 / 5A96DC..5A99C1. Top-to-bottom so reads
        // always see the old row and the old row below it. Only one
        // channel loses heat via the two bit masks.
        for y in 1..self.h - 1 {
            for x in 1..self.w - 1 {
                let i = y * stride + 4 * x;
                let mean = |channel: usize, here: u8, below: u8| {
                    let j = i + channel;
                    let p = &self.pixels;
                    ((u16::from(p[j - 4])
                        + u16::from(p[j + 4])
                        + u16::from(p[j] & here)
                        + u16::from(p[j + stride] & below))
                        >> 2) as u8
                };
                let high = mean(main, 255, 255);
                let low = mean(dim, 0xf9, 0xf2);
                let dst = i - stride;
                self.pixels[dst + main] = high;
                self.pixels[dst + dim] = low;
                self.pixels[dst + clear] = 0;
            }
        }
    }
}

impl Heat {
    pub(super) fn new(mode: i32) -> Self {
        Self {
            mode,
            ..Default::default()
        }
    }
    pub(super) fn invalidate(&mut self) {
        for band in &mut self.bands {
            band.dirty = true;
        }
    }
    pub(super) fn next_frame(&mut self) {
        self.drawn = false;
    }
    fn pixels(&self) -> usize {
        self.bands.iter().map(|b| b.pixels.len() / 4).sum()
    }
    fn parse(bytes: &[u8], mut budget: usize) -> Result<Vec<Band>> {
        // 49DBD0 / 47E16A consume one preamble record, then the
        // section name, followed by height, left, right until ##.
        let mut rows = bytes.split(|&b| b == b'\n').filter_map(|line| {
            let mut fields = anime::columns(line);
            let head = fields.next()?;
            Some([
                head,
                fields.next().unwrap_or_default(),
                fields.next().unwrap_or_default(),
            ])
        });
        if rows.nth(1).is_none_or(|row| row[0] != b"#aura_pos") {
            return Ok(Vec::new());
        }
        let mut work = PREHEAT_CELLS;
        let mut result = Vec::new();
        for row in rows {
            if row[0] == b"##" {
                break;
            }
            let h = anime::decimal(Some(row[0]))?;
            let left = anime::decimal(Some(row[1]))?;
            let right = anime::decimal(Some(row[2]))?;
            let w = i64::from(right) - i64::from(left);
            ensure!(
                result.len() < BANDS
                    && (1..=4096).contains(&w)
                    && (3..=4096).contains(&h)
                    && left.unsigned_abs() <= 32768,
                "invalid Neko #aura_pos surface"
            );
            let (w, h) = (w as usize, h as usize);
            budget = budget
                .checked_sub(w * h)
                .context("Neko aura surface budget")?;
            work = work
                .checked_sub((w * h).saturating_mul(h / 2))
                .context("Neko aura preheat budget")?;
            let mut band = Band {
                left,
                w,
                h,
                phase: 0,
                power: 1,
                pixels: vec![0; 4 * w * h],
                rng: Random::default(),
                dirty: true,
            };
            for p in band.pixels.chunks_exact_mut(4) {
                p[3] = 255;
            }
            // 5B90A6 / 5A8A16 warm up with mode zero even for blue
            // or cyan emitters. The live pass has a higher power cap.
            for _ in 0..h / 2 {
                band.tick(0, 40, true);
            }
            result.push(band);
        }
        Ok(result)
    }
}
// The four additive draws and the outline follow their owning sprite
// through both full-screen lists. Keep the original image leases until
// the outgoing list is discarded, even when the slot is immediately reused.
const BACK: u32 = 50_000_000;
pub(super) fn plane(id: u32, behind: bool) -> u32 {
    if behind { BACK + id } else { id }
}
pub(super) fn companion(id: u32, behind: bool) -> bool {
    let key = if behind { id.wrapping_sub(BACK) } else { id };
    (750000..750000 + 65536).contains(&key)
        || (10_000_000..10_000_000 + 4 * BANDS as u32 * 65536).contains(&key)
}

#[derive(Default)]
pub(super) struct Frozen {
    layers: Layers,
    leases: std::collections::BTreeSet<String>,
}
impl Effects {
    pub(in crate::neko) fn freeze_aura(&mut self, shown: &Layers) {
        self.frozen_aura.layers = shown
            .iter()
            .filter(|(k, _)| companion(**k, false))
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        self.frozen_aura
            .leases
            .extend(self.heat_leases.values().cloned());
    }
    pub(crate) fn aura_in_transition(&self) -> bool {
        !self.frozen_aura.layers.is_empty()
    }
    fn release_frozen_aura(&mut self, retire: &mut Vec<String>) {
        let old = std::mem::take(&mut self.frozen_aura);
        if !old.leases.is_empty() {
            let active = self
                .heat_leases
                .values()
                .collect::<std::collections::BTreeSet<_>>();
            retire.extend(old.leases.into_iter().filter(|p| !active.contains(p)));
        }
    }
    fn draw_frozen_aura(&self, scene: &Scene, layers: &mut Layers) {
        let Some((mode, step)) = scene.neko_screen_phase() else {
            return;
        };
        let behind = if Scene::neko_paired(mode) {
            !Scene::neko_outgoing(mode)
        } else if step < 512 {
            false
        } else {
            return;
        };
        for (&id, v) in &self.frozen_aura.layers {
            let mut v = v.clone();
            let key = plane(id, behind);
            v["id"] = json!(key);
            if behind {
                v["order"][0] = json!(v["order"][0].as_i64().unwrap_or_default() - 100000);
            }
            layers.insert(key, v);
        }
    }

    pub(super) fn valid_heat(&self) -> bool {
        self.auras.values().all(|a| {
            a.heat.bands.len() <= BANDS
                && (a.heat.bands.is_empty() || a.outline.is_some())
                && a.heat.bands.iter().all(Band::valid)
        }) && self.auras.values().map(|a| a.heat.pixels()).sum::<usize>() <= PIXELS
    }
    pub(crate) fn bind_aura(&mut self, slot: i32, bytes: &[u8]) -> Result<()> {
        let live = self
            .auras
            .iter()
            .filter(|(id, _)| **id != slot)
            .map(|(_, a)| a.heat.pixels())
            .sum::<usize>();
        let a = self
            .auras
            .get_mut(&slot)
            .context("Neko aura missing sprite")?;
        ensure!(a.outline.is_some(), "Neko aura missing outline");
        let bands = Heat::parse(bytes, PIXELS.saturating_sub(live))?;
        a.heat.bands = bands;
        a.heat.next_frame();
        Ok(())
    }
    pub(crate) fn discard_aura(&mut self, retire: &mut Vec<String>) {
        self.release_frozen_aura(retire);
        retire.extend(std::mem::take(&mut self.heat_leases).into_values());
    }
    pub(crate) fn draw_aura(
        &mut self,
        h: &mut dyn HostServices,
        id: ClientId,
        scene: &Scene,
        out: &mut Layers,
        retire: &mut Vec<String>,
    ) -> Result<()> {
        self.draw_heat(scene, out, retire, |key, w, height, pixels| {
            Ok(h.upload_rgba_lease(id, key, w, height, pixels.into())?
                .relative()
                .to_owned())
        })
    }
    fn draw_heat(
        &mut self,
        scene: &Scene,
        out: &mut Layers,
        retire: &mut Vec<String>,
        mut upload: impl FnMut(u32, u32, u32, &[u8]) -> Result<String>,
    ) -> Result<()> {
        if scene.neko_screen_phase().is_none() {
            self.release_frozen_aura(retire);
        } else {
            self.draw_frozen_aura(scene, out);
        }
        let frozen = &self.frozen_aura.leases;
        self.heat_leases.retain(|&(slot, i), path| {
            let keep = self
                .auras
                .get(&slot)
                .is_some_and(|a| i < a.heat.bands.len());
            if !keep && !frozen.contains(path) {
                retire.push(std::mem::take(path));
            }
            keep
        });
        let Some(behind) = scene.neko_incoming_behind() else {
            return Ok(());
        };
        for (&slot, a) in &mut self.auras {
            let target = MeshSlot::new(slot, behind);
            let Some(base) = out.get(&target.id) else {
                continue;
            };
            let [x, y] = [0, 1].map(|i| base["rect"][i].as_f64().unwrap_or_default() as i32);
            let heat = &mut a.heat;
            // 5B84CC / 5A8C48: one shared toggle per first draw of
            // each aura. A retried presentation must not tick it again.
            let first = !heat.drawn;
            if first {
                self.heat_tick = !self.heat_tick;
                heat.drawn = true;
                for b in &mut heat.bands {
                    b.tick(heat.mode, 128, self.heat_tick);
                }
            }
            for (i, b) in heat.bands.iter_mut().enumerate() {
                let index = slot as u32 * BANDS as u32 + i as u32;
                let key = (slot, i);
                let height = b.h - 2;
                if b.dirty || !self.heat_leases.contains_key(&key) {
                    let path = upload(
                        HEAT_LEASES + index,
                        b.w as u32,
                        height as u32,
                        &b.pixels[..height * b.w * 4],
                    )?;
                    if let Some(old) = self.heat_leases.insert(key, path.clone())
                        && old != path
                        && !frozen.contains(&old)
                    {
                        retire.push(old);
                    }
                    b.dirty = false;
                }
                let path = &self.heat_leases[&key];
                // 5B867C..5B889E / 5A8E4A..5A8FA0 submit the same
                // rectangle four times. 4B2E9F -> 4B17A9 uses
                // SRCCOLOR, ONE. The last two simulation rows stay hidden.
                for pass in 0..4 {
                    let id = plane(10_000_000 + 4 * index + pass, behind);
                    let mut v = json!({"id":id,"order":[target.z,4*i+pass as usize],
                        "rect":[x.saturating_add(b.left),y,b.w,height],
                        "paint":{"kind":"image","asset":path,"tint":[255,255,255,255]}});
                    actions::apply_color_blend(&mut v, false);
                    out.insert(id, v);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const POS: &[u8] = b"header\r\n#aura_pos\r\n6,2,10 // h,left,right\r\n##\r\n";
    #[test]
    fn heat_core_feeds_the_correct_two_channels_and_uses_masked_average() -> Result<()> {
        for (mode, expected) in [
            (0, [96, 96, 0, 255]),
            (1, [0, 96, 96, 255]),
            (2, [0, 96, 96, 255]),
        ] {
            let mut b = Heat::parse(POS, 48)?.pop().unwrap();
            assert_eq!((b.phase, b.power), (3, 4));
            b.phase = 255;
            b.power = 127;
            b.pixels.fill(0);
            for p in b.pixels.chunks_exact_mut(4) {
                p[3] = 255;
            }
            // Make both rows feeding (2,0) white. The primary channel
            // remains 255. Its neighbour loses (6+13) / 4.
            for (x, y) in [(1, 1), (2, 1), (3, 1), (2, 2)] {
                let j = (y * b.w + x) * 4;
                b.pixels[j..j + 4].fill(255);
            }
            b.tick(mode, 128, true);
            let j = (3 * b.w + 2) * 4;
            assert_eq!(&b.pixels[j..j + 4], &expected);
            let top = match mode {
                0 => [255, 250, 0, 255],
                1 => [0, 250, 255, 255],
                _ => [0, 255, 250, 255],
            };
            assert_eq!(&b.pixels[8..12], &top);
        }
        assert!(Heat::parse(POS, 47).is_err());
        assert!(Heat::parse(b"title\n#aura_pos\n2,0,16", PIXELS).is_err());
        assert!(Heat::parse(b"title\n#aura_pos\n40,30,10", PIXELS).is_err());
        assert!(Heat::parse(b"title\n#another_table\n3,0,2", PIXELS)?.is_empty());
        Ok(())
    }

    #[test]
    fn outgoing_heat_and_outline_stay_together_until_the_last_frame() -> Result<()> {
        for kind in [1, 2, 6] {
            let mut s = State::default();
            let canvas = [640, 360];
            s.neko.canvas = canvas;
            super::super::tests::run(&mut s, 88, &[0, 12, 8, 4, 0, 0, 0, 2], true)?;
            s.scene.pictures.insert(4, "sprite.bmp".into());
            s.neko.fx.outline(4, "sprite_ol.bmp".into(), Some([80, 48]));
            s.neko.fx.bind_aura(4, POS)?;
            let mut shown = s.scene.layers(canvas);
            let mut retire = vec![];
            s.neko
                .fx
                .draw_heat(&s.scene, &mut shown, &mut retire, |_, _, _, _| {
                    Ok("live/one".into())
                })?;
            s.neko.fx.draw(&s.scene, &mut shown, canvas);
            s.neko.fx.forget(4);
            s.scene.remove(4);
            s.neko.media_transition(&mut s.scene, kind, 1024, &shown);
            s.scene.animate(256);
            let mut layers = s.scene.layers(canvas);
            s.neko
                .fx
                .draw_heat(&s.scene, &mut layers, &mut retire, |_, _, _, _| {
                    panic!("unexpected upload")
                })?;
            assert!(retire.is_empty());
            let behind = kind == 2;
            assert_eq!(
                layers
                    .values()
                    .filter(|v| v["paint"]["asset"] == "live/one")
                    .count(),
                4
            );
            assert_eq!(
                layers[&plane(750004, behind)]["paint"]["asset"],
                "sprite_ol.bmp"
            );
            assert!(s.neko.fx.aura_in_transition());
            s.scene.animate(768);
            let mut end = s.scene.layers(canvas);
            s.neko
                .fx
                .draw_heat(&s.scene, &mut end, &mut retire, |_, _, _, _| {
                    panic!("unexpected upload")
                })?;
            assert!(!s.neko.fx.aura_in_transition());
            assert_eq!(retire, ["live/one"]);
        }
        Ok(())
    }

    #[test]
    fn aura_script_uploads_four_additive_passes_once_and_restores_pixels() -> Result<()> {
        for modern in [false, true] {
            let mut s = State::default();
            s.neko.canvas = [640, 360];
            super::super::tests::run(&mut s, 88, &[0, 12, 8, 4, 0, 0, 0, 2], modern)?;
            s.scene.pictures.insert(4, "sprite.bmp".into());
            let fx = &mut s.neko.fx;
            fx.outline(4, "sprite_ol.bmp".into(), Some([80, 48]));
            fx.bind_aura(4, POS)?;
            assert_eq!(fx.auras[&4].heat.mode, 2);
            let mut out = s.scene.layers(s.neko.canvas);
            let mut retire = Vec::new();
            let mut image = Vec::new();
            fx.draw_heat(&s.scene, &mut out, &mut retire, |lease, w, h, p| {
                assert_eq!(lease, 0x54800200);
                assert_eq!((w, h, p.len()), (8, 4, 8 * 4 * 4));
                image = p.to_vec();
                Ok("live/heat".into())
            })?;
            assert!(image.chunks_exact(4).any(|p| p[1] > 0 || p[2] > 0));
            let passes: Vec<_> = out.values().filter(|v| v["blend"] == "add").collect();
            assert_eq!(passes.len(), 4);
            for layer in passes {
                assert_eq!(layer["rect"], json!([14, 8, 8, 4]));
                assert_eq!(layer["paint"]["asset"], "live/heat");
                assert!(layer["filter"]["program"]["glsl"].is_string());
            }
            fx.draw_heat(&s.scene, &mut out, &mut retire, |_, _, _, _| {
                panic!("duplicate upload")
            })?;
            assert_eq!(fx.auras[&4].heat.bands[0].phase, 4);
            fx.auras.get_mut(&4).unwrap().heat.next_frame();
            fx.draw_heat(&s.scene, &mut out, &mut retire, |_, _, _, _| {
                panic!("half-rate upload")
            })?;
            assert_eq!(fx.auras[&4].heat.bands[0].phase, 5);
            let mut restored: Effects = serde_json::from_slice(&serde_json::to_vec(fx)?)?;
            assert!(restored.valid_heat());
            fx.discard_aura(&mut retire);
            assert_eq!(retire, ["live/heat"]);
            restored.draw_heat(&s.scene, &mut out, &mut retire, |_, _, _, p| {
                assert_eq!(p, image);
                Ok("live/restored".into())
            })?;
            restored.forget(4);
            restored.draw_heat(&s.scene, &mut out, &mut retire, |_, _, _, _| {
                panic!("deleted aura")
            })?;
            assert_eq!(retire, ["live/heat", "live/restored"]);
        }
        Ok(())
    }
}
