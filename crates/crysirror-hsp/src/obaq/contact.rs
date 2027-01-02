// SPDX-License-Identifier: MPL-2.0
//! Dish's directed vertex/edge force law. Sample identities are guest
//! body/vertex indices, so a saved contact iterator never contains pointers.
use super::*;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Contacts {
    entries: Vec<Contact>,
    query: [i32; 2],
    current: Option<usize>,
}
#[derive(Serialize, Deserialize)]
struct Contact {
    pair: [i32; 2],

    point: [f32; 2],
    normal: [f32; 2],
    depth: f32,
    velocity: [f32; 2],
}
impl Contacts {
    pub(super) fn valid(&self) -> bool {
        self.entries.len() <= 65536 && self.current.is_none_or(|i| i < self.entries.len())
    }
    pub(super) fn select(&mut self, id: i32, target: i32) {
        self.query = [id, target];
        self.current = None;
    }
    pub(super) fn get(&mut self, k: i32, out: &mut Vec<V>) {
        let [id, target] = self.query;
        if k == 0x1a {
            self.current = self
                .entries
                .iter()
                .enumerate()
                .skip(self.current.map_or(0, |n| n + 1))
                .find(|(_, c)| {
                    c.pair.contains(&id) && (target < 0 || target != id && c.pair.contains(&target))
                })
                .map(|(i, _)| i);
        }
        let hit = self.current.and_then(|i| self.entries.get(i));
        let f = |n: f32| V::F(n as f64);
        match k {
            0x1a => {
                out.push(V::I(
                    hit.map_or(-1, |c| c.pair[usize::from(c.pair[0] == id)]),
                ));
                out.extend(hit.map_or([0.; 2], |c| c.point).map(f));
            }
            0x1b => {
                out.push(f(hit.map_or(0., |c| c.depth)));
                out.extend(
                    hit.map_or([0.; 2], |c| {
                        if id == c.pair[1] {
                            c.normal.map(|n| -n)
                        } else {
                            c.normal
                        }
                    })
                    .map(f),
                );
            }
            _ => out.extend(hit.map_or([0.; 2], |c| c.velocity).map(f)),
        }
    }
}
#[derive(Default, Copy, Clone)]
pub(super) struct Load {
    pub force: Vec2,
    pub torque: f32,
    pub vertex_torque: f32,
}
struct Hull {
    origin: Vec2,
    inner: bool,
    areas: Vec<std::ops::Range<usize>>,
    neighbors: Vec<(usize, usize)>,
    points: Vec<Vec2>,
    sides: Vec<(Vec2, f32, f32)>,
    min: Vec2,
    max: Vec2,
    rot: Mat2,
}
impl Hull {
    // Convex areas share one body. A point penetrating several areas
    // uses the shallowest positive depth, never a connecting edge.
    fn probe(&self, p: Vec2) -> (f32, Vec2, bool) {
        let local = self.rot.transpose() * (p - self.origin);
        let mut best = if self.inner { -f32::MAX } else { f32::MAX };
        let mut outside = f32::MAX;
        let mut near = 0;
        let mut normal = Vec2::ZERO;
        for area in &self.areas {
            let mut depth = f32::MAX;
            let mut axis = Vec2::ZERO;
            for &(n, c, _) in &self.sides[area.clone()] {
                let d = local.dot(n) + c;
                if self.inner {
                    if d > best {
                        best = d;
                        normal = n;
                    }
                } else {
                    if d > -3. {
                        near += 1;
                    }
                    if d < depth {
                        depth = d;
                        axis = n;
                    }
                }
            }
            if near < 2 {
                near = 0;
            }
            if !self.inner {
                if depth > 0. && depth < best {
                    best = depth;
                    normal = axis;
                }
                if depth <= 0. {
                    outside = outside.min(depth);
                }
            }
        }
        (
            if best == f32::MAX { outside } else { best },
            normal,
            near >= 2,
        )
    }
    fn overlaps(&self, dst: &Self) -> bool {
        self.points.iter().enumerate().any(|(i, &p)| {
            let edge = self.points[self.neighbors[i].0] - p;
            (0..4).any(|k| dst.probe(p + edge * (k as f32 * 0.25)).0 >= -1.)
        })
    }
    fn new(b: &Body) -> Result<Self> {
        let points = b.world();
        let mut min = Vec2::splat(f32::MAX);
        let mut max = -min;
        let mut sides = vec![];
        let inside = b.kind & 1 != 0;
        let mut neighbors = vec![];
        let areas: Vec<_> = b.ranges().collect();
        for range in &areas {
            for i in range.clone() {
                let p = points[i];
                let next = if i + 1 == range.end {
                    range.start
                } else {
                    i + 1
                };
                let previous = if i == range.start {
                    range.end - 1
                } else {
                    i - 1
                };
                neighbors.push((previous, next));
                min = min.min(p);
                max = max.max(p);
                let a = Vec2::from_array(b.points[i]);
                let z = Vec2::from_array(b.points[next]);
                let len = a.distance(z);
                ensure!(len.is_finite() && len > 0., "invalid OBAQ edge");
                let n = if inside { z - a } else { a - z }.perp() / len;
                sides.push((n, -n.dot(a + z) * 0.5, len));
            }
        }
        let margin = Vec2::splat(if inside { f32::MAX } else { 2. });
        Ok(Self {
            areas,
            neighbors,
            origin: Vec2::from_slice(&b.pose),
            inner: inside,
            points,
            sides,
            min: min - margin,
            max: max + margin,
            rot: Mat2::from_angle(b.pose[2]),
        })
    }
}
struct Step<'a> {
    contacts: &'a mut Contacts,
    indices: &'a mut BTreeMap<[i32; 3], usize>,
    limit: usize,
    loads: Vec<Load>,
    budget: &'a mut usize,
}
impl Step<'_> {
    fn pair(&mut self, i: i32, a: &Body, src: &Hull, j: i32, b: &Body, dst: &Hull) -> Result<()> {
        let record = a.group[0] & b.group[2] != 0 || b.group[0] & a.group[2] != 0;
        let ignore = a.group[0] & b.group[1] != 0 || b.group[0] & a.group[1] != 0;
        if ignore && !record || src.max.cmplt(dst.min).any() || dst.max.cmplt(src.min).any() {
            return Ok(());
        }
        let penetrated = std::cell::Cell::new(false);
        for (idx, &pt) in src.points.iter().enumerate() {
            if pt.cmplt(dst.min).any() || pt.cmpgt(dst.max).any() {
                continue;
            }
            let mut sample = |p: Vec2, vertex: bool| -> Result<bool> {
                *self.budget = self
                    .budget
                    .checked_sub(dst.sides.len())
                    .context("OBAQ contact work limit")?;
                let ra = p - Vec2::from_slice(&a.pose);
                let rb = p - Vec2::from_slice(&b.pose);
                let (depth, normal, refine) = dst.probe(p);
                if depth <= 0. {
                    return Ok(refine);
                }
                penetrated.set(true);
                let normal = dst.rot * normal;
                let rel = ra.perp() * a.speed[2] + Vec2::from_slice(&a.speed)
                    - Vec2::from_slice(&b.speed)
                    - rb.perp() * b.speed[2];
                let bound = rel.dot(normal);
                let slide = rel.perp_dot(normal);
                if record && vertex {
                    let key = [i, j, idx as i32];
                    let slot = self.indices.get(&key).copied();
                    if slot.map_or(self.contacts.entries.len() < self.limit, |s| {
                        depth > self.contacts.entries[s].depth
                    }) {
                        let hit = Contact {
                            pair: [i.min(j), i.max(j)],
                            point: p.to_array(),
                            normal: if i < j { -normal } else { normal }.to_array(),
                            depth,
                            velocity: [bound, slide],
                        };
                        if let Some(s) = slot {
                            self.contacts.entries[s] = hit;
                        } else {
                            self.indices.insert(key, self.contacts.entries.len());
                            self.contacts.entries.push(hit);
                        }
                    }
                }
                if !ignore {
                    let threshold = if b.kind & 0x1c0 == 0x1c0 { 1.2 } else { 1. };
                    let factor = if depth < threshold {
                        depth * depth
                    } else {
                        threshold * threshold + (depth - threshold) * 0.01
                    };
                    let mass = b.mass[0] / (a.mass[0] + b.mass[0]) * a.mass[0];
                    let tangent = slide * (a.damping[1] * b.damping[1]);
                    let bounce =
                        bound * (a.damping[0] * b.damping[0] * if bound > 0. { 1.9 } else { 0.9 });
                    let f = (normal + (normal * bounce - normal.perp() * tangent) * mass) * factor;
                    for (index, offset, force) in [(i, ra, -f), (j, rb, f)] {
                        let l = &mut self.loads[index as usize];
                        l.force += force;
                        let torque = offset.perp_dot(force);
                        l.torque += torque;
                        if vertex {
                            l.vertex_torque += torque;
                        }
                    }
                }
                Ok(refine)
            };
            if sample(pt, true)? {
                let (previous, next) = src.neighbors[idx];
                let direct = !penetrated.get();
                for (other, edge) in [(previous, previous), (next, idx)] {
                    let len = src.sides[edge].2;
                    let mut delta = (src.points[other] - pt) / (2. * len);
                    let mut p = pt;
                    let mut step = 0.5;
                    while step < (len * 0.25).min(3.) {
                        p += delta;
                        sample(p, direct)?;
                        delta *= 2.;
                        step *= 2.;
                    }
                }
            }
        }
        Ok(())
    }
}
impl World {
    pub(super) fn can_place(&self, b: &Body, check: i32) -> Result<bool> {
        let src = Hull::new(b)?;
        let mut in_nest = false;
        for other in self.bodies.values() {
            if other.status[0] == 0 || (check == 1 && other.status[0] != 2) {
                continue;
            }
            if check == 3 && other.kind & 0x20000 != 0 {
                if other.status[0] == 2 {
                    let dst = Hull::new(other)?;
                    in_nest |= src.points.iter().all(|&p| dst.probe(p).0 >= 0.);
                }
                continue;
            }
            if b.group[0] & other.group[1] != 0 || other.group[0] & b.group[1] != 0 {
                continue;
            }
            let dst = Hull::new(other)?;
            if src.max.cmplt(dst.min).any() || dst.max.cmplt(src.min).any() {
                continue;
            }
            if src.overlaps(&dst) || dst.overlaps(&src) {
                return Ok(false);
            }
        }
        // The Dish wrapper reapplies the supplied group masks after admission.
        Ok(check != 3 || in_nest)
    }
    pub(super) fn simulate(&mut self) -> Result<()> {
        self.contacts.entries.clear();
        self.contacts.current = None;
        let mut indices = BTreeMap::new();
        let mut budget = 16_777_216;
        for _ in 0..self.params[0] as usize {
            let mut hulls = Vec::new();
            for (&i, b) in &mut self.bodies {
                b.wake();
                // The contact pass clears active loads before computing them.
                // Only pushMove transfers the script force to velocity.
                if b.status[0] == 2 {
                    b.force = [0.; 3];
                }
                if b.status[0] == 2 && b.kind & 0x40000 == 0 {
                    ensure!(b.mass.iter().all(|x| *x > 0.), "OBAQ nonpositive mass");
                    hulls.push((i, Hull::new(b)?));
                }
            }
            let mut step = Step {
                contacts: &mut self.contacts,
                indices: &mut indices,
                loads: vec![Load::default(); 512],
                limit: self.params[2] as usize,
                budget: &mut budget,
            };
            for (i, src) in &hulls {
                let a = &self.bodies[i];
                if a.kind & 1 != 0 {
                    continue;
                }
                for (j, dst) in &hulls {
                    if i != j {
                        step.pair(*i, a, src, *j, &self.bodies[j], dst)?;
                    }
                }
            }
            for (&i, b) in &mut self.bodies {
                b.advance(self.gravity, step.loads[i as usize]);
            }
        }
        Ok(())
    }
}
