// SPDX-License-Identifier: MPL-2.0
//! BeginRain/BeginRainEx. The two live emitters own different logical
//! slots. Native positions are in sixteenths, not time-scaled pixels.
use super::*;
use glam::Vec2;

#[derive(Serialize, Deserialize)]
struct Drop {
    point: [i32; 2],
    delta: [i32; 2],
    angle: i32,
    alpha: [i32; 2],
    gain: f64,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Rain {
    rng: Random,
    drops: Vec<Drop>,
    source: Option<[i32; 2]>,
    rotation: i32,
    count: i32,
    speed: i32,
    extent: [i32; 2],
}

impl Rain {
    pub(super) fn new(a: &[i32; 32], ex: bool, modern: bool, width: u32) -> Result<Self> {
        // 4AB900 and 4AB990 also push a trailing boolean in 2007.
        // 5B65A0 / 5B6B10 pop it but never read it. 4E04D8 / 4E0541
        // no longer pass it. It does not select a blend mode.
        let extent = if modern { [1280, 720] } else { [800, 600] };
        // 4E6436: the Ex constructor does not forward rotation. Its
        // fourth/fifth operands are the centre of the point emitter.
        let source = ex.then(|| {
            [a[3], a[4]].map(|v| {
                if modern {
                    (v as f32 * width as f32 / 1280.) as i32
                } else {
                    v
                }
            })
        });
        let mut r = Self {
            rng: Random::default(),
            drops: Vec::new(),
            source,
            rotation: if ex { 0 } else { a[0] & 255 },
            count: a[2],
            speed: a[1],
            extent,
        };
        ensure!(r.valid(), "invalid NekoSDK rain parameters");
        // 5B6849 / 5B6DC8 and 5A689F / 5A7841.
        for _ in 0..1000 {
            r.step();
        }
        Ok(r)
    }

    pub(super) fn valid(&self) -> bool {
        matches!(self.extent, [800, 600] | [1280, 720])
            && self
                .source
                .is_none_or(|p| p.iter().all(|v| v.unsigned_abs() <= 65536))
            && (0..=4096).contains(&self.count)
            && (0..=32767).contains(&self.speed)
            && (0..=255).contains(&self.rotation)
            && self.drops.len() <= self.count as usize + 171
            && self.drops.iter().all(|d| {
                (0..512).contains(&d.angle)
                    && d.point.iter().all(|v| v.unsigned_abs() <= 2_000_000)
                    && d.delta.iter().all(|v| v.unsigned_abs() <= 32768)
                    && (-128..=255).contains(&d.alpha[0])
                    && (0..=255).contains(&d.alpha[1])
                    && (0.0..820.0).contains(&d.gain)
            })
    }

    fn spawn(&mut self) {
        let [w, h] = self.extent;
        let mut random = |n| self.rng.0.signed_remainder(n);
        let plane = random(3);
        let angle = if self.source.is_some() {
            random(512)
        } else {
            (random(11) - 10) & 511
        };
        random(20480); // random scale is consumed but not used by these draw calls
        let origin = if let Some([x, y]) = self.source {
            [x + random(20) - 10 - 202, y + random(20) - 10]
        } else {
            match random(4) {
                0 => [-888, random(h * 3 / 2) - h * 3 / 20],
                1 => [w + 888, random(h * 3 / 2) - h * 3 / 20],
                2 => [random(w * 3 / 2) - w * 3 / 20, -888],
                _ => [random(w * 3 / 2) - w * 3 / 20, h + 888],
            }
        };
        let v = self.speed;
        let speed = match plane {
            0 => v - v / 4 + random(v / 2),
            1 => v / 2 - v / 8 + random(v / 4),
            _ => v / 3 - v / 8 + random(v / 4),
        };
        if self.source.is_some() {
            random(512);
        }
        if speed == 0 {
            return;
        }
        let delta = [
            -(((sine(angle + 384) as i32).wrapping_mul(speed)) >> 16),
            ((sine(angle + 256) as i32).wrapping_mul(speed)) >> 16,
        ];
        self.drops.push(Drop {
            point: origin.map(|x| 16 * x),
            delta,
            angle,
            alpha: if self.source.is_some() {
                [-128, 0]
            } else {
                [128, 128]
            },
            // 5B546A multiplies by the stored f32 constant. 5A8032
            // divides by the f64 50.0 instead.
            gain: if self.source.is_none() {
                0.
            } else if self.extent == [800, 600] {
                f64::from(speed) * f64::from(0.02_f32)
            } else {
                f64::from(speed) / 50.
            },
        });
    }

