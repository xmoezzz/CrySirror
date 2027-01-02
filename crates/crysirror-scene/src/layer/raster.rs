// SPDX-License-Identifier: MPL-2.0
use super::*;

/// Discrete operations on two retained, byte-encoded scenes. Distances are
/// logical canvas pixels. The first step is visible at elapsed time zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RasterPattern {
    /// Copy one more scanline in each band, optionally delaying successive bands.
    Blinds {
        columns: bool,
        width: u16,
        stagger: bool,
    },
    /// Reveal a disc at the canvas centre.
    Iris { start: u16, stride: u16 },
    /// Permute a square grid, blending each tile over a sliding window of steps.
    ShuffledTiles { divisions: u8, window: u8 },
    /// Incoming byte weight, in units of 1/256.
    Blend { start: u8, stride: u8 },
    /// Interleave even and odd scanlines from opposite edges.
    Comb { columns: bool, pairs: u16 },
    /// Grow centred squares, one diagonal of tiles per step.
    Squares { half: u16, delay: u16 },
    /// Move a 256-level horizontal ramp across the frame.
    Sweep { stride: u16 },
    /// Randomly split each row and permute the resulting segments.
    /// Split positions start at `split_start` plus a random row number.
    /// Use the last `order_tail` shuffled segment IDs as the first row splits.
    SplitRows {
        batch: u16,
        split_start: u16,
        order_tail: u16,
    },
    /// Move each byte towards the incoming byte by a bounded amount per visit.
    ChannelSweep { stride: u16, increment: u8 },
    /// Advance a staggered blind along x+y.
    Diagonal { width: u16, batch: u16 },
    /// Update one of four interleaved pixel fields per step.
    Fields { levels: u16 },
    /// Slide the incoming halves in from opposite edges.
    SplitSlide { stride: u16 },
    /// Push both scenes to the right.
    Push { stride: u16 },
    /// Quantize the outgoing scene, then resolve the incoming scene.
    Mosaic,
    /// Enlarge the outgoing scene about its centre as its weight falls.
    ZoomBlend { stride: u8 },
    /// Translate both scenes through black-filled margins while blending.
    DriftBlend { stride: u8, offset: i16 },
    /// Rotate a growing five-point aperture, increasing its inner radius separately.
    Star { stride: u16, growth: u16 },
    /// Offset each rule byte from negative to positive with saturation.
    Rule { asset: String, stride: u8 },
}

impl RasterPattern {
    // Packed for raster_sequence.wgsl. Step and seed are supplied by the clock.
    pub(super) fn parameters(&self) -> [i32; 4] {
        use RasterPattern::*;
        match *self {
            Blinds {
                columns,
                width,
                stagger,
            } => [0, width.into(), columns.into(), stagger.into()],
            Iris { start, stride } => [1, stride.into(), start.into(), 0],
            ShuffledTiles { divisions, window } => [2, divisions.into(), window.into(), 0],
            Blend { start, stride } => [3, stride.into(), start.into(), 0],
            Comb { columns, pairs } => [4, pairs.into(), columns.into(), 0],
            Squares { half, delay } => [5, half.into(), delay.into(), 0],
            Sweep { stride } => [6, stride.into(), 0, 0],
            SplitRows {
                batch,
                split_start,
                order_tail,
            } => [7, batch.into(), split_start.into(), order_tail.into()],
            ChannelSweep { stride, increment } => [8, stride.into(), increment.into(), 0],
            Diagonal { width, batch } => [9, width.into(), batch.into(), 0],
            Fields { levels } => [10, levels.into(), 0, 0],
            SplitSlide { stride } => [11, stride.into(), 0, 0],
            Push { stride } => [12, stride.into(), 0, 0],
            Mosaic => [13, 1, 0, 0],
            ZoomBlend { stride } => [14, stride.into(), 0, 0],
            DriftBlend { stride, offset } => [15, stride.into(), offset.into(), 0],
            Star { stride, growth } => [16, stride.into(), growth.into(), 0],
            Rule { stride, .. } => [17, stride.into(), 0, 0],
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        let [_, stride, extra, _] = self.parameters();
        ensure!((1..=16384).contains(&stride), "invalid raster interval");
        match self {
            Self::ShuffledTiles { .. } | Self::ChannelSweep { .. } | Self::Diagonal { .. } => {
                ensure!(extra > 0, "empty raster window")
            }
            Self::Rule { asset, .. } => {
                VfsPath::new(Mount::Asset, asset).map_err(|e| anyhow::anyhow!("{e}"))?;
            }
            _ => {}
        }
        Ok(())
    }
}
