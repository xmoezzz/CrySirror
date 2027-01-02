// SPDX-License-Identifier: MPL-2.0
//! 2017 CTransSlideColorPanel, scene slot 9000. The two banks of strips
//! and the foreground cell have independent clocks (59D25C).
use super::*;
use crate::scene::Layers;
use serde_json::json;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Panel(Option<Box<Slide>>);

#[derive(Serialize, Deserialize, PartialEq, Eq, Copy, Clone)]
enum Phase {
    Idle,
    Enter,
    Hold,
    Leave,
}

#[derive(Serialize, Deserialize)]
struct Slide {
    args: [i32; 15],
    assets: [String; 3],
    sizes: [[i32; 2]; 3],
    cuts: Vec<f32>,
    delays: Vec<u32>,
    blend: Vec<u32>,
    armed: bool,
    strip: Phase,
    cell: Phase,
    elapsed: u32,
    cell_elapsed: u32,
    random: fx::Random,
}

impl Script {
    pub(super) fn panel_step(&self, id: u32, node: &Node, s: &mut State) -> Result<Output> {
        // 4E4460 / 4E456C: either wait can end the panel early. Commit
        // the staged scene with selector 0, then unlink 9000 in both lists.
        if matches!(node.op, 161 | 163) && s.neko.skipping_effects() {
            s.neko.panel.0 = None;
            s.neko.actions.forget(9000);
            s.neko.fx.forget(9000);
            s.scene.remove(9000);
            s.neko.media_transition(&mut s.scene, 0, 0, &Layers::new());
            return Ok(Output::Frame);
        }
        let panel = &mut s.neko.panel;
        match node.op {
            160 => {
                let name = |i: usize| {
                    sjis(&self.bytes[node.strings[i].clone()]).map(|v| v.replace('\\', "/"))
                };
                let names = [name(1)?, name(2)?, name(3)?];
                ensure!(
                    !names[0].is_empty() && !names[1].is_empty(),
                    "SlideColorPanel needs two images"
                );
                let args = std::array::from_fn(|i| node.args[i]);
                ensure!(
                    Slide::supported(&args),
                    "unsupported SlideColorPanel layout/timing {args:?}"
                );
                // 4E7C30 removes the old image at the same logical slot.
                s.neko.actions.forget(9000);
                s.neko.fx.forget(9000);
                s.scene.remove(9000);
                panel.0 = Some(Box::new(Slide {
                    args,
                    assets: Default::default(),
                    sizes: [[0; 2]; 3],
                    cuts: vec![],
                    delays: vec![],
                    blend: vec![],
                    armed: false,
                    strip: Phase::Idle,
                    cell: Phase::Idle,
                    elapsed: 0,
                    cell_elapsed: 0,
                    random: Default::default(),
                }));
                return Ok(Output::NekoPanel(names));
            }
            // 4E4457 / 4E452B: start is idempotent while opening. Both
            // waits succeed on an absent panel. Only Idle removes the slot.
            162 => {
                if let Some(p) = panel.0.as_mut() {
                    p.strip = Phase::Enter;
                }
            }
            161 | 163 => match panel.0.as_deref().map(|p| p.strip) {
                None => (),
                Some(Phase::Idle) => {
                    panel.0 = None;
                    s.scene.dirty = true;
                }
                Some(Phase::Hold) if node.op == 161 => (),
                _ => s.pc = id,
            },
            _ => unreachable!(),
        }
        Ok(Output::Frame)
    }
}

impl Panel {
    pub(crate) fn bind(&mut self, assets: [String; 3], sizes: [[i32; 2]; 3]) -> Result<()> {
        let p = self
            .0
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("no SlideColorPanel to bind"))?;
        p.assets = assets;
        p.sizes = sizes;
        ensure!(
            p.valid_images(),
            "invalid SlideColorPanel assets or dimensions"
        );
        p.partition();
        p.stagger();
        Ok(())
    }
    pub(crate) fn valid(&self) -> bool {
        self.0.as_ref().is_none_or(|p| {
            Slide::supported(&p.args)
                && p.valid_images()
                && p.cuts.len() == p.band_count() + 1
                && p.cuts[0] == 0.
                && p.cuts.last() == Some(&1.)
                && p.cuts.windows(2).all(|x| x[0] < x[1] && x[1] <= 1.00001)
                && p.blend.len() == p.band_count()
                && p.delays.len() == p.band_count() * 2
                && p.delays.iter().all(|v| *v < 10000)
        })
    }
    pub(crate) fn advance(&mut self) -> bool {
        let Some(p) = self.0.as_mut() else {
            return false;
        };
        if p.strip == Phase::Idle && p.cell == Phase::Idle {
            return false;
        }
        p.tick();
        true
    }
    pub(crate) fn draw(&self, layers: &mut Layers, canvas: [u32; 2]) {
        if let Some(p) = self.0.as_ref() {
            p.draw(layers, canvas)
        }
    }
}

