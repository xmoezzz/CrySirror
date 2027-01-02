// SPDX-License-Identifier: MPL-2.0
//! NekoGameSDK4th CTalkCgImageDivideSliderX/Y. The texture is never
//! resliced on disk; the drawing loop addresses cells in row-major order,
//! independently of the permutation used by the timer controller.
use super::*;
use crate::scene::{Layers, Scene};
use glam::Vec2;
use serde_json::{Value, json};

#[cfg(test)]
#[path = "neko_slider_tests.rs"]
mod tests;

// Bound the serialized state and the number of host quads, including when
// loading untrusted saves. These are adapter budgets, not native limits.
const MAX_CELLS: usize = 4096;
const MAX_TOTAL: usize = 16384;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Bank(BTreeMap<i32, Slider>);

#[derive(Serialize, Deserialize)]
struct Slider {
    vertical: bool,
    running: bool,
    rng: fx::Random,
    grid: [usize; 2],
    interval: i32,
    displacement: i32,
    duration: i32,
    batch: usize,
    // Indexed by launch rank, each entry contains the spatial cell id,
    // whether the timer is armed and its current tick.
    cells: Vec<Cell>,
}

#[derive(Serialize, Deserialize)]
struct Cell {
    index: usize,
    active: bool,
    elapsed: i32,
}

impl Slider {
    fn duration(&self) -> i32 {
        self.duration.abs().max(1)
    }

    fn valid(&self) -> bool {
        let [cols, rows] = self.grid;
        if self.cells.is_empty()
            || self.cells.len() > MAX_CELLS
            || cols.checked_mul(rows) != Some(self.cells.len())
            || self.batch == 0
            || self.batch > i32::MAX as usize
            || self.duration.unsigned_abs() > 46340
            || self.displacement.unsigned_abs() > 65536
        {
            return false;
        }
        let mut seen = vec![false; self.cells.len()];
        self.cells[0].active
            && self.cells.iter().all(|c| {
                c.index < seen.len()
                    && !std::mem::replace(&mut seen[c.index], true)
                    && (0..=self.duration()).contains(&c.elapsed)
                    && (c.active || c.elapsed == 0)
            })
    }

    // 47249F..4725C5. One swap for each rank with an index drawn
    // from the full range every time. Reconfiguration keeps the RNG
    // and the +84 switch, but builds fresh clocks.
    fn reset(&mut self, args: &[i32; 32], count: usize) {
        self.grid = [args[2] as usize, args[3] as usize];
        self.interval = args[4];
        self.displacement = args[5];
        self.duration = args[6];
        self.batch = args[7] as usize;
        self.cells = (0..count)
            .map(|index| Cell {
                index,
                active: false,
                elapsed: 0,
            })
            .collect();
        for i in 0..count {
            self.cells.swap(i, self.rng.0.next_u32() as usize % count);
        }
        self.cells[0].active = true;
    }

    fn done(&self) -> bool {
        // 4726C1 tests the final *shuffled* timer, not a global counter.
        self.cells
            .last()
            .is_some_and(|c| c.elapsed == self.duration())
    }

    fn step(&mut self) -> bool {
        if !self.running || self.done() {
            return false;
        }
        let duration = self.duration();
        let mut changed = false;
        // 472617 performs two passes. A newly armed tile cannot move
        // until the next tick. The first cohort contains just one tile.
        for cell in &mut self.cells {
            if cell.active && cell.elapsed < duration {
                cell.elapsed += 1;
                changed = true;
            }
        }
        let count = self.cells.len();
        for i in (0..count).step_by(self.batch) {
            if self.cells[i].elapsed == self.interval {
                let end = (i + 1 + self.batch).min(count);
                for cell in &mut self.cells[i + 1..end] {
                    cell.active = true;
                }
            }
        }
        changed
    }

    // Quadratic timer vtable 675458, init 472167 and sample 4721D1.
    // Reverse easing truncates after adding the endpoint.
    fn offset(&self, elapsed: i32) -> i32 {
        let n = self.duration();
        if elapsed == 0 {
            return 0;
        }
        if elapsed == n {
            return self.displacement;
        }
        let (base, delta, x) = if self.duration < 0 {
            (self.displacement, -self.displacement, n - elapsed)
        } else {
            (0, self.displacement, elapsed)
        };
        (base as f64 + (delta as f64 / (n * n) as f64) * (x * x) as f64) as i32
    }

