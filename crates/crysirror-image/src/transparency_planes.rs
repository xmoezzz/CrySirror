// SPDX-License-Identifier: MPL-2.0
//! Packed 8-bit-index / 24-bit-BGR planes with an 8-bit *transparency*
//! convention (0 = opaque, 255 = invisible), as used by DIB-section software
//! engines. Kernels keep the native integer rounding of each operation:
//!
//! * `blend`: `d = ((t+1)*d + (256-t)*s) >> 8` per byte;
//! * `masked_blend`: per-pixel mask `m` (transparency) and global `t`:
//!   `v = m+1` (t == 0) or `m+t+1`; `v >= 255` skips, `v <= 2` copies,
//!   otherwise `d = (v*d + (257-v)*s) >> 8`; a destination mask becomes
//!   `dm = dm*(m+1) >> 8`;
//! * `additive`: `d = min(255, d + ((255-t)*s >> 8))`;
//! * `fill_blend`: `d = (c*(257-w) + w*d) >> 8` with weight `w` in 1..=256.
//!
//! Rectangles are `[x, y, w, h]`. Callers clip with [`clip`]/[`clip_pair`],
//! which reproduce the native joint source/destination clipping.
use anyhow::{Result, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneFormat {
    /// One palette index per pixel.
    Index8,
    /// Three bytes per pixel in B, G, R order.
    Bgr24,
}
#[derive(Clone, Debug)]
pub struct Plane {
    pub width: u32,
    pub height: u32,
    pub format: PlaneFormat,
    pub pixels: Vec<u8>,
    /// 256 B,G,R entries for `Index8`; empty for `Bgr24`.
    pub palette: Vec<[u8; 3]>,
}
pub type Rect = [i32; 4];
pub const MAX_PLANE_PIXELS: u64 = 64 * 1024 * 1024;

/// Identity grey palette (index i -> B=G=R=i), the native default for new
/// indexed pages.
pub fn grey_palette() -> Vec<[u8; 3]> {
    (0..=255u8).map(|i| [i, i, i]).collect()
}

impl Plane {
    pub fn new(width: u32, height: u32, format: PlaneFormat) -> Result<Self> {
        ensure!(width > 0 && height > 0, "plane dimensions");
        ensure!(
            u64::from(width) * u64::from(height) <= MAX_PLANE_PIXELS,
            "plane pixel budget"
        );
        let bpp = match format {
            PlaneFormat::Index8 => 1,
            PlaneFormat::Bgr24 => 3,
        };
        Ok(Self {
            width,
            height,
            format,
            pixels: vec![0; width as usize * height as usize * bpp],
            palette: if format == PlaneFormat::Index8 {
                grey_palette()
            } else {
                vec![]
            },
        })
    }
    pub fn from_pixels(
        width: u32,
        height: u32,
        format: PlaneFormat,
        pixels: Vec<u8>,
        palette: Vec<[u8; 3]>,
    ) -> Result<Self> {
        let mut plane = Self::new(width, height, format)?;
        ensure!(pixels.len() == plane.pixels.len(), "plane pixel extent");
        plane.pixels = pixels;
        if format == PlaneFormat::Index8 {
            ensure!(palette.len() == 256, "indexed plane palette extent");
            plane.palette = palette;
        }
        Ok(plane)
    }
    pub fn bpp(&self) -> usize {
        match self.format {
            PlaneFormat::Index8 => 1,
            PlaneFormat::Bgr24 => 3,
        }
    }
    pub fn stride(&self) -> usize {
        self.width as usize * self.bpp()
    }
    fn offset(&self, x: i32, y: i32) -> usize {
        y as usize * self.stride() + x as usize * self.bpp()
    }
    /// Native single-rectangle clip; None when empty.
    pub fn clip(&self, rect: Rect) -> Option<Rect> {
        clip(self.width, self.height, rect)
    }
    /// Pixel as B,G,R (palette-expanded for indexed planes).
    pub fn bgr_at(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        let at = self.offset(x, y);
        Some(match self.format {
            PlaneFormat::Bgr24 => [self.pixels[at], self.pixels[at + 1], self.pixels[at + 2]],
            PlaneFormat::Index8 => self.palette[self.pixels[at] as usize],
        })
    }
    pub fn index_at(&self, x: i32, y: i32) -> Option<u8> {
        if self.format != PlaneFormat::Index8
            || x < 0
            || y < 0
            || x >= self.width as i32
            || y >= self.height as i32
        {
            return None;
        }
        Some(self.pixels[self.offset(x, y)])
    }
    /// Fill with an index (indexed) or COLORREF 0x00BBGGRR (true colour).
    pub fn fill(&mut self, rect: Rect, color: u32) {
        let Some([x, y, w, h]) = self.clip(rect) else {
            return;
        };
        let bytes = match self.format {
            PlaneFormat::Index8 => vec![color as u8],
            PlaneFormat::Bgr24 => vec![(color >> 16) as u8, (color >> 8) as u8, color as u8],
        };
        let n = bytes.len();
        for row in y..y + h {
            let start = self.offset(x, row);
            for chunk in self.pixels[start..start + w as usize * n].chunks_exact_mut(n) {
                chunk.copy_from_slice(&bytes);
            }
        }
    }
    /// Weighted fill: weight 1 writes the colour, 256 keeps the pixel.
    pub fn fill_blend(&mut self, rect: Rect, color: u32, weight: u16) {
        let Some([x, y, w, h]) = self.clip(rect) else {
            return;
        };
        let weight = u32::from(weight.clamp(1, 256));
        let keep = 257 - weight;
        let bytes: Vec<u32> = match self.format {
            PlaneFormat::Index8 => vec![color & 0xff],
            PlaneFormat::Bgr24 => vec![(color >> 16) & 0xff, (color >> 8) & 0xff, color & 0xff],
        };
        let n = bytes.len();
        for row in y..y + h {
            let start = self.offset(x, row);
            for chunk in self.pixels[start..start + w as usize * n].chunks_exact_mut(n) {
                for (d, c) in chunk.iter_mut().zip(&bytes) {
                    *d = (((c * keep + weight * u32::from(*d)) & 0xffff) >> 8) as u8;
                }
            }
        }
    }
    /// Expand to straight RGBA. `mask` is an optional transparency plane of
    /// the same size (coverage = 255 - mask).
    pub fn to_rgba(&self, mask: Option<&Plane>) -> Vec<u8> {
        let n = self.width as usize * self.height as usize;
        let mut out = vec![255u8; n * 4];
        // One plain loop per format: the compiler uses vector instructions here.
        match self.format {
            PlaneFormat::Bgr24 => {
                for (o, p) in out.chunks_exact_mut(4).zip(self.pixels.chunks_exact(3)) {
                    o[0] = p[2];
                    o[1] = p[1];
                    o[2] = p[0];
                }
            }
            PlaneFormat::Index8 => {
                for (o, p) in out.chunks_exact_mut(4).zip(&self.pixels) {
                    let [b, g, r] = self.palette[*p as usize];
                    o[..3].copy_from_slice(&[r, g, b]);
                }
            }
        }
        if let Some(mask) = mask.filter(|m| m.width == self.width && m.height == self.height) {
            for i in 0..n {
                out[i * 4 + 3] = 255 - mask.pixels[i * mask.bpp()];
            }
        }
        out
    }
}

/// Native single-rectangle clip against a plane extent.
pub fn clip(width: u32, height: u32, [mut x, mut y, mut w, mut h]: Rect) -> Option<Rect> {
    if x < 0 {
        w = w.saturating_add(x);
        x = 0;
    }
    if y < 0 {
        h = h.saturating_add(y);
        y = 0;
    }
    if x.saturating_add(w) > width as i32 {
        w = width as i32 - x;
    }
    if y.saturating_add(h) > height as i32 {
        h = height as i32 - y;
    }
    (w > 0 && h > 0).then_some([x, y, w, h])
}
/// Joint source/destination clip preserving pixel correspondence. Returns
/// the clipped source rectangle and destination origin.
pub fn clip_pair(
    source: [u32; 2],
    [mut sx, mut sy, mut w, mut h]: Rect,
    destination: [u32; 2],
    [mut dx, mut dy]: [i32; 2],
) -> Option<(Rect, [i32; 2])> {
    if sx < 0 {
        dx = dx.saturating_sub(sx);
        w = w.saturating_add(sx);
        sx = 0;
    }
    if sy < 0 {
        dy = dy.saturating_sub(sy);
        h = h.saturating_add(sy);
        sy = 0;
    }
    w = w.min(source[0] as i32 - sx);
    h = h.min(source[1] as i32 - sy);
    if dx < 0 {
        sx = sx.saturating_sub(dx);
        w = w.saturating_add(dx);
        dx = 0;
    }
    if dy < 0 {
        sy = sy.saturating_sub(dy);
        h = h.saturating_add(dy);
        dy = 0;
    }
    w = w.min(destination[0] as i32 - dx);
    h = h.min(destination[1] as i32 - dy);
    (w > 0 && h > 0).then_some(([sx, sy, w, h], [dx, dy]))
}
fn rows<'a>(
    src: &'a Plane,
    [sx, sy, w, h]: Rect,
    dst: &'a mut Plane,
    [dx, dy]: [i32; 2],
) -> impl Iterator<Item = (&'a [u8], &'a mut [u8])> {
    let (ss, sb) = (src.stride(), src.bpp());
    let (ds, db) = (dst.stride(), dst.bpp());
    let src_rows = src.pixels.chunks_exact(ss).skip(sy as usize).take(h as usize);
    let dst_rows = dst.pixels.chunks_exact_mut(ds).skip(dy as usize).take(h as usize);
    src_rows.zip(dst_rows).map(move |(s, d)| {
        (
            &s[sx as usize * sb..(sx + w) as usize * sb],
            &mut d[dx as usize * db..(dx + w) as usize * db],
        )
    })
}
/// Straight copy. Index->BGR expands through the source palette; BGR->index
/// has no native conversion and writes nothing. Clipping must be done.
pub fn copy(src: &Plane, rect: Rect, dst: &mut Plane, at: [i32; 2]) {
    let palette = src.palette.clone();
    match (src.format, dst.format) {
        (PlaneFormat::Index8, PlaneFormat::Bgr24) => {
            for (s, d) in rows(src, rect, dst, at) {
                for (i, px) in d.chunks_exact_mut(3).enumerate() {
                    px.copy_from_slice(&palette[s[i] as usize]);
                }
            }
        }
        (a, b) if a == b => {
            for (s, d) in rows(src, rect, dst, at) {
                d.copy_from_slice(s);
            }
        }
        _ => {}
    }
}
/// Multiply indexed alpha values using `dst * (src + 1) >> 8`. Values255
/// preserve the destination exactly; palettes and colour planes are unused.
/// Both planes must be Index8. Coordinates are clipped as one source/destination
/// pair, so callers may use native offscreen rectangles without slicing errors.
pub fn alpha_multiply(src:&Plane,rect:Rect,dst:&mut Plane,at:[i32;2]){
    if src.format!=PlaneFormat::Index8 || dst.format!=PlaneFormat::Index8{return;}
    let Some((rect,at))=clip_pair([src.width,src.height],rect,[dst.width,dst.height],at)else{return;};
    for (source,destination) in rows(src,rect,dst,at){
        for (s,d) in source.iter().zip(destination){*d=((u16::from(*d)*(u16::from(*s)+1))>>8)as u8;}
    }
}
/// Alpha multiplication within one indexed plane. Rows/pixels execute forward;
/// an overlapping destination can therefore feed later source reads, as in
/// native row-major pointer loops. This differs from snapshot-source copying.
pub fn alpha_multiply_within(plane:&mut Plane,rect:Rect,at:[i32;2]){
    if plane.format!=PlaneFormat::Index8{return;}
    let size=[plane.width,plane.height];
    let Some(([sx,sy,w,h],[dx,dy]))=clip_pair(size,rect,size,at)else{return;};
    let stride=plane.stride();
    for y in 0..h as usize{
        for x in 0..w as usize{
            let source=(sy as usize+y)*stride+sx as usize+x;
            let destination=(dy as usize+y)*stride+dx as usize+x;
            plane.pixels[destination]=((u16::from(plane.pixels[destination])*(u16::from(plane.pixels[source])+1))>>8)as u8;
        }
    }
}
/// Invert BGR colour bytes in a clipped rectangle. Indexed palettes/alpha
/// bytes are intentionally left unchanged.
pub fn invert_bgr(plane:&mut Plane,rect:Rect){
    if plane.format!=PlaneFormat::Bgr24{return;}
    let Some([x,y,w,h])=plane.clip(rect)else{return;};
    let stride=plane.stride();
    for row in y..y+h{
        let begin=row as usize*stride+x as usize*3;
        for byte in &mut plane.pixels[begin..begin+w as usize*3]{*byte=255-*byte;}
    }
}
/// Global-transparency blend onto BGR, or bytewise between indexed planes.
/// Indexed destinations accept only indexed sources, without palette expansion.
pub fn blend(src: &Plane, rect: Rect, dst: &mut Plane, at: [i32; 2], transparency: u8) {
    if src.format==PlaneFormat::Index8 && dst.format==PlaneFormat::Index8{
        let keep=u32::from(transparency)+1;
        let take=256-u32::from(transparency);
        for (source,destination) in rows(src,rect,dst,at){
            for (s,d) in source.iter().zip(destination){*d=((keep*u32::from(*d)+take*u32::from(*s))>>8)as u8;}
        }
        return;
    }
    if dst.format != PlaneFormat::Bgr24 {
        return;
    }
    let keep = u16::from(transparency) + 1;
    if src.format == PlaneFormat::Index8 {
        for (s, d) in rows(src, rect, dst, at) {
            for (px, i) in d.chunks_exact_mut(3).zip(s) {
                mix(px, &src.palette[*i as usize], keep);
            }
        }
    } else {
        for (s, d) in rows(src, rect, dst, at) {
            mix(d, s, keep);
        }
    }
}
/// `(keep * dst + (257 - keep) * src) >> 8` for `keep` up to 256. The sum is
/// at most 257 * 255, so 16 bits are enough and a vector holds more values.
#[inline]
fn mix(dst: &mut [u8], src: &[u8], keep: u16) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d = ((keep * u16::from(*d) + (257 - keep) * u16::from(*s)) >> 8) as u8;
    }
}
/// Per-pixel transparency mask blend. `mask` has the source's dimensions;
/// `dst_mask` (destination's dimensions) is multiplied by the source mask.
pub fn masked_blend(
    src: &Plane,
    mask: &Plane,
    rect: Rect,
    dst: &mut Plane,
    dst_mask: Option<&mut Plane>,
    at: [i32; 2],
    transparency: u8,
) {
    let [sx, sy, w, h] = rect;
    if mask.width != src.width || mask.height != src.height || mask.format != PlaneFormat::Index8 {
        return;
    }
    if transparency < 255 && dst.format == PlaneFormat::Bgr24 {
        let extra = if transparency == 0 { 1 } else { u16::from(transparency) + 1 };
        // Native draws nothing from 255 on and copies up to 2. In the formula
        // of `mix` that is the same as 256 and 0, which needs no branch.
        let keep = |mask: u8| match u16::from(mask) + extra {
            255.. => 256,
            0..=2 => 0,
            v => v,
        };
        let mask_rows = mask.pixels.chunks_exact(mask.stride()).skip(sy as usize);
        for ((s, d), m) in rows(src, rect, dst, at).zip(mask_rows) {
            let m = &m[sx as usize..(sx + w) as usize];
            if src.format == PlaneFormat::Index8 {
                for ((px, i), m) in d.chunks_exact_mut(3).zip(s).zip(m) {
                    mix(px, &src.palette[*i as usize], keep(*m));
                }
            } else {
                // Blocks of 16 pixels: most of a mask is 255 or 0 over whole blocks.
                for ((d, s), m) in d.chunks_mut(48).zip(s.chunks(48)).zip(m.chunks(16)) {
                    let low = keep(m.iter().fold(255, |a, b| a.min(*b)));
                    let high = keep(m.iter().fold(0, |a, b| a.max(*b)));
                    if low == 256 {
                        continue;
                    }
                    if high == 0 {
                        d.copy_from_slice(s);
                        continue;
                    }
                    let mut keeps = [0u16; 48];
                    for (k, m) in keeps.chunks_exact_mut(3).zip(m) {
                        k.fill(keep(*m));
                    }
                    for ((d, s), keep) in d.iter_mut().zip(s).zip(keeps) {
                        *d = ((keep * u16::from(*d) + (257 - keep) * u16::from(*s)) >> 8) as u8;
                    }
                }
            }
        }
    }
    if let Some(dm) = dst_mask {
        if dm.format != PlaneFormat::Index8 || dm.width != dst.width || dm.height != dst.height {
            return;
        }
        for row in 0..h {
            let mrow = &mask.pixels[(sy + row) as usize * mask.stride()..];
            let dstart = (at[1] + row) as usize * dm.stride();
            for col in 0..w {
                let d = &mut dm.pixels[dstart + (at[0] + col) as usize];
                *d = ((u32::from(*d) * (u32::from(mrow[(sx + col) as usize]) + 1)) >> 8) as u8;
            }
        }
    }
}
/// Saturating additive draw of BGR pixels.
pub fn additive(src: &Plane, rect: Rect, dst: &mut Plane, at: [i32; 2], transparency: u8) {
    if src.format != PlaneFormat::Bgr24 || dst.format != PlaneFormat::Bgr24 {
        return;
    }
    let weight = 255 - u32::from(transparency);
    for (s, d) in rows(src, rect, dst, at) {
        for (d, s) in d.iter_mut().zip(s) {
            *d = (u32::from(*d) + ((weight * u32::from(*s)) >> 8)).min(255) as u8;
        }
    }
}
/// Exchange two equally formatted regions (rectangles already clipped).
pub fn swap(a: &mut Plane, rect: Rect, b: &mut Plane, at: [i32; 2]) {
    if a.format != b.format {
        return;
    }
    let [sx, sy, w, h] = rect;
    let n = a.bpp();
    for row in 0..h {
        let ar = (sy + row) as usize * a.stride() + sx as usize * n;
        let br = (at[1] + row) as usize * b.stride() + at[0] as usize * n;
        a.pixels[ar..ar + w as usize * n].swap_with_slice(&mut b.pixels[br..br + w as usize * n]);
    }
}
/// Nearest-neighbour stretch with native-style integer stepping. Index->index
/// copies indices; index->BGR expands; BGR->index writes nothing.
pub fn stretch(src: &Plane, src_rect: Rect, dst: &mut Plane, dst_rect: Rect) {
    let [sx, sy, sw, sh] = src_rect;
    let [dx, dy, dw, dh] = dst_rect;
    if sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0 {
        return;
    }
    if src.format == PlaneFormat::Bgr24 && dst.format == PlaneFormat::Index8 {
        return;
    }
    let Some([cx, cy, cw, ch]) = dst.clip(dst_rect) else {
        return;
    };
    let palette = src.palette.clone();
    for y in cy..cy + ch {
        let py = sy as i64 + (i64::from(y - dy) * i64::from(sh)) / i64::from(dh);
        if py < 0 || py >= i64::from(src.height) {
            continue;
        }
        for x in cx..cx + cw {
            let px = sx as i64 + (i64::from(x - dx) * i64::from(sw)) / i64::from(dw);
            if px < 0 || px >= i64::from(src.width) {
                continue;
            }
            let s = src.offset(px as i32, py as i32);
            let d = dst.offset(x, y);
            match (src.format, dst.format) {
                (PlaneFormat::Index8, PlaneFormat::Index8) => dst.pixels[d] = src.pixels[s],
                (PlaneFormat::Index8, PlaneFormat::Bgr24) => {
                    dst.pixels[d..d + 3].copy_from_slice(&palette[src.pixels[s] as usize])
                }
                _ => {
                    let p = [src.pixels[s], src.pixels[s + 1], src.pixels[s + 2]];
                    dst.pixels[d..d + 3].copy_from_slice(&p);
                }
            }
        }
    }
}
/// Two-colour luminance ramp (sepia): `l = B + 2*(R + 2*G) + 1`, each
/// channel `(dark*(2049-l) + light*l) / 2048` with COLORREF endpoints, then an
/// optional retain weight `w` in 1..=256: `(w*old + (257-w)*new) / 256`.
/// Indexed planes recolour their palette instead of pixels.
pub fn duotone(plane: &mut Plane, rect: Rect, dark: u32, light: u32, weight: Option<u16>) {
    let ramp = |px: &mut [u8]| {
        let l = u32::from(px[0]) + 2 * (u32::from(px[2]) + 2 * u32::from(px[1])) + 1;
        let channel = |shift: u32| -> u32 {
            (((dark >> shift) & 255) * (2049 - l) + ((light >> shift) & 255) * l) / 2048
        };
        // B,G,R bytes take COLORREF bytes 2,1,0.
        let new = [channel(16), channel(8), channel(0)];
        for c in 0..3 {
            px[c] = match weight {
                Some(w) => {
                    let w = u32::from(w.clamp(1, 256));
                    ((w * u32::from(px[c]) + (257 - w) * new[c]) / 256) as u8
                }
                None => new[c] as u8,
            };
        }
    };
    match plane.format {
        PlaneFormat::Index8 => {
            for entry in &mut plane.palette {
                ramp(entry);
            }
        }
        PlaneFormat::Bgr24 => {
            let Some([x, y, w, h]) = plane.clip(rect) else {
                return;
            };
            for row in y..y + h {
                let start = plane.offset(x, row);
                for px in plane.pixels[start..start + w as usize * 3].chunks_exact_mut(3) {
                    ramp(px);
                }
            }
        }
    }
}
/// Square mosaic: each `size` block takes its top-left pixel.
pub fn mosaic(plane: &mut Plane, rect: Rect, size: i32) {
    if size <= 1 {
        return;
    }
    let Some([x, y, w, h]) = plane.clip(rect) else {
        return;
    };
    let n = plane.bpp();
    let mut by = y;
    while by < y + h {
        let mut bx = x;
        while bx < x + w {
            let s = plane.offset(bx, by);
            let sample = plane.pixels[s..s + n].to_vec();
            for yy in by..(by + size).min(y + h) {
                for xx in bx..(bx + size).min(x + w) {
                    let d = plane.offset(xx, yy);
                    plane.pixels[d..d + n].copy_from_slice(&sample);
                }
            }
            bx += size;
        }
        by += size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blends_match_the_native_formula_for_all_values() {
        let gray = |v: u32| [v as u8; 3];
        // One column for each mask value, one row for each destination value.
        let mask = Plane::from_pixels(256, 256, PlaneFormat::Index8, (0..65536).map(|i| i as u8).collect(), vec![[0; 3]; 256]).unwrap();
        let back: Vec<u8> = (0..65536u32).flat_map(|i| gray(i / 256)).collect();
        for source in [0u32, 1, 100, 254, 255] {
            let colour = Plane::from_pixels(256, 256, PlaneFormat::Bgr24, [source as u8; 3 * 65536].to_vec(), vec![]).unwrap();
            let indexed = Plane::from_pixels(256, 256, PlaneFormat::Index8, vec![7; 65536], vec![gray(source); 256]).unwrap();
            for src in [&colour, &indexed] {
                for transparency in [0u32, 1, 2, 127, 253, 254] {
                    let screen = || Plane::from_pixels(256, 256, PlaneFormat::Bgr24, back.clone(), vec![]).unwrap();
                    let (mut plain, mut masked) = (screen(), screen());
                    blend(src, [0, 0, 256, 256], &mut plain, [0, 0], transparency as u8);
                    masked_blend(src, &mask, [0, 0, 256, 256], &mut masked, None, [0, 0], transparency as u8);
                    for i in 0..65536usize {
                        let (m, d) = (i as u32 % 256, i as u32 / 256);
                        let expected = ((transparency + 1) * d + (256 - transparency) * source) >> 8;
                        assert_eq!(plain.pixels[i * 3..i * 3 + 3], gray(expected), "blend {source} {transparency} {d}");
                        let expected = match m + if transparency == 0 { 1 } else { transparency + 1 } {
                            255.. => d,
                            0..=2 => source,
                            v => (v * d + (257 - v) * source) >> 8,
                        };
                        assert_eq!(masked.pixels[i * 3..i * 3 + 3], gray(expected), "mask {m} {source} {transparency} {d}");
                    }
                }
            }
        }
    }
    #[test]
    fn blend_and_mask_rounding() {
        let mut dst = Plane::new(2, 1, PlaneFormat::Bgr24).unwrap();
        dst.pixels = vec![100, 100, 100, 0, 0, 0];
        let mut src = Plane::new(2, 1, PlaneFormat::Bgr24).unwrap();
        src.pixels = vec![200; 6];
        blend(&src, [0, 0, 2, 1], &mut dst, [0, 0], 0);
        assert_eq!(dst.pixels[0], ((100 + 256 * 200) >> 8) as u8);
        let mut mask = Plane::new(2, 1, PlaneFormat::Index8).unwrap();
        mask.pixels = vec![0, 255];
        let mut out = Plane::new(2, 1, PlaneFormat::Bgr24).unwrap();
        masked_blend(&src, &mask, [0, 0, 2, 1], &mut out, None, [0, 0], 0);
        assert_eq!(out.pixels, vec![200, 200, 200, 0, 0, 0]);
    }
    #[test]
    fn joint_clip_keeps_correspondence() {
        let (r, at) = clip_pair([10, 10], [-2, 0, 5, 5], [4, 4], [0, 1]).unwrap();
        assert_eq!((r, at), ([0, 0, 2, 3], [2, 1]));
    }
}
