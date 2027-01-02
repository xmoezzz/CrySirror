// SPDX-License-Identifier: MPL-2.0
//! Fixed point sprite motion. Sprite links affect presentation coordinates,
//! while position writes and distance searches use local coordinates.
use super::*;

const TIMED: i32 = 0x7e8000;

impl Sprites {
    pub(super) fn world(&self, s: &[i32; 32]) -> Option<[i32; 2]> {
        let mut v = s;
        let mut pos = [s[1], s[2]];
        for _ in 0..16 {
            if v[0] & 0x800 == 0 {
                break;
            }
            if v[20] & 0x10000 != 0 {
                let offset = self.maps.get(&(v[20] & 65535))?.scroll;
                return Some(std::array::from_fn(|i| {
                    pos[i].wrapping_sub(offset[i] << 16)
                }));
            }
            v = &self.slots.get(v[20] as usize)?.0;
            pos[0] = pos[0].wrapping_add(v[1]);
            pos[1] = pos[1].wrapping_add(v[2]);
        }
        Some(pos)
    }

    pub(super) fn near(&self, id: i32, group: i32, radius: i32) -> i32 {
        let Some(Sprite(src, _)) = self.slots.get(id as usize) else {
            return -1;
        };
        // With no explicit radius the runtime uses 9999 *raw* units.
        let mut limit = if radius == 0 {
            9999.
        } else {
            (radius << 16) as f64
        };
        let mut result = -1;
        for (i, Sprite(v, _)) in self.slots.iter().enumerate() {
            if i == id as usize || v[0] == 0 || v[8] & mask(group) == 0 {
                continue;
            }
            let distance = (v[1] as f64 - src[1] as f64).hypot(v[2] as f64 - src[2] as f64);
            if distance < limit {
                limit = distance;
                result = i as i32;
            }
        }
        result
    }

