// SPDX-License-Identifier: MPL-2.0
//! CTransBeginParticle1 (4E0CA8 / 4E2F26). The six classes selected at
//! 5AC7F9 share a point list and a renderer, not ParticleEx's wrap logic.
use super::*;
use glam::Vec2;

#[derive(Serialize, Deserialize)]
struct Point {
    texture: usize,
    xy: Vec2,
    delta: Vec2,
    intensity: f32,
    change: f32,
    phase: f32,
    frequency: f32,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Burst {
    kind: i32,
    rate: f32,
    count: u32,
    origin: Vec2,
    magnitude: f32,
    heading: i32,
    width: i32,
    images: [Option<usize>; 5],
    paths: Vec<String>,
    sizes: Vec<[u32; 2]>,
    rng: Random,
    points: Vec<Point>,
}

fn unit(angle: i32) -> Vec2 {
    Vec2::new(sine(angle.wrapping_add(128)), sine(angle)) / 65536.
}

impl Effects {
    pub(crate) fn bind_particles(
        &mut self,
        slot: i32,
        paths: Vec<String>,
        sizes: Vec<[u32; 2]>,
    ) -> Result<()> {
        let b = self
            .bursts
            .get_mut(&slot)
            .context("missing BeginParticle1")?;
        ensure!(
            paths.len() == b.images.iter().flatten().count()
                && paths.len() == sizes.len()
                && paths
                    .iter()
                    .all(|p| !p.is_empty() && VfsPath::new(Mount::Asset, p).is_ok())
                && sizes.iter().flatten().all(|n| (1..=16384).contains(n)),
            "invalid BeginParticle1 textures"
        );
        b.paths = paths;
        b.sizes = sizes;
        Ok(())
    }
}

impl Burst {
    pub(super) fn new(a: &[i32; 32], images: [Option<usize>; 5]) -> Result<Self> {
        let kind = a[1];
        ensure!(
            (0..=5).contains(&kind) && a[3] >= 0 && images.iter().any(Option::is_some),
            "invalid BeginParticle1"
        );
        let scale = match kind {
            0 | 1 => 30,
            2 | 3 => 6,
            _ => 60,
        };
        let count = a[3].checked_mul(scale).context("particle density")? as u32 / 1000;
        let mut b = Self {
            kind,
            rate: a[2] as f32 / 1000.,
            count,
            origin: Vec2::new(a[4] as f32, a[5] as f32),
            magnitude: a[7] as f32 / 1000. * 30.,
            heading: a[8],
            width: a[9],
            images,
            paths: vec![],
            sizes: vec![],
            rng: Random::default(),
            points: vec![],
        };
        ensure!(b.bounded(), "BeginParticle1 trajectory budget");
        match kind {
            0 | 1 => {
                for i in 0..count {
                    b.radial(Some((i * 512 / count) as i32));
                }
            }
            5 => {
                for _ in 0..1000 {
                    b.step();
                }
            } // 5AC348: full updates, including RNG
            _ => {}
        }
        Ok(b)
    }

