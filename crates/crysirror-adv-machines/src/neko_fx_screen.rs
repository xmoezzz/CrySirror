// SPDX-License-Identifier: MPL-2.0
//! ADVScript2 full-screen effects. The source is the composed screen, not each sprite.
use super::*;
use crysirror_core::{
    image_processing::{ImageInput, ImageJob, ImageProcessState, ImageResource},
    service::HostServices,
    state::ClientId,
};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Buffer {
    pending: Option<ImageJob>,
    source: Layers,
    image: Option<Arc<dyn ImageResource>>,
    masks: std::collections::BTreeMap<String, String>,
    decoding_mask: Option<String>,
    lease: Option<String>,
    lease_is_source: bool,
}

// 42E8D1/42E920 → 59EA30/59EDB0. The distance from the middle of
// the transition is rounded differently on the two sides.
fn spread(step: u32) -> i32 {
    match step {
        0 | 1023.. => 0,
        1..512 => step as i32 / 2,
        _ => 256 - (step as i32 - 512) / 2,
    }
}

// 2007: 557960 and 583982. 2017 software path: 5575B5 and 56271A,
// selected by 551DB1/552B47. A scan starts up to half a span before the
// boundary. Read centers from the unmodified source. The 2007 loop
// advances to the center (5579AB, 583A46), overlapping consecutive
// writes. The 2017 loop adds the full width (557638, 5627A9).
fn streaks(
    size: [u32; 2],
    axis: usize,
    span: i32,
    src: &[u8],
    rng: &mut Mt19937,
    full_width: bool,
) -> Vec<u8> {
    let mut out = vec![0; src.len()];
    let extent = size[axis] as i32;
    let stride = [4, size[0] as usize * 4];
    for line in 0..size[1 - axis] as usize {
        let start = line * stride[1 - axis];
        let offset = |n: i32| start + n as usize * stride[axis];
        let mut pos = rng.signed_remainder(span) - span / 2;
        while pos < extent + span {
            let width = rng.signed_remainder(span).max(2);
            let center = pos + width / 2;
            if (0..extent).contains(&center) {
                let from = offset(center);
                for i in pos.max(0)..(pos + width).min(extent) {
                    let to = offset(i);
                    out[to..to + 4].copy_from_slice(&src[from..from + 4]);
                }
            }
            pos = if full_width { pos + width } else { center };
        }
    }
    out
}

// 59F0B0/59F3C0 and 510D80/511159 draw the new screen over the old.
// 59F230/59F560 and 510F69/51134B shrink the old screen instead.
fn zoom(kind: i32, step: u32, size: [u32; 2]) -> ([f64; 4], u32) {
    let incoming = kind < 20;
    let pos = if incoming { step } else { 1024 - step };
    let scale = sine((pos / 8) as i32) as f64 / 65536.;
    let [w, h] = size.map(f64::from);
    let alpha = match kind {
        19 => step >> 2,
        21 => 255 - (step >> 2),
        _ => 255,
    };
    (
        [
            (w - w * scale) / 2.,
            (h - h * scale) / 2.,
            w * scale,
            h * scale,
        ],
        alpha,
    )
}

// 59F700 / 511549 apply scale to the two composites independently.
// The incoming sine lookup advances an extra quarter-turn.
fn zoom_pair(step: u32, behind: bool, [w, h]: [u32; 2]) -> ([f64; 4], u32) {
    let (scale, alpha) = if behind {
        (1. + f64::from(sine((step / 8) as i32)) / 131072., 255)
    } else {
        (
            1.5 - f64::from(sine(128 + ((1024 - step) / 8) as i32)) / 131072.,
            step >> 2,
        )
    };
    let (w, h) = (f64::from(w), f64::from(h));
    (
        [
            (w - w * scale) / 2.,
            (h - h * scale) / 2.,
            w * scale,
            h * scale,
        ],
        alpha,
    )
}