    // 472E97 / 473705: before starting (or while stopped), draw the
    // original image. Completion takes precedence over the switch and
    // draws a single quad at the final displacement. In between, submit
    // each cell with its own translation and intact fractional UVs.
    fn draw(&self, layer: &mut Value, canvas: [u32; 2]) {
        let scale = canvas[0] as f32 / 1280.;
        let axis = if self.vertical { Vec2::Y } else { Vec2::X };
        let [x, y, w, h] = std::array::from_fn(|i| layer["rect"][i].as_f64().unwrap_or(0.) as f32);
        let origin = Vec2::new(x, y) * scale;
        let size = Vec2::new(w, h) * scale;
        let complete = self.done();
        if complete || !self.running {
            let at = if complete {
                origin + axis * (self.displacement as f32 * scale)
            } else {
                origin
            };
            layer["rect"] = json!([
                at.x.round() as i32,
                at.y.round() as i32,
                (size.x.round() as i32).max(1),
                (size.y.round() as i32).max(1)
            ]);
            if let Some(transform) = layer.get_mut("transform") {
                for key in ["pivot_x", "pivot_y"] {
                    transform[key] =
                        json!(transform[key].as_f64().unwrap_or_default() * scale as f64);
                }
            }
            return;
        }
        let rotation =
            Vec2::from_angle(layer["transform"]["rotate"].as_f64().unwrap_or_default() as f32);
        let pivot = Vec2::new(
            layer["transform"]["pivot_x"].as_f64().unwrap_or_default() as f32,
            layer["transform"]["pivot_y"].as_f64().unwrap_or_default() as f32,
        ) * scale;
        let tint: [f32; 4] = std::array::from_fn(|i| {
            layer["paint"]["tint"][i].as_f64().unwrap_or(255.) as f32 / 255.
        });
        let [cols, rows] = self.grid;
        let extent = Vec2::new(cols as f32, rows as f32);
        let count = self.cells.len();
        let mut offsets = vec![0.; count];
        for c in &self.cells {
            offsets[c.index] = self.offset(c.elapsed) as f32 * scale;
        }
        let mut positions = Vec::with_capacity(count * 4);
        let mut uvs = Vec::with_capacity(count * 4);
        let mut indices = Vec::with_capacity(count * 6);
        for (index, distance) in offsets.into_iter().enumerate() {
            let tile = Vec2::new((index % cols) as f32, (index / cols) as f32);
            let first = positions.len() as u32;
            for corner in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
                let uv = (tile + corner) / extent;
                let point = origin + pivot + rotation.rotate(uv * size - pivot) + axis * distance;
                positions.push(point.to_array());
                uvs.push(uv.to_array());
            }
            indices.extend([first, first + 1, first + 2, first + 2, first + 1, first + 3]);
        }
        let part = json!({"id":"divide","texture":0,"positions":positions,"uvs":uvs,
            "colors":vec![tint;count*4],"indices":indices,"blend":"normal",
            "masks":[],"invert_mask":false,"visible":true});
        let texture = layer["paint"]["asset"].take();
        layer.as_object_mut().unwrap().remove("transform");
        layer["rect"] = json!([0, 0, canvas[0], canvas[1]]);
        layer["paint"] =
            json!({"kind":"mesh","frame":{"size":canvas,"textures":[texture],"parts":[part]}});
    }
}

