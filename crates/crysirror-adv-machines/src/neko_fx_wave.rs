// SPDX-License-Identifier: MPL-2.0
//! 2017 CTalkCgImage wave. The image remains owned by the normal sprite
//! manager. Replace the draw call only, so EndWave sees the live pose.
use super::*;

#[derive(Serialize, Deserialize)]
pub(super) struct Wave {
    size: [i32; 2],
    phase: i32,
    speed: i32,
    stride: i32,
    amplitude: i32,
}

impl Wave {
    // 4E10BF -> 4EABB3,4EAC19,4EAC7F,4EAB4B. The final enable
    // setter 506EE2 also resets the clock on *repeated* BeginWave.
    pub(super) fn new(args: &[i32; 32], size: [i32; 2]) -> Self {
        Self {
            size,
            phase: 0,
            speed: args[1] & 511,
            stride: args[2] & 511,
            amplitude: args[3],
        }
    }
    pub(super) fn valid(&self) -> bool {
        self.size.iter().all(|n| (1..=16384).contains(n))
            && [self.phase, self.speed, self.stride]
                .iter()
                .all(|p| (0..512).contains(p))
    }
    pub(super) fn resize(&mut self, size: [i32; 2]) {
        self.size = size;
    }
    pub(super) fn step(&mut self) -> bool {
        // 506F79..506FB3 wraps once per scene update. Only the low
        // nine bits can reach the table, also for signed increments.
        self.phase = (self.phase + self.speed) & 511;
        self.speed != 0 && self.amplitude != 0
    }
    fn shift(&self, row: i32) -> i32 {
        // 50785A..5078AF: signed sine * 2^-16, then FIST via
        // 622920 (CVTTSD2SI). Negative fractions truncate toward zero.
        (sine(self.phase + row * self.stride) as f64 * self.amplitude as f64 / 65536.) as i32
    }
    pub(super) fn draw(&self, out: &mut Layers, slot: MeshSlot, canvas: [u32; 2]) {
        let Some(base) = out.get_mut(&slot.id) else {
            return;
        };
        // 507828..507A0A: one full-width source rectangle for each
        // pair of rows. 4D5D77 intersects it with the texture, including
        // the single row left at the bottom of odd-height bitmaps.
        let [w, h] = self.size;
        let [x, y, rw, rh] =
            std::array::from_fn(|i| base["rect"][i].as_f64().unwrap_or_default() as f32);
        let theta = base["transform"]["rotate"].as_f64().unwrap_or_default() as f32;
        let (sin, cos) = theta.sin_cos();
        let [px, py] = ["pivot_x", "pivot_y"]
            .map(|k| base["transform"][k].as_f64().unwrap_or_default() as f32);
        let sx = rw / w as f32;
        let sy = rh / h as f32;
        // The source rectangle precedes the pose matrix. Emit final
        // vertices in canvas coordinates so a displaced strip can extend
        // on either side of the old sprite without being cropped.
        let strips = ((h + 1) / 2) as usize;
        let mut positions = Vec::with_capacity(4 * strips);
        let mut uvs = Vec::with_capacity(4 * strips);
        let mut indices = Vec::with_capacity(6 * strips);
        for row in (0..h).step_by(2) {
            let offset = self.shift(row) as f32;
            let index = positions.len() as u32;
            for v in [row, (row + 2).min(h)] {
                for u in [0, w] {
                    let dx = (u as f32 + offset) * sx - px;
                    let dy = v as f32 * sy - py;
                    positions.push([x + px + dx * cos - dy * sin, y + py + dx * sin + dy * cos]);
                    uvs.push([u as f32 / w as f32, v as f32 / h as f32]);
                }
            }
            indices.extend([index, index + 1, index + 2, index + 2, index + 1, index + 3]);
        }
        // 507292..50729E and 507844 use white RGB with the live
        // sprite alpha. Leave layer-level opacity and draw order intact.
        let alpha = base["paint"]["tint"][3].as_u64().unwrap_or(255) as f32 / 255.;
        let part = json!({"id":"wave","texture":0,"positions":positions,"uvs":uvs,
            "colors":vec![[1.,1.,1.,alpha];positions.len()],"indices":indices,
            "blend":"normal","masks":[],"invert_mask":false,"visible":true});
        if let Some(layer) = base.as_object_mut() {
            layer.remove("transform");
        }
        base["rect"] = json!([0, 0, canvas[0], canvas[1]]);
        base["paint"] = json!({"kind":"mesh","frame":{"size":canvas,
            "textures":[base["paint"]["asset"]],"parts":[part]}});
    }
}
