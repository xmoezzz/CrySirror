// SPDX-License-Identifier: MPL-2.0
//! Media and text-entry lifetimes do not enter snapshots.
use super::*;
use crysirror_core::service::{
    MediaPhase, MediaRequest, TextInputSessionHandle, TextInputSessionSpec,
};
const MOVIE: u32 = 1;
const PANEL: u32 = 500;
pub(super) enum Modal {
    Viewer(Box<viewer::Viewer>),
    Gallery {
        images: Vec<String>,
        index: usize,
    },
    Movie {
        path: VfsPath,
        visible: bool,
        started: u64,
        close_at: Option<u64>,
    },
    Names {
        handle: Option<TextInputSessionHandle>,
        index: usize,
        fields: [String; 2],
    },
}
impl Player {
    pub(super) fn modal(&mut self, h: &mut dyn HostServices, op: usize, arg: &str) -> Result<()> {
        self.modal = Some(if op == 24 {
            let file = arg.replace('\\', "/");
            let path = VfsPath::new(Mount::Asset, &file)?;
            let path = h.media_request(
                self.id,
                MediaRequest::Play {
                    id: MOVIE,
                    asset: path.relative().to_owned(),
                    looping: false,
                    audio: true,
                    gain: 1.0,
                },
            )?;
            Modal::Movie {
                path,
                visible: false,
                started: h.now_ms(),
                close_at: None,
            }
        } else {
            let handle = match h.open_text_input_session(
                self.id,
                TextInputSessionSpec {
                    capture: true,
                    max_committed_bytes: 256,
                    cursor_area: Some([161, 278, 206, 38]),
                    ..Default::default()
                },
            ) {
                Ok(handle) => Some(handle),
                Err(Error::Unsupported("text input presenter")) => None,
                Err(err) => return Err(err.into()),
            };
            self.dirty = true;
            Modal::Names {
                handle,
                index: 0,
                fields: [self.state.strings[0].clone(), self.state.strings[1].clone()],
            }
        });
        Ok(())
    }
    pub(super) fn modal_tick(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
    ) -> Result<VmYield> {
        let s = &mut self.state;
        let edges = input.buttons_pressed | (input.buttons_down & !s.down);
        s.down = input.buttons_down;
        let cancel = edges & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0;
        match self.modal.as_mut().context("missing Marble modal")? {
            Modal::Viewer(_) => return self.viewer_tick(h, input, edges),
            Modal::Gallery { images, index } => {
                if !cancel {
                    if !images.is_empty() {
                        if edges & (buttons::LEFT | buttons::UP) != 0 {
                            *index = (*index + images.len() - 1) % images.len();
                        }
                        if edges
                            & (buttons::RIGHT
                                | buttons::DOWN
                                | buttons::ENTER
                                | buttons::MOUSE_LEFT)
                            != 0
                        {
                            *index = (*index + 1) % images.len();
                        }
                    }
                    self.dirty = true;
                    return Ok(VmYield::WaitForInput);
                }
            }
            Modal::Movie {
                visible,
                started,
                close_at,
                ..
            } => {
                let now = h.now_ms();
                if let Some(end) = *close_at {
                    if now < end {
                        return Ok(VmYield::WaitUntil(end));
                    }
                } else {
                    let info = h.media_info(self.id, MOVIE)?;
                    ensure!(
                        info.phase != MediaPhase::Failed,
                        "Marble movie decoder failed"
                    );
                    // Timer1 (4032f8 / 403448) counts 20 down to 1 before
                    // Panel2Click is armed. The next callback polls playback.
                    let elapsed = now.saturating_sub(*started);
                    let skip = elapsed >= 19 * dialogue::TICK_MS
                        && (cancel
                            || edges & (buttons::ENTER | buttons::SPACE | buttons::MOUSE_LEFT)
                                != 0);
                    let ended = elapsed >= 20 * dialogue::TICK_MS
                        && matches!(info.phase, MediaPhase::Stopped | MediaPhase::Ended);
                    if skip || ended {
                        // 4055b3 / 4056cb hide the panel, then wait 50 ms
                        // before stopping the player. Never sleep on the VM thread.
                        self.dirty |= *visible;
                        *visible = false;
                        let end = now.saturating_add(50);
                        *close_at = Some(end);
                        return Ok(VmYield::WaitUntil(end));
                    }
                    if !*visible && info.published_frames > 0 {
                        self.dirty = true;
                        *visible = true;
                    }
                    return Ok(VmYield::BudgetExhausted);
                }
            }
            Modal::Names {
                handle,
                index,
                fields,
            } => {
                let previous = *index;
                let click = edges & buttons::MOUSE_LEFT != 0;
                let x = input.pointer_x;
                let y = input.pointer_y;
                if click && (271..323).contains(&y) {
                    if (154..382).contains(&x) {
                        *index = 0;
                    }
                    if (399..639).contains(&x) {
                        *index = 1;
                    }
                }
                let defaults = click && interface::inside(input, [156, 344, 161, 42]);
                let ok = click && interface::inside(input, [478, 344, 161, 42]);
                let committed = handle
                    .map(|id| h.take_text_input_committed(self.id, id))
                    .transpose()?
                    .unwrap_or_default();
                let edited = &mut fields[*index];
                if edges & buttons::BACKSPACE != 0 {
                    edited.pop();
                }
                for c in committed.chars().filter(|c| !c.is_control()) {
                    edited.push(c);
                    let (bytes, _, invalid) = encoding_rs::SHIFT_JIS.encode(edited);
                    if invalid || bytes.len() > 8 {
                        edited.pop();
                    }
                }
                self.dirty = true;
                if !cancel {
                    if defaults {
                        fields.clone_from(&s.default_names);
                        return Ok(VmYield::WaitForInput);
                    }
                    if ok || (edges & buttons::ENTER != 0 && *index == 1) {
                        // 0043eadd / 0044180b compare both slots against
                        // DEFAULT_NAME and DEFAULT_NAME2, even on reentry.
                        s.vars.system[6] = i32::from(s.default_names != *fields);
                        s.strings[..2].clone_from_slice(fields);
                    } else {
                        if edges & (buttons::TAB | buttons::UP | buttons::DOWN | buttons::ENTER)
                            != 0
                        {
                            *index ^= 1;
                        }
                        if previous != *index
                            && let Some(handle) = *handle
                        {
                            let spec = TextInputSessionSpec {
                                capture: true,
                                max_committed_bytes: 256,
                                cursor_area: Some([161 + 250 * (*index as i32), 278, 206, 38]),
                                ..Default::default()
                            };
                            match h.configure_text_input_session(self.id, handle, spec) {
                                Ok(()) | Err(Error::Unsupported(_)) => {}
                                Err(e) => return Err(e.into()),
                            }
                        }
                        return Ok(VmYield::WaitForInput);
                    }
                }
            }
        }
        self.close_modal(h)?;
        Ok(VmYield::BudgetExhausted)
    }
    pub(super) fn close_modal(&mut self, h: &mut dyn HostServices) -> Result<()> {
        match self.modal.take() {
            None => (),
            Some(Modal::Gallery { .. } | Modal::Viewer(_)) => self.dirty = true,
            Some(Modal::Movie { visible, .. }) => {
                // Retire the layer before releasing its client-scoped surface.
                if visible {
                    self.dirty = true;
                    self.present(h)?;
                }
                h.media_request(self.id, MediaRequest::Remove { id: MOVIE })?;
            }
            Some(Modal::Names { handle, .. }) => {
                if let Some(handle) = handle {
                    h.release_text_input_session(self.id, handle)?;
                }
                self.dirty = true;
            }
        }
        Ok(())
    }
}
impl Modal {
    pub(super) fn draw(
        &self,
        put: &mut impl FnMut(u32, [i32; 4], Option<serde_json::Value>),
        profile: crate::Profile,
    ) {
        if let Self::Movie {
            path,
            visible: true,
            ..
        } = self
        {
            put(
                PANEL,
                [0, 0, 800, 600],
                Some(json!({"kind":"image","asset":path.relative()})),
            );
            return;
        }
        if let Self::Gallery { images, index } = self {
            put(
                PANEL,
                [0, 0, 800, 600],
                Some(json!({"kind":"solid","color":[0,0,0,255]})),
            );
            let label = if let Some(name) = images.get(*index) {
                put(
                    PANEL + 1,
                    [0, 0, 800, 600],
                    Some(json!({"kind":"image","asset":format!("gra/{name}")})),
                );
                format!("{} / {}", index + 1, images.len())
            } else {
                "No images available".to_owned()
            };
            put(
                PANEL + 2,
                [0, 552, 800, 48],
                Some(json!({"kind":"solid","color":[0,0,0,190]})),
            );
            put(
                PANEL + 3,
                [20, 560, 760, 40],
                Some(
                    json!({"kind":"text","font":"default","size":22,"text":format!("{label}        Esc   Back")}),
                ),
            );
            return;
        }
        let Self::Names { index, fields, .. } = self else {
            return;
        };
        // TForm2 has two edit controls. Only the older form asks for a surname.
        use interface::{button, label, panel};
        panel(put, PANEL, [128, 158, 544, 250], [240, 240, 240, 255]);
        panel(put, PANEL + 1, [128, 158, 544, 40], [201, 224, 245, 255]);
        label(put, PANEL + 2, [146, 164, 500, 30], "名前の変更", 20);
        label(
            put,
            PANEL + 3,
            [155, 211, 510, 30],
            "主人公の名前を入力してください。 （全角４文字以内）",
            18,
        );
        let names = if profile == crate::Profile::Marble64 {
            ["姓", "名"]
        } else {
            ["名前", "ニックネーム"]
        };
        for (i, name) in fields.iter().enumerate() {
            let id = PANEL + 4 + i as u32 * 4;
            let x = 156 + i as i32 * 250;
            label(put, id, [x, 243, 220, 27], names[i], 18);
            panel(
                put,
                id + 1,
                [x, 273, 231, 47],
                if *index == i {
                    [33, 115, 193, 255]
                } else {
                    [166, 171, 176, 255]
                },
            );
            panel(put, id + 2, [x + 2, 275, 227, 43], [255; 4]);
            label(put, id + 3, [x + 10, 281, 210, 36], name, 22);
        }
        button(put, PANEL + 12, [156, 344, 161, 42], "デフォルト", false);
        button(put, PANEL + 14, [478, 344, 161, 42], "ＯＫ", true);
    }
}