    pub(super) fn configure(&mut self, k: i32, args: &[V]) -> Result<i32> {
        let a = |i, d| arg(args, i, d);
        let (id, x, y, z) = (a(0, 0), a(1, 0), a(2, 0), a(3, 0));
        if id < 0 && k == 0x219 {
            self.defaults[..2].copy_from_slice(&[x, y]);
            return Ok(0);
        }
        let gain = a(1, 128);
        let axes = a(2, 3);
        if id < 0 && k == 0x21a {
            self.defaults[2..].copy_from_slice(&[gain, axes & 3]);
            return Ok(0);
        }
        if self.slots.get(id as usize).is_none() {
            return Ok(-1);
        }
        if k == 0x22c {
            let end = if a(1, -1) < 0 {
                self.slots.len()
            } else {
                (x as usize + 1).min(self.slots.len())
            };
            let option = a(5, 0);
            let offset = match option & 0xfff {
                0 => 1,
                1 => 3,
                2 => 9,
                4 => 17,
                _ => bail!("unsupported es_modaxis mode"),
            };
            let shift = if option & 4096 == 0 { 16 } else { 0 };
            let mut count = 0;
            for Sprite(s, _) in self.slots[..end].iter_mut().skip(id as usize) {
                if s[0] != 0 && s[8] & mask(y) != 0 {
                    s[offset] = s[offset].wrapping_add(z << shift);
                    s[offset + 1] = s[offset + 1].wrapping_add(a(4, 0) << shift);
                    count += 1;
                }
            }
            return Ok(count);
        }
        let target = self.slots.get(x as usize).map(|v| (v.0[1], v.0[2], v.1[2]));
        let Sprite(s, life) = &mut self.slots[id as usize];
        match k {
            0x219 => {
                s[9] = x.clamp(-32767, 32767);
                s[10] = y.clamp(-32767, 32767);
            }
            0x21a => {
                s[11] = gain.clamp(0, 256);
                s[12] = axes.max(0) & 3;
                if axes.max(0) & 16 == 0 {
                    s[0] = (s[0] & !0x6000) | (s[12] << 13);
                }
            }
            0x21b => {
                let (mode, duration) = (a(1, 1), a(2, 30));
                s[0] &= !TIMED;
                if s[0] & 256 == 0 || !(1..=13).contains(&mode) {
                    return Ok(-1);
                }
                let effect = match mode / 2 {
                    1 => 0x8000,
                    2 => 0x100000,
                    3 | 4 if duration > 0 => {
                        s[22] = duration;
                        if mode < 8 { 0x40000 } else { 0x20000 }
                    }
                    5 => 0x200000,
                    6 => 0x400000,
                    _ => 0,
                };
                if effect & 0x660000 != 0 {
                    s[16] = s[15] & 255;
                }
                s[0] |= effect | ((mode & 1) << 19);
                s[21] = duration;
            }
            0x22b => {
                if s[0] == 0 {
                    return Ok(-1);
                }
                if x < 0 {
                    s[0] &= !0x800;
                    s[20] = 0;
                } else {
                    if !matches!(y, 0 | 1) {
                        return Ok(-1);
                    }
                    s[0] |= 0x800;
                    s[20] = x | (y << 16);
                }
            }
            0x22d => {
                if s[0] & 256 == 0 {
                    return Ok(-1);
                }
                s[23] = x;
                s[24] = (y << 16) / 100;
                s[25] = (z << 16) / 100;
                if x | y | z == 0 {
                    s[0] &= !0x800000;
                } else {
                    s[0] |= 0x800000;
                }
                return Ok(id);
            }
            0x234 => {
                if x < 0 {
                    s[27] = -1;
                } else if let Some((tx, ty, _)) = target {
                    s[27] = x;
                    s[28] = tx.wrapping_sub(s[1]);
                    s[29] = ty.wrapping_sub(s[2]);
                } else {
                    return Ok(-2);
                }
            }
            0x23c => {
                match y {
                    0 => life[0] = x,
                    1 => {
                        life[2] = x;
                        return Ok(life[0]);
                    }
                    2 => {
                        life[1] = x.max(0);
                        return Ok(life[0]);
                    }
                    4 => life[0] = life[0].wrapping_sub(x),
                    5 => {
                        if let Some((_, _, power)) = target {
                            life[0] = life[0].wrapping_sub(power)
                        } else {
                            return Ok(-1);
                        }
                    }
                    _ => {}
                }
                life[0] = life[0].clamp(0, life[1].max(0));
                return Ok(life[0]);
            }
            _ => unreachable!(),
        }
        Ok(0)
    }
    pub(super) fn advance(&self, s: &mut [i32; 32]) -> Result<()> {
        let flags = s[0];
        if flags & 0x200 != 0 {
            for i in 1..=2 {
                s[i] = s[i].wrapping_add(s[i + 2]);
            }
        }
        if flags & 0x800000 != 0 {
            for (i, j) in [(17, 24), (18, 25), (19, 23)] {
                s[i] = s[i].wrapping_add(s[j]);
            }
        }
        let mut pos = self.world(s).unwrap_or_default();
        if flags & 0x400 != 0 {
            let pat = self.pattern(s[7])?;
            s[30] = 0;
            for i in [1, 0] {
                let old = s[1 + i];
                let acc = s[9 + i];
                s[1 + i] = old.wrapping_add(s[3 + i]);
                pos[i] = s[1 + i];
                s[3 + i] = s[3 + i].wrapping_add(acc << 8);
                if acc == 0 || s[12] & (1 << i) == 0 {
                    continue;
                }
                let edge = self.land[i].wrapping_sub(pat.rect[i + 2]) << 16;
                if if acc > 0 { pos[i] > edge } else { pos[i] < 0 } {
                    s[1 + i] = old;
                    pos[i] = old;
                    let speed = if acc > 0 {
                        s[3 + i].max(0)
                    } else {
                        s[3 + i].saturating_abs()
                    };
                    if speed < 0x18000 {
                        s[0] = (flags & !0x400) | 0x300;
                        s[3 + i] = 0;
                    } else {
                        let rebound = (speed & !65535).wrapping_mul(s[11]) >> 8;
                        s[3 + i] = if acc > 0 { -rebound } else { rebound };
                    }
                }
            }
        }
        for i in 0..2 {
            let x = pos[i] >> 16;
            let (low, high) = (self.area[i], self.area[i + 2]);
            if !(low..=high).contains(&x) {
                if flags & 0x1000 == 0 {
                    s[0] = 0;
                    return Ok(());
                }
                if flags & (0x2000 << i) != 0 {
                    let speed = s[3 + i].saturating_abs();
                    s[3 + i] = if x < low { speed } else { -speed };
                }
            }
        }
        let timer = s[21];
        if timer != 0 {
            let alpha = s[16].clamp(0, 255);
            if flags & 0x60000 != 0 {
                ensure!(s[22] > 0, "invalid fade duration");
                let left = if timer <= 1 {
                    0
                } else {
                    ((i64::from(timer) * i64::from(alpha)) / i64::from(s[22])).min(alpha as i64)
                        as i32
                };
                let level = if flags & 0x20000 != 0 {
                    alpha - left
                } else {
                    left
                };
                s[15] = (s[15] & !255) | level;
            }
            if flags & 0x600000 != 0 {
                let rate = match flags & 0x600000 {
                    0x200000 => 16,
                    0x400000 => 8,
                    _ => 2,
                };
                if timer < alpha / rate {
                    s[15] = (s[15] & !255) | (timer.saturating_sub(1).max(0) * rate);
                }
            }
            if timer > 0 {
                s[21] -= 1;
                if s[21] == 0 {
                    s[0] = if flags & 0x80000 != 0 {
                        0
                    } else {
                        s[0] & !TIMED
                    };
                }
            }
        }
        s[5] = s[5].wrapping_add(1);
        Ok(())
    }
}