// 2007 4F44B0..4F59E0, 2017 54DB10..54EA5E. Even selectors swap
// images at half time. Odd selectors resize each one independently.
fn mosaic(kind: i32, step: u32, back: bool, size: [u32; 2]) -> ([u32; 2], u32) {
    let (factor, alpha) = if kind % 2 == 0 {
        (step.min(1024 - step) >> 3, 255)
    } else if back {
        (step >> 4, 255)
    } else {
        ((1024 - step) >> 4, step >> 2)
    };
    let mut grid = size;
    if !matches!(kind, 8 | 9) {
        grid[0] = (size[0] / factor.max(1)).max(1);
    }
    if kind >= 8 {
        grid[1] = (size[1] / factor.max(1)).max(1);
    }
    (grid, alpha)
}

// 4F6B90..4F7520 / 54EDB9..54F670. Only complete four-pixel
// strips are drawn. The paired variant advances phase by eight per strip.
fn ripple(kind: i32, step: u32, behind: bool, size: [u32; 2], src: &[u8]) -> (Vec<u8>, u32) {
    let axis = usize::from(kind >= 15);
    let [w, h] = size.map(|x| x as usize);
    let span = size[axis] as i32;
    let mut out = vec![0; src.len()];
    let (pos, amp, rate, alpha) = match kind {
        12 | 15 => (step, step >> 2, 1, 255 - (step >> 2)),
        13 | 16 => (1024 - step, (1024 - step) >> 2, 1, step >> 2),
        14 | 17 => (
            step,
            step.min(1024 - step) >> 1,
            2,
            if behind { 255 } else { step >> 2 },
        ),
        _ => unreachable!(),
    };
    for band in 0..size[1 - axis] / 4 {
        let at = 4 * band;
        let shift = (sine((pos + rate * at) as i32) as i32 * amp as i32) >> 16;
        let len = (span - shift.abs()).max(0) as usize;
        if len == 0 {
            continue;
        }
        let start = (-shift).max(0) as usize;
        let end = shift.max(0) as usize;
        let mut copy = |to: usize, from: usize, px: usize| {
            out[4 * to..4 * (to + px)].copy_from_slice(&src[4 * from..4 * (from + px)]);
        };
        if axis == 0 {
            for row in at..at + 4 {
                let offset = row as usize * w;
                copy(offset + end, offset + start, len);
            }
        } else {
            for row in 0..len {
                copy(
                    (row + end) * w + at as usize,
                    (row + start) * w + at as usize,
                    4,
                );
            }
        }
    }
    debug_assert_eq!(out.len(), 4 * w * h);
    (out, alpha)
}

// Tables at 64C9B0/64C9F0 and 6982C8/698308 contain the upper
// boundaries. The software loops compare against each value minus 64.
fn dissolve(kind: i32, step: u32, size: [u32; 2], src: &[u8], rng: &mut Option<Random>) -> Vec<u8> {
    let [w, h] = size.map(|x| x as usize);
    let mut pixels = src.to_vec();
    let remaining = 1024 - step;
    if kind == 5 {
        // 53D930 and 538203 consume one sample per clipped 4x4 tile.
        let rng = &mut rng.get_or_insert_with(Random::default).0;
        for y in (0..h).step_by(4) {
            for x in (0..w).step_by(4) {
                if rng.next_u32() & 1023 > remaining {
                    for row in y..h.min(y + 4) {
                        pixels[4 * (row * w + x)..4 * (row * w + w.min(x + 4))].fill(0);
                    }
                }
            }
        }
    } else {
        let order = if kind == 3 {
            [4, 10, 2, 12, 14, 8, 16, 6, 2, 12, 4, 10, 16, 6, 14, 8]
        } else {
            [1, 2, 3, 4, 12, 13, 14, 5, 11, 16, 15, 6, 10, 9, 8, 7]
        };
        let keep = order.map(|rank: u32| remaining >= (rank - 1) * 64);
        for (y, row) in pixels.chunks_exact_mut(4 * w).enumerate() {
            for (x, p) in row.chunks_exact_mut(4).enumerate() {
                if !keep[4 * (y % 4) + x % 4] {
                    p.fill(0);
                }
            }
        }
    }
    pixels
}

