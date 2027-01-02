// SPDX-License-Identifier: MPL-2.0
//! ISF page coordinates are in original pixels. Retain source rectangles
//! and issue shared layer commands. PATINVERT uses detached page capture
//! with the shared surface raster operation on a bounded worker.
use super::*;

#[derive(Clone, Serialize, Deserialize)]
struct Piece {
    rect: [i32; 4],
    paint: Value,
    crop: Option<[i32; 4]>,
    opacity: u8,
}
#[derive(Default, Serialize, Deserialize)]
struct Page {
    size: [i32; 2],
    pieces: Vec<Piece>,
}
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Drawing {
    pages: BTreeMap<i32, Page>,
    #[serde(default)]
    uploads: BTreeMap<String, Patch>,
    #[serde(default)]
    invert: Option<Invert>,
    shown: usize,
    pending: Option<usize>,
    shaking: bool,
    pan: Option<usize>,
    front: i32,
    letters: i32,
    style: u8,
    ink: Option<[u8; 4]>,
}
pub(crate) fn rect(vm: &mut Machine, a: &mut Args<'_>) -> Result<[i32; 4]> {
    Ok([vm.value(a)?, vm.value(a)?, vm.value(a)?, vm.value(a)?])
}
fn bounds(r: [i32; 4]) -> Result<()> {
    ensure!(
        r.iter().all(|&x| (-65536..=65536).contains(&x)) && r[2] > 0 && r[3] > 0,
        "invalid Ikura rectangle {r:?}"
    );
    Ok(())
}
pub(crate) fn color(a: &mut Args<'_>) -> Result<[u8; 4]> {
    Ok([a.byte()?, a.byte()?, a.byte()?, 255])
}
pub(crate) fn graphic(vm: &Machine, name: &str) -> String {
    let mut stem = name.to_ascii_uppercase();
    if !stem.contains('.') {
        stem.push_str(".GGD");
    }
    vm.asset("ggd", &stem)
}
pub(crate) fn size(id: ClientId, h: &mut dyn HostServices, asset: &str) -> Result<[i32; 2]> {
    let file = h
        .storage(id)?
        .open_asset(&VfsPath::new(Mount::Asset, &asset)?)
        .with_context(|| asset.to_owned())?;
    let mut head = [0; 12];
    crysirror_resource::read_exact_at(file.as_ref(), 0, &mut head)?;
    Ok(if head.starts_with(b"GGA00000") {
        [
            i32::from(u16::from_le_bytes(head[8..10].try_into()?)),
            i32::from(u16::from_le_bytes(head[10..12].try_into()?)),
        ]
    } else {
        match &head[..4] {
            [0xb9, 0xaa, 0xb3, 0xb3] | [0xab, 0xad, 0xaa, 0xba] | [0xb7, 0xb6, 0xb8, 0xb7] => [
                i32::from(u16::from_le_bytes(head[4..6].try_into()?)),
                i32::from(u16::from_le_bytes(head[6..8].try_into()?)),
            ],
            _ => h.image_size(id, asset)?.map(|v| v as i32),
        }
    })
}
impl Drawing {
    fn page(&mut self, slot: i32) -> Result<&mut Page> {
        ensure!((0..=255).contains(&slot), "invalid page {slot}");
        Ok(self.pages.entry(slot).or_insert_with(|| Page {
            size: [640, 480],
            pieces: Vec::new(),
        }))
    }
    pub fn capture(&self, slot: i32) -> Result<([u32; 2], Vec<u8>)> {
        self.capture_page(slot, false)
    }
    fn capture_page(&self, slot: i32, opaque: bool) -> Result<([u32; 2], Vec<u8>)> {
        let page = self
            .pages
            .get(&slot)
            .context("undefined ISF capture page")?;
        let size = page.size.map(|v| v as u32);
        ensure!(
            size[0] > 0 && size[1] > 0 && u64::from(size[0]) * u64::from(size[1]) <= 16 << 20,
            "invalid ISF capture size"
        );
        let mut commands:Vec<_>=page.pieces.iter().enumerate().map(|(i,p)|json!({"op":"put","layer":{"id":i+1,"order":[0,i+1],"rect":p.rect,"opacity":p.opacity,"paint":p.paint,"source_crop":p.crop}})).collect();
        if opaque {
            commands.insert(0,json!({"op":"put","layer":{"id":2048,"rect":[0,0,size[0],size[1]],"order":[-1,0],"paint":{"kind":"solid","color":[0,0,0,255]}}}));
        }
        Ok((size, serde_json::to_vec(&commands)?))
    }
    fn layers(&self, ops: &mut Vec<Value>, back: bool) -> Result<usize> {
        let pieces = &self.pages.get(&0).context("missing output page")?.pieces;
        let parent = if back { 4000 } else { 3000 };
        let offset = if back { 4000 } else { 0 };
        ops.push(json!({"op":"put","layer":{"id":parent,"visible":!back,"rect":[0,0,640,480],"order":[0,0],"paint":{"kind":"group"}}}));
        for (index, piece) in pieces.iter().enumerate() {
            let key = offset + 1 + index;
            ops.push(json!({"op":"put","layer":{"id":key,"parent":parent,"order":[0,key],"rect":piece.rect,"opacity":piece.opacity,"paint":piece.paint,"source_crop":piece.crop}}));
        }
        Ok(pieces.len())
    }
    pub fn replace_page(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        previous: &mut Self,
    ) -> Result<()> {
        previous.finish(id, h)?;
        self.restore_resources(id, h)?;
        self.shown = previous.shown;
        self.present(id, h)
    }
    fn present(&mut self, id: ClientId, h: &mut dyn HostServices) -> Result<()> {
        let mut ops = vec![];
        if let Some(count) = self.pan.take() {
            for i in (0..=count).rev() {
                ops.push(json!({"op":"remove","id":6000+i}))
            }
        }
        if let Some(count) = self.pending.take() {
            ops.push(json!({"op":"end_crossfade","id":3000}));
            for i in (0..=count).rev() {
                ops.push(json!({"op":"remove","id":4000+i}))
            }
        }
        let count = self.layers(&mut ops, false)?;
        for i in count..self.shown {
            ops.push(json!({"op":"remove","id":i+1}));
        }
        h.submit_engine(id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        self.shown = count;
        Ok(())
    }
    pub fn finish(&mut self, id: ClientId, h: &mut dyn HostServices) -> Result<()> {
        if self.shaking {
            h.submit_engine(
                id,
                1,
                &serde_json::to_vec(
                    &json!({"layers":[{"op":"set_rect","id":3000,"rect":[0,0,640,480]}]}),
                )?,
            )?;
            self.shaking = false;
        }
        if self.pending.is_some() || self.pan.is_some() {
            self.present(id, h)?
        }
        Ok(())
    }
    fn transition(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        duration: i32,
        rule: Option<Value>,
    ) -> Result<Option<VmYield>> {
        ensure!(
            duration <= 600_000,
            "Ikura transition duration exceeds limit"
        );
        if duration <= 0 || self.shown == 0 {
            self.present(id, h)?;
        } else {
            let mut ops = vec![];
            self.pending = Some(self.layers(&mut ops, true)?);
            ops.push(json!({"op":"begin_crossfade","id":3000,"source":4000,"duration_ms":duration,"rule":rule}));
            h.submit_engine(id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        Ok((duration > 0).then(|| VmYield::WaitUntil(h.now_ms().saturating_add(duration as u64))))
    }
    pub fn execute(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        vm: &mut Machine,
        op: u8,
        a: &mut Args<'_>,
    ) -> Result<Option<VmYield>> {
        match op {
            0x50 => {
                let slot = vm.value(a)?;
                let w = vm.value(a)?;
                let h = vm.value(a)?;
                bounds([0, 0, w, h])?;
                *self.page(slot)? = Page {
                    size: [w, h],
                    pieces: Vec::new(),
                };
            }
            0x51 => {
                let x = vm.value(a)?;
                let y = vm.value(a)?;
                self.front = vm.value(a)?;
                ensure!(
                    x == 0 && y == 0 && self.front == 0,
                    "unsupported display page origin"
                );
            }
            0x52 => self.present(id, h)?,
            0x53 => {
                let slot = vm.value(a)?;
                let color = color(a)?;
                let page = self.page(slot)?;
                page.pieces = vec![Piece {
                    rect: [0, 0, page.size[0], page.size[1]],
                    paint: json!({"kind":"solid","color":color}),
                    crop: None,
                    opacity: 255,
                }];
                if slot == 0 {
                    self.present(id, h)?;
                }
            }
            0x54 => {
                let duration = vm.value(a)?;
                let slot = vm.value(a)?;
                let c = color(a)?;
                let solid = Piece {
                    rect: [0, 0, 640, 480],
                    paint: json!({"kind":"solid","color":c}),
                    crop: None,
                    opacity: 255,
                };
                if slot < 0 {
                    self.page(0)?.pieces = vec![solid];
                } else {
                    let target = self
                        .pages
                        .get(&(slot % 128))
                        .context("undefined fade page")?
                        .pieces
                        .clone();
                    self.page(0)?.pieces = vec![solid];
                    self.present(id, h)?;
                    self.page(0)?.pieces = target;
                }
                return self.transition(id, h, duration, None);
            }
            0x55 => {
                let duration = vm.value(a)?;
                let c = color(a)?;
                let mode = a.byte()?;
                ensure!(mode <= 1, "unsupported Ikura fade mode {mode}");
                let page = self.page(0)?;
                page.pieces = vec![Piece {
                    rect: [0, 0, 640, 480],
                    paint: json!({"kind":"solid","color":c}),
                    crop: None,
                    opacity: 255,
                }];
                return self.transition(id, h, duration, None);
            }
            0x56 => {
                let slot = vm.value(a)?;
                let asset = graphic(vm, &a.name()?);
                let [w, height] = size(id, h, &asset)?;
                bounds([0, 0, w, height])?;
                self.page(slot)?.pieces = vec![Piece {
                    rect: [0, 0, w, height],
                    paint: json!({"kind":"image","asset":asset}),
                    crop: None,
                    opacity: 255,
                }];
                if slot == 0 {
                    self.present(id, h)?;
                }
            }
            0x57 => {
                let effect = a.byte()?;
                let src = vm.value(a)?;
                let area = rect(vm, a)?;
                let parameter = vm.value(a)?;
                let x = vm.value(a)?;
                let y = vm.value(a)?;
                bounds(area)?;
                bounds([x, y, area[2], area[3]])?;
                // The dispatch at 00431CD8 splits page copies (sixth
                // value is the destination) from timed screen effects.
                let timed = matches!(effect,2..=19|24..=29);
                let dst = if timed { 0 } else { parameter };
                let alpha = match effect {
                    0..=14 | 19 | 22..=27 => 255,
                    15..=18 | 28..=29 => {
                        for _ in 0..if effect >= 28 { 4 } else { 2 } {
                            vm.value(a)?;
                        }
                        255
                    }
                    20 | 21 => vm.value(a)?.clamp(0, 255) as u8,
                    _ => bail!("unsupported ISF blit mode {effect}"),
                };
                if alpha == 0 {
                    return Ok(None);
                }
                self.blit(src, dst, area, [x, y], alpha)?;
                if dst == 0 {
                    return self.transition(id, h, if timed { parameter } else { 0 }, None);
                }
            }
            0x58 => {
                let slot = vm.value(a)?;
                let rgb = color(a)?;
                let mode = a.byte()?;
                let slot = slot % 128;
                let rect = rect(vm, a)?;
                bounds(rect)?;
                let p = self.page(slot)?;
                ensure!(p.pieces.len() < 1024, "page full");
                if mode != 0 {
                    let [x, y, w, height] = rect;
                    let l = x.max(0);
                    let t = y.max(0);
                    let rw = (x + w).min(p.size[0]) - l;
                    let rh = (y + height).min(p.size[1]) - t;
                    if rw <= 0 || rh <= 0 {
                        return Ok(None);
                    }
                    ensure!(
                        p.size.iter().all(|n| (1..=8192).contains(n))
                            && i64::from(rw) * i64::from(rh) * 4 <= PATCH_LIMIT as i64,
                        "XOR page bounds"
                    );
                    self.invert = Some(Invert {
                        slot,
                        color: rgb,
                        rect: [l, t, rw, rh],
                        shot: None,
                        job: None,
                    });
                    return Ok(Some(VmYield::BudgetExhausted));
                }
                p.pieces.push(Piece {
                    rect,
                    crop: None,
                    opacity: 255,
                    paint: json!({"kind":"solid","color":rgb}),
                });
                if slot == 0 {
                    self.present(id, h)?;
                }
            }
            0x59 => {
                let height = vm.value(a)?;
                if height > 0 {
                    self.letters = height;
                }
            }
            0x5a => self.style = a.byte()? & 3,
            0x5b => {
                let slot = vm.value(a)?;
                let x = vm.value(a)?;
                let y = vm.value(a)?;
                let mut glyphs = Vec::new();
                let size = if self.letters == 0 { 16 } else { self.letters };
                ensure!(size <= 512, "invalid page glyph height");
                while !a.0.is_empty() {
                    let text = match a.byte()? {
                        0 => break,
                        1 => {
                            self.ink = Some(color(a)?);
                            continue;
                        }
                        10 => {
                            let v = vm.get(a.word()?);
                            let _style = a.byte()?;
                            let width = usize::from(a.byte()?).min(16);
                            format!("{v:width$}")
                        }
                        255 => windows::run(a)?,
                        k => bail!("unknown page text control {k:#x}"),
                    };
                    for c in text.chars() {
                        ensure!(glyphs.len() < 1024, "page text too long");
                        let at = glyphs.len() as i32 * size;
                        let rgb = self.ink.unwrap_or([255; 4]);
                        glyphs.push(json!({"character":c,"color":rgb,"baseline":[at,size],"style":{"bold":self.style&1!=0,"italic":self.style&2!=0}}));
                    }
                }
                if !glyphs.is_empty() {
                    let rect = [x, y, glyphs.len() as i32 * size, size + 2];
                    bounds(rect)?;
                    let p = self.page(slot)?;
                    ensure!(p.pieces.len() < 1024, "page full");
                    p.pieces.push(Piece{rect,crop:None,opacity:255,paint:json!({"kind":"glyph_run","font":"default","size":size,"glyphs":glyphs})});
                    if slot == 0 {
                        self.present(id, h)?;
                    }
                }
            }
            0x60 => {
                let mode = vm.value(a)?;
                let src = vm.value(a)?;
                let duration = vm.value(a)?;
                let _direction = vm.value(a)?;
                let softness = vm.value(a)?;
                let name = a.name()?.to_ascii_uppercase();
                ensure!(
                    (0..=1).contains(&mode),
                    "unsupported rule transition {mode}"
                );
                self.blit(src, 0, [0, 0, 640, 480], [0, 0], 255)?;
                let rule = json!({"asset":vm.asset("data",&name),"vague":softness.clamp(0,4096)});
                return self.transition(id, h, duration, Some(rule));
            }
            0x61 => {
                let mode = a.byte()?;
                ensure!(mode <= 1, "invalid stretch mode {mode}");
                let src = vm.value(a)? % 128;
                let from = rect(vm, a)?;
                let dst = vm.value(a)? % 128;
                let to = rect(vm, a)?;
                bounds(from)?;
                bounds(to)?;
                self.stretch(src, dst, from, to, 255, mode == 0)?;
                if dst == 0 {
                    self.present(id, h)?;
                }
            }
            0x62 => {
                // 0043D200 limits each end of the camera motion to
                // [map origin, map extent - viewport extent].
                let mode = a.byte()?;
                let page = vm.value(a)?;
                let area = rect(vm, a)?;
                let viewport = rect(vm, a)?;
                let [x0, y0, x1, y1] = rect(vm, a)?;
                let duration = u64::from(vm.value(a)? as u16).max(1);
                ensure!(
                    mode == 1 && viewport == [0, 0, 640, 480],
                    "unsupported scroll mode {mode} or viewport {viewport:?}"
                );
                bounds(area)?;
                let source = self.pages.get(&page).context("missing scroll source")?;
                let [x, y, w, hgt] = area;
                let xmax = (x + w).min(source.size[0]) - 640;
                let ymax = (y + hgt).min(source.size[1]) - 480;
                let x = x.max(0);
                let y = y.max(0);
                if x >= xmax && y >= ymax {
                    return Ok(None);
                }
                let x0 = x0.clamp(x, xmax.max(x));
                let x1 = x1.clamp(x, xmax.max(x));
                let y0 = y0.clamp(y, ymax.max(y));
                let y1 = y1.clamp(y, ymax.max(y));
                let mut ops = vec![
                    json!({"op":"put","layer":{"id":6000,"order":[10,0],"rect":[-x0,-y0,source.size[0],source.size[1]],"paint":{"kind":"group"}}}),
                ];
                for (i, piece) in source.pieces.iter().enumerate() {
                    ops.push(json!({"op":"put","layer":{"id":6001+i,"parent":6000,"order":[0,i],"rect":piece.rect,"paint":piece.paint,"opacity":piece.opacity,"source_crop":piece.crop}}))
                }
                for (prop, from, to) in [("x", -x0, -x1), ("y", -y0, -y1)] {
                    ops.push(json!({"op":"begin_motion","id":6000,"track":{"property":prop,"duration":duration,"from":from,"to":to}}));
                }
                self.pan = Some(source.pieces.len());
                self.blit(page, 0, [x1, y1, 640, 480], [0, 0], 255)?;
                h.submit_engine(id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
                return Ok(Some(VmYield::WaitUntil(
                    h.now_ms().saturating_add(duration),
                )));
            }
            0x63 => {
                let cycles = a.word()?;
                let dx = i32::from(a.byte()?);
                let dy = i32::from(a.byte()?);
                let duration = vm.value(a)?;
                if cycles > 0 && duration > 0 && (dx != 0 || dy != 0) {
                    ensure!(duration <= 600_000, "invalid shake duration");
                    if self.shown == 0 {
                        self.present(id, h)?;
                    }
                    let pass = (duration / i32::from(cycles)).max(1);
                    let layers:Vec<Value>=[("x",dx),("y",dy)].into_iter().map(|(axis,amplitude)|json!({
                        "op":"begin_motion","id":3000,"track":{"property":axis,"from":-amplitude,
                        "to":amplitude,"duration":pass,"repeat":cycles-1}
                    })).collect();
                    h.submit_engine(id, 1, &serde_json::to_vec(&json!({"layers":layers}))?)?;
                    self.shaking = true;
                    return Ok(Some(VmYield::WaitUntil(
                        h.now_ms().saturating_add(duration as u64),
                    )));
                }
            }
            _ => bail!("unsupported drawing command {op:#x}"),
        }
        Ok(None)
    }
    fn blit(&mut self, src: i32, dst: i32, area: [i32; 4], at: [i32; 2], alpha: u8) -> Result<()> {
        self.stretch(
            src,
            dst,
            area,
            [at[0], at[1], area[2], area[3]],
            alpha,
            true,
        )
    }
    fn stretch(
        &mut self,
        src: i32,
        dst: i32,
        area: [i32; 4],
        at: [i32; 4],
        alpha: u8,
        replace: bool,
    ) -> Result<()> {
        let input = self.pages.get(&src).context("undefined source page")?;
        let mut pieces = Vec::new();
        for p in &input.pieces {
            let [px, py, pw, ph] = p.rect;
            let [sx, sy, w, h] = area;
            let [cx, cy, cw, ch] = p.crop.unwrap_or([0, 0, pw, ph]);
            let left = (px + cx).max(sx);
            let top = (py + cy).max(sy);
            let right = (px + cx + cw).min(sx + w);
            let bottom = (py + cy + ch).min(sy + h);
            if left >= right || top >= bottom {
                continue;
            }
            let scale = |v: i32, i: usize| -> Result<i32> {
                let a = i64::from(v) - i64::from(area[i]);
                Ok(i32::try_from(
                    a * i64::from(at[i + 2]) / i64::from(area[i + 2]) + i64::from(at[i]),
                )?)
            };
            let x = scale(px, 0)?;
            let y = scale(py, 1)?;
            let rect = [
                x,
                y,
                scale(px + pw, 0)?.saturating_sub(x),
                scale(py + ph, 1)?.saturating_sub(y),
            ];
            let (left, top, right, bottom) = (
                scale(left, 0)?,
                scale(top, 1)?,
                scale(right, 0)?,
                scale(bottom, 1)?,
            );
            if right <= left || bottom <= top {
                continue;
            }

            bounds(rect)?;
            pieces.push(Piece {
                rect,
                paint: p.paint.clone(),
                opacity: ((u16::from(p.opacity) * u16::from(alpha) + 127) / 255) as u8,
                crop: Some([left - x, top - y, right - left, bottom - top]),
            });
        }
        let page = self.page(dst)?;
        if alpha == 255 && replace {
            page.pieces.retain(|p| {
                let [x, y, w, h] = p.rect;
                let [u, v, cw, ch] = p.crop.unwrap_or([0, 0, w, h]);
                x + u < at[0]
                    || y + v < at[1]
                    || x + u + cw > at[0] + at[2]
                    || y + v + ch > at[1] + at[3]
            });
        }
        ensure!(
            page.pieces.len() + pieces.len() <= 1024,
            "Ikura page layer budget exceeded"
        );
        page.pieces.extend(pieces);
        Ok(())
    }
}

// The nonzero branch at 0043CAB8 reaches PATINVERT (0040513D).
// Keep a logical request across restore. The detached capture and CPU job
// belong to this player and can always be restarted from the frozen page.
#[derive(Serialize, Deserialize)]
struct Invert {
    slot: i32,
    color: [u8; 4],
    rect: [i32; 4],
    #[serde(skip)]
    shot: Option<crysirror_core::image_processing::ImageJob>,
    #[serde(skip)]
    job: Option<Task<Patch>>,
}
#[derive(Serialize, Deserialize)]
struct Patch {
    size: [u32; 2],
    pixels: Vec<u8>,
}
const PATCH_ID: u32 = 0x495346;
const PATCH_LIMIT: usize = 4 << 20;
impl Drawing {
    pub fn inverting(&self) -> bool {
        self.invert.is_some()
    }
    pub fn visit(&self, f: &mut dyn FnMut(&str)) {
        for path in self.uploads.keys() {
            f(path)
        }
    }
    pub fn restore_resources(
        &self,
        id: ClientId,
        h: &mut dyn HostServices,
    ) -> crysirror_core::Result<()> {
        for (path, patch) in &self.uploads {
            let [w, height] = patch.size;
            if h.upload_rgba(id, PATCH_ID, w, height, &patch.pixels)?
                .relative()
                != path
            {
                return Err(Error::CorruptSnapshot);
            }
        }
        Ok(())
    }
    pub fn checked(&self) -> bool {
        self.uploads.len() <= 128
            && self.uploads.values().map(|v| v.pixels.len()).sum::<usize>() <= PATCH_LIMIT
            && self.uploads.iter().all(|(p, v)| {
                p.starts_with("__crysirror/")
                    && v.size.iter().all(|x| (1..=8192).contains(x))
                    && v.pixels.len() == (4 * v.size[0] * v.size[1]) as usize
            })
            && self.invert.as_ref().is_none_or(|v| {
                bounds(v.rect).is_ok()
                    && v.rect[0] >= 0
                    && v.rect[1] >= 0
                    && self.pages.get(&v.slot).is_some_and(|p| {
                        v.rect[0] + v.rect[2] <= p.size[0]
                            && v.rect[1] + v.rect[3] <= p.size[1]
                            && i64::from(v.rect[2]) * i64::from(v.rect[3]) * 4 <= PATCH_LIMIT as i64
                    })
            })
    }
    pub fn collect(&mut self, id: ClientId, h: &mut dyn HostServices) -> Result<()> {
        if self.uploads.is_empty() || self.pending.is_some() || self.pan.is_some() {
            return Ok(());
        }
        let stale = self
            .uploads
            .keys()
            .filter(|path| {
                !self
                    .pages
                    .values()
                    .flat_map(|p| &p.pieces)
                    .any(|p| p.paint["asset"].as_str() == Some(path.as_str()))
            })
            .cloned()
            .collect::<Vec<_>>();
        for path in stale {
            h.release_image_resource(id, &path)?;
            self.uploads.remove(&path);
        }
        Ok(())
    }
    pub fn poll_invert(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        pool: &TaskPool,
    ) -> Result<bool> {
        use crysirror_core::image_processing::ImageProcessState;
        use crysirror_image::surface::{Rect, Surface, raster_op::Op};
        self.collect(id, h)?;
        let Some(request) = self.invert.as_mut() else {
            return Ok(true);
        };
        let Invert {
            slot, color, rect, ..
        } = *request;
        let [x, y, w, height] = rect;
        if let Some(job) = &mut request.job {
            let Some(patch) = job.poll_owner()? else {
                return Ok(false);
            };
            ensure!(
                self.uploads.len() < 128
                    && self.uploads.values().map(|v| v.pixels.len()).sum::<usize>()
                        + patch.pixels.len()
                        <= PATCH_LIMIT,
                "ISF XOR image budget"
            );
            let path = h
                .upload_rgba(id, PATCH_ID, w as u32, height as u32, &patch.pixels)?
                .relative()
                .to_owned();
            self.uploads.insert(path.clone(), patch);
            let page = self.page(slot)?;
            if rect == [0, 0, page.size[0], page.size[1]] {
                page.pieces.clear();
            }
            page.pieces.push(Piece {
                rect,
                paint: json!({"kind":"image","asset":path}),
                crop: None,
                opacity: 255,
            });
            self.invert = None;
            if slot == 0 {
                self.present(id, h)?;
            }
            return Ok(false);
        }
        if let Some(shot) = &mut request.shot {
            let image = match shot.poll()? {
                ImageProcessState::Pending => return Ok(false),
                ImageProcessState::Failed(e) => bail!("ISF XOR capture: {e}"),
                ImageProcessState::Ready(im) => im,
            };
            let [sw, sh] = image.size();
            ensure!(
                image.client() == id
                    && sw <= 8192
                    && sh <= 8192
                    && self.pages[&slot].size == [sw as i32, sh as i32],
                "invalid XOR capture"
            );
            request.shot = None;
            request.job = Some(pool.spawn(move |cancel| {
                cancel.check()?;
                let source = Surface {
                    width: sw as i32,
                    height: sh as i32,
                    rgba: image.rgba().to_vec(),
                };
                let mut dst = source.crop(Rect::new(x, y, w, height));
                cancel.check()?;
                dst.raster_op_rgb([x, y], rect, [1, 1], &color, Op::Xor)?;
                cancel.check()?;
                Ok(Patch {
                    size: [w as u32, height as u32],
                    pixels: dst.rgba,
                })
            })?);
        } else {
            let (size, ops) = self.capture_page(slot, true)?;
            self.invert.as_mut().unwrap().shot =
                Some(h.begin_detached_layers_image(id, size, [i32::MAX; 2], &ops)?);
        }
        Ok(false)
    }
}
