// SPDX-License-Identifier: MPL-2.0
//! HGIMG4 events share a slot pool. Each node owns four independent
//! cursors. Interpolators repeat up to the next wait barrier.
use super::*;

#[derive(Serialize, Deserialize)]
pub(super) struct Event {
    root: i32,
    next: Option<i32>,
    op: Action,
}
#[derive(Serialize, Deserialize)]
enum Action {
    Cell(i32),
    Wait(i32),
    Jump(i32, i32),
    Delete,
    Param(i32, i32, i32, i32, i32),
    Set(i32, [f32; 3], [f32; 3]),
    Add(i32, [f32; 3]),
    Move(i32, i32, i32, [f32; 3]),
}
use Action::*;

impl Scene {
    pub(super) fn next_event(&self) -> i32 {
        (0..1024)
            .find(|i| !self.events.contains_key(i))
            .unwrap_or(-1)
    }
    pub(super) fn event(&mut self, k: i32, v: &[V], status: i32) -> Result<i32> {
        let a = |i, d| arg(v, i, d);
        let (id, x, y) = (a(0, 0), a(1, 0), a(2, 0));
        if k == 0x100 {
            let Some(node) = self.nodes.get_mut(&id) else {
                return Ok(-1);
            };
            let i = a(2, -1);
            let slot = if i < 0 {
                node.tracks.iter().position(Option::is_none).unwrap_or(4)
            } else {
                i as usize
            };
            if x < 0 {
                if (0..4).contains(&i) {
                    node.tracks[slot] = None
                }
                return Ok(i);
            }
            if slot >= 4 || !self.events.contains_key(&x) {
                return Ok(-1);
            }
            node.tracks[slot] = Some((x, 0));
            return Ok(slot as i32);
        }
        if k == 0x101 {
            let mut next = Some(id);
            while let Some(n) = next {
                next = self.events.remove(&n).and_then(|e| e.next);
                for obj in self.nodes.values_mut() {
                    for slot in &mut obj.tracks {
                        if slot.is_some_and(|(i, _)| i == n) {
                            *slot = None
                        }
                    }
                }
            }
            for e in self.events.values_mut() {
                if e.next == Some(id) {
                    e.next = None
                }
            }
            return Ok(status);
        }
        let angle = matches!(k, 0x11c | 0x13c);
        let channel = if angle { 9 } else { k & 15 };
        let vector = |offset: usize, default: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|i| match v.get(offset + i) {
                None | Some(V::Omitted) => default[i],
                Some(n) if angle => n.int() as f32 * (std::f32::consts::TAU / 256.),
                Some(n) => n.float() as f32,
            })
        };
        let op = match k {
            0x102 => Wait(x),
            0x103 => Cell(x),
            0x105 => Jump(x, y),
            0x106..=0x109 => {
                ensure!(matches!(x, 2..=7 | 12 | 13), "unsupported event field");
                Param(k, x, y, a(3, 0), a(4, 255))
            }
            0x10a => Delete,
            0x110..=0x11c => {
                let mode = a(5, i32::from(k == 0x110));
                ensure!(
                    mode & !0x13 == 0 && a(1, 10) > 0,
                    "unsupported event interpolation"
                );
                Move(channel, a(1, 10), mode, vector(2, [0.; 3]))
            }
            0x120..=0x12c => Add(channel, vector(1, [0.; 3])),
            0x130..=0x13c => {
                let lo = vector(1, [0.; 3]);
                Set(channel, lo, vector(4, lo))
            }
            _ => bail!("unsupported HGIMG4 event {k:#x}"),
        };
        let free = self.next_event();
        if free < 0 {
            return Ok(-1);
        }
        let mut tail = id;
        for _ in 0..=self.events.len() {
            let Some(item) = self.events.get_mut(&tail) else {
                break;
            };
            if let Some(i) = item.next {
                tail = i
            } else {
                item.next = Some(free);
                break;
            }
        }
        self.events.insert(
            free,
            Event {
                root: id,
                next: None,
                op,
            },
        );
        Ok(free)
    }

    pub(super) fn update(&mut self, seed: &mut u32) -> Result<()> {
        let mut budget = 262144usize;
        for n in self.nodes.values_mut() {
            for slot in 0..4 {
                if n.prm[2] == 0 {
                    break;
                }
                n.run_track(slot, &self.events, seed, &mut budget)?;
            }
        }
        self.nodes
            .retain(|_, n| n.prm[2] != 0 && n.step(self.border));
        Ok(())
    }
}

fn destination(events: &BTreeMap<i32, Event>, root: i32, skip: i32) -> Option<i32> {
    let mut current = root;
    for _ in 0..skip.clamp(0, 1024) {
        current = events.get(&current)?.next?
    }
    events.contains_key(&current).then_some(current)
}

