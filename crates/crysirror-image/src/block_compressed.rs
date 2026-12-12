// SPDX-License-Identifier: MPL-2.0
//! GPU block-compressed textures (BC1–BC7, including BC6H, PVRTC 1 and
//! ETC1) decoded to
//! top-down RGBA8 through `texture2ddecoder` (MIT/Apache-2.0). Rows follow
//! the stored order; consumers flip bottom-up sources themselves.
use crate::{ImageSurface, MAX_DECODED_BYTES};
use anyhow::{ensure, Context, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Bc1,
    /// Explicit 4-bit alpha (DXT3).
    Bc2,
    Bc3,
    Bc4,
    Bc5,
    /// Unsigned BC6H, tone-clamped to 8 bits.
    Bc6hUnsigned,
    Bc7,
    /// PVRTC 1, 2 and 4 bits per pixel (Morton-ordered blocks).
    Pvrtc2,
    Pvrtc4,
    /// ETC1 (opaque RGB).
    Etc1,
}

impl Block {
    /// Bytes per 4×4 block.
    pub fn block_bytes(self) -> usize {
        match self {
            Block::Bc1 | Block::Bc4 | Block::Pvrtc2 | Block::Pvrtc4 | Block::Etc1 => 8,
            _ => 16,
        }
    }

    /// Bytes of one `width`×`height` level (PVRTC levels are at least
    /// 2×2 blocks: 16×8 pixels at 2 bpp, 8×8 at 4 bpp).
    pub fn level_bytes(self, width: u32, height: u32) -> usize {
        let (w, h) = (width as usize, height as usize);
        match self {
            Block::Pvrtc2 => w.max(16) * h.max(8) / 4,
            Block::Pvrtc4 => w.max(8) * h.max(8) / 2,
            _ => w.div_ceil(4).max(1) * h.div_ceil(4).max(1) * self.block_bytes(),
        }
    }
}

/// DXT3: an explicit alpha half followed by a colour half that always uses
/// the four-colour interpolation. Writes BGRA in `out` like texture2ddecoder.
fn decode_bc2(data: &[u8], w: usize, h: usize, out: &mut [u32]) {
    let rgb = |c: u16| {
        let (r, g, b) = ((c >> 11) as u32, ((c >> 5) & 63) as u32, (c & 31) as u32);
        [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]
    };
    for (i, block) in data.chunks_exact(16).enumerate() {
        let (bx, by) = (i % w.div_ceil(4) * 4, i / w.div_ceil(4) * 4);
        let alpha = u64::from_le_bytes(block[..8].try_into().unwrap());
        let (c0, c1) = (u16::from_le_bytes([block[8], block[9]]), u16::from_le_bytes([block[10], block[11]]));
        let bits = u32::from_le_bytes(block[12..16].try_into().unwrap());
        let (a, b) = (rgb(c0), rgb(c1));
        let mix = |p: u32, q: u32| -> [u32; 3] { std::array::from_fn(|k| (a[k] * p + b[k] * q) / 3) };
        let palette = [a, b, mix(2, 1), mix(1, 2)];
        for t in 0..16 {
            let (x, y) = (bx + t % 4, by + t / 4);
            if x >= w || y >= h {
                continue;
            }
            let c = palette[(bits >> (2 * t) & 3) as usize];
            let al = ((alpha >> (4 * t)) & 15) as u32 * 17;
            out[y * w + x] = c[2] | c[1] << 8 | c[0] << 16 | al << 24;
        }
    }
}

/// Decode straight into the output rows. Adjacent tiles in an atlas often share
/// all sixteen encoded bytes. Only an all-zero RGBA tile can skip the row writes.
fn decode_bc3_rgba(width: usize, height: usize, data: &[u8]) -> Vec<u8> {
    let stride = width * 4;
    let blocks_per_row = width.div_ceil(4);
    let mut rgba = vec![0; stride * height];
    let mut previous: Option<&[u8]> = None;
    let mut tile = [[0u8; 4]; 16];
    let mut empty = false;
    for (band, encoded) in rgba.chunks_mut(stride * 4).zip(data.chunks(blocks_per_row * 16)) {
        for (column, block) in encoded.chunks_exact(16).enumerate() {
            if previous != Some(block) {
                let mut pixels = [0u32; 16];
                texture2ddecoder::decode_bc3_block(block, &mut pixels);
                tile = pixels.map(|pixel| {
                    let [b, g, r, a] = pixel.to_le_bytes();
                    [r, g, b, a]
                });
                empty = tile == [[0; 4]; 16];
                previous = Some(block);
            }
            if empty {
                continue;
            }
            let left = column * 16;
            let count = (stride - left).min(16);
            for (row, colors) in band.chunks_exact_mut(stride).zip(tile.chunks_exact(4)) {
                row[left..left + count].copy_from_slice(&colors.as_flattened()[..count]);
            }
        }
    }
    rgba
}

