// Copyright (c) 2026 CrySirror contributors. MPL-2.0.
//! Palette-indexed linear image plans over ordinary engine packed-pixel and
//! image-processing jobs. No native framebuffer or private colour renderer.
use crate::{
    effects::{ImageEffect, MAX_EFFECT_PIXELS},
    integer_color::ColorMatrixFixed,
    rgb_lut::{RgbLookup, RgbLookupProfile},
};
use anyhow::{Result, ensure};
use crysirror_core::image_processing::{PackedImageSpec, PackedPixelLayout};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct IndexedPlane {
    pub size: [u32; 2],
    pub palette: [[u8; 3]; 256],
    pub indices: Arc<[u8]>,
}
impl IndexedPlane {
    pub fn validate(&self) -> Result<()> {
        let bytes = crate::rgba_len(self.size[0], self.size[1])?;
        ensure!(
            bytes / 4 <= MAX_EFFECT_PIXELS as usize && self.indices.len() == bytes / 4,
            "indexed plane dimensions/index bytes"
        );
        Ok(())
    }
    /// First worker stage retains the original index in red and opaque alpha.
    /// Palette colour is deliberately applied only by the second worker stage.
    pub fn packed(&self) -> Result<PackedImageSpec> {
        self.validate()?;
        Ok(PackedImageSpec {
            size: self.size,
            layout: PackedPixelLayout::Red8,
            bytes: self.indices.clone(),
        })
    }
    /// Replicate the index, then apply independent palette channel tables.
    /// These are existing reusable image operations; no adapter scans pixels.
    pub fn effects(&self) -> Result<Vec<ImageEffect>> {
        self.validate()?;
        Ok(vec![
            ImageEffect::IntegerColorMatrix {
                spec: ColorMatrixFixed {
                    matrix: [[1, 0, 0]; 3],
                    offset: [0; 3],
                    divisor: 1,
                },
            },
            ImageEffect::RgbLookup {
                spec: RgbLookup {
                    red: self.palette.iter().map(|p| p[0]).collect(),
                    green: self.palette.iter().map(|p| p[1]).collect(),
                    blue: self.palette.iter().map(|p| p[2]).collect(),
                    profile: RgbLookupProfile::StraightRgba,
                },
            },
        ])
    }
}

/// Read palette indices without mapping them to RGB. Interaction masks can
/// distinguish two palette entries even when both point at the same colour.
pub fn bmp_indices(bytes: &[u8], expected: [u32; 2]) -> Result<Vec<u8>> {
    ensure!(
        bytes.len() >= 54 && bytes.starts_with(b"BM"),
        "invalid indexed BMP"
    );
    let word = |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap());
    let dword = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let [w, h] = expected;
    ensure!(w != 0 && h != 0, "empty indexed BMP");
    let pixels = crate::rgba_len(w, h)? / 4;
    let top_down = (dword(22) as i32) < 0;
    let bits = word(28);
    ensure!(
        dword(14) >= 40
            && dword(18) == w
            && (dword(22) as i32).unsigned_abs() == h
            && word(26) == 1
            && matches!(bits, 4 | 8)
            && dword(30) == 0,
        "unsupported indexed BMP dimensions or encoding"
    );
    let start = dword(10) as usize;
    let w = w as usize;
    let pitch = (w * bits as usize).div_ceil(32) * 4;
    ensure!(
        start as u64 >= 14 + u64::from(dword(14))
            && start <= bytes.len()
            && h as usize <= (bytes.len() - start) / pitch,
        "invalid BMP index range"
    );
    let mut out = Vec::with_capacity(pixels);
    for y in 0..h as usize {
        let row = start + pitch * if top_down { y } else { h as usize - 1 - y };
        if bits == 8 {
            out.extend_from_slice(&bytes[row..row + w]);
        } else {
            out.extend((0..w).map(|x| (bytes[row + x / 2] >> if x % 2 == 0 { 4 } else { 0 }) & 15));
        }
    }
    Ok(out)
}

#[test]
fn bmp_indices_keep_palette_ids_and_row_order() {
    let mut bmp = vec![0; 54];
    bmp[..2].copy_from_slice(b"BM");
    bmp[10] = 54;
    bmp[14] = 40;
    bmp[18] = 3;
    bmp[22] = 2;
    bmp[26] = 1;
    bmp[28] = 4;
    bmp.extend([0x45, 0x6f, 0, 0, 0x12, 0x3f, 0, 0]);
    assert_eq!(bmp_indices(&bmp, [3, 2]).unwrap(), [1, 2, 3, 4, 5, 6]);
    bmp[22..26].copy_from_slice(&(-2i32).to_le_bytes());
    bmp[28] = 8;
    assert_eq!(bmp_indices(&bmp, [3, 2]).unwrap(), [0x45, 0x6f, 0, 0x12, 0x3f, 0]);
    bmp.pop();
    assert!(bmp_indices(&bmp, [3, 2]).is_err());
    assert!(bmp_indices(&bmp, [0, 2]).is_err());
}