    fn bounded(&self) -> bool {
        // Reject pathological streams at construction, never trim live points.
        let life = match self.kind {
            0 | 1 => 1.,
            2 | 3 => (64. / self.rate).ceil() + 2.,
            4 | 5 => {
                let v = unit(self.heading).abs();
                let slow = if v.min_element() == 0. {
                    v.max_element()
                } else {
                    v.min_element()
                };
                (1536. / (slow * 8. * self.rate)).ceil() + 2.
            }
            _ => return false,
        };
        self.rate.is_finite()
            && (self.kind <= 1 || self.rate > 0.)
            && self.count <= 4096
            && self.count as f32 * life <= 65536.
    }
    pub(super) fn valid(&self) -> bool {
        let n = self.paths.len();
        self.bounded()
            && self.origin.is_finite()
            && self.magnitude.is_finite()
            && n > 0
            && self.rng.0.state().0.iter().any(|word| *word != 0)
            && self.images.iter().flatten().copied().eq(0..n)
            && self
                .paths
                .iter()
                .all(|s| !s.is_empty() && VfsPath::new(Mount::Asset, s).is_ok())
            && self.sizes.len() == n
            && self.sizes.iter().flatten().all(|x| (1..=16384).contains(x))
            && self.points.len() <= 65536
            && self.points.iter().all(|p| {
                p.texture < n
                    && p.xy.is_finite()
                    && p.delta.is_finite()
                    && p.phase.is_finite()
                    && p.frequency.is_finite()
                    && p.intensity.is_finite()
                    && p.change.is_finite()
            })
    }
    fn texture(&mut self) -> usize {
        // Preserve holes and RNG consumption of the five-way retry loop.
        loop {
            if let Some(i) = self.images[(self.rng.0.next_u32() % 5) as usize] {
                return i;
            }
        }
    }
    fn radial(&mut self, fixed: Option<i32>) {
        let texture = self.texture();
        let angle = fixed.unwrap_or_else(|| (self.rng.0.next_u32() & 511) as i32);
        // 5AB24F: signed remainder, inclusive endpoints. Equal or
        // reversed limits do not exclude a candidate in this branch.
        let lo = self.heading.wrapping_sub(self.width / 2) % 512;
        let hi = self.heading.wrapping_add(self.width / 2) % 512;
        if lo < hi && !(lo..=hi).contains(&angle) {
            return;
        }
        let inward = self.kind & 1 != 0;
        let speed = self.rate * if inward { -8. } else { 8. };
        let d = unit(angle);
        let xy = if inward {
            self.origin + (d * (512. + speed)).trunc()
        } else {
            self.origin
        };
        self.points.push(Point {
            texture,
            xy,
            delta: d * speed,
            intensity: if inward { 0. } else { 255. },
            change: self.rate
                * if inward {
                    4.
                } else if self.kind == 0 {
                    -3.
                } else {
                    -4.
                },
            phase: 0.,
            frequency: speed * 0.6,
        });
    }
    fn ellipse(&mut self) {
        if self.rng.0.next_u32() % 10 != 0 {
            return;
        }
        // 5ABFB6 adds 2^32 on negative conversion: unsigned subtraction.
        let jitter = (self.rng.0.next_u32() % 200).wrapping_sub(100);
        let speed = (self.rate as f64 * (8. + jitter as f64 * 0.02)) as f32;
        let texture = self.texture();
        let d = unit((self.rng.0.next_u32() & 1023) as i32);
        self.points.push(Point {
            texture,
            xy: Vec2::new(640., 300.) + d * Vec2::new(768., 512.),
            delta: unit(self.heading) * speed,
            intensity: 255.,
            change: 0.,
            phase: (self.rng.0.next_u32() & 1023) as f32,
            frequency: speed * 0.6,
        });
    }
    pub(super) fn step(&mut self) -> bool {
        if self.kind >= 2 && self.count != 0 {
            for _ in 0..self.rng.0.next_u32() % self.count {
                if self.kind >= 4 {
                    self.ellipse();
                } else {
                    self.radial(None);
                }
            }
        }
        let dirty = !self.points.is_empty();
        self.points.retain_mut(|p| {
            p.xy += p.delta;
            p.phase += p.frequency;
            p.intensity += p.change;
            match self.kind {
                0 | 2 => p.intensity > 0.,
                1 | 3 => p.intensity < 255.,
                // 5AC1F1 clears the deletion flag on either valid axis.
                _ => {
                    (p.delta.x < 0. && p.xy.x >= -128.)
                        || (p.delta.x > 0. && p.xy.x <= 1408.)
                        || (p.delta.y < 0. && p.xy.y >= -212.)
                        || (p.delta.y > 0. && p.xy.y <= 812.)
                }
            }
        });
        dirty
    }
    pub(super) fn draw(&self, out: &mut Layers, slot: MeshSlot, canvas: [u32; 2]) {
        if self.paths.is_empty() {
            return;
        }
        let scale = canvas[0] as f32 / 1280.;
        let mut parts = Vec::new();
        // Preserve draw order for overlapping particles of different textures.
        let mut remaining = self.points.as_slice();
        while let Some(first) = remaining.first() {
            let texture = first.texture;
            let n = remaining
                .iter()
                .take_while(|p| p.texture == texture)
                .count();
            let (run, tail) = remaining.split_at(n);
            remaining = tail;
            let [w, h] = self.sizes[texture];
            let half = Vec2::new((w / 2) as f32, (h / 2) as f32);
            let size = Vec2::new(w as f32, h as f32) * scale;
            let mut positions = Vec::new();
            let mut indices = Vec::new();
            let mut uvs = Vec::new();
            let mut colors = Vec::new();
            for p in run {
                let axis = if p.delta == Vec2::ZERO {
                    Vec2::Y
                } else {
                    p.delta.normalize().perp()
                };
                let xy =
                    (p.xy - half) * scale + axis * (self.magnitude * sine(p.phase as i32) / 65536.);
                if xy.x >= canvas[0] as f32
                    || xy.y >= canvas[1] as f32
                    || xy.x + size.x <= 0.
                    || xy.y + size.y <= 0.
                {
                    continue;
                }
                // 5AAF16 packs ffRRGGBB. Brightness is not opacity.
                let i = (p.intensity as i32 & 255) as f32 / 255.;
                let k = positions.len() as u32;
                for uv in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
                    positions.push((xy + uv * size).to_array());
                    uvs.push(uv.to_array());
                    colors.push([i, i, i, 1.]);
                }
                indices.extend([k, k + 1, k + 2, k + 2, k + 1, k + 3]);
            }
            if !positions.is_empty() {
                parts.push(json!({"id":format!("particle1-{}",parts.len()),"texture":texture,"positions":positions,"uvs":uvs,
                    "colors":colors,"indices":indices,"blend":"normal","masks":[],"invert_mask":false,"visible":true}));
            }
        }
        if parts.is_empty() {
            return;
        }
        let id = slot.id;
        out.insert(
            id,
            json!({"id":id,"order":[slot.z,id],"rect":[0,0,canvas[0],canvas[1]],
            "paint":{"kind":"mesh","frame":{"size":canvas,"textures":self.paths,"parts":parts}}}),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn effect(kind: i32, density: i32, heading: i32, width: i32) -> Burst {
        let mut a = [0; 32];
        a[..10].copy_from_slice(&[11, kind, 1000, density, 640, 360, 0, 0, heading, width]);
        let mut b = Burst::new(&a, [None, Some(0), None, None, Some(1)]).unwrap();
        b.paths = vec!["one.bmp".into(), "two.bmp".into()];
        b.sizes = vec![[8, 8], [16, 16]];
        b
    }
    #[test]
    fn radial_sector_and_lifetime() {
        // Four candidates at 0/128/256/384, sector 0..=256.
        let mut b = effect(0, 134, 128, 256);
        assert_eq!(b.points.len(), 3);
        b.step();
        assert_eq!(b.points[1].xy, Vec2::new(640., 368.));
        for _ in 1..84 {
            b.step();
        }
        assert_eq!(b.points[0].intensity, 3.);
        b.step();
        assert!(b.points.is_empty());
        let mut b = effect(1, 34, 0, 0);
        assert_eq!(b.points[0].xy, Vec2::new(1144., 360.));
        for _ in 0..63 {
            b.step();
        }
        assert_eq!(b.points[0].xy, b.origin);
        assert_eq!(b.points[0].intensity, 252.);
        b.step();
        assert!(b.points.is_empty());
    }
    #[test]
    fn streamed_particles_step_on_birth_and_resume_texture_lottery() {
        for kind in [2, 3] {
            let mut b = effect(kind, 1000, 0, 0);
            assert!(b.points.is_empty());
            for _ in 0..32 {
                b.step();
                if !b.points.is_empty() {
                    break;
                }
            }
            assert_eq!(b.points[0].intensity, if kind == 2 { 251. } else { 4. });
            let mut resumed: Burst =
                serde_json::from_value(serde_json::to_value(&b).unwrap()).unwrap();
            for _ in 0..10 {
                b.step();
                resumed.step();
            }
            assert!(resumed.valid());
            assert_eq!(
                serde_json::to_value(&b).unwrap(),
                serde_json::to_value(&resumed).unwrap()
            );
        }
    }
    #[test]
    fn ellipse_preroll_matches_one_thousand_live_ticks() {
        let mut live = effect(4, 1000, 128, 0);
        assert!(live.points.is_empty());
        for _ in 0..1000 {
            live.step();
        }
        let warm = effect(5, 1000, 128, 0);
        assert!(!warm.points.is_empty());
        let mut a = Layers::new();
        let mut b = Layers::new();
        live.draw(&mut a, MeshSlot::new(11, false), [1280, 720]);
        warm.draw(&mut b, MeshSlot::new(11, false), [1280, 720]);
        assert_eq!(a, b);
        let frame = &a[&layer(11)]["paint"]["frame"];
        assert_eq!(frame["textures"], json!(["one.bmp", "two.bmp"]));
        for index in [0, 1] {
            assert!(
                frame["parts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|p| p["texture"] == index)
            );
        }
    }
}