impl Bank {
    pub(super) fn forget(&mut self, id: i32) {
        self.0.remove(&id);
    }
    pub(super) fn contains(&self, id: i32) -> bool {
        self.0.contains_key(&id)
    }
    pub(super) fn rekey(&mut self, from: i32, to: i32) {
        if let Some(slider) = self.0.remove(&from) {
            self.0.insert(to, slider);
        }
    }
    pub(super) fn valid(&self) -> bool {
        self.0
            .iter()
            .all(|(&id, s)| (0..65536).contains(&id) && s.valid())
            && self.0.values().map(|s| s.cells.len()).sum::<usize>() <= MAX_TOTAL
    }
    pub(super) fn advance(&mut self, scene: &mut Scene) {
        self.0.retain(|id, slider| {
            if !scene.sprites.contains_key(id) {
                return false;
            }
            scene.dirty |= slider.step();
            true
        });
    }
    pub(super) fn draw(&self, layers: &mut Layers, canvas: [u32; 2], base: u32) {
        for (&id, slider) in &self.0 {
            if let Some(layer) = layers.get_mut(&(base + id as u32)) {
                slider.draw(layer, canvas);
            }
        }
    }
    fn check(&self, id: i32, args: &[i32; 32]) -> Result<usize> {
        let count = (args[2] as usize)
            .checked_mul(args[3] as usize)
            .context("slider grid overflow")?;
        ensure!(
            args[2] > 0
                && args[3] > 0
                && count <= MAX_CELLS
                && args[7] > 0
                && args[6].unsigned_abs() <= 46340
                && args[5].unsigned_abs() <= 65536,
            "invalid Neko divide slider timing or dimensions"
        );
        let others = self
            .0
            .iter()
            .filter(|(k, _)| **k != id)
            .map(|(_, s)| s.cells.len())
            .sum::<usize>();
        ensure!(
            count + others <= MAX_TOTAL,
            "Neko slider cell budget exceeded"
        );
        Ok(count)
    }
}

pub(super) fn execute(script: &Script, node: &Node, s: &mut State) -> Result<Output> {
    let a = &node.args;
    let actions = &mut s.neko.actions;
    match node.op {
        103 | 104 => {
            // 4E140D / 4E1564 -> 4E9C9A / 4E9D30 -> shared 472821.
            let path = sjis(&script.bytes[node.strings[1].clone()])?;
            if path.is_empty() {
                return Ok(Output::Continue);
            }
            let id = a[8];
            ensure!(
                (0..65536).contains(&id)
                    && matches!(a[9], 0 | 1)
                    && a[0].unsigned_abs() <= 65536
                    && a[1].unsigned_abs() <= 65536,
                "invalid Neko slider slot, mode or position"
            );
            // +94, +9C and +A0 on both slider vtables are RET (4F76E9,
            // 5A248F), so a10/a11 don't install a per-image fade.
            let count = actions.sliders.check(id, a)?;
            let mut slider = Slider {
                vertical: node.op == 104,
                running: false,
                rng: fx::Random::default(),
                grid: [0; 2],
                interval: 0,
                displacement: 0,
                duration: 0,
                batch: 1,
                cells: Vec::new(),
            };
            slider.reset(a, count);
            actions.forget(id);
            s.neko.fx.forget(id);
            s.scene.set_sprite(id, a[0], a[1]);
            actions.sliders.0.insert(id, slider);
            return Ok(Output::Picture(id, path));
        }
        105..=108 => {
            // 4E16BB..4E17B2: failed RTTI downcasts leave the object alone.
            if let Some(slider) = actions.sliders.0.get_mut(&a[0])
                && slider.vertical == matches!(node.op, 106 | 108)
            {
                slider.running = node.op <= 106;
                s.scene.dirty = true;
            }
        }
        109 => {
            // 4E17CE switches on a8, not on the class of an arbitrary slot.
            let id = a[8];
            if !matches!(id, 800 | 801)
                || !actions
                    .sliders
                    .0
                    .get(&id)
                    .is_some_and(|s| s.vertical == (id == 801))
            {
                return Ok(Output::Continue);
            }
            let count = actions.sliders.check(id, a)?;
            let sp = s
                .scene
                .sprites
                .get_mut(&id)
                .context("missing Neko slider sprite")?;
            let mut pose = sp.pose;
            pose[..2].copy_from_slice(&a[..2]);
            sp.animate(pose, 0)?;
            actions.sliders.0.get_mut(&id).unwrap().reset(a, count);
            s.scene.dirty = true;
        }
        _ => unreachable!(),
    }
    Ok(Output::Continue)
}
