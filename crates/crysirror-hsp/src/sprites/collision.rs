// SPDX-License-Identifier: MPL-2.0
use super::*;

// Dish rotates the hit offset with the image around its scaled pivot.
// Its rotated test includes touching projections, unlike the AABB test.
pub(super) struct Box2 {
    axes: [[f64; 2]; 2],
    corners: [[f64; 2]; 4],
}

impl Box2 {
    pub(super) fn new(pattern: Pattern, sprite: &[i32; 32], table: &Sprites) -> Self {
        let bounds = pattern.bounds(sprite, table);
        let (s, c) = (-f64::from(sprite[19]) * (628318528.0 / 100000000.0)
            / f64::from(table.angles))
        .sin_cos();
        let mut pivot = [0.; 2];
        let mut edges = [[0.; 2]; 2];
        for i in 0..2 {
            let size = pattern.rect[i + 2] as i64;
            let shift = pattern
                .hit
                .map_or((size - size * pattern.rate as i64 / 100) / 2, |h| {
                    h[i] as i64
                });
            let scale = sprite[i + 17] as i64;
            let full = (size * scale) as i32;
            let span = (bounds[i + 2] - bounds[i]) as i32;
            pivot[i] = ((bounds[i] - shift * scale + (full >> 1) as i64) as i32) as f64;
            let offset = (span.wrapping_sub(full) >> 1).wrapping_add((shift * scale) as i32) as f64;
            edges[i] = [offset - span as f64 * 0.5, offset + span as f64 * 0.5];
        }
        let corners = std::array::from_fn(|n| {
            let (x, y) = (edges[0][n & 1], edges[1][n >> 1]);
            [pivot[0] + x * c - y * s, pivot[1] + x * s + y * c]
        });
        Self {
            axes: [[c, s], [-s, c]],
            corners,
        }
    }
    pub(super) fn overlaps(&self, b: &Self) -> bool {
        self.axes.into_iter().chain(b.axes).all(|[x, y]| {
            let interval = |r: &Self| {
                r.corners
                    .iter()
                    .map(|[a, b]| a * x + b * y)
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), n| {
                        (lo.min(n), hi.max(n))
                    })
            };
            let (l, r) = interval(self);
            let (u, v) = interval(b);
            l <= v && u <= r
        })
    }
}
