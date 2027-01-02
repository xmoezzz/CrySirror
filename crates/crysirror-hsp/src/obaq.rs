// SPDX-License-Identifier: MPL-2.0
//! Dish receiver 18. World coordinates, rates and forces are binary32.
//! Object IDs belong to the script and never name native addresses.
use super::*;
mod contact;
use glam::{Mat2, Vec2};

#[derive(Serialize, Deserialize)]
struct Body {
    #[serde(default)]
    sign: u32,
    #[serde(default)]
    force: [f32; 3],
    points: Vec<[f32; 2]>,
    #[serde(default)]
    breaks: Vec<usize>,
    pose: [f32; 3],
    speed: [f32; 3],
    mass: [f32; 2],
    damping: [f32; 2],
    drag: [f32; 2],
    group: [i32; 3],
    kind: i32,
    status: [i32; 2],
    material: [i32; 3],
    offset: [i32; 2],
    zoom: [f32; 2],
    blend: [i32; 2],
    user: [i32; 3],
    user_f: [f32; 3],
}
impl Body {
    fn new(points: Vec<[f32; 2]>, pose: [f32; 3], params: &[f32; 7]) -> Self {
        Self {
            sign: 0,
            force: [0.; 3],
            points,
            breaks: vec![],
            pose,
            speed: [0.; 3],
            mass: [params[3], params[4]],
            damping: [params[5], params[6]],
            drag: [0.999, 1.],
            group: [1, 0, 0],
            kind: 0,
            status: [2, 0],
            material: [0; 3],
            offset: [0; 2],
            zoom: [1.; 2],
            blend: [0; 2],
            user: [0; 3],
            user_f: [0.; 3],
        }
    }
    fn ranges(&self) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
        let mut start = 0;
        self.breaks
            .iter()
            .copied()
            .chain(std::iter::once(self.points.len()))
            .map(move |end| {
                let range = start..end;
                start = end;
                range
            })
    }
    fn valid_shape(&self) -> bool {
        self.points.len() <= 127
            && self.breaks.len() <= 41
            && self.points.iter().flatten().all(|x| x.is_finite())
            && self
                .ranges()
                .all(|r| r.end <= self.points.len() && r.len() >= 3)
    }
    fn world(&self) -> Vec<Vec2> {
        let r = Mat2::from_angle(self.pose[2]);
        self.points
            .iter()
            .map(|p| Vec2::from_slice(&self.pose) + r * Vec2::from_array(*p))
            .collect()
    }
    fn inside(&self, p: Vec2) -> bool {
        let points = self.world();
        self.ranges().any(|range| {
            let pts = &points[range];
            pts.iter()
                .zip(pts.iter().cycle().skip(1))
                .all(|(&a, &b)| (b - a).perp_dot(p - a) < 0.)
        })
    }
    fn push(&mut self, point: Vec2, mut force: Vec2) -> Result<()> {
        if self.kind & 0x2000 != 0 && force.y > 0. {
            force.y *= 0.5;
        }
        self.force[0] += force.x;
        self.force[1] += force.y;
        self.force[2] += (point - Vec2::from_slice(&self.pose)).perp_dot(force);
        ensure!(
            self.force.iter().all(|f| f.is_finite()),
            "OBAQ force overflow"
        );
        Ok(())
    }
    fn impulse(&mut self) -> Result<()> {
        ensure!(!self.mass.contains(&0.), "zero OBAQ mass");
        self.speed[0] += self.force[0] / self.mass[0];
        self.speed[1] += self.force[1] / self.mass[0];
        self.speed[2] += self.force[2] / self.mass[1];
        Ok(())
    }
    fn blast(&mut self, at: Vec2, power: f32, near: f32, far: f32) -> Result<()> {
        let pts = self.world();
        self.force = [0.; 3];
        let ranges = self.ranges().collect::<Vec<_>>();
        for range in ranges {
            let pts = &pts[range];
            let mut a = *pts.last().context("empty polygon")?;
            let mut distance = 0.;
            for &b in pts {
                let len = a.distance(b);
                ensure!(len > 0. && len <= 8192., "invalid OBAQ edge");
                while distance <= len {
                    let point = (b * distance + a * (len - distance)) / len;
                    let diff = point - at;
                    let r2 = diff.length_squared();
                    if r2 <= far * far && r2 > 0. {
                        let scale = if r2 < near * near {
                            power / r2.sqrt() / near
                        } else {
                            power / r2
                        };
                        self.push(point, diff * scale)?;
                    }
                    distance += 4.;
                }
                distance -= len;
                a = b;
            }
        }
        self.impulse()
    }
    fn wake(&mut self) {
        if self.status[0] == 1 && self.status[1] > 0 {
            self.status[1] -= 1;
            if self.status[1] == 0 {
                self.status[0] = 2;
            }
        }
    }
    fn advance(&mut self, gravity: [f32; 2], load: contact::Load) {
        if self.status[0] != 2 {
            return;
        }
        let g = Vec2::from_array(gravity) * self.drag[1];
        let mut accel = load.force / self.mass[0] + g;
        self.sign = (self.sign << 1) | u32::from(load.vertex_torque < 0.);
        let stop = accel.length_squared() < self.damping[1] * g.length_squared() / 16.
            && (load.vertex_torque == 0. || !matches!(self.sign, 0 | u32::MAX));
        if self.kind & 0xc0 == 0 {
            accel = accel.clamp_length_max(0.5);
        }
        for i in 0..2 {
            self.speed[i] = if self.kind & (0x10000 | (64 << i)) == 0 {
                if stop && self.kind & 192 == 0 {
                    self.speed[i] * 0.95
                } else {
                    (self.speed[i] + accel[i]) * self.drag[0]
                }
            } else {
                0.
            };
        }
        let velocity = Vec2::from_slice(&self.speed).clamp_length_max(9.9);
        self.speed[..2].copy_from_slice(&velocity.to_array());
        if self.kind & 0x10100 == 0 {
            let max = std::f32::consts::PI / 360.;
            self.speed[2] += (load.torque / self.mass[1]).clamp(-max, max);
            if !stop {
                self.speed[2] *= self.drag[0];
            }
            self.pose[2] += self.speed[2];
        } else {
            self.speed[2] = 0.;
        }
        self.pose[0] += velocity.x;
        self.pose[1] += velocity.y;
    }
}

