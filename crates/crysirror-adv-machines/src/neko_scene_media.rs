// SPDX-License-Identifier: MPL-2.0
//! Scene-manager labels and movies are indexed independently of the FLOW
//! interpreter and of the host decoder IDs. Neither is a dialogue line.
use super::*;
use crysirror_core::service::{HostServices, MediaPhase, MediaRequest};

#[cfg(test)]
#[path = "neko_scene_media_tests.rs"]
mod tests;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Media {
    labels: BTreeMap<i32, Label>,
    #[serde(skip)]
    movies: BTreeMap<i32, Movie>,
    #[serde(skip)]
    retired: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
struct Label {
    text: String,
    size: i32,
    anchor: i32,
    color: [u8; 3],
    shadow: Option<[u8; 3]>,
    // An older snapshot with shadow but no style used mode 1.
    #[serde(default)]
    style: u8,
}

// er_lucifer.exe: 4E0A32 -> 462660 -> 4E6C1D -> 4E9A2B ->
// 5AA4A7 -> 50B868 -> 5BBB17. The jump table at 5BBCDB selects
// complete bitmap recipes, not a radius. Each pushes (y,x) before
// 4D035D, secondary ink first and primary ink last. The bitmap size
// is what the texture allocator (+9C) receives, not +90/+94 metadata.
// Negative offsets and overhangs are clipped by that local target.
struct Raster {
    extra: [i32; 2],
    passes: &'static [[i32; 2]],
}
const fn raster(extra: [i32; 2], passes: &'static [[i32; 2]]) -> Raster {
    Raster { extra, passes }
}
const RASTERS: [Raster; 13] = [
    raster([0, 0], &[[0, 0]]),
    raster([2, 2], &[[2, 2], [0, 0]]), // 5BC5DA, default displacement 50B7C5
    raster([2, 2], &[[0, 1], [1, 0], [1, 2], [2, 1], [1, 1]]), // 5BC783
    raster([1, 2], &[[-1, 1], [0, 0], [0, 2], [1, 1], [0, 1]]), // 5BC913
    raster([-1, 2], &[[1, 1], [2, 0], [2, 2], [3, 1], [2, 1]]), // 5BCA9D
    raster([2, 1], &[[0, 0], [1, -1], [1, 1], [2, 0], [1, 0]]), // 5BCC29
    raster([2, 1], &[[0, 1], [1, 0], [1, 2], [2, 1], [1, 1]]), // 5BCDB3
    raster([-1, 2], &[[-1, 1], [0, 0], [0, 2], [1, 1], [0, 1]]), // 5BCF41
    raster([2, 0], &[[0, 0], [1, -1], [1, 1], [2, 0], [1, 0]]), // 5BD0CB
    raster([5, 5], &[[0, 1], [1, 0], [1, 2], [2, 1], [3, 3], [1, 1]]), // 5BD254
    raster([0, 5], &[[0, 0], [0, 2], [1, 1], [0, 3], [3, 3], [0, 1]]), // 5BD3FD
    raster([1, 5], &[[0, 1], [0, 0], [0, 2], [1, 3], [1, 1]]), // 5BD5A1
    raster([0, 5], &[[0, 0], [0, 2], [0, 3], [0, 1]]), // 5BD72B
];

impl Label {
    fn raster(&self) -> &Raster {
        &RASTERS[usize::from(self.style.max(u8::from(self.shadow.is_some())))]
    }
    fn paint(&self, [w, h]: [i32; 2], alpha: u8) -> serde_json::Value {
        let ink = |[r, g, b]: [u8; 3], a| {
            json!({"kind":"text","font":"default",
            "text":self.text,"size":self.size,"color":[r,g,b,a]})
        };
        let Some(secondary) = self.shadow else {
            return ink(self.color, alpha);
        };
        let raster = self.raster();
        let mut layers = vec![json!({"id":0,"rect":[0,0,w,h],"paint":{"kind":"group"}})];
        for (i, &[x, y]) in raster.passes.iter().enumerate() {
            let n = i + 1;
            let rgb = if n == raster.passes.len() {
                self.color
            } else {
                secondary
            };
            layers.push(json!({"id":n,"parent":0,"order":[n,0],
                "rect":[x,y,w-raster.extra[0],h-raster.extra[1]],"paint":ink(rgb,255)}));
        }
        // Keep one retained layer per slot. Fades, scaling, removal and
        // old/new scene captures must apply to the composed bitmap.
        json!({"kind":"snapshot","size":[w,h],"layers":layers})
    }
}

struct Movie {
    decoder: u32,
    looping: bool,
    frame: Option<String>,
    visible: Option<[u32; 2]>,
}

impl Media {
    pub(super) fn valid(&self) -> bool {
        self.labels.iter().all(|(&id, l)| {
            slot(id).is_ok()
                && (l.style as usize) < RASTERS.len()
                && (l.style == 0 || l.shadow.is_some())
                && (0..=3).contains(&l.anchor)
                && (1..=256).contains(&l.size)
                && l.text.len() <= 3 * 65536
        })
    }
    pub(super) fn contains(&self, id: i32) -> bool {
        self.labels.contains_key(&id) || self.movies.contains_key(&id)
    }
    pub(super) fn forget(&mut self, id: i32) {
        self.labels.remove(&id);
        if let Some(m) = self.movies.remove(&id)
            && m.frame.is_some()
        {
            self.retired.push(m.decoder);
        }
    }
    pub(super) fn clear(&mut self) {
        self.labels.clear();
        self.retired.extend(
            std::mem::take(&mut self.movies)
                .into_values()
                .filter(|m| m.frame.is_some())
                .map(|m| m.decoder),
        );
    }
    pub(super) fn rekey(&mut self, from: i32, to: i32) {
        if let Some(l) = self.labels.remove(&from) {
            self.labels.insert(to, l);
        }
        if let Some(m) = self.movies.remove(&from) {
            self.movies.insert(to, m);
        }
    }
    fn drain(&mut self, h: &mut dyn HostServices, client: ClientId) -> Result<()> {
        while let Some(&id) = self.retired.last() {
            h.media_request(client, MediaRequest::Remove { id })?;
            self.retired.pop();
        }
        Ok(())
    }
}

pub(super) fn execute(script: &Script, node: &Node, s: &mut State) -> Result<Output> {
    let a = &node.args;
    let name = sjis(&script.bytes[node.strings[1].clone()])?;
    if node.op == 100 && name.is_empty() {
        return Ok(Output::Continue);
    }
    let id = slot(a[3])?;
    let active = a[4] == 1;
    let actions = &mut s.neko.actions;
    if node.op == 93 {
        // 4E0AC6: only 0 and 1 load new text. Other selectors branch
        // straight to the position/opacity tail on the existing object.
        if !matches!(a[4], 0 | 1) {
            if let Some(sp) = s.scene.sprites.get_mut(&id) {
                let pos = match a[0] {
                    0 => [a[1], a[2]],
                    1..=3 => position(
                        s.neko.canvas,
                        sp.size.context("unmeasured LoadText target")?,
                        a[0],
                        [a[1], a[2]],
                    )?,
                    _ => [sp.pose[0], sp.pose[1]],
                };
                let mut pose = sp.pose;
                pose[..2].copy_from_slice(&pos);
                pose[4] = 256;
                sp.animate(pose, 0)?;
                s.scene.dirty = true;
            }
            return Ok(Output::Continue);
        }
        ensure!(
            (a[14] as usize) < RASTERS.len(),
            "unsupported LoadText style {}",
            a[14]
        );
        ensure!(
            (1..=256).contains(&a[15]),
            "unsupported LoadText height {}",
            a[15]
        );
        let rgb = |i: usize| [a[i] as u8, a[i + 1] as u8, a[i + 2] as u8];
        let label = Label {
            text: name,
            size: a[15],
            anchor: if (1..=3).contains(&a[0]) { a[0] } else { 0 },
            color: rgb(7),
            shadow: (a[14] != 0).then(|| rgb(10)),
            style: a[14] as u8,
        };
        if active {
            Actions::entry_ticks(a[5], a[6], script.fps)?;
        }
        actions.forget(id);
        s.neko.fx.forget(id);
        s.scene.remove(id);
        if active {
            actions.start_entry(id, a[5], a[6], script.fps)?;
        }
        // 4E0BA1 jumps past the position setter for other anchors.
        // New sprite instances start at (0,0), 5068F1..50692E.
        let [x, y] = if (0..=3).contains(&a[0]) {
            [a[1], a[2]]
        } else {
            [0; 2]
        };
        s.scene.set_sprite(id, x, y);
        actions.media.labels.insert(id, label);
        return Ok(Output::NekoText(id));
    }
    // 4E1155 -> 4E6928 -> 4E993F -> 5A9F89. 5AA005 writes the loop
    // selector; 5AA012 rewinds on EOF only for positive selectors.
    // Both 4F7A1A and 4F7A5B first query 4F7D72. An occupied
    // non-excluded slot rejects insertion. Unlike 93 the movie loader
    // never calls 4E9E81 to remove an older object before insertion.
    if actions.uses_custom_draw(id)
        || s.scene.pictures.contains_key(&id)
        || s.scene.sprites.contains_key(&id)
    {
        s.neko.movie_slot = None;
        return Ok(Output::Continue);
    }
    actions.forget(id);
    if active {
        // 4E12BB -> 4EAE33 -> movie vtable 699EB4 +94 = 4F76E9
        // (ret 8). Movie entry effects ignore selector and duration.
        actions.start_entry(id, 0, 0, None)?;
    }
    s.neko.fx.forget(id);
    s.scene.remove(id);
    // Host IDs are capped at 1024. An ID can be reused after drain(),
    // but a ChangeSprite operation must not change its live decoder.
    let decoder = (2..1024)
        .find(|&n| actions.media.movies.values().all(|m| m.decoder != n))
        .context("Neko movie decoder limit")?;
    actions.media.movies.insert(
        id,
        Movie {
            decoder,
            looping: a[9] > 0,
            frame: None,
            visible: None,
        },
    );
    s.neko.movie_slot = Some(id);
    Ok(Output::NekoMovie(id, name))
}

fn position(canvas: [u32; 2], size: [i32; 2], anchor: i32, mut pos: [i32; 2]) -> Result<[i32; 2]> {
    // 4E0B8A..4E0C99: signed division truncates toward zero.
    if (1..=3).contains(&anchor) {
        for i in 0..2 {
            pos[i] = pos[i]
                .checked_add((canvas[i] as i32 - size[i]) / 2)
                .context("LoadText anchor overflow")?;
        }
        pos[0] = pos[0]
            .checked_add(match anchor {
                2 => -170,
                3 => 170,
                _ => 0,
            })
            .context("LoadText offset overflow")?;
    }
    Ok(pos)
}

impl ContextState {
    pub(crate) fn measure_text(
        &mut self,
        h: &dyn HostServices,
        id: i32,
        scene: &mut Scene,
    ) -> Result<()> {
        let label = self
            .actions
            .media
            .labels
            .get(&id)
            .context("missing Neko label")?;
        // 47C939 measures the string before anchoring. Use the host's
        // actual fallback font for both metrics and rendering; the Windows
        // MS PMincho / PGothic / Gothic faces are not bundled.
        let (mut width, mut height) = (0f32, 0f32);
        for line in label.text.split('\n') {
            let (mut w, mut line_height) = (0f32, label.size as f32);
            for c in line.chars() {
                let m = h.font_metrics("default", label.size as f32, c)?;
                w += m.advance;
                line_height = line_height.max(m.ascent - m.descent);
            }
            width = width.max(w);
            height += line_height;
        }
        let [dx, dy] = label.raster().extra;
        let size = [
            (width.ceil() as i32).max(1).saturating_add(dx),
            (height.ceil() as i32).max(1).saturating_add(dy),
        ];
        let limit = if label.shadow.is_some() { 8192 } else { 16384 };
        ensure!(
            size.iter().all(|n| (1..=limit).contains(n)),
            "invalid LoadText surface"
        );
        let sp = scene
            .sprites
            .get_mut(&id)
            .context("missing Neko label transform")?;
        let mut pose = sp.pose;
        let pos = position(self.canvas, size, label.anchor, [pose[0], pose[1]])?;
        pose[..2].copy_from_slice(&pos);
        sp.animate(pose, 0)?;
        sp.size = Some(size);
        scene.dirty = true;
        Ok(())
    }

