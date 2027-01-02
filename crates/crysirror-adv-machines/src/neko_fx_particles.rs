// SPDX-License-Identifier: MPL-2.0
//! CTransBeginParticleEx (4E0DD3). A single texture, equally spaced
//! horizontal strata, per-point angle, velocity and lateral oscillation.
//! The older six-class BeginParticle1 dispatch is a separate family.
use super::*;
use glam::Vec2;

#[derive(Serialize, Deserialize)]
struct Particle {
    xy: Vec2,
    delta: Vec2,
    phase: f32,
    rate: f32,
    amount: f32,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Field(Vec<Particle>);
impl Field {
    pub(super) fn new(a: &[i32; 32]) -> Result<Self> {
        ensure!(
            (0..=4096).contains(&a[2]) && (0..=360).contains(&a[5]),
            "invalid particle field"
        );
        let mut field = Self(Vec::with_capacity(a[2] as usize));
        if a[2] == 0 {
            return Ok(field);
        }
        // 5ACA33, fields +98..+AC: count, speed, heading, spread,
        // phase increment, displacement. No pre-roll for this class.
        let mut rng = Random::default();
        let mut random = |n| rng.0.signed_remainder(n);
        let stride = 1_280_000 / a[2];
        for i in 0..a[2] {
            let angle = (a[4].wrapping_sub(a[5] / 2).wrapping_add(random(a[5])) as f32
                * (512. / 360.)) as i32;
            let x = (i * stride + random(stride)) as f32 / 1000.;
            let y = (720 + random(720)) as f32;
            let speed = a[3] as f32 / 1000. * (1. + (random(40) - 20) as f32 / 100.);
            let rate = a[6] as f32 / 1000. * (1. + (random(40) - 20) as f32 / 100.);
            let phase = random(512000) as f32 / 1000.;
            let angle = angle & 511;
            let delta = Vec2::new(sine(angle + 128), sine(angle)) * (speed / 65536.);
            field.0.push(Particle {
                xy: Vec2::new(x, y),
                delta,
                phase,
                rate,
                amount: a[7] as f32 / 1000.,
            });
        }
        ensure!(field.valid(), "invalid particle trajectory");
        Ok(field)
    }
    pub(super) fn valid(&self) -> bool {
        self.0.len() <= 4096
            && self.0.iter().all(|p| {
                p.xy.is_finite()
                    && p.delta.is_finite()
                    && p.delta.abs().max_element() <= 16384.
                    && p.phase.is_finite()
                    && p.rate.abs() <= 512.
                    && p.amount.abs() <= 16384.
            })
    }
    pub(super) fn step(&mut self, size: [i32; 2]) {
        // 5ACD4D. The original positive Y branch at 5ACEDF compares
        // velocity again (not position), unlike its positive X branch.
        for p in &mut self.0 {
            p.xy += p.delta;
            p.phase += p.rate;
            if p.delta.x < 0. && p.xy.x < -(size[0] as f32) {
                p.xy.x = 1280.;
            }
            if p.delta.x > 0. && p.xy.x > 1280. {
                p.xy.x = -(size[0] as f32);
            }
            if p.delta.y < 0. && p.xy.y < -(size[1] as f32) {
                p.xy.y = 720.;
            }
            if p.delta.y > 720. {
                p.xy.y = -(size[1] as f32);
            }
            if p.phase > 512. {
                p.phase -= 512.;
            }
        }
    }
    pub(super) fn draw(&self, layers: &mut Layers, slot: MeshSlot, canvas: [u32; 2]) {
        let Some(base) = layers.remove(&slot.id) else {
            return;
        };
        let scale = canvas[0] as f32 / 1280.;
        let size = Vec2::new(
            base["rect"][2].as_f64().unwrap_or_default() as f32,
            base["rect"][3].as_f64().unwrap_or_default() as f32,
        ) * scale;
        let mut positions = Vec::new();
        let mut uvs = Vec::new();
        let mut indices = Vec::new();
        for p in &self.0 {
            let direction = if p.delta == Vec2::ZERO {
                Vec2::Y
            } else {
                p.delta.normalize().perp()
            };
            let xy = p.xy * scale + direction * (p.amount * sine(p.phase as i32) / 65536.);
            if xy.x >= canvas[0] as f32
                || xy.y >= canvas[1] as f32
                || xy.x + size.x <= 0.
                || xy.y + size.y <= 0.
            {
                continue;
            }
            let first = positions.len() as u32;
            for uv in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
                positions.push((xy + size * uv).to_array());
                uvs.push(uv.to_array());
            }
            indices.extend([first, first + 1, first + 2, first + 2, first + 1, first + 3]);
        }
        if positions.is_empty() {
            return;
        }
        let id = slot.id;
        let part = json!({"id":"field","texture":0,"positions":positions,"uvs":uvs,
            "colors":vec![[1.;4];positions.len()],"indices":indices,"blend":"normal","masks":[],"invert_mask":false,"visible":true});
        layers.insert(id,json!({"id":id,"order":[slot.z,id],"rect":[0,0,canvas[0],canvas[1]],
            "paint":{"kind":"mesh","frame":{"size":canvas,"textures":[base["paint"]["asset"]],"parts":[part]}}}));
    }
    pub(super) fn count(&self) -> usize {
        self.0.len()
    }
}