#[derive(Serialize, Deserialize)]
pub struct World {
    #[serde(default)]
    contacts: contact::Contacts,
    params: [f32; 7],
    view: [f32; 4],
    center: [f32; 2],
    gravity: [f32; 2],
    bodies: BTreeMap<i32, Body>,
    search: [i32; 3],
    active: bool,
    wall: i32,
}
impl Default for World {
    fn default() -> Self {
        Self {
            contacts: Default::default(),
            params: [4., 512., 256., 6., 1200., 0.7, 1.],
            view: [4., 4., 0., 0.],
            center: [0.; 2],
            gravity: [0., 0.0025],
            bodies: BTreeMap::new(),
            search: [512, 0, 0],
            active: false,
            wall: -1,
        }
    }
}
impl World {
    pub fn valid(&self) -> bool {
        self.bodies
            .iter()
            .all(|(&i, b)| (0..512).contains(&i) && b.valid_shape())
            && self.contacts.valid()
            && (0. ..=65536.).contains(&self.params[2])
            && (0. ..=64.).contains(&self.params[0])
            && (1. ..=512.).contains(&self.params[1])
    }
    fn free(&self) -> i32 {
        (0..512)
            .find(|n| !self.bodies.contains_key(n))
            .unwrap_or(-1)
    }
    fn border(&mut self, [x, y, r, b]: [f32; 4]) -> Result<()> {
        self.bodies.remove(&self.wall);
        self.wall = self.free();
        ensure!(self.wall >= 0, "OBAQ body limit");
        let mut frame = Body::new(
            vec![[x, y], [x, b], [r, b], [r, y]],
            [self.center[0], self.center[1], 0.],
            &self.params,
        );
        frame.kind = 0x11c1;
        frame.group[0] = i32::MIN;
        frame.mass = [f32::MAX; 2];
        self.bodies.insert(self.wall, frame);
        Ok(())
    }
    fn view(&mut self, size: [i32; 2], v: [f32; 4]) -> Result<()> {
        ensure!(v[0] != 0. && v[1] != 0., "invalid OBAQ zoom");
        self.view = v;
        self.center = std::array::from_fn(|i| size[i] as f32 / v[i] * 0.5);
        Ok(())
    }
    fn screen(&self, i: usize, x: f32) -> i32 {
        (x * self.view[i] + self.view[i + 2]) as i32
    }
    fn add(&mut self, b: Body, check: i32) -> Result<i32> {
        let id = self.free();
        if id < 0 {
            return Ok(-1);
        }
        ensure!((0..=3).contains(&check), "unsupported OBAQ placement mode");
        ensure!(b.valid_shape(), "invalid OBAQ areas");
        if check > 0 && !self.can_place(&b, check)? {
            return Ok(-2);
        }
        self.bodies.insert(id, b);
        Ok(id)
    }
}