    pub(crate) fn begin_movie(
        &mut self,
        h: &mut dyn HostServices,
        client: ClientId,
        id: i32,
        asset: String,
    ) -> Result<()> {
        let media = &mut self.actions.media;
        media.drain(h, client)?;
        let m = media.movies.get_mut(&id).context("missing Neko movie")?;
        ensure!(m.frame.is_none(), "Neko movie already playing");
        let path = h.media_request(
            client,
            MediaRequest::Play {
                id: m.decoder,
                asset,
                looping: m.looping,
                audio: true,
                gain: 1.,
            },
        )?;
        m.frame = Some(path.relative().to_owned());
        Ok(())
    }
    pub(crate) fn poll_movies(
        &mut self,
        h: &mut dyn HostServices,
        client: ClientId,
        scene: &mut Scene,
    ) -> Result<()> {
        let media = &mut self.actions.media;
        let mut ended = Vec::new();
        for (&id, m) in &mut media.movies {
            if m.frame.is_none() {
                continue;
            }
            let info = h.media_info(client, m.decoder)?;
            match info.phase {
                MediaPhase::Loading => continue,
                MediaPhase::Failed => anyhow::bail!("Neko movie decode failed on layer {id}"),
                MediaPhase::Ended | MediaPhase::Stopped => ended.push(id),
                MediaPhase::Playing => {
                    if info.published_frames > 0
                        && let Some(size) = info.size
                        && m.visible != Some(size)
                    {
                        ensure!(
                            size.iter().all(|&n| (1..=16384).contains(&n)),
                            "invalid Neko movie dimensions"
                        );
                        m.visible = Some(size);
                        scene.dirty = true;
                    }
                }
            }
        }
        for id in ended {
            media.forget(id);
            scene.dirty = true;
        }
        media.drain(h, client)
    }
    pub(crate) fn movies_busy(&self) -> bool {
        !self.actions.media.movies.is_empty() || !self.actions.media.retired.is_empty()
    }
    pub(crate) fn retire_movies(&mut self, out: &mut Vec<u32>) {
        let media = &mut self.actions.media;
        out.append(&mut media.retired);
        out.extend(
            std::mem::take(&mut media.movies)
                .into_values()
                .filter(|m| m.frame.is_some())
                .map(|m| m.decoder),
        );
    }
    // 4F7A5B inserts into +50, captured at 4FA3A6 before 4FA490
    // adds +6C for the new scene. Never edit the host's submitted set.
    pub(crate) fn media_transition(
        &mut self,
        scene: &mut Scene,
        kind: i32,
        ms: u32,
        shown: &Layers,
    ) {
        if ms != 0 {
            self.fx.freeze_aura(shown);
        }
        if ms == 0 || !self.actions.has_active() {
            scene.neko_transition(kind, ms, shown);
        } else {
            let mut outgoing: Layers = shown
                .range(100001..=165537)
                .map(|(&key, layer)| (key, layer.clone()))
                .collect();
            // 101 with immediate removal unlinks the previous object,
            // not a later active insertion using the same slot.
            for key in std::mem::take(&mut scene.neko_removed_before_capture) {
                outgoing.remove(&key);
            }
            self.actions.apply_active(scene, &mut outgoing, self.canvas);
            self.compose_media(scene, &mut outgoing, self.canvas, true, false);
            scene.neko_transition(kind, ms, &outgoing);
        }
        self.actions.release_active();
    }
    pub(crate) fn draw_media(&self, scene: &Scene, layers: &mut Layers, canvas: [u32; 2]) {
        self.actions
            .entries
            .draw_scene(scene, layers, &self.actions.media);
        let Some(behind) = scene.neko_incoming_behind() else {
            return;
        };
        self.actions
            .draw_sheets(scene, layers, if behind { 400002 } else { 100002 });
        self.compose_media(scene, layers, canvas, false, behind);
    }
    fn compose_media(
        &self,
        scene: &Scene,
        layers: &mut Layers,
        canvas: [u32; 2],
        active_only: bool,
        behind: bool,
    ) {
        let key_order = |id: i32| {
            let key = 100002 + id as u32;
            if behind {
                (key + 300000, id - 100000)
            } else {
                (key, id)
            }
        };
        for (&id, l) in &self.actions.media.labels {
            if active_only && !self.actions.active(id) {
                continue;
            }
            let Some(sp) = scene.sprites.get(&id) else {
                continue;
            };
            let Some([w, h]) = sp.size else { continue };
            let [mut x, mut y, sx, sy, alpha] = sp.pose;
            if scene.shake_targets.is_empty() || scene.shake_targets.contains(&id) {
                x += scene.image_offset[0];
                y += scene.image_offset[1];
            }
            let alpha = self.actions.entry_alpha(id, alpha.clamp(0, 255) as u8);
            let (key, order) = key_order(id);
            let rect = [x, y, (w * sx / 1000).max(1), (h * sy / 1000).max(1)];
            let mut paint = l.paint([w, h], alpha);
            let opacity = if l.shadow.is_some() {
                alpha
            } else {
                paint["size"] = json!((l.size * sy / 1000).clamp(1, 256));
                255
            };
            layers.insert(
                key,
                json!({"id":key,"order":[order,1],"rect":rect,"opacity":opacity,"paint":paint}),
            );
        }
        for (&id, m) in &self.actions.media.movies {
            if active_only && !self.actions.active(id) {
                continue;
            }
            let (Some(asset), Some([w, h])) = (&m.frame, m.visible) else {
                continue;
            };
            // 5AA127 scales both axes by the canvas/decoder width ratio.
            let height = (canvas[0] as u64 * h as u64 / w as u64).max(1);
            let (key, order) = key_order(id);
            layers.insert(key,json!({"id":key,"order":[order,100002+id],"rect":[0,0,canvas[0],height],"paint":{"kind":"image","asset":asset,"tint":[255,255,255,255]}}));
        }
    }
}