impl Slide {
    fn supported(a: &[i32; 15]) -> bool {
        // Timing 2 has a separate set of blend/extent counters at 59D4EA.
        (1..=256).contains(&a[8])
            && (0..=3).contains(&a[11])
            && (a[11] != 2 || a[8] > 9)
            && (0..=2).contains(&a[12])
            && (a[12] != 2 || matches!(a[11], 2 | 3) || a[8] <= 22)
            && (0..=100000).contains(&a[14])
    }
    fn valid_images(&self) -> bool {
        self.assets
            .iter()
            .zip(self.sizes)
            .enumerate()
            .all(|(i, (name, size))| {
                if i == 2 && name.is_empty() {
                    return true;
                }
                !name.is_empty()
                    && VfsPath::new(Mount::Asset, name).is_ok()
                    && size.into_iter().all(|x| (1..=65536).contains(&x))
                    && (i != 2
                        || ((1..=size[0]).contains(&self.args[0])
                            && (1..=size[1]).contains(&self.args[1])))
            })
            && (self.args[11] != 0 || self.sizes[0][1] > 5)
    }
    fn band_count(&self) -> usize {
        match self.args[11] {
            2 => 7,
            3 => 22,
            _ => self.args[8] as usize,
        }
    }
    // 59EF96, 59F1E2, 59F290, 59F381. Keep normalized source coordinates
    // so resizing does not reroll the random partition.
    fn partition(&mut self) {
        let n = self.args[8];
        self.cuts = match self.args[11] {
            0 => {
                let height = self.sizes[0][1] * 1000;
                let mut cuts = std::collections::BTreeSet::from([0]);
                while cuts.len() < n as usize {
                    cuts.insert(5000 + self.random.0.signed_remainder(height - 5000));
                }
                cuts.into_iter().map(|x| x as f32 / height as f32).collect()
            }
            1 => (0..n).map(|i| i as f32 / n as f32).collect(),
            2 => [0, 1, 3, 4, 7, 8, 9].map(|x| x as f32 / n as f32).to_vec(),
            _ => {
                let widths = [3.7, 2., 0.8, 1.1, 2.3, 2.7, 0.9, 1.8, 0.9, 0.6, 3.4];
                let mut y = 0.;
                (5..27)
                    .map(|i| {
                        let top = y;
                        y += widths[i % 11] / (2. * 20.2);
                        top
                    })
                    .collect()
            }
        };
        self.cuts.push(1.);
    }
    // The two passes of timing 2 use different delays and counters
    // (59F780 and 59FE9A). The retail tables contain 22 entries.
    fn secondary_progress(&self, i: usize) -> u32 {
        let delay = if self.strip == Phase::Leave {
            [8, 1, 3, 6, 9, 4, 2, 10, 7, 11, 5][i % 11] * 5 / 2
        } else {
            [1, 3, 6, 9, 4, 2, 10, 7, 11, 5, 8][i % 11]
        };
        self.elapsed.saturating_sub(delay - 1)
    }
    // 59F667, 59FD61, 59FC09.
    fn stagger(&mut self) {
        let total = 2 * self.band_count();
        self.delays = vec![0; total];
        self.blend = vec![0; total / 2];
        if self.args[12] == 2 {
            for i in 0..total / 2 {
                let delay = if self.strip == Phase::Leave {
                    [3, 5, 11, 1, 8, 7, 4, 10, 2, 6, 9][i % 11] * 3
                } else {
                    [1, 3, 6, 9, 4, 2, 3, 10, 8, 11, 5, 7][i % 12] * 2
                };
                self.delays[i] = delay;
                self.delays[i + total / 2] = delay;
            }
        } else if self.args[12] == 0 {
            for i in 0..total / 2 {
                for j in [i, i + total / 2] {
                    self.delays[j] = self.random.0.signed_remainder(4) as u32 * 10;
                }
            }
        } else {
            for (i, delay) in self.delays.iter_mut().enumerate() {
                *delay = 5 * if self.strip == Phase::Leave {
                    total - 2 + i
                } else {
                    (total - 2).saturating_sub(i)
                } as u32;
            }
        }
        self.elapsed = 0;
    }
    fn duration(&self, index: usize) -> i32 {
        // Index 8 here is the secondary strip timer, derived from
        // operand 4 just like the primary strip timer.
        let raw = self.args[if index == 8 { 4 } else { index }];
        let d = ((raw as f32 * (self.args[14] as f32 / 1000.)) as i32).clamp(-i32::MAX, i32::MAX);
        if self.args[12] == 2
            && ((index == 4 && self.strip != Phase::Leave)
                || (index == 8 && self.strip == Phase::Leave))
        {
            (d as f64 * 0.8f32 as f64) as i32
        } else {
            d
        }
    }
    fn ticks(&self, index: usize) -> u32 {
        self.duration(index).unsigned_abs().max(1)
    }
    fn progress(&self, i: usize) -> u32 {
        // 59D451 checks delay completion after ticking it. A strip
        // starts moving on that same tick, including a zero delay.
        self.elapsed
            .saturating_sub(self.delays[i].saturating_sub(1))
    }
    fn tick(&mut self) {
        if matches!(self.strip, Phase::Enter | Phase::Leave) {
            self.elapsed = self.elapsed.saturating_add(1);
            let total = self.delays.len();
            let done = (0..total)
                .filter(|&i| self.progress(i) >= self.ticks(4))
                .count();
            if self.args[12] == 2 && self.armed {
                for i in 0..self.blend.len() {
                    if self.secondary_progress(i) > 0 {
                        self.blend[i] = self.blend[i].saturating_add(1);
                    }
                }
            }
            if self.strip == Phase::Enter
                && done != total
                && (done >= total / 4 || done + 6 >= total)
            {
                self.armed = true;
            }
            if done == total {
                self.strip = if self.strip == Phase::Enter {
                    Phase::Hold
                } else {
                    Phase::Idle
                };
            } else if self.strip == Phase::Enter && done + 6 >= total && self.cell == Phase::Idle {
                self.cell = Phase::Enter;
                self.cell_elapsed = 0;
            }
        }
        // 59D6B3, 59D819, 59D779. The auxiliary 30-tick counter
        // also runs when the optional image did not load.
        if self.args[12] == 2 && self.armed && self.cell != Phase::Idle {
            for value in &mut self.blend {
                *value = value.saturating_add(1);
            }
        }
        self.cell_elapsed = self.cell_elapsed.saturating_add(1);
        self.cell = match self.cell {
            Phase::Enter if self.cell_elapsed >= self.ticks(5).max(30) => Phase::Hold,
            Phase::Hold if self.cell_elapsed >= self.ticks(6) => {
                self.strip = Phase::Leave;
                self.stagger();
                // 59D865 advances the newly created fade counters on
                // the same tick that the foreground turns to Leave.
                if self.args[12] == 2 && self.armed {
                    self.blend.fill(1);
                }
                Phase::Leave
            }
            Phase::Leave if self.cell_elapsed >= self.ticks(7).max(30) => Phase::Idle,
            _ => return,
        };
        self.cell_elapsed = 0;
    }
    // 472167 / 4721D1: signed quadratic counters, integer positions.
    fn tween(&self, start: f32, end: f32, index: usize, elapsed: u32) -> f32 {
        let t = elapsed.min(self.ticks(index)) as f64 / self.ticks(index) as f64;
        let (a, b, t) = if self.duration(index) < 0 {
            (end, start, 1. - t)
        } else {
            (start, end, t)
        };
        (a.trunc() as f64 + (b.trunc() - a.trunc()) as f64 * t * t).trunc() as f32
    }
    fn draw(&self, layers: &mut Layers, [width, _]: [u32; 2]) {
        // 59CF81 scales the 1280x720 design canvas by width. The two
        // rotated squares meet at the horizontal centre line.
        let scale = width as f32 / 1280.;
        let (cx, cy) = (width as f32 / 2., (720. * scale).trunc() / 2.);
        let d = 2. * cx.hypot(cy);
        let angle = ((self.args[9] % 360) as f32).to_radians();
        let mut emit = |index: u32,
                        image: usize,
                        [x, y, w, h]: [f32; 4],
                        uv: [f32; 4],
                        rotation: f32,
                        opacity: u32| {
            if w <= 0. || h <= 0. || opacity == 0 {
                return;
            }
            let id = 870000 + index;
            layers.insert(id,json!({"id":id,"order":[9000,id],"rect":[x,y,w,h],"uv":uv,
                "paint":{"kind":"image","asset":self.assets[image],"tint":[255,255,255,opacity]},
                "transform":{"pivot_x":cx-x,"pivot_y":cy-y,"rotate":rotation,"scale_x":1.,"scale_y":1.}}));
        };
        if self.strip != Phase::Idle {
            let n = self.band_count();
            let split = if self.args[11] == 2 {
                2
            } else {
                self.args[10].saturating_sub(1).clamp(0, self.args[8] - 1)
            };
            let period = self.args[8].checked_div(split);
            let w = self.sizes[0][0] as f32;
            for (i, pair) in self.cuts.windows(2).enumerate() {
                let accented = period.is_some_and(|p| i % p as usize == 0);
                let sub = accented
                    && match self.strip {
                        Phase::Enter => !matches!(self.cell, Phase::Enter | Phase::Hold),
                        Phase::Leave => true,
                        _ => false,
                    };
                for bank in 0..2 {
                    let slot = i + bank * n;
                    let mut paint = |pass: u32, image: usize, frac: f32, opacity: u32| {
                        let (u0, u1) = match self.strip {
                            Phase::Enter => (0., frac),
                            Phase::Leave => (frac, 1.),
                            _ => (0., 1.),
                        };
                        let y = cy + d * (pair[0] + bank as f32 - 1.);
                        let sx = w / self.sizes[image][0] as f32;
                        let sy = self.sizes[0][1] as f32 / self.sizes[image][1] as f32;
                        emit(
                            slot as u32 + pass * 128,
                            image,
                            [
                                cx + d * (u0 - 0.5),
                                y,
                                d * (u1 - u0),
                                d * (pair[1] - pair[0]),
                            ],
                            [u0 * sx, pair[0] * sy, u1 * sx, pair[1] * sy],
                            angle,
                            opacity,
                        );
                    };
                    let frac = self.tween(0., w, 4, self.progress(slot)) / w;
                    if self.args[12] != 2 {
                        paint(0, usize::from(sub), frac, 255);
                        continue;
                    }
                    // 59E4E1/59E146/59EA09. Draw base and trailing
                    // edges separately; only accented bands crossfade.
                    let leave = self.strip == Phase::Leave;
                    let fade = if leave {
                        self.blend[i].min(50) * 255 / 50
                    } else {
                        255 - self.blend[i].min(20) * 255 / 20
                    };
                    let progress = self.secondary_progress(i);
                    let alpha = if leave {
                        30 + progress.min(50) * 225 / 50
                    } else {
                        progress.min(50) * 255 / 50
                    };
                    let trail = self.tween(0., w, 8, progress) / w;
                    if !accented {
                        paint(0, 0, frac, 255);
                        if self.strip != Phase::Hold {
                            paint(2, 0, trail, alpha);
                        }
                    } else {
                        paint(0, 0, frac, 255);
                        paint(1, 1, frac, fade);
                        if self.strip != Phase::Hold {
                            if leave && self.cell != Phase::Leave
                                || !leave && self.cell == Phase::Idle && fade == 255 && alpha < 255
                            {
                                paint(3, 1, trail, alpha);
                            } else if leave || self.cell != Phase::Idle || fade > 0 {
                                paint(2, 0, trail, 255);
                                paint(3, 1, trail, fade);
                            }
                        }
                    }
                }
            }
        }
        if self.cell == Phase::Idle || self.assets[2].is_empty() {
            return;
        }
        // 461660 clamps both tile coordinates; the grid is not a
        // frame counter. 59DDDD additionally rotates around the tile's
        // own centre before the canvas rotation when requested.
        let [cols, rows, x, y, ..] = self.args;
        let (u, v) = (x.clamp(0, cols - 1) as f32, y.clamp(0, rows - 1) as f32);
        let [tw, th] = self.sizes[2];
        let (w, h) = ((tw / cols) as f32 * scale, (th / rows) as f32 * scale);
        let mid = cx - w * 0.5;
        let (start, end, index) = match self.cell {
            Phase::Enter => (-d - w, mid - 15., 5),
            Phase::Hold => (mid - 15., mid + 15., 6),
            Phase::Leave => (mid + 15., d + w, 7),
            _ => return,
        };
        let x = self.tween(start, end, index, self.cell_elapsed);
        let (cols, rows) = (cols as f32, rows as f32);
        let rotate = if self.args[13] != 0 { angle } else { 0. };
        emit(
            1024,
            2,
            [x, cy - h * 0.5, w, h],
            [u / cols, v / rows, (u + 1.) / cols, (v + 1.) / rows],
            rotate,
            255,
        );
        if rotate != 0.
            && let Some(layer) = layers.get_mut(&871024)
        {
            // Compose the extra tile rotation with the transformed centre.
            let dx = x - mid;
            layer["rect"][0] = json!(mid + dx * rotate.cos());
            layer["rect"][1] = json!(cy - h * 0.5 + dx * rotate.sin());
            layer["transform"] = json!({"pivot_x":w*0.5,"pivot_y":h*0.5,
                "rotate":2.*rotate,"scale_x":1.,"scale_y":1.});
        }
    }
}

#[cfg(test)]
#[path = "neko_panel_tests.rs"]
mod tests;
