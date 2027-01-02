// SPDX-License-Identifier: MPL-2.0
use super::*;
impl Player {
    fn dialogue_paint(&self, bounds: [i32; 2]) -> Result<serde_json::Value> {
        use crysirror_text::grid::{
            CellCursor, CellGlyph, CellGroup, CellLayoutOptions, layout_cell_groups,
        };
        let s = &self.state;
        let normal = self.text_settings.normal;
        let size = if s.dialogue.large { 30 } else { normal };
        let text = if s.speaker.is_empty() || (self.skin.active() && s.vars.system[150] == 0) {
            s.text.clone()
        } else {
            format!("{}\n{}", s.speaker, s.text)
        };
        let prefix = text.len() - s.text.len();
        let changes = &s.dialogue.sizes;
        if !self.ui.prefs.bold
            && !self.skin.active()
            && changes.len() <= 1
            && (prefix == 0 || !s.dialogue.large)
        {
            return Ok(
                json!({"kind":"text","font":"default","color":[255,255,255,255],"size":size,"text":text}),
            );
        }
        // The script switches size at the current byte cursor. Reflow only
        // mixed pages, keeping the speaker independent of body formatting.
        let mut groups = Vec::new();
        let mut sizes = Vec::new();
        let mut next = changes.iter().peekable();
        let mut large = changes.is_empty() && s.dialogue.large;
        for (pos, character) in text.char_indices() {
            while let Some(&&(at, value)) = next.peek() {
                if prefix + at > pos {
                    break;
                }
                large = value;
                next.next();
            }
            let px = if pos >= prefix && large { 30 } else { normal };
            let newline = character == '\n';
            let cell = if self.skin.active() && s.vars.system[150] == 0 {
                (2 * self.skin.pitch[0]).max(i32::from(px))
            } else {
                i32::from(px)
            };
            let advance = if newline {
                0
            } else if crysirror_text::unit_flow::half_cell(character) {
                (cell + 1) / 2
            } else {
                cell
            };
            let glyphs = if newline {
                Vec::new()
            } else {
                sizes.push(px);
                vec![CellGlyph {
                    character,
                    position: [0, 0],
                }]
            };
            groups.push(CellGroup {
                glyphs,
                advance,
                reset_before: None,
                automatic_wrap: true,
                break_before: false,
                break_after: newline,
            });
        }
        let pitch = if self.skin.active() {
            self.skin.pitch[1].max(i32::from(size))
        } else {
            i32::from(normal.max(30))
        };
        let layout = layout_cell_groups(
            &groups,
            &CellLayoutOptions {
                bounds,
                size: pitch,
                spacing: [0, 0],
                half_width: true,
                half_spacing: false,
                hanging: 0,
                forbidden_line_start: String::new(),
                indent_pairs: Vec::new(),
                cell_widths: Vec::new(),
            },
            &mut CellCursor::at_start(),
            false,
        )?;
        let glyphs: Vec<_> = layout
            .glyphs
            .into_iter()
            .zip(sizes)
            .map(|(g, px)| {
                let [x, y] = g.position;
                json!({"character":g.character,"size":px,"baseline":[x,y+pitch-3],"style":{"bold":self.ui.prefs.bold,"shadow":{"offset":[1,1],"color":[0,0,0,176]}}})
            })
            .collect();
        Ok(json!({"kind":"glyph_run","font":"default","size":size,"glyphs":glyphs}))
    }