impl Machine {
    pub fn obaq(
        &mut self,
        p: &Program,
        h: &mut command::Host,
        k: i32,
        s: &mut &[Token],
        imported: bool,
    ) -> Result<()> {
        let fields = modules::args(s, false)?;
        let (start, count) = match k {
            6 | 11 | 0x2d | 0x30 | 0x31 => (0, 1),
            9 | 0x2b | 0x1c => (0, 2),
            0x1a | 0x1b => (0, 3),
            10 | 16 | 24 | 0x22 | 0x28 | 0x2f => (1, 2),
            0x16 => (1, 1),
            0x21 => (1, 4),
            14 | 18 | 20 | 0x20 | 0x25 | 0x26 => (1, 3),
            _ => (0, 0),
        };
        let mut out = Vec::new();
        let mut v = Vec::new();
        for (index, mut f) in fields.into_iter().enumerate() {
            if (start..start + count).contains(&index) {
                out.push(self.operand(p, h, &mut f)?);
                ensure!(f.is_empty(), "bad OBAQ reference");
            } else {
                let mut values = self.tail_args(p, h, &mut f)?;
                ensure!(values.len() <= 1, "bad OBAQ argument");
                v.push(values.pop().unwrap_or(V::Omitted));
            }
        }
        ensure!(out.len() == count, "missing OBAQ output");
        let i = |n, d| arg(&v, n, d);
        let f = |n: usize, d: f32| match v.get(n) {
            None | Some(V::Omitted) => d,
            Some(v) => v.float() as f32,
        };
        let id = i(0, 0);
        let world = &mut self.obaq;
        if imported {
            self.stat = 0;
            if (!world.active && !matches!(k, 0 | 1 | 5 | 6 | 0x30))
                || (matches!(k,10|13..=24|29..=40|46|47) && !world.bodies.contains_key(&id))
            {
                self.stat = -1;
                return Ok(());
            }
        }
        let mut result = vec![];
        let float = |n: f32| V::F(n.into());
        ensure!(
            world.active || matches!(k, 0 | 1 | 5 | 6 | 0x30),
            "qreset required"
        );
        match k {
            0 => {
                *world = World {
                    params: world.params,
                    active: true,
                    ..World::default()
                };
                world.view(self.gfx.primary_size(), world.view)?;
                let [x, y] = world.center.map(|n| n * 0.9);
                world.border([-x, -y, x, y])?;
            }
            1 => {
                *world = World {
                    params: world.params,
                    ..World::default()
                }
            }
            2 => world.simulate()?,
            0x19 => world.contacts.select(id, i(1, -1)),
            0x1a..=0x1c => world.contacts.get(k, &mut result),
            3 => world.draw(&mut self.gfx, id)?,
            4 => world.view(
                self.gfx.primary_size(),
                [f(0, 4.), f(1, 4.), f(2, 0.), f(3, 0.)],
            )?,
            5 | 6 => {
                ensure!((39..=45).contains(&id), "unsupported OBAQ request");
                let key = (id - 39) as usize;
                if k == 5 {
                    let n = f(1, 0.);
                    ensure!(
                        n.is_finite()
                            && match key {
                                0 => (0. ..=64.).contains(&n),
                                1 => (1. ..=512.).contains(&n),
                                2 => (0. ..=65536.).contains(&n),
                                _ => true,
                            },
                        "OBAQ request bounds"
                    );
                    world.params[key] = n;
                } else {
                    result.push(float(world.params[key]));
                }
            }
            7 => world.border([f(0, -100.), f(1, -100.), f(2, 100.), f(3, 100.)])?,
            8 => world.gravity = [f(0, 0.), f(1, 0.005)],
            9 => {
                for axis in 0..2 {
                    let x = f(axis, 0.);
                    result.push(if i(2, 0) == 1 {
                        float((x.trunc() - world.view[axis + 2]) / world.view[axis])
                    } else {
                        V::I(world.screen(axis, x))
                    });
                }
            }
            11 | 0x2b => {
                let (sx, sy) = (f(4, 10.), f(5, 10.));
                let mut breaks = vec![];
                let points = if k == 11 {
                    let sides = i(0, 3).clamp(3, 32);
                    (0..sides)
                        .map(|n| {
                            let (s, c) =
                                ((n as f32 + 0.5) * std::f32::consts::TAU / sides as f32).sin_cos();
                            [sx * c, -sy * s]
                        })
                        .collect()
                } else {
                    let (var, _) = out.pop().unwrap();
                    let arr = &self.vars[var];
                    let count = if id < 0 { arr.dim[0] } else { id as usize };
                    ensure!(
                        (6..=256).contains(&count)
                            && count % 2 == 0
                            && count <= arr.cells.len()
                            && matches!(arr.cells[0].ty(), 3 | 4),
                        "invalid OBAQ vertex array"
                    );
                    let mut pts = vec![];
                    for [x, y] in arr.cells[..count].as_chunks::<2>().0 {
                        let xy = [x.float() as f32 * sx, y.float() as f32 * sy];
                        let start = breaks.last().copied().unwrap_or(0);
                        if pts.get(start) == Some(&xy) {
                            ensure!(pts.len() - start >= 3, "short OBAQ area");
                            breaks.push(pts.len());
                            continue;
                        }
                        pts.push(xy);
                    }
                    if breaks.last() == Some(&pts.len()) {
                        breaks.pop();
                    }
                    pts
                };
                let mut b = Body::new(points, [f(1, 0.), f(2, 0.), f(3, 0.)], &world.params);
                b.breaks = breaks;
                b.group = [i(7, 1), i(8, 0), i(9, 0)];
                result.push(V::I(world.add(b, i(6, 1))?));
            }
            12 => {
                world.bodies.remove(&id);
            }
            0x2a => {
                for b in world.bodies.values_mut().filter(|b| b.status[0] == 2) {
                    b.blast(
                        Vec2::new(f(0, 0.), f(1, 0.)),
                        f(2, 1.),
                        f(3, 1.),
                        f(4, 9999.),
                    )?;
                }
            }
            0x2c => world.search = [0, i(0, -1), i(1, 0)],
            0x2d => {
                let [cursor, group, st] = world.search;
                let end = world.params[1] as i32;
                let next = (cursor..end).find(|x| {
                    world
                        .bodies
                        .get(x)
                        .is_some_and(|b| b.group[0] & group != 0 && (st == 0 || b.status[0] == st))
                });
                world.search[0] = next.map_or(end, |n| n + 1);
                result.push(V::I(next.unwrap_or(-1)));
            }
            // Guest-visible version banner queried by scripts.
            0x30 => result.push(V::S(
                "OBAQ.DLL ver.090707\r\nCopyright 2009(C) Zener Works, Inc./kuni/onitama".into(),
            )),
            0x31 => {
                let key = i(2, -1);
                let pos = Vec2::new(f(0, 0.), f(1, 0.));
                result.push(V::I(
                    world
                        .bodies
                        .iter()
                        .find(|&(&n, b)| {
                            (key < 0 || n == key)
                                && b.kind & 1 == 0
                                && b.status[0] == 2
                                && b.inside(pos)
                        })
                        .map_or(-1, |(&n, _)| n),
                ));
            }
            10 => {
                let b = world.bodies.get(&id).context("missing OBAQ polygon")?;
                for axis in 0..2 {
                    let (lo, hi) = b
                        .points
                        .iter()
                        .map(|p| p[axis])
                        .fold((0f32, 0f32), |(a, b), n| (a.min(n), b.max(n)));
                    result.push(V::I(match i(1, 0) {
                        0 => lo as i32,
                        1 => hi as i32,
                        2 => world
                            .screen(axis, hi)
                            .wrapping_sub(world.screen(axis, lo))
                            .wrapping_add(1),
                        _ => 0,
                    }));
                }
            }
            _ => {
                let b = world.bodies.get_mut(&id).context("missing OBAQ body")?;
                let pair = [f(1, 0.), f(2, 0.)];
                let xyz = [pair[0], pair[1], f(3, 0.)];
                let ints = [i(1, 0), i(2, 0), i(3, 0)];
                match k {
                    13 => b.pose = xyz,
                    14 => result.extend(b.pose.map(float)),
                    15 => {
                        if b.kind & 192 != 192 {
                            b.mass[0] = f(1, 6.)
                        }
                        b.mass[1] = f(2, 1200.)
                    }
                    16 => result.extend(b.mass.map(float)),
                    17 => {
                        let opt = i(4, 0);
                        for (a, x) in b.speed.iter_mut().zip(xyz) {
                            *a = match opt {
                                1 => x + x,
                                2 => x,
                                _ => *a + x,
                            }
                        }
                    }
                    18 => result.extend(b.speed.map(float)),
                    19 => b.group = [i(1, 1), ints[1], ints[2]],
                    20 => result.extend(b.group.map(V::I)),
                    21 => {
                        b.kind = match ints[1] {
                            1 => b.kind | ints[0],
                            2 => b.kind & !ints[0],
                            _ => ints[0],
                        }
                    }
                    22 => result.push(V::I(b.kind)),
                    23 => {
                        b.status = [ints[0], ints[1].wrapping_mul(world.params[0] as i32)];
                        if b.status[0] == 0 {
                            world.bodies.remove(&id);
                        }
                    }
                    24 => result.extend(b.status.map(V::I)),
                    0x1d => {
                        b.material = ints;
                        b.offset = [0; 2];
                        b.zoom = [1.; 2];
                        b.blend = [2, 256];
                    }
                    0x1e => {
                        b.offset = [ints[0], ints[1]];
                        b.zoom = [f(3, 1.), f(4, 1.)];
                    }
                    0x1f => b.blend = [ints[0], i(2, 256)],
                    0x20 => result.extend(b.material.map(V::I)),
                    0x21 => {
                        result.extend(b.offset.map(V::I));
                        result.extend(b.zoom.map(float));
                    }
                    0x22 => result.extend(b.blend.map(V::I)),
                    0x23 => b.user = ints,
                    0x24 => b.user_f = xyz,
                    0x25 => result.extend(b.user.map(V::I)),
                    0x26 => result.extend(b.user_f.map(float)),
                    0x27 => b.damping = [f(1, 0.7), f(2, 1.)],
                    0x28 => result.extend(b.damping.map(float)),
                    0x29 => {
                        let immediate = i(5, 1) != 0;
                        if immediate {
                            b.force = [0.; 3];
                        }
                        b.push(Vec2::from_array(pair), Vec2::new(xyz[2], f(4, 0.)))?;
                        if immediate {
                            b.impulse()?;
                        }
                    }
                    0x2e => b.drag = [f(1, 0.999), f(2, 1.)],
                    0x2f => result.extend(b.drag.map(float)),
                    _ => bail!("unavailable OBAQ selector {k:#x}"),
                }
            }
        }
        ensure!(out.len() == result.len(), "OBAQ output mismatch");
        for ((n, at), v) in out.into_iter().zip(result) {
            self.set(n, at, vec![v])?;
        }
        Ok(())
    }
}

