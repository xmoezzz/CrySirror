// SPDX-License-Identifier: MPL-2.0
use super::*;

fn image(id: u32, path: &str, rect: [i32; 4]) -> Value {
    json!({"op":"put","layer":{"id":id,"order":[id,0],"rect":rect,"paint":{"kind":"image","asset":path}}})
}
fn text(id: u32, line: &str, rect: [i32; 4], size: u16) -> Value {
    json!({"op":"put","layer":{"id":id,"order":[id,0],"rect":rect,"paint":{"kind":"text","text":line,"font":"default","size":size,"color":[255,255,255,255]}}})
}
fn solid(id: u32, rect: [i32; 4], color: [u8; 4]) -> Value {
    json!({"op":"put","layer":{"id":id,"order":[id,0],"rect":rect,"paint":{"kind":"solid","color":color}}})
}
pub(super) fn choice_y(n: usize) -> i32 {
    200 - (n as i32 * 40) / 2
}

impl Player {
    pub(super) fn paint(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let mut ops = Vec::new();
        let screen = [0, 0, 640, 480];
        match self.state.page {
            Page::Intro | Page::EndingMovie => {
                if let Some((path, true)) = &self.movie {
                    ops.push(image(1, path, screen));
                }
            }
            Page::Title => {
                ops.push(image(1, "data/sys_pt/title_b.bmp", screen));
                for (index, count) in [2, 3, 3, 3].into_iter().enumerate() {
                    let mut item = image(
                        2 + index as u32,
                        &format!("data/sys_pt/s_menu0{}.yga", index + 1),
                        [255, 288 + 36 * index as i32, 130, 34],
                    );
                    let frame = if !self.enabled(index) {
                        2
                    } else {
                        usize::from(self.state.menu == Some(index))
                    };
                    item["layer"]["uv"] = json!([
                        frame as f32 / count as f32,
                        0.,
                        (frame + 1) as f32 / count as f32,
                        1.
                    ]);
                    ops.push(item);
                }
            }
            Page::Gallery | Page::Replay => {
                let replay = self.state.page == Page::Replay;
                let items = self.catalog.items(&self.file, replay);
                let n = self.state.selected.min(items.len().saturating_sub(1));
                if self.state.preview
                    && let Some((key, _)) = items.get(n)
                {
                    ops.push(image(1, &format!("data/bg/{key}.bmp"), screen));
                } else {
                    ops.push(solid(1, screen, [16, 33, 65, 255]));
                    ops.push(text(
                        2,
                        &format!(
                            "{}     {} / {}",
                            if replay { "Replay" } else { "CG" },
                            n + 1,
                            items.len()
                        ),
                        [50, 14, 530, 36],
                        26,
                    ));
                    for (row, (_, caption)) in items.iter().skip(n / 10 * 10).take(10).enumerate() {
                        let y = 60 + row as i32 * 38;
                        let id = 3 + row as u32 * 2;
                        ops.push(solid(
                            id,
                            [48, y, 544, 36],
                            if row == n % 10 {
                                [66, 112, 177, 255]
                            } else {
                                [28, 50, 88, 255]
                            },
                        ));
                        ops.push(text(id + 1, caption, [62, y + 4, 510, 28], 20));
                    }
                    for (k, caption) in ["< Prev", "Title", "Next >"].iter().enumerate() {
                        ops.push(text(
                            24 + k as u32,
                            caption,
                            [50 + 220 * k as i32, 448, 140, 30],
                            20,
                        ));
                    }
                }
            }
            Page::Campus => {
                let cal = &self.state.calendar;
                let bg = if matches!(cal.stage, calendar::Stage::Search(_)) {
                    "data/bg/map_bg01.bmp"
                } else {
                    "data/bg/map_bg00.bmp"
                };
                ops.push(image(1, bg, screen));
                if let Some(mask) = &self.areas {
                    let mut points = BTreeMap::<u8, (u64, u64, u64)>::new();
                    for (n, &id) in mask.iter().enumerate() {
                        if cal.rooms.contains_key(&id) {
                            let pt = points.entry(id).or_default();
                            pt.0 += (n % 640) as u64;
                            pt.1 += (n / 640) as u64;
                            pt.2 += 1;
                        }
                    }
                    for (id, (x, y, n)) in points {
                        let active = cal.current == Some(id);
                        ops.push(solid(
                            10 + id as u32,
                            [(x / n) as i32 - 7, (y / n) as i32 - 7, 14, 14],
                            if active {
                                [255, 208, 30, 255]
                            } else {
                                [95, 192, 255, 240]
                            },
                        ));
                    }
                }
            }
            Page::Game => {
                let s = &self.state.scene;
                if let Some(asset) = &s.bg {
                    let [w, height] = h.image_size(self.id, asset)?;
                    let w = w as i32;
                    let height = height as i32;
                    let z = s.zoom;
                    ops.push(image(
                        1,
                        asset,
                        [
                            (640 - w) / 2 + s.shift[0] - z / 2,
                            (480 - height) / 2 + s.shift[1] - z * 3 / 8,
                            w + z,
                            height + z * 3 / 4,
                        ],
                    ));
                } else {
                    ops.push(solid(1, screen, [s.color, s.color, s.color, 255]));
                }
                for (n, path) in s.actors.iter().enumerate() {
                    if let Some(path) = path {
                        let [w, height] = h.image_size(self.id, path)?;
                        ops.push(image(
                            2 + n as u32,
                            path,
                            [
                                160 * (n as i32 + 1) - w as i32 / 2,
                                480 - height as i32,
                                w as i32,
                                height as i32,
                            ],
                        ));
                    }
                }
                if !s.hidden && !s.text.is_empty() {
                    let large = s.mode == 1;
                    if large {
                        ops.push(solid(10, [12, 18, 616, 444], [0, 0, 0, 158]));
                    } else {
                        ops.push(image(10, "data/sys_pt/win0.yga", [20, 332, 606, 145]));
                        if let Some(n) = s.speaker {
                            let mut name =
                                image(12, "data/sys_pt/win_name.bmp", [43, 337, 100, 22]);
                            name["layer"]["uv"] =
                                json!([0., n as f32 / 9., 1., (n + 1) as f32 / 9.]);
                            ops.push(name);
                        }
                        for (n, x) in [444, 497, 550, 602].into_iter().enumerate() {
                            let active = if n == 3 {
                                self.state.advance_mode == 0
                            } else {
                                n == self.state.advance_mode as usize
                            };
                            let w = if n == 3 { 19 } else { 37 };
                            let u = if active { 0 } else { w };
                            let mut button =
                                image(13 + n as u32, "data/sys_pt/win0_btn.yga", [x, 452, w, 20]);
                            button["layer"]["uv"] = json!([
                                u as f32 / 74.,
                                n as f32 / 4.,
                                (u + w) as f32 / 74.,
                                (n + 1) as f32 / 4.
                            ]);
                            ops.push(button);
                        }
                        if matches!(self.state.wait, Wait::Click) {
                            let mut mark = image(17, "data/sys_pt/msg_csl.yga", [590, 430, 15, 15]);
                            mark["layer"]["uv"] = json!([0., 0., 1. / 3., 1.]);
                            ops.push(mark);
                        }
                    }
                    let size = if s.large { 40 } else { 20 };
                    let left = if large { 40 } else { 62 };
                    let y = if large { 32 } else { 366 };
                    let width = if large { 560 } else { 530 };
                    let mut line = String::new();
                    let mut cells = 0;
                    for c in s.text.chars() {
                        let len = if c.is_ascii() { 1 } else { 2 };
                        if cells + len > width * 2 / size {
                            line.push('\n');
                            cells = 0;
                        }
                        cells = if c == '\n' { 0 } else { cells + len };
                        line.push(c);
                    }
                    ops.push(text(
                        11,
                        &line,
                        [left, y, width, if large { 425 } else { 85 }],
                        size as u16,
                    ));
                }
                if matches!(self.state.wait, Wait::Choice) {
                    for (n, (label, _)) in s.choices.iter().enumerate() {
                        let y = choice_y(s.choices.len()) + n as i32 * 40;
                        let id = 20 + 2 * n as u32;
                        let mut button = image(id, "data/sys_pt/selbtn1.yga", [143, y, 354, 34]);
                        if s.focus != Some(n) {
                            button["layer"]["opacity"] = json!(175);
                        }
                        ops.push(button);
                        ops.push(text(id + 1, label, [158, y + 5, 326, 28], 20));
                    }
                }
            }
            Page::Boot | Page::Quit => {}
        }
        if let Some(alpha) = self.fade
            && alpha > 0
        {
            ops.push(solid(99, screen, [0, 0, 0, alpha]));
        }
        if self.state.panel_until.is_some() {
            ops.push(image(95, "data/bg/map_bg00.bmp", screen));
            ops.push(text(
                96,
                &format!("Room {}", self.state.cpu.global[&94]),
                [20, 10, 300, 40],
                24,
            ));
        }
        if let Some((save, focus)) = self.state.slots {
            ops.push(solid(101, screen, [12, 20, 45, 235]));
            ops.push(text(
                102,
                if save { "Save" } else { "Load" },
                [100, 14, 440, 36],
                26,
            ));
            for n in 0..10 {
                let y = 60 + 38 * n as i32;
                ops.push(solid(
                    103 + 2 * n as u32,
                    [100, y, 440, 36],
                    if focus == n {
                        [66, 112, 177, 255]
                    } else {
                        [28, 50, 88, 255]
                    },
                ));
                ops.push(text(
                    104 + 2 * n as u32,
                    &self.file.describe(n),
                    [115, y + 4, 420, 30],
                    20,
                ));
            }
        }
        let next: Vec<u32> = ops
            .iter()
            .map(|v| v["layer"]["id"].as_u64().unwrap() as u32)
            .collect();
        for id in &self.state.painted {
            if !next.contains(id) {
                ops.push(json!({"op":"remove","id":id}));
            }
        }
        if self.transition_ms > 0 {
            let effect = if let Some(amplitude) = self.shake.take() {
                json!({"kind":"camera_hold","amplitude":amplitude,"overscan":32})
            } else {
                json!({"kind":"crossfade"})
            };
            ops.push(json!({"op":"transition","transition":{"duration_ms":std::mem::take(&mut self.transition_ms),"effect":effect}}));
        }
        if !ops.is_empty() {
            h.submit_engine(self.id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        self.state.painted = next;
        Ok(())
    }
}