fn in_plane(range: &std::ops::RangeInclusive<u32>, id: u32) -> bool {
    let behind = *range.start() == 400001;
    range.contains(&id) || Sand::range(behind).contains(&id) || aura::companion(id, behind)
}

impl Buffer {
    fn clear(&mut self, retire: &mut Vec<String>) {
        retire.extend(self.lease.take());
        retire.extend(std::mem::take(&mut self.masks).into_values());
        *self = Self::default();
    }
    fn prepare(
        &mut self,
        h: &mut dyn HostServices,
        id: ClientId,
        out: &Layers,
        size: [u32; 2],
        range: std::ops::RangeInclusive<u32>,
        retire: &mut Vec<String>,
    ) -> Result<bool> {
        let source: Layers = out
            .iter()
            .filter(|(k, _)| in_plane(&range, **k))
            .map(|(&k, v)| (k, v.clone()))
            .collect();
        if source.is_empty() {
            self.clear(retire);
            return Ok(true);
        }
        if self.source != source || self.image.is_none() {
            // A loose ALP depends on a second file. Detached captures require
            // immutable inputs. Pin the decoded pair for the life of this
            // transition, and keep only the original paths in the VM.
            let masks = source
                .values()
                .flat_map(|v| {
                    let paint = &v["paint"];
                    paint["asset"].as_str().into_iter().chain(
                        paint["frame"]["textures"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|path| path.as_str()),
                    )
                })
                .filter(|p| p.ends_with(".alp"))
                .collect::<std::collections::BTreeSet<_>>();
            self.masks.retain(|path, lease| {
                if masks.contains(path.as_str()) {
                    return true;
                }
                retire.push(lease.clone());
                false
            });
            for path in masks {
                if self.masks.contains_key(path)
                    || h.storage(id)?
                        .served_by_container(&VfsPath::new(Mount::Asset, path)?)
                {
                    continue;
                }
                // The isolated image worker only accepts self-contained
                // inputs. Decode RGB there and join the checked alpha plane
                // on completion, before publishing the immutable image.
                let bmp = format!("{}.bmp", path.trim_end_matches(".alp"));
                let input = ImageInput::Asset {
                    size: h.image_size(id, &bmp)?,
                    path: bmp,
                    fingerprint: None,
                };
                self.pending = Some(
                    h.image_metadata(id)?
                        .begin_process(input, Arc::from(&b"[]"[..]))?,
                );
                self.decoding_mask = Some(path.to_owned());
                return Ok(false);
            }
            let mut ops = source
                .values()
                .map(|layer| json!({"op":"put","layer":layer}))
                .collect::<Vec<_>>();
            for op in &mut ops {
                let paint = &mut op["layer"]["paint"];
                let substitute = |asset: &mut serde_json::Value| {
                    if let Some(lease) = asset.as_str().and_then(|p| self.masks.get(p)) {
                        *asset = json!(lease);
                    }
                };
                if let Some(asset) = paint.get_mut("asset") {
                    substitute(asset);
                }
                if let Some(textures) = paint
                    .get_mut("frame")
                    .and_then(|frame| frame["textures"].as_array_mut())
                {
                    textures.iter_mut().for_each(substitute);
                }
            }
            self.pending = Some(h.begin_detached_layers_image(
                id,
                size,
                [i32::MAX; 2],
                &serde_json::to_vec(&ops)?,
            )?);
            self.lease_is_source = false;
            self.source = source;
            self.image = None;
            return Ok(false);
        }
        Ok(true)
    }
}