impl Node {
    fn run_track(
        &mut self,
        slot: usize,
        events: &BTreeMap<i32, Event>,
        seed: &mut u32,
        budget: &mut usize,
    ) -> Result<()> {
        let Some((start, tick)) = self.tracks[slot] else {
            return Ok(());
        };
        self.tracks[slot] = Some((start, tick.saturating_add(1)));
        let time = tick as f32;
        // ExecuteObjEvent reuses a Vector4 across the current chain.
        // In particular ANGY and ANGZ set the node in a different
        // rotation order but have no node getter to replace this value.
        let mut scratch = [0.; 4];
        let mut cursor = Some(start);
        let mut random = |limit| value::function(1, &[V::I(limit)], true, seed).map(|v| v.int());
        while let Some(id) = cursor {
            ensure!(*budget > 0, "HGIMG4 event budget");
            *budget -= 1;
            let event = events.get(&id).context("missing event")?;
            cursor = event.next;
            let next = cursor.map(|i| (i, 0));
            match event.op {
                Wait(frames) => {
                    let ready = if frames < 0 {
                        let n = self.channels[6][0];
                        n == 0. || time / n >= 1.
                    } else if frames == 0 {
                        // Native comparison uses time * (1 / 0). It is
                        // false at tick zero and true on the next tick.
                        tick > 0
                    } else {
                        time * (1. / frames as f32) >= 1.
                    };
                    if ready {
                        self.tracks[slot] = next
                    }
                    return Ok(());
                }
                Jump(skip, chance) => {
                    if chance == 0 || random(100)? < chance {
                        self.tracks[slot] = destination(events, event.root, skip).map(|i| (i, 0));
                        return Ok(());
                    }
                    self.tracks[slot] = next;
                }
                Delete => {
                    self.prm[2] = 0;
                    return Ok(());
                }
                Cell(cell) => {
                    if let Some(s) = &mut self.sprite {
                        s.params[1] = cell;
                    }
                    self.tracks[slot] = next;
                }
                Param(op, i, v, low, high) => {
                    ensure!(matches!(i, 2..=7 | 12 | 13), "invalid event parameter");
                    let p = &mut self.prm[i as usize];
                    *p = match op {
                        0x106 => v,
                        0x107 => *p | v,
                        0x108 => *p & !v,
                        _ => p.wrapping_add(v).max(low).min(high),
                    };
                    if i == 2 {
                        *p = *p as i16 as i32
                    }
                    self.tracks[slot] = next;
                }
                Add(m, [x, y, z]) => {
                    scratch = [x, y, z, 1.];
                    self.write(m, scratch, true)?;
                }
                Set(m, lo, hi) => {
                    let mut v = scratch;
                    for i in 0..3 {
                        v[i] = lo[i];
                        if hi[i] != lo[i] {
                            v[i] += (hi[i] - lo[i]) * (random(32768)? & 1023) as f32 / 1024.;
                        }
                    }
                    self.write(m, v, false)?;
                    scratch = v;
                    self.tracks[slot] = next;
                }
                Move(m, frames, mode, target) => {
                    let mut v = match m {
                        4 | 8 => scratch,
                        10 | 11 if self.sprite.is_none() => scratch,
                        _ => self.read(m)?,
                    };
                    let old = [v[0], v[1], v[2]];
                    if tick == 0 {
                        self.origins.insert(m, old);
                    }
                    let base = Vec3::from_array(*self.origins.entry(m).or_insert(old));
                    let t = (time * (1. / frames as f32)).min(1.);
                    // The dispatcher records bit 16, but only Wait
                    // reads the work channel in this runtime version.
                    let goal = Vec3::from_array(target);
                    let delta = if mode & 2 != 0 { goal } else { goal - base };
                    let mut pos = base + delta * t;
                    if mode & 1 != 0 {
                        let mut after = cursor;
                        let mut end = goal;
                        for _ in 0..events.len() {
                            let Some(i) = after else { break };
                            if i == id {
                                break;
                            }
                            let e = events.get(&i).context("missing spline key")?;
                            after = e.next;
                            match e.op {
                                Move(j, _, q, v) if m == j && q & 1 != 0 => {
                                    end = Vec3::from_array(v);
                                    break;
                                }
                                Jump(n, _) => after = destination(events, e.root, n),
                                _ => {}
                            }
                        }
                        let tangent = if mode & 2 != 0 { end } else { end - goal };
                        pos += (delta - tangent) * (t * t * (1. - t));
                        v[3] = 1.;
                    }
                    v[..3].copy_from_slice(&pos.to_array());
                    self.write(m, v, false)?;
                    scratch = v;
                }
            }
        }
        self.tracks[slot] = None;
        Ok(())
    }
}
