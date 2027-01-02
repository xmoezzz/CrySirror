// SPDX-License-Identifier: MPL-2.0
//! Dish sprite parameters are guest 16.16 coordinates. Pattern pixels
//! remain on the host Canvas, just like gcopy sources.
use super::*;
use command::Host;
mod collision;
mod dynamics;
mod effects;
mod maps;
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Pattern {
    source: i32,
    rect: [i32; 4],
    rate: i32,
    hit: Option<[i32; 4]>,
    put: [i32; 2],
    effect: i32,
    wait: i32,
    next: i32,
}
// Numeric HSP field IDs through XREVCHR, plus life/maximum/power. No native object pointers.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Sprite([i32; 32], [i32; 3]);
#[derive(Default, Serialize, Deserialize)]
pub struct Sprites {
    slots: Vec<Sprite>,
    patterns: BTreeMap<i32, Pattern>,
    max: i32,
    angles: i32,
    offset: [i32; 2],
    area: [i32; 4],
    size: [i32; 4],
    defaults: [i32; 4],
    land: [i32; 2],
    hit: Option<[i32; 4]>,
    put: [i32; 2],
    pub frame: u32,
    maps: BTreeMap<i32, maps::Map>,
    map_limit: i32,
    link: Option<i32>,
    map_flags: i32,
    callbacks: BTreeMap<usize, u32>,
    decorations: Vec<[i32; 5]>,
    scaling: bool,
    no_clip: bool,
    resolution: [i32; 2],
}
fn edit(old: i32, n: i32, op: i32) -> i32 {
    match op {
        1 => old | n,
        2 => old & !n,
        _ => n,
    }
}
fn mask(v: i32) -> i32 {
    if v == 0 { -1 } else { v }
}
impl Pattern {
    fn bounds(self, s: &[i32; 32], sprites: &Sprites) -> [i64; 4] {
        let mut b = [0; 4];
        for i in 0..2 {
            let size = i64::from(self.rect[i + 2]);
            let width = size * i64::from(self.rate) / 100;
            let (offset, width) = self.hit.map_or(((size - width) / 2, width), |h| {
                (i64::from(h[i]), i64::from(h[i + 2]))
            });
            let zoom = i64::from(s[17 + i]);
            let adjust = if s[17] == 65536 && s[18] == 65536 {
                0
            } else if sprites.scaling {
                -(zoom >> 1)
            } else {
                (size * (65536 - zoom)) >> 1
            };
            b[i] = i64::from(sprites.world(s).unwrap_or_default()[i]) + offset * zoom + adjust;
            b[i + 2] = b[i] + width * zoom;
        }
        b
    }
    fn put(
        self,
        g: &mut Screen,
        [x, y]: [i32; 2],
        display: (bool, Option<[i32; 2]>),
        effect: i32,
        zoom: [i32; 2],
        angle: f64,
    ) -> Result<()> {
        let mode = if effect < 0 { self.effect } else { effect };
        ensure!(
            matches!(mode >> 8, 0..=6),
            "unsupported Dish pattern effect {mode}"
        );
        let pos = std::array::from_fn(|i| {
            [x, y][i].wrapping_add(if display.0 {
                self.put[i]
            } else {
                self.put[i].wrapping_mul(zoom[i]) >> 16
            })
        });
        if let Some(size) = display.1 {
            let deform = zoom != [65536; 2] || angle != 0.;
            for i in 0..2 {
                let width = i64::from(self.rect[i + 2]);
                let center = i64::from(pos[i]) + if deform { width / 2 } else { 0 };
                let extent = (width * i64::from(zoom[i])) >> 16;
                if center + extent <= 0
                    || center - if deform { extent } else { 0 } > i64::from(size[i])
                {
                    return Ok(());
                }
            }
        }
        g.sprite(self.source, self.rect, pos, zoom, angle, mode)
    }
}
impl Sprites {
    pub fn valid(&self) -> bool {
        if self.slots.is_empty() {
            return self.patterns.is_empty() && self.max == 0;
        }
        self.slots.len() <= 8192
            && self.decorations.len() <= 8192
            && self.callbacks.keys().all(|&i| i < self.slots.len())
            && (1..=64).contains(&self.map_limit)
            && self
                .maps
                .iter()
                .all(|(i, m)| (0..self.map_limit).contains(i) && m.valid())
            && (1..=8192).contains(&self.max)
            && (64..=65536).contains(&self.angles)
            && self.size[..2].iter().all(|v| (1..=8192).contains(v))
            && self.patterns.iter().all(|(n, p)| {
                (0..self.max).contains(n)
                    && p.rect[2..].iter().all(|v| (1..=8192).contains(v))
                    && (0..=1000).contains(&p.rate)
            })
    }
    fn pattern(&self, n: i32) -> Result<Pattern> {
        self.patterns
            .get(&n)
            .copied()
            .context("unknown Dish pattern")
    }
    fn spawn(
        &mut self,
        id: i32,
        [x, y]: [i32; 2],
        w: i32,
        option: i32,
        priority: i32,
    ) -> Result<()> {
        let pat = self.pattern(w)?;
        let mut v = [0; 32];
        v[0] = 256;
        v[17] = 65536;
        v[18] = 65536;
        v[1] = x << 16;
        v[2] = y << 16;
        v[6] = pat.wait;
        v[7] = w;
        v[8] = 1;
        v[9..13].copy_from_slice(&self.defaults);
        v[27] = -1;
        v[26] = self.map_flags;
        self.callbacks.remove(&(id as usize));
        if let Some(link) = self.link {
            v[0] |= 0x800;
            v[20] = 0x10000 | link;
        }
        v[13] = option;
        v[14] = priority;
        v[15] = pat.effect;
        self.slots[id as usize] = Sprite(v, [100, 100, 1]);
        Ok(())
    }
    fn display(&self) -> (bool, Option<[i32; 2]>) {
        (self.scaling, (!self.no_clip).then_some(self.resolution))
    }
}
impl Machine {
    fn draw_sprites(&mut self, p: &Program, h: &mut Host, args: &[V]) -> Result<i32> {
        let a = |i, d| arg(args, i, d);
        let start = a(0, 0).max(0) as usize;
        if start >= self.sprites.slots.len() {
            return Ok(-1);
        }
        let mode = a(2, 0);
        ensure!(mode & !31 == 0, "unsupported es_draw mode");
        let (lo, hi) = (a(3, -1), a(4, -1));
        let filter = lo >= 0 && hi >= lo;
        let mut ids: Vec<_> = self
            .sprites
            .slots
            .iter()
            .enumerate()
            .skip(start)
            .take(a(1, -1) as usize)
            .filter(|(_, s)| !filter || (lo..=hi).contains(&s.0[14]))
            .map(|(i, _)| i)
            .collect();
        ids.reverse();
        ids.sort_by_key(|&i| self.sprites.slots[i].0[0] & 0x1000000);
        if filter && mode & 16 == 0 {
            ids.sort_by_key(|&i| self.sprites.slots[i].0[14])
        }
        let count = ids.len() as i32;
        for id in ids {
            if self.sprites.slots[id].0[0] == 0 {
                continue;
            }
            let mut state = self.sprites.slots[id].0;
            let s = &mut state;
            ensure!(s[0] & !0x1ffffff == 0, "unsupported sprite flags");
            if mode & 1 == 0 && s[0] & 256 != 0 {
                if s[0] & 512 != 0 && s[26] & 256 != 0 {
                    let done = self.sprites.vector(id, s, &mut self.vars, &mut self.seed)?;
                    if done {
                        s[0] &= !512;
                    }
                    if s[0] != 0 {
                        self.sprites.advance(s)?;
                        if done && s[0] != 0 {
                            s[0] |= 512;
                        }
                    }
                } else {
                    self.sprites.advance(s)?;
                }
                self.sprites.slots[id].0 = *s;
                if s[0] == 0 {
                    continue;
                }
            }
            if mode & 4 == 0
                && let Some(&target) = self.sprites.callbacks.get(&id)
            {
                self.internal.irq = [id as i32, s[8], s[7]];
                self.synchronous_callback(p, h, target)?;
                *s = self
                    .sprites
                    .slots
                    .get(id)
                    .context("sprite table changed in callback")?
                    .0;
                if s[0] == 0 {
                    continue;
                }
            }
            let display = self.sprites.display();
            let blink = match s[0] & 0x108000 {
                0 => 0,
                0x8000 => 1,
                0x100000 => 2,
                _ => 4,
            };
            if s[0] & 0x10000 != 0 || self.sprites.frame & blink != 0 {
                continue;
            }
            let Some([x, y]) = self.sprites.world(s) else {
                self.sprites.slots[id].0[0] = 0;
                continue;
            };
            let s = &mut self.sprites.slots[id].0;
            let pat = self
                .sprites
                .patterns
                .get(&s[7])
                .context("unbound Dish pattern")?;
            if mode & 8 == 0 && s[0] & 0x10000 == 0 {
                pat.put(
                    &mut self.gfx,
                    [
                        (x >> 16).saturating_add(self.sprites.offset[0]),
                        (y >> 16).saturating_add(self.sprites.offset[1]),
                    ],
                    display,
                    s[15],
                    [s[17], s[18]],
                    -std::f64::consts::TAU * (s[19] as f64) / self.sprites.angles as f64,
                )?;
            }
            if mode & 2 == 0 && s[6] > 0 {
                s[6] -= 1;
                if s[6] == 0 {
                    if pat.next < 0 {
                        s[0] = 0;
                        continue;
                    }
                    s[7] = pat.next;
                    s[6] = self
                        .sprites
                        .patterns
                        .get(&pat.next)
                        .context("unknown linked pattern")?
                        .wait;
                }
            }
            if s[0] & 255 != 0 {
                s[0] -= 1;
                if s[0] & 255 == 0 {
                    s[0] = 0
                }
            }
        }
        Ok(count)
    }
}
impl Machine {
    pub fn sprite(&mut self, p: &Program, h: &mut Host, k: i32, t: &mut &[Token]) -> Result<()> {
        if k == 0x228 {
            return self.map_bind(p, h, t);
        }
        if k == 0x227 {
            let mut parts = modules::args(t, false)?.into_iter();
            let mut n = parts.next().context("missing es_getpos index")?;
            let id = arg(&self.args(p, Some(h), &mut n, false, 0)?, 0, 0);
            let mut outputs = [(0, 0); 2];
            for dst in &mut outputs {
                let mut field = parts.next().context("missing es_getpos variable")?;
                *dst = self.operand(p, h, &mut field)?;
                ensure!(field.is_empty(), "invalid es_getpos variable");
            }
            let mut mode = parts.next().unwrap_or_default();
            let mode = arg(&self.tail_args(p, h, &mut mode)?, 0, 0);
            ensure!(
                parts.next().is_none() && mode & !0x1007 == 0,
                "unsupported es_getpos flags"
            );
            self.stat = -1;
            if let Some(Sprite(v, _)) = self.sprites.slots.get(id as usize).filter(|s| s.0[0] != 0)
            {
                let coords = match mode & 7 {
                    6 => {
                        let pat = self.sprites.pattern(v[7])?;
                        [
                            v[1].wrapping_add(pat.rect[2] / 2),
                            v[2].wrapping_add(pat.rect[3] / 2),
                        ]
                    }
                    7 => self.sprites.world(v).unwrap_or([0, 0]),
                    opt => {
                        let offset = [1, 3, 9, 11, 17, 24][opt as usize];
                        [v[offset], v[offset + 1]]
                    }
                };
                let shift = if mode & 0x1000 == 0 { 16 } else { 0 };
                let values = coords.map(|n| n >> shift);
                for ((id, at), n) in outputs.into_iter().zip(values) {
                    self.set(id, at, vec![V::I(n)])?;
                }
                self.stat = 0;
            }
            return Ok(());
        }
        let out = if matches!(
            k,
            0x207 | 0x208 | 0x20a | 0x20b | 0x223 | 0x225 | 0x23b | 0x231 | 0x232
        ) {
            Some(self.operand(p, h, t)?)
        } else {
            None
        };
        let args = if out.is_some() {
            self.tail_args(p, h, t)?
        } else {
            self.args(p, Some(h), t, false, 0)?
        };
        let a = |i, d| arg(&args, i, d);
        let (x, y, z, w) = (a(0, 0), a(1, 0), a(2, 0), a(3, 0));
        let s = &mut self.sprites;
        let last = s.slots.len() as i32 - 1;
        ensure!(k == 0x200 || last >= 0, "es_ini required");
        let rate = s.angles.max(1);
        let angle = |dx: i32, dy: i32| {
            ((dx as f64).atan2(dy as f64) / std::f64::consts::TAU * rate as f64).round() as i32
        };
        let direction = |n: i32| {
            let phase = n.rem_euclid(rate) as f64 * std::f64::consts::TAU / rate as f64;
            [(phase.sin() * 1024.) as i32, (phase.cos() * 1024.) as i32]
        };
        let mut value = -1;
        match k {
            0x200 => {
                let (n, m) = (if x <= 0 { 512 } else { x }, if y <= 0 { 1024 } else { y });
                ensure!(
                    (1..=8192).contains(&n)
                        && (1..=8192).contains(&m)
                        && a(2, 64) <= 65536
                        && (1..=64).contains(&a(3, 16)),
                    "unsupported es_ini configuration"
                );
                *s = Sprites {
                    slots: vec![Sprite::default(); n as usize],
                    max: m,
                    resolution: [
                        self.gfx.info(26, self.input)?,
                        self.gfx.info(27, self.input)?,
                    ],
                    map_limit: a(3, 16),
                    angles: if a(2, 64) < 256 { 64 } else { a(2, 64) },
                    size: [16, 16, 100, 0x3ff],
                    defaults: [0, 0, 128, 3],
                    land: [
                        self.gfx.info(26, self.input)?,
                        self.gfx.info(27, self.input)?,
                    ],
                    area: [
                        -128,
                        -128,
                        self.gfx.info(12, self.input)? + 128,
                        self.gfx.info(13, self.input)? + 128,
                    ],
                    ..Default::default()
                };
            }
            0x229 | 0x22a | 0x22e..=0x233 | 0x238 => return self.map_op(k, &args, out, p.utf8),
            0x220 => self.stat = angle(z.wrapping_sub(x), w.wrapping_sub(y)).rem_euclid(rate),
            0x221 => self.stat = direction(x)[1],
            0x222 => self.stat = direction(x)[0],
            0x223 => value = ((z as f64 - x as f64).hypot(w as f64 - y as f64) * 256.) as i32,
            0x225 => {
                let start = x.clamp(0, last);
                let end = if y < 0 {
                    if z < 0 { 0 } else { last }
                } else {
                    y.min(last)
                };
                let step = if z == 0 {
                    if end < start { -1 } else { 1 }
                } else {
                    z
                };
                let mut i = start;
                while (start.min(end)..=start.max(end)).contains(&i) {
                    if s.slots[i as usize].0[0] == 0 {
                        value = i;
                        break;
                    }
                    let Some(next) = i.checked_add(step) else {
                        break;
                    };
                    i = next;
                }
            }
            0x226 => {
                let first = if a(0, -1) < 0 {
                    (0..s.max)
                        .find(|i| !s.patterns.contains_key(i))
                        .unwrap_or(-1)
                } else {
                    x
                };
                let count = a(1, 1) & 4095;
                ensure!(
                    args.len() >= 4
                        && first >= 0
                        && count > 0
                        && first.saturating_add(count) <= s.max,
                    "invalid pattern sequence"
                );
                let [width, height, rate, effect] = s.size;
                for i in 0..count {
                    let next = if i + 1 < count {
                        first + i + 1
                    } else if y & 4096 == 0 {
                        first
                    } else {
                        -1
                    };
                    s.patterns.insert(
                        first + i,
                        Pattern {
                            hit: s.hit,
                            put: s.put,
                            source: a(5, self.gfx.info(3, self.input)?),
                            rect: [z.saturating_add(i * width), w, width, height],
                            rate,
                            effect,
                            wait: a(4, 1),
                            next,
                        },
                    );
                }
                self.stat = first
            }
            0x201 => {
                let sx = if x <= 0 {
                    self.gfx.info(26, self.input)?
                } else {
                    x
                };
                let sy = if y <= 0 {
                    self.gfx.info(27, self.input)?
                } else {
                    y
                };
                s.area = [-128, -128, sx.saturating_add(128), sy.saturating_add(128)];
                s.land = [sx, sy];
                s.resolution = [sx, sy];
            }
            0x224 => s.land = [x, y],
            0x219..=0x21b | 0x22b..=0x22d | 0x234 | 0x23c => self.stat = s.configure(k, &args)?,
            0x23b => value = s.near(x, y, z),
            0x202 => s.area = [x, y, z, w],
            0x203 | 0x239 => {
                let width = if x == 0 && !args.is_empty() {
                    s.size[0]
                } else {
                    a(0, 16)
                };
                let height = if y == 0 && args.len() > 1 {
                    s.size[1]
                } else {
                    a(1, 16)
                };
                ensure!(
                    (1..=8192).contains(&width)
                        && (1..=8192).contains(&height)
                        && (k == 0x239 || (0..=1000).contains(&a(2, 100))),
                    "invalid pattern size"
                );
                if k == 0x239 {
                    s.size = [width, height, 100, a(2, 0x3ff)];
                    s.hit = Some([
                        a(5, 0),
                        a(6, 0),
                        if w == 0 { width } else { w },
                        if a(4, 0) == 0 { height } else { a(4, 0) },
                    ]);
                    s.put = [a(7, 0), a(8, 0)];
                } else {
                    s.size = [width, height, if z == 0 { 100 } else { z }, a(3, 0x3ff)];
                    s.hit = None;
                    s.put = [0, 0];
                }
            }
            0x204 => {
                let n = if a(0, -1) < 0 {
                    (0..s.max)
                        .find(|i| !s.patterns.contains_key(i))
                        .unwrap_or(-1)
                } else {
                    x
                };
                self.stat = -1;
                if (0..s.max).contains(&n) {
                    ensure!(args.len() >= 3 && w >= 0, "invalid pattern");
                    s.patterns.insert(
                        n,
                        Pattern {
                            hit: s.hit,
                            put: s.put,
                            source: a(4, self.gfx.info(3, self.input)?),
                            rect: [y, z, s.size[0], s.size[1]],
                            rate: s.size[2],
                            effect: s.size[3],
                            wait: w,
                            next: n + 1,
                        },
                    );
                    self.stat = n;
                }
            }
            0x205 => {
                s.patterns.get_mut(&x).context("unbound pattern link")?.next = y;
                self.stat = x;
            }
            0x206 | 0x211 => {
                let count = if k == 0x211 {
                    1
                } else if y <= 0 {
                    last + 1
                } else {
                    y
                };
                for item in s.slots.iter_mut().skip(x as usize).take(count as usize) {
                    item.0[0] = 0;
                    item.0[8] = 0
                }
            }
            0x207 => {
                let start = x.clamp(0, last);
                value = (start..=if y == 0 {
                    last
                } else {
                    start.saturating_add(y).min(last)
                })
                    .find(|&i| s.slots[i as usize].0[0] == 0)
                    .unwrap_or(-1);
            }
            0x208
            | 0x209
            | 0x20e
            | 0x20f
            | 0x210
            | 0x212..=0x214
            | 0x216
            | 0x217
            | 0x21c
            | 0x21e => {
                if let Some(Sprite(v, life)) = s.slots.get_mut(x as usize) {
                    self.stat = match k {
                        0x208 => {
                            ensure!(matches!(y,0..=30|34..=36), "unsupported es_get field");
                            value = if y >= 34 {
                                life[y as usize - 34]
                            } else {
                                v[y as usize]
                            };
                            0
                        }
                        0x209 => {
                            ensure!(matches!(y,0..=30|34..=36), "unsupported es_setp field");
                            let dst = if y >= 34 {
                                &mut life[y as usize - 34]
                            } else {
                                &mut v[y as usize]
                            };
                            *dst = edit(*dst, z, w);
                            0
                        }
                        0x20e => {
                            let prev = v[0];
                            v[0] = edit(prev, y, z);
                            prev
                        }
                        0x20f => {
                            let pat = s.patterns.get(&y).context("unknown pattern")?;
                            v[7] = y;
                            v[6] = pat.wait;
                            v[15] = pat.effect;
                            x
                        }
                        0x210 => {
                            v[8] = y;
                            x
                        }
                        0x212 => {
                            let offset = match w & 0xfff {
                                0 | 9 => 1,
                                1 | 8 => 3,
                                2 => 9,
                                3 => 11,
                                4 => 17,
                                _ => {
                                    self.stat = -1;
                                    return Ok(());
                                }
                            };
                            for (dst, n) in v[offset..offset + 2].iter_mut().zip([y, z]) {
                                let delta = if w & 0x1000 != 0 { n } else { n << 16 };
                                *dst = if w & 0xfff >= 8 {
                                    dst.wrapping_add(delta)
                                } else if w & 0x2000 != 0 {
                                    delta | (*dst & 65535)
                                } else {
                                    delta
                                };
                            }
                            x
                        }
                        0x213 if v[0] & 256 != 0 => {
                            if a(2, -1) >= 0 {
                                v[17] = (z << 16) / 100;
                            }
                            if a(3, -1) >= 0 {
                                v[18] = (w << 16) / 100;
                            }
                            v[19] = y;
                            0
                        }
                        0x216 | 0x217 if v[0] & 256 != 0 => {
                            let (dir, speed) = if k == 0x216 {
                                (y, a(2, 100))
                            } else {
                                (
                                    angle(
                                        (y << 16).wrapping_sub(v[1]),
                                        (z << 16).wrapping_sub(v[2]),
                                    ),
                                    a(3, 100),
                                )
                            };
                            for (i, n) in direction(dir).into_iter().enumerate() {
                                v[3 + i] = (n << 6).wrapping_mul(speed) / 100;
                            }
                            v[0] |= 512;
                            x
                        }
                        0x213 | 0x216 | 0x217 => -1,
                        0x214 if v[0] & 256 != 0 => {
                            v[0] |= 512;
                            for (i, d) in [y, z].into_iter().enumerate() {
                                v[3 + i] = (d << 16).wrapping_mul(a(3, 100)) / 100;
                            }
                            x
                        }
                        0x214 => -1,
                        0x21c => {
                            ensure!(a(2, -1) == -1, "sprite tint unavailable");
                            v[15] = a(1, 0x3ff);
                            0
                        }
                        0x21e => {
                            v[14] = y;
                            self.stat
                        }
                        _ => unreachable!(),
                    }
                } else if k != 0x21e {
                    self.stat = -1
                }
            }
            0x20a => {
                let end = if a(2, -1) < 0 { last } else { z };
                let step = if w == 0 {
                    if end < y { -1 } else { 1 }
                } else {
                    w
                };
                let mut i = y;
                for _ in 0..s.slots.len() {
                    let Some(Sprite(v, _)) = s.slots.get(i as usize) else {
                        break;
                    };
                    if v[0] != 0 && v[8] & mask(x) != 0 {
                        value = i;
                        break;
                    }
                    if i == end {
                        break;
                    }
                    i = i.saturating_add(step);
                }
            }
            0x20b => {
                use collision::Box2;
                if w >= 0
                    && let Some(Sprite(src, _)) = s.slots.get(x as usize)
                {
                    let pattern = s.pattern(src[7])?;
                    let b = pattern.bounds(src, s);
                    let rotated = (z & 1 != 0).then(|| Box2::new(pattern, src, s));
                    let end = if a(4, -1) < 0 {
                        last
                    } else {
                        a(4, last).min(last)
                    };
                    for i in w.max(0)..=end {
                        let v = &s.slots[i as usize].0;
                        if i == x || v[0] == 0 || v[8] & mask(y) == 0 {
                            continue;
                        }
                        let other = s.pattern(v[7])?;
                        if let Some(r) = &rotated {
                            if r.overlaps(&Box2::new(other, v, s)) {
                                value = i;
                                break;
                            }
                            continue;
                        }
                        let c = other.bounds(v, s);
                        if b[0] < c[2] && c[0] < b[2] && b[1] < c[3] && c[1] < b[3] {
                            value = i;
                            break;
                        }
                    }
                }
            }
            0x20c => s.offset = [x, y],
            0x20d => {
                let id = if a(0, -1) < 0 {
                    s.slots
                        .iter()
                        .position(|v| v.0[0] == 0)
                        .map_or(-1, |i| i as i32)
                } else {
                    x
                };
                self.stat = -1;
                if (0..=last).contains(&id) {
                    s.spawn(
                        id,
                        [
                            a(1, self.gfx.info(22, self.input)?),
                            a(2, self.gfx.info(23, self.input)?),
                        ],
                        w,
                        a(4, 0),
                        a(5, 0),
                    )?;
                    self.stat = id;
                }
            }
            0x215 => {
                let Some(V::Label(target)) = args.get(1) else {
                    bail!("expected sprite callback label")
                };
                if (0..=last).contains(&x) {
                    s.callbacks.insert(x as usize, *target);
                }
            }
            0x235 => {
                self.stat = -1;
                if let Some(slot) = s.slots.get(x as usize) {
                    let mut state = slot.0;
                    self.stat = 1;
                    if state[26] & 256 != 0 {
                        state[0] &= !512;
                        if s.vector(x as usize, &mut state, &mut self.vars, &mut self.seed)? {
                            self.stat = 0;
                        }
                        s.slots[x as usize].0 = state;
                    }
                }
            }
            0x236 => self.stat = s.register_decoration(&args)?,
            0x237 => {
                self.stat = s.decorate(
                    [
                        a(0, self.gfx.info(22, self.input)?),
                        a(1, self.gfx.info(23, self.input)?),
                    ],
                    z,
                    &mut self.seed,
                )?
            }
            0x23a => {
                s.scaling = x & 1 != 0;
                s.no_clip = y != 0;
            }
            0x218 => self.stat = self.draw_sprites(p, h, &args)?,
            0x21d => {
                let n = a(0, 1);
                ensure!(
                    (n.max(0) as usize).saturating_mul(s.slots.len()) <= 262144,
                    "sprite move budget"
                );
                for _ in 0..n {
                    self.stat = self.draw_sprites(
                        p,
                        h,
                        &[V::I(y), V::I(a(2, -1)), V::I(if w == 0 { 8 } else { 10 })],
                    )?
                }
            }
            0x21f => {
                ensure!(args.len() >= 2, "unsupported es_put transform");
                s.pattern(z)?.put(
                    &mut self.gfx,
                    [x, y],
                    s.display(),
                    a(3, -1),
                    [a(4, 65536), a(5, 65536)],
                    -std::f64::consts::TAU * a(6, 0) as f64 / rate as f64,
                )?;
                self.stat = 0
            }
            _ => bail!("unsupported Dish sprite 0x{k:x}"),
        }
        if let Some((id, at)) = out {
            self.set(id, at, vec![V::I(value)])?
        }
        Ok(())
    }
}