    pub(super) fn step(&mut self) {
        // 5A692A, 5A78CC. The comparison includes equality. It can
        // overshoot the requested count by one burst.
        let n = self.drops.len() as i32;
        if n <= self.count {
            let divisor = if n < self.count / 3 { 128 } else { 24 };
            let burst = self.rng.0.signed_remainder(self.count / divisor).max(5);
            for _ in 0..burst {
                self.spawn();
            }
        }
        let [w, h] = self.extent;
        self.drops.retain_mut(|d| {
            for i in 0..2 {
                d.point[i] = d.point[i].saturating_add(d.delta[i]);
                // 5B5472..5B54B0 / 5A8059..5A80BF convert to integer
                // *after* adding. A negative tail advances by ceil(gain)
                // until it crosses zero, while the head uses floor(gain).
                d.alpha[i] = ((f64::from(d.alpha[i]) + d.gain) as i32).min(255);
            }
            let [x, y] = d.point.map(|v| v / 16);
            (if (128..384).contains(&d.angle) {
                x >= -404
            } else {
                x <= w + 404
            }) && (if d.angle < 256 {
                y >= -404
            } else {
                y <= h + 404
            })
        });
    }

    // 5A71E7 & 5A8163 submit textured quads, with different left and
    // right vertex alphas for the point emitter. Use the host mesh paint
    // to keep both ends, including drops with one fully transparent end.
    pub(super) fn draw(&self, layers: &mut Layers, slot: MeshSlot, canvas: [u32; 2]) {
        let Some(base) = layers.remove(&slot.id) else {
            return;
        };
        let Some(path) = base["paint"]["asset"].as_str() else {
            return;
        };
        let [w, h] = [2, 3].map(|i| base["rect"][i].as_f64().unwrap_or_default() as f32);
        if w <= 0. || h <= 0. {
            return;
        }
        // 5B6718/5B6C9D and 5A6776/5A7718 allocate W x 20, clear to
        // transparent, then copy the image at (0,0). Elide transparent
        // padding, but clip taller sources without stretching the UVs.
        let height = h.min(20.);
        let mut positions = Vec::new();
        let mut uvs = Vec::new();
        let mut colors = Vec::new();
        let mut indices = Vec::new();
        let pivot = Vec2::new(202., 3.);
        let global = Vec2::new(400., 300.);
        let spin = |angle: i32| Vec2::new(sine(angle + 128), sine(angle)) / 65536.;
        let rotation = spin(self.rotation * 2);
        let rgb = if self.source.is_some() {
            1.
        } else {
            200. / 255.
        };
        for drop in &self.drops {
            let alpha = drop.alpha.map(|v| v.clamp(0, 200) as f32 / 255.);
            if alpha == [0., 0.] {
                continue;
            }
            let local = spin(-drop.angle);
            let center = Vec2::from_array(drop.point.map(|x| (x / 16) as f32)) + pivot;
            let p = positions.len() as u32;
            for [u, v] in [[0, 0], [1, 0], [0, 1], [1, 1]] {
                let uv = Vec2::new(u as f32, v as f32 * height / h);
                let xy = (uv * Vec2::new(w, h) - pivot) * Vec2::new(0.5, 0.3);
                let pos = rotation.rotate(local.rotate(xy) + center - global) + global;
                positions.push(pos.to_array());
                uvs.push(uv.to_array());
                colors.push([rgb, rgb, rgb, alpha[u]]);
            }
            indices.extend([p, p + 1, p + 2, p + 2, p + 1, p + 3]);
        }
        if positions.is_empty() {
            return;
        }
        let id = slot.id;
        let part = json!({"id":"rain","texture":0,"positions":positions,"uvs":uvs,
            "colors":colors,"indices":indices,"blend":"normal","masks":[],"invert_mask":false,"visible":true});
        layers.insert(
            id,
            json!({"id":id,"order":[slot.z,id],"rect":[0,0,canvas[0],canvas[1]],
            "paint":{"kind":"mesh","frame":{"size":canvas,"textures":[path],"parts":[part]}}}),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_rain_adds_fraction_before_truncation_and_clamps_draw_alpha() {
        for extent in [[800, 600], [1280, 720]] {
            let mut rain = Rain {
                rng: Random::default(),
                drops: vec![Drop {
                    point: [0, 0],
                    delta: [0, 0],
                    angle: 0,
                    alpha: [-2, 199],
                    gain: 1.5,
                }],
                source: Some([0, 0]),
                rotation: 0,
                count: 0,
                speed: 75,
                extent,
            };
            rain.step();
            assert_eq!(rain.drops[0].alpha, [0, 200]);
            rain.step();
            assert_eq!(rain.drops[0].alpha, [1, 201]);
            let mut layers = Layers::new();
            layers.insert(
                layer(9996),
                json!({"rect":[0,0,404,40],"paint":{"asset":"rain.bmp"}}),
            );
            rain.draw(&mut layers, MeshSlot::new(9996, false), [800, 600]);
            let part = &layers[&layer(9996)]["paint"]["frame"]["parts"][0];
            assert_eq!(part["colors"][0][3], json!(1f32 / 255.));
            assert_eq!(part["colors"][1][3], json!(200f32 / 255.));
            assert_eq!(part["uvs"][3], json!([1., 0.5]));
            let y = |i: usize| part["positions"][i][1].as_f64().unwrap();
            assert!((y(2) - y(0) - 6.).abs() < 0.001);
        }
    }
}