/// Decode one level.
pub fn decode(kind: Block, width: u32, height: u32, data: &[u8]) -> Result<ImageSurface> {
    ensure!(width > 0 && height > 0, "empty block-compressed texture");
    let pixels = (width as usize).checked_mul(height as usize).context("texture size")?;
    ensure!(pixels <= MAX_DECODED_BYTES / 4, "block-compressed texture exceeds the decode limit");
    let need = kind.level_bytes(width, height);
    ensure!(data.len() >= need, "truncated {kind:?} data: {} of {need} bytes", data.len());
    let (w, h) = (width as usize, height as usize);
    let data = &data[..need];
    let decode_bgra: fn(&[u8], usize, usize, &mut [u32]) -> Result<(), &'static str> = match kind {
        Block::Bc1 => texture2ddecoder::decode_bc1,
        Block::Bc2 => |data, w, h, out| {
            decode_bc2(data, w, h, out);
            Ok(())
        },
        Block::Bc3 => return Ok(ImageSurface { width, height, rgba: decode_bc3_rgba(w, h, data) }),
        Block::Bc4 => texture2ddecoder::decode_bc4,
        Block::Bc5 => texture2ddecoder::decode_bc5,
        Block::Bc6hUnsigned => texture2ddecoder::decode_bc6_unsigned,
        Block::Bc7 => texture2ddecoder::decode_bc7,
        Block::Pvrtc2 => texture2ddecoder::decode_pvrtc_2bpp,
        Block::Pvrtc4 => texture2ddecoder::decode_pvrtc_4bpp,
        Block::Etc1 => texture2ddecoder::decode_etc1,
    };
    let mut out = vec![0u32; pixels];
    decode_bgra(data, w, h, &mut out).map_err(|e| anyhow::anyhow!("{kind:?} decode: {e}"))?;
    // texture2ddecoder writes BGRA packed in u32 (B in the low byte).
    let mut rgba = Vec::with_capacity(pixels * 4);
    for p in out {
        let [b, g, r, a] = p.to_le_bytes();
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    Ok(ImageSurface { width, height, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bc1_solid_block_decodes() {
        // color0 = color1 = pure red (RGB565 0xF800), all indices 0.
        let block = [0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0];
        let s = decode(Block::Bc1, 4, 4, &block).unwrap();
        assert_eq!(&s.rgba[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn bc3_publication_matches_the_reference_for_repeated_and_cropped_blocks() {
        let blocks = [
            [0; 16],
            [0, 255, 0x88, 0xc6, 0xfa, 0x28, 0x60, 0xa1, 0, 0xf8, 0xe0, 7, 0xe4, 0x1b, 0x4e, 0x39],
            [255, 64, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0xe0, 7, 0, 0xf8, 0x1b, 0xe4, 0x39, 0x4e],
            // Transparent texels can still carry stored RGB.
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0xf8, 0, 0xf8, 0, 0, 0, 0],
        ];
        for (width, height) in [(1, 1), (17, 3), (7, 13), (16, 8), (37, 19)] {
            let size = Block::Bc3.level_bytes(width, height);
            let data: Vec<_> = (0..size / 16)
                .flat_map(|i| blocks[(i / 2 + 1) % blocks.len()])
                .collect();
            let mut reference = vec![0; (width * height) as usize];
            texture2ddecoder::decode_bc3(&data, width as usize, height as usize, &mut reference).unwrap();
            let expected: Vec<_> = reference.into_iter().flat_map(|pixel| {
                let [b, g, r, a] = pixel.to_le_bytes();
                [r, g, b, a]
            }).collect();
            assert_eq!(decode(Block::Bc3, width, height, &data).unwrap().rgba, expected);
        }
    }

    #[test]
    fn bc2_alpha_is_explicit_and_colour_four_level() {
        // Alpha nibbles 0 and 15; colour0 white, colour1 black; index 2/3 mixes.
        let mut block = [0u8; 16];
        block[0] = 0xF0;
        block[8..12].copy_from_slice(&[0xFF, 0xFF, 0, 0]);
        block[12] = 0b0000_1000;
        let s = decode(Block::Bc2, 4, 4, &block).unwrap();
        assert_eq!(&s.rgba[..8], &[255, 255, 255, 0, 170, 170, 170, 255]);
    }

    #[test]
    fn byte_size_overflow_is_rejected_before_reading_a_block() {
        let error = decode(Block::Bc3, 1 << 31, 1 << 31, &[]).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("decode limit") || message.contains("texture size"));
    }


    #[test]
    fn truncated_data_fails() {
        assert!(decode(Block::Bc7, 8, 8, &[0; 16]).is_err());
    }
}