impl Effects {
    pub(crate) fn screen_pending(&self) -> bool {
        self.screen.pending.is_some() || self.screen_back.pending.is_some()
    }
    pub(crate) fn poll_screen(&mut self, h: &mut dyn HostServices, id: ClientId) -> Result<bool> {
        for b in [&mut self.screen, &mut self.screen_back] {
            if let Some(job) = &mut b.pending {
                match job.poll()? {
                    ImageProcessState::Pending => continue,
                    ImageProcessState::Failed(e) => anyhow::bail!("Neko transition capture: {e}"),
                    ImageProcessState::Ready(img) => {
                        if let Some(name) = b.decoding_mask.take() {
                            let [w, height] = img.size();
                            let mask = read(&*h.storage(id)?, &name)?;
                            let mut pixels = img.rgba();
                            ensure!(
                                mask.len() == pixels.len() / 4,
                                "Neko transition mask size mismatch"
                            );
                            for (pixel, a) in
                                Arc::make_mut(&mut pixels).chunks_exact_mut(4).zip(mask)
                            {
                                pixel[3] = a;
                            }
                            let lease = h.upload_rgba_lease(id, 0x54500002, w, height, pixels)?;
                            b.masks.insert(name, lease.relative().to_owned());
                        } else {
                            b.image = Some(img);
                        }
                    }
                }
                b.pending = None;
            }
        }
        Ok(!self.screen_pending())
    }
    pub(crate) fn discard_screen(&mut self, retire: &mut Vec<String>) {
        self.screen.clear(retire);
        self.screen_back.clear(retire);
    }
    pub(crate) fn screen_frame(
        &mut self,
        h: &mut dyn HostServices,
        id: ClientId,
        out: &mut Layers,
        size: [u32; 2],
        phase: Option<(i32, u32)>,
        mask: Option<&str>,
        retire: &mut Vec<String>,
    ) -> Result<bool> {
        let Some((kind, step)) = phase else {
            self.discard_screen(retire);
            return Ok(true);
        };
        let front = 100001..=165537;
        let back = 400001..=465537;
        let scaling = matches!(kind, 1 | 2 | 18..=25 | 53);
        let dual = matches!(kind, 7 | 9 | 11 | 14 | 17 | 38..=40 | 53);
        if step == 0 || step >= 1023 {
            if Scene::neko_paired(kind) {
                let hide = if Scene::neko_outgoing(kind) == (step == 0) {
                    back
                } else {
                    front
                };
                out.retain(|k, _| !in_plane(&hide, *k));
            }
            self.discard_screen(retire);
            return Ok(true);
        }
        let mut ready = self
            .screen
            .prepare(h, id, out, size, front.clone(), retire)?;
        if dual {
            ready &= self
                .screen_back
                .prepare(h, id, out, size, back.clone(), retire)?;
        } else {
            self.screen_back.clear(retire);
        }
        if !ready {
            return Ok(false);
        }
        for (behind, b, range) in [
            (true, &mut self.screen_back, back),
            (false, &mut self.screen, front),
        ] {
            let Some(image) = b.image.as_ref() else {
                continue;
            };
            let src = &image.rgba();
            let key = *range.start();
            let order = if behind { -100001 } else { -1 };
            let full = [0., 0., size[0] as f64, size[1] as f64];
            ensure!(
                src.len() as u64 == u64::from(size[0]) * u64::from(size[1]) * 4,
                "Neko transition size mismatch"
            );
            let mut angle = None;
            let (rect, opacity, pixels) = if kind == 1 {
                (full, 255 - (step >> 2), src.clone())
            } else if kind == 2 {
                (full, 255, src.clone())
            } else if kind == 53 {
                let (rect, alpha) = zoom_pair(step, behind, size);
                (rect, alpha, src.clone())
            } else if (22..=25).contains(&kind) {
                let (rect, opacity, theta) = super::slides::spin(kind, step, size);
                angle = Some(theta);
                (rect, opacity, src.clone())
            } else if scaling {
                let (rect, opacity) = zoom(kind, step, size);
                (rect, opacity, src.clone())
            } else if (3..=5).contains(&kind) {
                (
                    full,
                    255,
                    dissolve(kind, step, size, src, &mut self.dissolve_rng).into(),
                )
            } else if (26..=29).contains(&kind) {
                (full, 255, super::slides::tilt(kind, step, src, size).into())
            } else if (6..=11).contains(&kind) {
                let (grid, alpha) = mosaic(kind, step, behind, size);
                let pixels = if grid == size {
                    src.clone()
                } else {
                    crysirror_image::overlap_resample::point_mosaic(src, size, grid)?.into()
                };
                (full, alpha, pixels)
            } else if (12..=17).contains(&kind) {
                let (pixels, alpha) = ripple(kind, step, behind, size, src);
                (full, alpha, pixels.into())
            } else if (30..=37).contains(&kind) {
                (
                    full,
                    255,
                    super::slides::triangles(kind, step, src, size).into(),
                )
            } else if (38..=40).contains(&kind) {
                let (pixels, alpha) = super::blur::draw(kind, step, behind, src, size)?;
                (full, alpha, pixels)
            } else if (41..=52).contains(&kind) {
                (full, 255, super::blinds::draw(kind, step, src, size).into())
            } else {
                ensure!(matches!(kind, 54 | 55), "unknown Neko screen effect {kind}");
                let axis = usize::from(kind == 55);
                let rng = self.streak_rng[axis].get_or_insert_with(Random::default);
                let rgba = streaks(
                    size,
                    axis,
                    spread(step),
                    src,
                    &mut rng.0,
                    self.full_width_streaks,
                );
                ([0., 0., size[0] as f64, size[1] as f64], 255, rgba.into())
            };
            out.retain(|k, _| !in_plane(&range, *k));
            if rect[2] <= 0. || rect[3] <= 0. || opacity == 0 {
                continue;
            }
            // A zoom only updates geometry and alpha. Keep one host texture
            // until the input composite changes, including after a save restore.
            let path = if scaling && b.lease_is_source {
                b.lease.clone().context("missing Neko zoom texture")?
            } else {
                let slot = 0x54500000 + u32::from(behind);
                // Live layers change every tick. A geometry-only transition
                // can publish its immutable capture without a PNG round trip.
                let asset = if scaling {
                    h.publish_image_resource(id, slot, image.clone())?.path
                } else {
                    h.upload_rgba_lease(id, slot, size[0], size[1], pixels)?
                };
                let path = asset.relative().to_owned();
                if let Some(old) = b.lease.replace(path.clone())
                    && old != path
                {
                    retire.push(old);
                }
                b.lease_is_source = scaling;
                path
            };
            let mut layer = json!({"id":key,"order":[order,0],"rect":rect,"opacity":opacity,"paint":{"kind":"image","asset":path}});
            if let Some(theta) = angle {
                layer["transform"] = json!({"pivot_x":rect[2]/2.,"pivot_y":rect[3]/2.,"scale_x":1.,"scale_y":1.,"rotate":theta});
            }
            if kind == 2 {
                // Apply one mask to the merged screen. Per-sprite masks skip
                // solid fills and change the opacity of overlapping layers.
                let asset = mask.context("Neko transition requires a mask")?;
                layer["filter"] = json!({"mask":{"asset":asset,"channel":"red","preserve_source_alpha":true,"coverage":{"progress":step as f32/1024.,"feather":0.03,"canvas":size}}});
            }
            out.insert(key, layer);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paired_zoom_uses_a_quarter_turn_offset() {
        let size = [800, 600];
        let (old, oa) = zoom_pair(256, true, size);
        let (new, na) = zoom_pair(256, false, size);
        assert_eq!((oa, na), (255, 64));
        assert!((old[2] - 953.07).abs() < 0.02);
        assert!((new[2] - 1046.93).abs() < 0.02);
        assert_eq!(new[1] + new[3] / 2., 300.);
    }
    #[test]
    fn dissolve_threshold_and_random_tile_snapshot() {
        let src = [255; 4 * 4 * 4];
        let count = |k, s| {
            dissolve(k, s, [4, 4], &src, &mut None)
                .chunks_exact(4)
                .filter(|p| p[3] != 0)
                .count()
        };
        assert_eq!([count(3, 64), count(3, 65), count(3, 961)], [16, 14, 0]);
        assert_eq!([count(4, 64), count(4, 65), count(4, 961)], [16, 15, 1]);
        let mut rng = None;
        let src = [255; 19 * 21 * 4];
        let img = dissolve(5, 512, [19, 21], &src, &mut rng);
        assert!(img.contains(&0) && img.contains(&255));
        for y in 0..21 {
            for x in 0..19 {
                assert_eq!(
                    img[4 * (19 * y + x)],
                    img[4 * (19 * (y / 4 * 4) + x / 4 * 4)]
                );
            }
        }
        let mut saved = serde_json::from_slice(&serde_json::to_vec(&rng).unwrap()).unwrap();
        assert_eq!(
            dissolve(5, 512, [19, 21], &src, &mut rng),
            dissolve(5, 512, [19, 21], &src, &mut saved)
        );
    }

    #[test]
    fn wave_moves_four_pixel_bands_on_the_selected_axis() {
        let size = [64, 64];
        let pixels: Vec<u8> = (0..64)
            .flat_map(|y| (0..64).flat_map(move |x| [x, y, 99, 255]))
            .collect();
        for k in [12, 15] {
            let axis = usize::from(k == 15);
            let (out, alpha) = ripple(k, 128, false, size, &pixels);
            assert_eq!(alpha, 223);
            let idx = if axis == 0 { 32 } else { 32 * 64 };
            assert_eq!(out[3], 0);
            assert_eq!(out[4 * idx..4 * idx + 4], [0, 0, 99, 255]);
            let (incoming, a) = ripple(k + 1, 896, false, size, &pixels);
            assert_eq!(incoming, out);
            assert_eq!(a, 224);
            let (next, a) = ripple(k + 2, 128, false, size, &pixels);
            let (prev, b) = ripple(k + 2, 128, true, size, &pixels);
            assert_eq!((a, b), (32, 255));
            assert_eq!(next, prev);
            assert_eq!(next[idx * 4 + 3], 0);
        }
    }

    #[test]
    fn mosaic_axes_and_two_screen_weights_are_independent() {
        let size = [800, 600];
        assert_eq!(mosaic(6, 512, false, size), ([12, 600], 255));
        assert_eq!(mosaic(8, 512, false, size), ([800, 9], 255));
        assert_eq!(mosaic(10, 512, false, size), ([12, 9], 255));
        assert_eq!(mosaic(11, 256, false, size), ([16, 12], 64));
        assert_eq!(mosaic(11, 256, true, size), ([50, 37], 255));
        assert_eq!(mosaic(9, 1, false, [12, 12]), ([12, 1], 0));
        assert_eq!(mosaic(7, 1, true, size), (size, 255));
        let mut s = Scene::default();
        s.pictures.insert(-1, "old.bmp".into());
        let old = s.layers(size);
        s.pictures.insert(-1, "new.bmp".into());
        for k in (6..=11).chain(41..=52) {
            s.neko_transition(k, 1024, &old);
            s.animate(256);
            let s: Scene = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
            assert!(s.valid());
            assert_eq!(s.neko_screen_phase(), Some((k, 256)));
            let out = s.layers(size);
            if matches!(k, 6 | 8 | 10) {
                assert_eq!(out, old);
            } else {
                assert_eq!(out[&100001]["paint"]["asset"], "new.bmp");
                assert_eq!(out[&400001]["paint"]["asset"], "old.bmp");
            }
        }
    }
    #[test]
    fn zoom_overlays_only_the_moving_composite_and_never_tags_pj_slides() {
        let mut scene = Scene::default();
        let size = [800, 600];
        scene.pictures.insert(-1, "a.bmp".into());
        let old = scene.layers(size);
        scene.pictures.insert(-1, "b.bmp".into());
        for k in 18..=21 {
            scene.neko_transition(k, 1024, &old);
            scene.animate(512);
            assert!(scene.valid());
            let layers = scene.layers(size);
            assert_eq!(
                layers[&100001]["paint"]["asset"],
                if k < 20 { "b.bmp" } else { "a.bmp" }
            );
            assert_eq!(
                layers[&400001]["paint"]["asset"],
                if k < 20 { "a.bmp" } else { "b.bmp" }
            );
            let (rect, alpha) = zoom(k, 512, size);
            assert_eq!(alpha, [255, 128, 255, 127][(k - 18) as usize]);
            assert!((rect[2] - 565.68).abs() < 0.02);
            assert_eq!(rect[0] + rect[2] / 2., 400.);
            assert_eq!(rect[1] + rect[3] / 2., 300.);
            assert_eq!(zoom(k, 128, size).0[2] < zoom(k, 896, size).0[2], k < 20);
        }
        scene.transition(20, 1024, &old);
        assert!(scene.neko_screen_phase().is_none());
    }
    #[test]
    fn two_buffers_at_midpoint_and_exact_endpoints() {
        let mut scene = Scene::default();
        scene.pictures.insert(-1, "previous.bmp".into());
        let old = scene.layers([800, 600]);
        scene.pictures.insert(-1, "next.bmp".into());
        for kind in [54, 55] {
            scene.transition(kind, 1024, &old);
            assert!(scene.valid());
            assert_eq!(scene.layers([800, 600]), old);
            scene.animate(511);
            assert_eq!(scene.layers([800, 600]), old);
            scene.animate(1);
            assert_eq!(scene.neko_screen_phase(), Some((kind, 512)));
            assert_eq!(
                scene.layers([800, 600])[&100001]["paint"]["asset"],
                "next.bmp"
            );
            scene.animate(512);
            assert!(scene.neko_screen_phase().is_none());
        }
        assert_eq!(
            [0, 1, 2, 511, 512, 513, 514, 1022, 1023].map(spread),
            [0, 0, 1, 255, 256, 256, 255, 1, 0]
        );
    }
    #[test]
    fn modern_streaks_advance_the_whole_run_in_both_directions() {
        let pixels: Vec<u8> = (1..=8).flat_map(|n| [n, 1, 1, 255]).collect();
        // With span 1 the first sample starts at 0 and every width
        // falls back to 2. The 2007 loop writes every other pixel twice.
        for (axis, size) in [[8, 1], [1, 8]].into_iter().enumerate() {
            let row = |full| {
                streaks(size, axis, 1, &pixels, &mut Random::default().0, full)
                    .into_iter()
                    .step_by(4)
                    .collect::<Vec<_>>()
            };
            assert_eq!(row(false), [2, 3, 4, 5, 6, 7, 8, 8]);
            assert_eq!(row(true), [2, 2, 4, 4, 6, 6, 8, 8]);
        }
    }

    #[test]
    fn runs_sample_the_original_center_on_the_requested_axis() {
        let pixels: Vec<u8> = (0..32)
            .flat_map(|y| (0..48).flat_map(move |x| [x, y, 42, 255]))
            .collect();
        for axis in [0, 1] {
            let mut rng = Random::default();
            let a = streaks([48, 32], axis, 16, &pixels, &mut rng.0, false);
            assert_ne!(a, pixels);
            let mut changed = 0;
            for (p, q) in a.chunks_exact(4).zip(pixels.chunks_exact(4)) {
                if p[3] != 0 {
                    assert_eq!(p[1 - axis], q[1 - axis]);
                    assert_eq!(p[2..], q[2..]);
                    assert!(p[axis].abs_diff(q[axis]) <= 7);
                    changed += usize::from(p != q);
                }
            }
            assert!(changed > 500);
            let mut saved: Random =
                serde_json::from_slice(&serde_json::to_vec(&rng).unwrap()).unwrap();
            let b = streaks([48, 32], axis, 16, &pixels, &mut rng.0, false);
            assert_ne!(a, b);
            assert_eq!(b, streaks([48, 32], axis, 16, &pixels, &mut saved.0, false));
        }
    }
}
