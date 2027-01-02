// SPDX-License-Identifier: MPL-2.0
//! Compact inverse permutations. RG holds the activation rank, BA the row split.
//! The transition serial seeds the order independently of the game's RNG.
use anyhow::{Result, ensure};

pub(super) fn generate(options: &[i32; 16], [w, h]: [u32; 2]) -> Result<(u32, u32, Vec<u8>)> {
    let rows = options[0] == 7;
    let divisions = options[1] as u32;
    let (width, height) = if rows { (2, h) } else { (divisions, divisions) };
    ensure!(
        w > 0 && h > 0 && w <= 16384 && h <= 16384 && width > 0 && width <= 255,
        "invalid raster permutation"
    );
    let count = (width * height) as usize;
    let mut seed = options[15] as u32;
    let mut random = |limit: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((u64::from(seed) * limit as u64) >> 32) as usize
    };
    let mut rgba = vec![0; count * 4];
    if rows {
        for row in rgba.chunks_exact_mut(8) {
            let split = (options[2] as usize + random(h as usize)).min(w as usize) as u16;
            row[2..4].copy_from_slice(&split.to_le_bytes());
        }
    }
    let mut order: Vec<_> = (0..count).collect();
    for i in 0..count {
        let other = if rows {
            2 * random(count / 2)
        } else {
            random(count)
        };
        order.swap(i, other);
    }
    if rows {
        // The serialized segment IDs number all left pieces before all right
        // pieces. The permutation itself uses interleaved storage.
        let tail = (options[3] as usize).min(height as usize);
        for (row, &segment) in rgba.chunks_exact_mut(8).zip(&order[count - tail..]) {
            let id = segment / 2 + (segment % 2) * height as usize;
            let split = id.min(w as usize) as u16;
            row[2..4].copy_from_slice(&split.to_le_bytes());
        }
    }
    for (rank, index) in order.into_iter().enumerate() {
        rgba[index * 4..index * 4 + 2].copy_from_slice(&(rank as u16).to_le_bytes());
    }
    Ok((width, height, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn segment_ids_can_supply_leading_row_splits() {
        let mut opt = [0; 16];
        opt[..4].copy_from_slice(&[7, 24, 20, 240]);
        let (_, _, bytes) = generate(&opt, [800, 600]).unwrap();
        let mut segments = [0u16; 1200];
        for (idx, cell) in bytes.chunks_exact(4).enumerate() {
            let rank = u16::from_le_bytes([cell[0], cell[1]]);
            segments[rank as usize] = (idx / 2 + idx % 2 * 600) as u16;
        }
        for (y, row) in bytes.chunks_exact(8).enumerate() {
            let split = u16::from_le_bytes([row[2], row[3]]);
            if y < 240 {
                assert_eq!(split, segments[960 + y].min(800));
            } else {
                assert!((20..620).contains(&split));
            }
        }
    }
    #[test]
    fn permutations_cover_each_region_once() {
        for (kind, count) in [(2, 100), (7, 1200)] {
            let mut opt = [0; 16];
            opt[0] = kind;
            opt[1] = 10;
            opt[2] = 20;
            let sample = generate(&opt, [800, 600]).unwrap();
            assert_eq!(sample, generate(&opt, [800, 600]).unwrap());
            opt[15] = 1;
            assert_ne!(sample, generate(&opt, [800, 600]).unwrap());
            let mut ranks: Vec<_> = sample
                .2
                .chunks_exact(4)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect();
            ranks.sort_unstable();
            assert_eq!(ranks, (0..count).collect::<Vec<_>>());
            if kind == 7 {
                assert!(
                    sample
                        .2
                        .chunks_exact(8)
                        .all(|p| (20..620).contains(&u16::from_le_bytes([p[2], p[3]])))
                );
            }
        }
    }
}