    pub(super) fn present(&mut self, h: &mut dyn HostServices) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let mut ops = vec![];
        let offset = self.state.shake.as_ref().map_or([0; 2], |v| v.offset);
        let mut put = |id: u32, mut rect: [i32; 4], paint: Option<serde_json::Value>| {
            rect[0] = rect[0].wrapping_add(offset[0]);
            rect[1] = rect[1].wrapping_add(offset[1]);
            if let Some(paint) = paint {
                ops.push(
                    json!({"op":"put","layer":{"id":id,"order":[id,id],"rect":rect,"paint":paint}}),
                );
            }
        };
        let s = &self.state;
        let mut back_rect = [0, 0, 800, 600];
        let background = if let Some(asset) = s.bg_anim.as_ref().and_then(|bg| bg.image()) {
            Some(json!({"kind":"image","asset":asset}))
        } else if let Some(scroll) = &s.scroll {
            back_rect = scroll.rect();
            Some(json!({"kind":"image","asset":scroll.image.name}))
        } else if let Some(path) = &s.image {
            Some(json!({"kind":"image","asset":path,"tint":[255,255,255,255]}))
        } else {
            s.background.map(|c| json!({"kind":"solid","color":c}))
        };
        put(1, back_rect, background);
        if let Some(bg) = &s.bg_anim {
            bg.draw(s.image.as_deref(), &mut put);
        }
        let mut shown = 0;
        let mut portrait_masks = [false; 8];
        for &(slot, x, y) in portraits(s.portraits.len(), s.vars.system[24] != 0) {
            let Some(image) = &s.portraits[slot] else {
                continue;
            };
            portrait_masks[shown] = image.masks[0];
            portrait_masks[shown + 4] = image.masks[1];
            let [w, h] = image.size;
            put(
                2 + shown as u32,
                [s.vars.system[x].wrapping_sub(w / 2), s.vars.system[y], w, h],
                Some(json!({"kind":"image","asset":image.name,"tint":[255,255,255,255]})),
            );
            if let Some((asset, [dx, dy, pw, ph])) = &image.patch {
                put(
                    6 + shown as u32,
                    [
                        s.vars.system[x].wrapping_sub(w / 2).wrapping_add(*dx),
                        s.vars.system[y].wrapping_add(*dy),
                        *pw,
                        *ph,
                    ],
                    Some(json!({"kind":"image","asset":asset})),
                );
            }
            shown += 1;
        }
        for (i, obj) in s.objects.visible.iter().enumerate() {
            let [w, h] = obj.image.size;
            put(
                i as u32 + 10,
                [obj.x, obj.y, w, h / 2],
                Some(
                    json!({"kind":"image","asset":self.skin.object(&obj.image.name)?,"tint":[255,255,255,255]}),
                ),
            );
        }
        let overlay = s.overlay.as_ref().filter(|_| s.vars.system[35] != 0);
        if let Some(image) = overlay {
            let [w, h] = image.size;
            let alpha = match s.vars.system[23] {
                0 => 255,
                v => v.clamp(0, 255),
            };
            put(
                190,
                [s.vars.system[21], s.vars.system[22], w, h],
                Some(json!({"kind":"image","asset":image.name,"tint":[255,255,255,alpha]})),
            );
        }
        let visible = !s.hidden && !self.ui.hidden && !s.text.is_empty();
        let fullscreen = s.vars.system[150] != 0;
        if visible {
            let rect = if fullscreen {
                [0, 0, 800, 600]
            } else if self.skin.active() {
                self.skin.rect
            } else {
                [24, 414, 752, 162]
            };
            let mut background = if fullscreen { None } else { self.skin.window() };
            if let Some(paint) = &mut background {
                paint["tint"] = json!(self.ui.prefs.tint);
            }
            put(
                200,
                rect,
                Some(background.unwrap_or_else(|| json!({"kind":"solid","color":[0,0,0,192]}))),
            );
            let body = if fullscreen {
                [42, 36, 716, 528]
            } else if self.skin.active() {
                let [x, y, w, height] = rect;
                let [dx, dy] = self.skin.origin;
                let old = self.config.profile == crate::Profile::Marble64;
                if !s.speaker.is_empty() {
                    let r = if old {
                        [x + 90, y + 16, 192, 36]
                    } else {
                        [x + 22, y + 5, w - 96, 32]
                    };
                    put(
                        202,
                        r,
                        Some(
                            json!({"kind":"text","font":"default","size":self.text_settings.normal,"text":s.speaker,"color":if old{[86,46,28,255]}else{[255,255,255,255]}}),
                        ),
                    );
                }
                let top = dy
                    + if old {
                        28
                    } else if !s.speaker.is_empty() {
                        self.skin.pitch[1]
                    } else {
                        0
                    };
                [
                    x + dx,
                    y + top,
                    (w - dx - if old { 100 } else { 28 }).max(1),
                    (height - top - 4).max(1),
                ]
            } else {
                [42, 432, 716, 130]
            };
            put(201, body, Some(self.dialogue_paint([body[2], body[3]])?));
        }
        self.draw_interface(&mut put);
        if let Some(menu) = &s.menu {
            menu.draw(s.selected, &mut put);
        }
        self.anim.draw(&mut put);
        if let Some(roll) = &self.roll {
            roll.draw(&mut put);
        }
        if let Some(modal) = &self.modal {
            modal.draw(&mut put, self.config.profile);
        }
        if let Some(modal::Modal::Viewer(v)) = &self.modal {
            v.draw(s, &mut ops)
        }
        if !self.ui.hidden {
            self.skin.draw(self, &mut ops);
        }
        for op in &mut ops {
            let layer = &mut op["layer"];
            let Some(id @ 2..=9) = layer["id"].as_u64() else {
                continue;
            };
            if id >= 6 {
                layer["order"] = json!([id - 4, id]);
            }
            if portrait_masks[id as usize - 2] {
                let name = layer["paint"]["asset"]
                    .as_str()
                    .context("missing portrait asset")?;
                let mask = Image::mask_name(name).context("invalid portrait mask name")?;
                layer["filter"]["mask"] = json!({"asset":mask,"channel":"red"});
            }
        }
        for (i, part) in s.parts.iter().enumerate() {
            ops.push(part.layer(140 + i as u32, offset));
        }
        if let Some(menu) = &s.menu
            && !self.pointer_missed
        {
            menu.highlights(s.selected, &mut ops, offset);
        }
        self.masks.draw(&mut ops);
        s.effect.draw(&mut ops);
        if let Some(fx) = &s.effects {
            fx.draw(&mut ops);
        }
        // Removal is strict. Reconcile every drawable, including sparse modal
        // and transient media layers, against the last accepted host batch.
        let mut next = BTreeSet::new();
        for op in &ops {
            let id = u32::try_from(
                op["layer"]["id"]
                    .as_u64()
                    .context("missing Marble layer ID")?,
            )?;
            ensure!(next.insert(id), "duplicate Marble layer {id}");
        }
        ops.extend(
            self.live_layers
                .difference(&next)
                .map(|id| json!({"op":"remove","id":id})),
        );
        if let Some(ms) = self.roll.as_mut().and_then(|roll| roll.fade_ms.take()) {
            ops.push(json!({"op":"transition","transition":{"effect":{"kind":"crossfade"},"duration_ms":ms}}));
        }
        let mut delay = None;
        if self.ui.prefs.fast_graphics || self.ui.prefs.suppress && s.dialogue.skipping() {
            self.transition = None;
        }
        if let Some(code) = self.transition
            && self.loading.is_none()
        {
            let (effect, ms) = wipes::effect(
                self.config.profile,
                code,
                &s.vars.system,
                s.wipe.as_ref().map(|mask| mask.name.as_str()),
            )?;
            // Fast Marble65 rates can truncate a per-field delay to zero.
            if ms != 0 {
                ops.push(json!({"op":"transition","transition":{"effect":effect,"duration_ms":ms}}));
            }
            delay = Some(ms);
        }
        if !ops.is_empty() {
            h.submit_engine(self.id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        if let Some(ms) = delay {
            self.state.deadline = self.state.deadline.max(h.now_ms().saturating_add(ms));
            self.transition = None;
        }
        self.live_layers = next;
        self.dirty = false;
        Ok(())
    }
}
