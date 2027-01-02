// SPDX-License-Identifier: MPL-2.0
//! Dish decoration presets and in-order sprite callbacks.
use super::*;

impl Sprites {
    pub(super) fn register_decoration(&mut self, v: &[V]) -> Result<i32> {
        let preset = std::array::from_fn(|i| arg(v, i, [0, 0, -1, -1, 30][i]));
        let index = arg(v, 5, -1) as usize;
        if let Some(entry) = self.decorations.get_mut(index) {
            *entry = preset;
            return Ok(index as i32);
        }
        ensure!(self.decorations.len() < 8192, "decoration limit");
        self.decorations.push(preset);
        Ok(self.decorations.len() as i32 - 1)
    }
    pub(super) fn decorate(&mut self, pos: [i32; 2], preset: i32, seed: &mut u32) -> Result<i32> {
        let Some(&[pattern, options, direction, speed, life]) =
            self.decorations.get(preset as usize)
        else {
            return Ok(-1);
        };
        let count = if options & 1024 != 0 {
            16
        } else if options & 512 != 0 {
            8
        } else if options & 256 != 0 {
            4
        } else {
            1
        };
        let mut random = |n| value::function(1, &[V::I(n)], true, seed).map(|v| v.int());
        let mut last = -1;
        for i in 0..count {
            let Some(id) = self.slots.iter().position(|s| s.0[0] == 0) else {
                return Ok(-1);
            };
            last = id as i32;
            let mut chr = pattern;
            for (bit, n) in [(4096, 2), (8192, 4)] {
                if options & bit != 0 {
                    chr = chr.wrapping_add(random(n)?);
                }
            }
            self.spawn(last, pos, chr, 0, 0)?;
            let dir = if direction < 0 {
                random(self.angles)?
            } else {
                direction.wrapping_add(i * (self.angles / count))
            };
            let rate = if speed < 0 {
                (random(50)? + 50) * if options & 32 != 0 { 2 } else { 1 }
            } else {
                speed
            };
            let angle =
                dir.rem_euclid(self.angles) as f64 * std::f64::consts::TAU / self.angles as f64;
            if life >= 0 {
                self.configure(
                    0x21b,
                    &[
                        V::I(last),
                        V::I(if options & 0x8000 != 0 { 11 } else { 1 }),
                        V::I(life),
                    ],
                )?;
            }
            let v = &mut self.slots[id].0;
            if options & 1 != 0 {
                v[0] |= 0x1000000;
                v[14] = 100;
            }
            if options & 2 == 0 {
                v[26] = 0;
            }
            if options & 4 == 0 {
                v[9..11].fill(0);
            }
            for (j, f) in [angle.sin(), angle.cos()].into_iter().enumerate() {
                v[3 + j] = (((f * 1024.) as i32) << 6).wrapping_mul(rate) / 100;
            }
            v[0] |= 512;
            if options & 64 != 0 {
                v[19] = random(self.angles)?;
            }
            if options & 24 != 0 {
                v[0] |= 0x800000;
            }
            if options & 16 != 0 {
                v[23] = 2;
            }
            if options & 8 != 0 {
                v[24..26].fill(512);
            }
            if options & 0x4000 != 0 {
                v[15] = 0x5ff;
            }
        }
        Ok(last)
    }
}
