// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::display::{image, solid, text};
pub(super) fn row(html: bool, playing: bool, n: usize, i: usize) -> [i32; 4] {
    if playing {
        [64, 220 - 24 * n as i32 + 48 * i as i32, 512, 42]
    } else if html {
        [240, 320 + i as i32 * 48, 160, 42]
    } else {
        [216, 320 + i as i32 * 32, 208, 32]
    }
}
pub(super) fn inside([x, y, w, h]: [i32; 4], [a, b]: [i32; 2]) -> bool {
    (x..x + w).contains(&a) && (y..y + h).contains(&b)
}
impl Machine {
    pub(super) fn paint(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let b = self.book.as_ref().unwrap();
        let s = &mut self.s;
        let screen = [0, 0, 640, 480];
        let mut ops = vec![solid(1, screen, [0, 0, 0, 255])];
        if !s.playing {
            ops.push(image(
                2,
                b.path(if self.html {
                    "interface/title/bg02.bmp"
                } else {
                    "gr/b00d.jpg"
                })?,
                screen,
            ));
            if self.html {
                // The "k" member is a shadow mask. It never replaces the glyphs.
                for (i, key) in ["hajimekara", "syuuryou"].into_iter().enumerate() {
                    let [x, y, w, height] = row(true, false, 2, i);
                    for (j, suffix) in ["k", ""].into_iter().enumerate() {
                        if j == 0 && s.focus != i {
                            continue;
                        }
                        let asset = b.path(&format!("interface/title/menu/{key}{suffix}.yga"))?;
                        let [a, c] = h.image_size(self.id, asset)?.map(|v| v as i32);
                        ops.push(image(
                            10 + (i * 2 + j) as u32,
                            asset,
                            [x + (w - a) / 2, y + (height - c) / 2, a, c],
                        ));
                    }
                }
            } else {
                // B00D already has all four labels. I4 contains the highlighted
                // versions in the same rectangles on a magenta sheet.
                let r @ [x, y, w, h] = row(false, false, 4, s.focus);
                let mut active = image(10, b.path("gr/i4.jpg")?, r);
                active["layer"]["uv"] = json!([
                    x as f32 / 640.,
                    y as f32 / 480.,
                    (x + w) as f32 / 640.,
                    (y + h) as f32 / 480.
                ]);
                ops.push(active);
            }
        } else {
            for (i, key) in s.pictures.iter().enumerate() {
                let Some((center, key)) = key else { continue };
                let Ok(path) = b.path(key) else {
                    log::warn!("YaneSDK missing scene image {key}");
                    continue;
                };
                let [w, height] = h.image_size(self.id, path)?.map(|v| v as i32);
                ops.push(image(
                    2 + i as u32,
                    path,
                    [center - w / 2, 480 - height, w, height],
                ));
            }
            if !s.hidden && !s.line.is_empty() {
                if self.html {
                    let layout = &b.layout;
                    let [bx, by] = layout.panel;
                    let path = b.path(&layout.image)?;
                    let [w, height] = h.image_size(self.id, path)?.map(|n| n as i32);
                    ops.push(image(10, path, [bx, by, w, height]));
                    for (id, k, [x, y]) in [
                        (11, &s.face, layout.face),
                        (
                            12,
                            &s.name,
                            [
                                layout.face[0] + layout.name[0],
                                layout.face[1] + layout.name[1],
                            ],
                        ),
                    ] {
                        if let Some(k) = k {
                            let path = b.path(k)?;
                            let [w, height] = h.image_size(self.id, path)?.map(|v| v as i32);
                            ops.push(image(id, path, [x, y, w, height]));
                        }
                    }
                    let [x, y] = layout.origin;
                    for (i, line) in layout.lines(&s.line)?.iter().enumerate() {
                        let top = y + i as i32 * (layout.size + layout.gap);
                        if top >= 480 {
                            break;
                        }
                        ops.push(text(
                            14 + i as u32,
                            line,
                            [x, top, 640 - x, layout.size + layout.gap + 6],
                            layout.size as u16,
                        ));
                    }
                    if let Some((path, [x, y], _)) = &layout.prompt
                        && self.blink
                    {
                        let asset = b.path(path)?;
                        let [w, height] = h.image_size(self.id, asset)?.map(|v| v as i32);
                        ops.push(image(29, asset, [*x, *y, w, height]));
                    }
                } else {
                    s.ui.message(b, &mut ops, &s.line)?;
                }
            }
            for (i, (caption, _)) in s.choices.iter().enumerate() {
                let [x, y, w, height] = row(self.html, true, s.choices.len(), i);
                let id = 20 + i as u32 * 2;
                ops.push(solid(id, [x, y, w, height], button(s.focus == i)));
                ops.push(text(id + 1, caption, [x + 12, y + 7, w - 20, 33], 20));
            }
        }
        s.ui.overlay(b, &mut ops);
        let next: Vec<_> = ops
            .iter()
            .filter_map(|v| v["layer"]["id"].as_u64().map(|n| n as u32))
            .collect();
        for id in &s.painted {
            if !next.contains(id) {
                ops.push(json!({"op":"remove","id":id}));
            }
        }
        if self.transition > 0 {
            let effect = if let Some(amplitude) = self.shake.take() {
                json!({"kind":"camera_hold","amplitude":amplitude,"overscan":32})
            } else {
                json!({"kind":"crossfade"})
            };
            ops.push(json!({"op":"transition","transition":{"duration_ms":std::mem::take(&mut self.transition),"effect":effect}}));
        }
        h.submit_engine(self.id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        s.painted = next;
        Ok(())
    }
}
pub(super) fn button(active: bool) -> [u8; 4] {
    if active {
        [46, 92, 176, 241]
    } else {
        [9, 24, 53, 214]
    }
}