impl World {
    fn draw(&self, screen: &mut Screen, mode: i32) -> Result<()> {
        let rate = (self.params[0] as i32).max(1);
        for delayed in [false, true] {
            for body in self.bodies.values() {
                let [kind, source, tile] = body.material;
                if body.status[0] == 1 && (body.status[1] / rate) & 2 != 0 {
                    continue;
                }
                let center = [self.screen(0, body.pose[0]), self.screen(1, body.pose[1])];
                let wire = |screen: &mut Screen, color: i32, outline: bool| -> Result<()> {
                    let pts = body.world();
                    let map = |p: Vec2| [self.screen(0, p.x), self.screen(1, p.y)];
                    for range in body.ranges() {
                        let pts = &pts[range];
                        let mut last = map(*pts.last().context("no wire points")?);
                        if outline {
                            last[0] = last[0].saturating_sub(1);
                        }
                        screen.draw(0x4e, &[V::I(color)], "")?;
                        for &p in pts {
                            let [x, y] = map(p);
                            if outline {
                                let x0 = last[0].saturating_add(2);
                                screen.draw(
                                    0x2f,
                                    &[x0, last[1], last[0], last[1]].map(V::I),
                                    "",
                                )?;
                                screen.draw(
                                    0x2f,
                                    &[x.saturating_add(1), y, x0, last[1]].map(V::I),
                                    "",
                                )?;
                                last = [x.saturating_sub(1), y.saturating_sub(1)];
                                screen.draw(
                                    0x2f,
                                    &[last[0], last[1], x.saturating_add(1), y].map(V::I),
                                    "",
                                )?;
                            } else {
                                screen.draw(0x2f, &[x, y, last[0], last[1]].map(V::I), "")?;
                                last = [x, y];
                            }
                        }
                    }
                    Ok(())
                };
                if (kind & 4096 != 0) == delayed {
                    match kind & 4095 {
                        0 => {}
                        1 | 2 => {
                            let mut zoom = body.zoom;
                            if kind & 4095 == 1 {
                                let cell = screen.cell_size(source)?;
                                for j in 0..2 {
                                    let (lo, hi) = body
                                        .points
                                        .iter()
                                        .map(|p| p[j])
                                        .fold((0f32, 0f32), |(a, b), x| (a.min(x), b.max(x)));
                                    zoom[j] *= (i64::from(self.screen(j, hi))
                                        - i64::from(self.screen(j, lo))
                                        + 1) as f32
                                        / cell[j] as f32;
                                }
                            }
                            screen.centered_cell(
                                source,
                                tile,
                                center,
                                zoom,
                                body.pose[2],
                                body.blend,
                            )?;
                        }
                        3 | 4 => {
                            if kind & 4095 == 4 {
                                wire(screen, tile, true)?;
                            }
                            wire(screen, source, false)?;
                        }
                        _ => bail!("unknown OBAQ material"),
                    }
                }
                if delayed && mode == 0 {
                    wire(
                        screen,
                        if body.status[0] == 1 {
                            0x808080
                        } else {
                            0xffffff
                        },
                        false,
                    )?;
                    let c = [
                        0xff0000, 0xff00, 0xffff00, 0xff, 0xff00ff, 0xffff, 0xffffff, 0xff80ff,
                        0x80ffff,
                    ];
                    let color = (0..9)
                        .rev()
                        .find(|i| body.group[0] & (1 << i) != 0)
                        .map_or(0x808080, |i| c[i]);
                    screen.draw(0x4e, &[V::I(color)], "")?;
                    let [x, y] = center;
                    for (i, j) in [(0, 1), (1, 0), (2, 0), (3, 1)] {
                        screen.draw(
                            0x31,
                            &[
                                x.saturating_add(j),
                                y.saturating_add(i),
                                x.saturating_add(3 - j),
                                y.saturating_add(i),
                            ]
                            .map(V::I),
                            "",
                        )?;
                    }
                }
            }
        }
        Ok(())
    }
}
