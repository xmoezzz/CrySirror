// SPDX-License-Identifier: MPL-2.0
//! ADVScript2 nodes carry IDs, not physical successor indices.
use super::*;
#[path = "neko_scene_actions.rs"]
mod actions;
#[path = "neko_device.rs"]
mod device;
#[path = "neko_flow.rs"]
mod flow;
#[path = "neko_fx.rs"]
mod fx;
#[path = "neko_panel.rs"]
mod panel;
#[cfg(test)]
#[path = "neko_scene_tests.rs"]
mod scene_tests;
#[path = "neko_slider.rs"]
mod slider;
use actions::is_bust_slot;
#[path = "neko_sand.rs"]
mod sand;
#[path = "neko_shake.rs"]
mod shake;
use crate::player::{Output, State};
pub(crate) use sand::Sand;
use std::collections::BTreeMap;

struct Node {
    op: u32,
    next: u32,
    alternate: u32,
    // All sixteen branch IDs, starting at byte 148 in the fixed record.
    branches_at: usize,
    strings: [std::ops::Range<usize>; 6],
    args: [i32; 32],
}
pub(crate) struct Script {
    bytes: Vec<u8>,
    nodes: BTreeMap<u32, Node>,
    pub first: u32,
    weather_base: Option<i32>,
    fps: Option<u32>,
    macros: flow::Macros,
    para: fx::Sequences,
    anime2: actions::AnimeCatalog,
    native_route: Option<flow::Route>,
}
impl Script {
    pub(crate) fn records_music(&self) -> bool {
        self.weather_base == Some(101)
    }

    pub fn load(
        bytes: Vec<u8>,
        fs: &dyn ClientStorage,
        macro_path: Option<&str>,
        init_path: Option<&str>,
        cache: &std::sync::OnceLock<Option<i32>>,
        entry: &str,
        roots: &[String],
    ) -> Result<Self> {
        let mut script = Self::new(bytes)?;
        if let Some(path) = macro_path {
            script.macros = flow::Macros::parse(&read(fs, path)?)?;
        }
        if script
            .nodes
            .values()
            .any(|n| matches!(n.op, 9..=12 | 16 | 18 | 48 | 50 | 51 | 71 | 74 | 75 | 81 | 83..=88))
        {
            script.weather_base = *cache.get_or_init(|| {
                let mut found = None;
                for name in fs.list(Mount::Asset, "").ok()? {
                    if !name.to_ascii_lowercase().ends_with(".exe") {
                        continue;
                    }
                    let Ok(b) = read(fs, &name) else { continue };
                    if let Some(id) = weather_slots(&b) {
                        if found.is_some_and(|x| x != id) {
                            return None;
                        }
                        found = Some(id);
                    }
                }
                found
            });
        }
        if script
            .nodes
            .values()
            .any(|n| matches!(n.op, 9 | 16 | 23 | 50 | 88 | 93 | 120 | 130 | 132))
            && let Some(path) = init_path
        {
            script.fps = Self::fps_setting(&read(fs, path)?);
        }
        if script.weather_base == Some(101)
            || cache.get() == Some(&Some(101))
            || (cache.get().is_none() && entry.to_ascii_lowercase().contains("scr/"))
        {
            script.native_route = flow::Route::read(fs, entry)?;
        }
        script.para = fx::Sequences::load(
            fs,
            script
                .nodes
                .values()
                .any(|n| matches!(n.op, 117 | 118 | 121 | 139)),
            script.nodes.values().any(|n| n.op == 139),
        )?;
        script.load_anime2(fs, roots);
        Ok(script)
    }

    // Reader 41747e stores the configured FPS at +1676c. The INI is
    // CP932, with ASCII field names and values separated by whitespace.
    fn fps_setting(bytes: &[u8]) -> Option<u32> {
        bytes.split(|&b| b == b'\n').find_map(|line| {
            let mut items = line
                .split(u8::is_ascii_whitespace)
                .filter(|s| !s.is_empty());
            if !items.next()?.eq_ignore_ascii_case(b"FPS") {
                return None;
            }
            std::str::from_utf8(items.next()?)
                .ok()?
                .parse::<u32>()
                .ok()
                .filter(|v| *v > 0)
        })
    }

    pub fn new(bytes: Vec<u8>) -> Result<Self> {
        ensure!(bytes.starts_with(NEKO_HEADER), "not ADVScript2");
        let count = word(&bytes, NEKO_HEADER.len())? as usize;
        let mut p = NEKO_HEADER.len() + 4;
        ensure!(
            count > 0 && count <= (bytes.len() - p) / (212 + 33 * 4),
            "invalid node count"
        );
        let first = word(&bytes, p)?;
        let mut nodes = BTreeMap::new();
        for _ in 0..count {
            let id = word(&bytes, p)?;
            let op = word(&bytes, p + 12)?;
            let next = word(&bytes, p + 144)?;
            let branches_at = p + 148;
            let alternate = word(&bytes, branches_at)?;
            let mut args = [0i32; 32];
            for (i, v) in args.iter_mut().enumerate() {
                *v = word(&bytes, p + 16 + i * 4)? as i32;
            }
            p += 212;
            let mut strings = std::array::from_fn(|_| 0..0);
            for i in 0..33 {
                let len = word(&bytes, p)? as usize;
                p += 4;
                ensure!(len <= bytes.len() - p, "truncated node {id} string {i}");
                if let Some(dst) = strings.get_mut(i) {
                    *dst = p..p + len;
                }
                p += len;
            }
            ensure!(
                nodes
                    .insert(
                        id,
                        Node {
                            op,
                            next,
                            alternate,
                            branches_at,
                            strings,
                            args
                        }
                    )
                    .is_none(),
                "duplicate node {id}"
            );
        }
        ensure!(p == bytes.len(), "unrecognized ADVScript2 trailer");
        Ok(Self {
            bytes,
            nodes,
            first,
            weather_base: None,
            fps: None,
            macros: Default::default(),
            para: Default::default(),
            anime2: Default::default(),
            native_route: None,
        })
    }
    pub fn step(&self, s: &mut State) -> Result<Output> {
        if s.neko.actions.waiting() {
            return Ok(Output::Frame);
        }
        let Some(node) = self.nodes.get(&s.pc) else {
            if let Some((script, pc)) = s.neko.stack.pop() {
                s.neko.script = script;
                s.pc = pc;
                return Ok(Output::Switch);
            }
            if !s.neko.flow
                && let Some(route) = &self.native_route
            {
                return route.finish(s);
            }
            s.halted = true;
            return Ok(Output::Continue);
        };
        let a = node.args;
        let text = |i: usize| sjis(&self.bytes[node.strings[i].clone()]);
        let id = s.pc;
        s.pc = node.next;
        match node.op {
            // Slots 0 and 1 share CTransComment in the scene translator.
            // Neither transfers to another script. The flow table is distinct.
            // The two scene vtables share the comment handler for these
            // entries (2007 4AA4A0, 2017 4E042C), including the entries
            // named MultiPlayBGM, MultiPlaySE and BeginFog.
            0 | 1 | 7 | 8 | 46 | 47 | 80 if !s.neko.flow => {
                s.neko.debug = text(0)?;
            }
            0 => ensure!(id == self.first, "misplaced ADVScript2 entry marker"),
            // The same record type is used for a labelled edge when
            // there is no file operand. Flow calls have a successor to
            // resume at, unlike the tail transfer to the next flow.
            // The 2017 flow factory (45E720) maps 1 and 42 to CTalk.
            // Scene opcode 42 stops a voice and must never intercept this.
            1 | 31 | 42 if s.neko.flow => {
                let name = text(1)?;
                if !name.is_empty() {
                    if node.op != 31 {
                        ensure!(s.neko.stack.len() < 64, "Neko script nesting limit");
                        s.neko.stack.push((s.neko.script.clone(), node.next));
                    }
                    s.neko.script = Some(name.replace('\\', "/"));
                    s.pc = 0;
                    return Ok(Output::EnterScript);
                }
            }
            2 | 3 | 20 | 22 | 30 | 40 | 41 if s.neko.flow => return self.flow_step(id, node, s),
            4..=8 | 21 if s.neko.flow => self.macros.execute(node, s)?,
            43 if s.neko.flow => {
                s.neko.debug = text(0)?;
            }
            op if s.neko.flow => {
                anyhow::bail!("unsupported ADVScript2 flow opcode {op:#x} at node {id}")
            }
            // 4AA590 / 4DE2A5: common node bookkeeping, then return 1
            // (frame boundary), with no balloon or dialogue rendering.
            6 => return Ok(Output::Frame),
            // CTransIsPlayView, 4ABA00 / 4E05B9. The replay instance
            // takes the first alternate edge, the story instance falls through.
            60 => {
                if s.neko.play_view {
                    s.pc = node.alternate;
                }
            }
            // 2017 4E0612 uses +5016c in the scenario object. The same
            // bank starts at +4b344 (45E36A, 46FD98), i.e. slot 5002.
            61 => {
                ensure!(
                    (0..4998).contains(&a[0]),
                    "invalid Neko route index {}",
                    a[0]
                );
                let branch = s.neko.flags.scenario(5002 + a[0] as u32);
                ensure!(
                    (0..16).contains(&branch),
                    "invalid Neko route branch {branch}"
                );
                s.pc = word(&self.bytes, node.branches_at + branch as usize * 4)?;
            }
            2 => {
                ensure!(a[0] >= 0, "negative ADVScript2 wait");
                s.scene.delay = a[0] as u32;
                s.scene.skippable = a[1] != 0;
            }
            // 2017 [0x1009D64] CTransSetStop. Both translator entries
            // point to 4E32F7: push 2, pop eax, ret 4 (advance normally).
            170 if !s.neko.flow => return Ok(Output::Continue),
            3 | 4 => {
                s.scene.show_box = node.op == 3;
                if node.op == 4 {
                    s.scene.say(String::new(), String::new(), false, false)?;
                }
                s.scene.dirty = true;
            }
            13 | 14 => {
                let slot = match a[0] {
                    0..=4 => 200 + a[0] * 100,
                    5 if (0..=65535).contains(&a[1]) => a[1],
                    _ => anyhow::bail!("invalid scene layer"),
                };
                s.neko.actions.forget(slot);
                s.neko.fx.forget(slot);
                if node.op == 14 {
                    s.scene.remove(slot);
                } else {
                    s.scene.set_sprite(slot, 0, 0);
                    return Ok(Output::Picture(slot, text(1)?));
                }
            }
            21 => {
                for slot in [200, 300, 400, 500, 600] {
                    s.neko.actions.forget(slot);
                    s.neko.fx.forget(slot);
                    s.scene.remove(slot);
                }
            }
            22 => {
                // The bust-up manager is independent of the scene image manager.
                s.scene.pictures.retain(|&k, _| is_bust_slot(k));
                s.scene.sprites.retain(|&k, _| is_bust_slot(k));
                s.neko.actions.clear(false);
                s.neko.fx.clear_scene();
                s.neko.set_sand(None);
                s.scene.dirty = true;
            }
            32 | 37 | 40 | 43 => {
                ensure!(a[1] >= 0, "invalid sound fade");
                let base = match node.op {
                    32 => 256,
                    37 => 768,
                    43 => 512,
                    _ => 0,
                };
                return Ok(Output::StopGroup(base, a[1] as u32));
            }
            33 | 34 | 38 | 39 | 44 | 45 => {
                let volume = matches!(node.op, 33 | 38 | 44);
                let base = match node.op {
                    33 | 34 => 256,
                    38 | 39 => 768,
                    _ => 512,
                };
                ensure!(
                    (0..=255).contains(&a[0])
                        && (if volume { 0 } else { -100 }..=100).contains(&a[1])
                        && a[2] >= 0,
                    "invalid audio control"
                );
                return Ok(Output::Mix(base + a[0] as u32, volume, a[1], a[2] as u32));
            }
            140 | 141 if !s.neko.flow => {
                // 4EC46F / 4EC572 read the first decimal field per line.
                // 4ECC76 gates each pair of scene layers by logical id.
                let list = text(1)?;
                let mut targets = s.scene.shake_targets.clone();
                if node.op == 141 && list.is_empty() {
                    targets.clear();
                }
                for line in list.split(['\n', '\r']) {
                    let field = line.split("//").next().unwrap_or("").trim();
                    if field.is_empty() {
                        continue;
                    }
                    let slot = field
                        .split([',', ' ', '\t'])
                        .next()
                        .unwrap()
                        .parse::<i32>()
                        .context("invalid shake target")?;
                    if node.op == 140 {
                        targets.insert(slot);
                        ensure!(targets.len() <= 65536, "shake target budget");
                    } else {
                        targets.remove(&slot);
                    }
                }
                s.scene.shake_targets = targets;
                s.scene.dirty = true;
            }
            // EndNoise 4ab780 / 4e020c
            52 => {
                s.neko.actions.forget(10000);
                s.scene.remove(10000);
                s.neko.fx.end_noise();
            }
            116 if !s.neko.flow => return device::execute(node, s),
            160..=163 => return self.panel_step(id, node, s),
            51
            | 53..=55
            | 71..=75
            | 84
            | 86
            | 88
            | 94
            | 95
            | 96
            | 98
            | 99
            | 115
            | 117
            | 118
            | 121
            | 139
            | 145..=147
            | 150 => {
                return fx::execute(self, node, s);
            }
            82 => return Ok(Output::Sand([a[0], a[1], a[2], a[3]])),
            81 | 83 | 85 | 87 => {
                let idx = ((node.op - 81) / 2) as i32;
                if let Some(base) = self.weather_base {
                    s.neko.actions.forget(base + idx);
                    s.scene.remove(base + idx);
                } else {
                    for key in [101 + idx, 111 + idx] {
                        ensure!(
                            !s.scene.pictures.contains_key(&key)
                                && !s.scene.sprites.contains_key(&key),
                            "ambiguous ADVScript2 weather companion layer for node {id}"
                        );
                    }
                }
                s.neko.fx.forget(9999 - idx);
                s.neko.actions.forget(9999 - idx);
                s.scene.remove(9999 - idx);
                if node.op == 83 {
                    s.neko.set_sand(None);
                }
            }
            89 => {
                let line = (text(1)?, text(2)?, text(3)?);
                if s.neko.log.len() >= 256 {
                    s.neko.log.pop_front();
                }
                s.neko.log.push_back(line);
            }
            5 => {
                s.scene.say(text(1)?, text(2)?, false, true)?;
                s.lines = s.lines.saturating_add(1);
                let voice = text(3)?;
                if !voice.is_empty() {
                    s.neko.voices.clear();
                    return Ok(Output::Audio(1, voice, false));
                }
            }
            9 => {
                ensure!(
                    matches!(a[0], 0..=55) && a[1] >= 0,
                    "unsupported ADVScript2 transition type {}",
                    a[0]
                );
                // 4AA5C8 / 4DE31E commit immediately before any mask lookup.
                // The 2017 handler returns 2 on skip, the older one returns 1.
                if s.neko.skipping_effects() {
                    s.neko
                        .media_transition(&mut s.scene, 0, 0, &crate::scene::Layers::new());
                    return Ok(if self.weather_base == Some(101) {
                        Output::Frame
                    } else {
                        Output::Continue
                    });
                }
                let duration = s.scene.neko_duration(a[1] as u32, self.fps)?;
                if matches!(a[0], 54 | 55) {
                    s.neko.fx.full_width_streaks = self.weather_base == Some(111);
                }
                if matches!(a[0], 1 | 3..=55) {
                    return Ok(Output::Transition(a[0], duration));
                }
                if a[0] == 2 && duration > 0 {
                    return Ok(Output::Wipe(text(1)?, duration));
                }
                s.neko
                    .media_transition(&mut s.scene, 0, 0, &crate::scene::Layers::new());
            }
            10..=12 => {
                // 4AA670 / 4AA6E0 use a regular image-manager slot, 100,
                // for both file-backed pictures and the RGB clear surface.
                // 4DE519 / 4DE635 / 4DE7AD split CG into 102 and also
                // retire the respective secondary layers on replacement.
                let modern = self.weather_base == Some(111);
                let target = if modern && node.op == 11 { 102 } else { 100 };
                let name = if node.op == 12 { None } else { Some(text(1)?) };
                let clear: &[i32] = match (modern, node.op) {
                    (true, 11) => &[102, 100],
                    (true, _) => &[100, 101, 102, 103],
                    _ => &[100],
                };
                for &slot in clear {
                    s.neko.actions.forget(slot);
                    s.neko.fx.forget(slot);
                    s.scene.remove(slot);
                }
                // Older adapter snapshots stored a non-addressable backdrop.
                s.scene.remove(-1);
                if modern && node.op == 11 && name.as_deref() == Some("") {
                    return Ok(Output::Continue);
                }
                s.scene.set_sprite(target, 0, 0);
                if let Some(name) = name {
                    if modern && node.op == 11 {
                        // 4DE6C8..4DE6F2: insert "2" at byte offset two in
                        // the CP932 path only for a second CG lookup.
                        let raw = &self.bytes[node.strings[1].clone()];
                        let retry = if raw.len() >= 2 && !raw[..2].contains(&0) {
                            let mut alt = raw.to_vec();
                            alt.insert(2, b'2');
                            sjis(&alt).ok()
                        } else {
                            None
                        };
                        return Ok(Output::NekoCg(name, retry));
                    }
                    return Ok(Output::Picture(target, name));
                }
                let sprite = s.scene.sprites.get_mut(&target).unwrap();
                sprite.solid = Some([a[0] as u8, a[1] as u8, a[2] as u8]);
                if s.neko.canvas.iter().all(|&v| (1..=16384).contains(&v)) {
                    sprite.size = Some(s.neko.canvas.map(|v| v as i32));
                }
            }
            15 => {
                let slot = a[3];
                ensure!((0..=65535).contains(&slot), "bad image slot {slot}");
                s.neko.actions.forget(slot);
                s.neko.fx.forget(slot);
                s.scene.set_sprite(slot, a[1], a[2]);
                return Ok(Output::Picture(slot, text(1)?));
            }
            // 4E13CA -> 4629CB -> 4E9E81 deletes the indexed layer
            // even when it is not a movie. +44 (4F7B1E) adds it to
            // the exclusion list at +88 for the new composition only.
            // +4C (4F7BD6) unlinks it from both lists before capture.
            17 | 101 => {
                ensure!((0..=65535).contains(&a[0]), "invalid scene layer");
                if node.op == 101 && a[1] == 1 {
                    s.scene
                        .neko_removed_before_capture
                        .insert(100002 + a[0] as u32);
                }
                s.neko.actions.forget(a[0]);
                s.neko.fx.forget(a[0]);
                s.scene.remove(a[0]);
                if node.op == 101 {
                    s.neko.movie_slot = Some(a[0]);
                }
            }
            16 | 19 | 20 | 23 | 50 | 90..=93 | 97 | 100 | 103..=109 | 120 | 130..=138 => {
                return actions::execute(self, node, s);
            }
            18 | 25 => {
                let slot = a[3];
                ensure!((0..=65535).contains(&slot), "bad image slot {slot}");
                s.neko.actions.stop(slot);
                let Some(sprite) = s.scene.sprites.get_mut(&slot) else {
                    anyhow::bail!("missing sprite {slot}")
                };
                let mut to = sprite.pose;

                if a[16] != 0 {
                    to[0] = a[1];
                    to[1] = a[2];
                    if node.op == 18 && a[0] != 0 {
                        match self.weather_base {
                            Some(101) => {
                                // 4AAF48: bottom alignment, horizontal shifts
                                // relative to the unscaled image dimensions.
                                if (1..=3).contains(&a[0]) {
                                    let [w, h] = s.neko.canvas.map(|v| v as i32);
                                    let [iw, ih] = sprite
                                        .crop
                                        .map(|r| [r[2], r[3]])
                                        .or(sprite.size)
                                        .unwrap_or([w, h]);
                                    let offset = [0, 0, -170, 170][a[0] as usize];
                                    to[0] = to[0].saturating_add((w - iw) / 2 + offset);
                                    to[1] = to[1].saturating_add(h - ih);
                                } else {
                                    to[..2].copy_from_slice(&sprite.pose[..2]);
                                }
                            }
                            Some(111) => {
                                // 4DF36B calls +48 to fetch the current position.
                                to[0] = to[0].saturating_add(sprite.pose[0]);
                                to[1] = to[1].saturating_add(sprite.pose[1]);
                            }
                            _ => anyhow::bail!("ambiguous Neko position profile"),
                        }
                    }
                }
                if a[17] != 0 {
                    to[2] = a[4];
                    to[3] = a[5];
                }
                if a[19] != 0 {
                    to[4] = a[15];
                }
                if a[16] != 0 {
                    sprite.centered = node.op == 25 && a[0] != 0;
                }
                let ms = if node.op == 18 {
                    0
                } else if a[25] < 0 {
                    a[25].unsigned_abs().saturating_mul(1000) / 60
                } else {
                    a[25] as u32
                };
                sprite.animate(to, ms)?;
                if a[17] != 0 {
                    sprite.scale_anchor =
                        std::array::from_fn(|i| (a[8 + i] == 0).then_some(a[6 + i]));
                }
                if a[18] != 0 {
                    sprite.rotate_anchor =
                        std::array::from_fn(|i| (a[13 + i] == 0).then_some(a[11 + i]));
                    sprite.turn(a[10]);
                }
                s.scene.dirty = true;
            }
            26 => {
                ensure!((0..=65535).contains(&a[0]), "bad image slot {}", a[0]);
                s.neko.actions.stop(a[0]);
                if let Some(sp) = s.scene.sprites.get_mut(&a[0]) {
                    sp.duration = 0;
                }
            }
            // MultiPlayVoice. 4AC461/40DD40 use the configured voice
            // gain and centre pan. 4E0016/463B0A take explicit levels.
            48 => {
                let (volume, pan) = match self.weather_base {
                    Some(101) => (100, 0),
                    Some(111) => (a[1], a[2]),
                    _ => anyhow::bail!("ambiguous Neko MultiPlayVoice profile"),
                };
                ensure!(
                    (0..=100).contains(&volume) && (-100..=100).contains(&pan),
                    "invalid Neko voice levels"
                );
                let mut voices = std::collections::VecDeque::new();
                for line in text(1)?.lines() {
                    let path = line
                        .split("//")
                        .next()
                        .unwrap_or("")
                        .trim()
                        .replace('\\', "/");
                    let field = path.split(',').next().unwrap().trim();
                    if matches!(field, "" | "voice/.ogg") {
                        continue;
                    }
                    let mut file = if field.starts_with("voice/") {
                        field.to_owned()
                    } else {
                        format!("voice/{field}")
                    };
                    if !file.ends_with(".ogg") {
                        file.push_str(".ogg");
                    }
                    ensure!(
                        voices.len() < 20 && valid_voice(&file, volume, pan),
                        "invalid Neko voice list"
                    );
                    voices.push_back((file, volume, pan));
                }
                s.neko.voices = voices;
                return Ok(s.neko.next_voice().unwrap_or(Output::Stop(1, 0)));
            }
            30 | 35 | 41 => {
                ensure!(
                    (0..=255).contains(&a[0])
                        && (0..=100).contains(&a[1])
                        && (-100..=100).contains(&a[2])
                        && a[3] >= 0,
                    "invalid sound parameters"
                );
                let base = match node.op {
                    30 => 256,
                    41 => 512,
                    _ => 768,
                };
                return Ok(Output::Sound(
                    base + a[0] as u32,
                    text(1)?,
                    a[4] != 0,
                    a[1],
                    a[2],
                    a[3],
                ));
            }
            31 | 36 | 42 => {
                ensure!(
                    (0..=255).contains(&a[0]) && a[1] >= 0,
                    "invalid sound channel"
                );
                let base = match node.op {
                    31 => 256,
                    42 => 512,
                    _ => 768,
                };
                return Ok(Output::Stop(base + a[0] as u32, a[1] as u32));
            }
            _ => anyhow::bail!(
                "unsupported ADVScript2 node opcode {:#x}, args {:?}",
                node.op,
                &a[..8]
            ),
        }
        Ok(Output::Continue)
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct ContextState {
    #[serde(default)]
    pub(crate) chapter: flow::Chapter,
    #[serde(skip)]
    pub anime_skip: bool,
    #[serde(default)]
    device: device::Deferred,
    #[serde(default)]
    flags: flow::Flags,
    #[serde(default)]
    pub(crate) panel: panel::Panel,
    #[serde(default)]
    shake: shake::Shake,
    #[serde(default)]
    pub sand: Option<Sand>,
    #[serde(default)]
    old_sand: Option<Sand>,
    #[serde(default)]
    sand_presented: bool,
    #[serde(default)]
    pub channels: std::collections::BTreeSet<u32>,
    #[serde(default)]
    voices: std::collections::VecDeque<(String, i32, i32)>,
    #[serde(default)]
    pub pans: BTreeMap<u32, (i32, u32)>,
    pub script: Option<String>,
    pub stack: Vec<(Option<String>, u32)>,
    pub flow: bool,
    #[serde(default)]
    pub play_view: bool,
    // Manager +D38. EndMovie stores the target, not a cleared sentinel.
    #[serde(default)]
    movie_slot: Option<i32>,
    #[serde(default)]
    pub(crate) fx: fx::Effects,
    #[serde(skip)]
    pub canvas: [u32; 2],
    #[serde(default)]
    actions: actions::Actions,
    #[serde(skip)]
    pub debug: String,
    #[serde(default)]
    log: std::collections::VecDeque<(String, String, String)>,
}

fn valid_voice(file: &str, volume: i32, pan: i32) -> bool {
    file.starts_with("voice/")
        && file.ends_with(".ogg")
        && VfsPath::new(Mount::Asset, file).is_ok()
        && (0..=100).contains(&volume)
        && (-100..=100).contains(&pan)
}

impl ContextState {
    // 463FEB and 463FFB test the skip latch and held action 4 separately.
    pub(crate) fn skipping_effects(&self) -> bool {
        self.anime_skip
    }
    pub(crate) fn next_voice(&mut self) -> Option<Output> {
        self.voices
            .pop_front()
            .map(|(name, volume, pan)| Output::Sound(1, name, false, volume, pan, 0))
    }
    pub fn advance(&mut self, scene: &mut crate::scene::Scene, dt: u32) {
        scene.dirty |= self.panel.advance();
        if let Some(effect) = &mut self.sand {
            effect.step();
            scene.dirty = true;
        }
        if let Some(old) = &mut self.old_sand {
            old.step();
            scene.dirty = true;
        }
        self.actions.advance_with_fx(scene, &mut self.fx);
        self.fx.advance(scene, dt, &mut self.shake);
        self.advance_flow(scene, dt);
    }
}
// The bitmap can be taller than the canvas. Its authored centre and the
// scene centre coincide before the script applies pan and per-mille zoom.
pub(crate) fn size(fs: &dyn ClientStorage, path: &str) -> Result<[i32; 2]> {
    let source = fs.open_asset(&VfsPath::new(Mount::Asset, path)?)?;
    let mut b = [0u8; 26];
    let tga = path
        .rsplit_once('.')
        .is_some_and(|(_, e)| e.eq_ignore_ascii_case("tga"));
    crysirror_resource::io::read_exact_at(&*source, 0, &mut b[..16])?;
    let len = if tga {
        18
    } else if b.starts_with(b"EP") {
        16
    } else if b.starts_with(b"BM") {
        26
    } else {
        24
    };
    if len > 16 {
        crysirror_resource::io::read_exact_at(&*source, 16, &mut b[16..len])?;
    }
    let dims = if tga && matches!(b[2],1..=3|9..=11) {
        [
            u16::from_le_bytes([b[12], b[13]]) as u32,
            u16::from_le_bytes([b[14], b[15]]) as u32,
        ]
    } else if b.starts_with(b"EP") {
        [word(&b, 8)?, word(&b, 12)?]
    } else if b.starts_with(b"BM") {
        [word(&b, 18)?, (word(&b, 22)? as i32).unsigned_abs()]
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        [word(&b, 16)?.swap_bytes(), word(&b, 20)?.swap_bytes()]
    } else {
        anyhow::bail!("unrecognized sprite header {path} {:02x?}", &b[..4]);
    };
    ensure!(
        dims.iter().all(|v| (1..=16384).contains(v)),
        "invalid sprite size"
    );
    Ok(dims.map(|n| n as i32))
}

// The four paired layer-removal calls in EndFog through EndRainEx identify
// the secondary plane bank. Neither the script header nor the game's name
// identifies it. Match all four decreasing large IDs, increasing small IDs,
// and the identical relative call destinations before touching any low slot.
fn weather_slots(exe: &[u8]) -> Option<i32> {
    let pe = crysirror_resource::pe::PeData::parse(exe).ok()?;
    let text = pe
        .sections()
        .iter()
        .find(|s| s.name.starts_with(b".text\0"))?;
    let code = pe.rva_slice(text.rva, text.file_size as usize).ok()?;
    weather_slots_in_code(code)
}

fn weather_slots_in_code(code: &[u8]) -> Option<i32> {
    // Newer builds fetch the layer manager from the owner before each
    // removal. The two calls must still target the same routine.
    const MANAGER: &[u8] = &[0x8b, 0x89, 0xd8, 0, 0, 0];
    let mut mask = [0u8; 2];
    for (at, header) in code.windows(7).enumerate().filter(|(_, b)| b[0] == 0x6a) {
        if header[1..3] != [0, 0x68]
            || header[4..] != [0x27, 0, 0]
            || !(12..=15).contains(&header[3])
        {
            continue;
        }
        let rest = &code[at + 7..];
        let manager: &[u8] = if rest.starts_with(MANAGER) { MANAGER } else { &[] };
        let stride = 12 + manager.len();
        let Some(pair) = rest[manager.len()..].get(..stride + 5) else {
            continue;
        };
        if pair[0] != 0xe8
            || pair[5] != 0x8b
            || !matches!(pair[6], 0x46 | 0x4e)
            || pair[7..11] != [8, 0x6a, 0, 0x6a]
            || &pair[12..stride] != manager
            || pair[stride] != 0xe8
            || word(pair, 1).ok()?.wrapping_sub(stride as u32) != word(pair, stride + 1).ok()?
        {
            continue;
        }
        let index = 15 - header[3];
        match pair[11].checked_sub(index) {
            Some(101) => mask[0] |= 1 << index,
            Some(111) => mask[1] |= 1 << index,
            _ => {}
        }
    }
    match mask {
        [15, 0] => Some(101),
        [0, 15] => Some(111),
        _ => None,
    }
}

#[cfg(test)]
mod weather_tests {
    use super::*;
    fn cleanup_pairs(base: u8, indirect: bool) -> Vec<u8> {
        let mut code = Vec::new();
        for index in 0..4 {
            for id in [9999 - u32::from(index), u32::from(base + index)] {
                code.extend([0x8b, 0x4e, 8, 0x6a, 0]);
                if id > 127 {
                    code.push(0x68);
                    code.extend(id.to_le_bytes());
                } else {
                    code.extend([0x6a, id as u8]);
                }
                if indirect {
                    code.extend([0x8b, 0x89, 0xd8, 0, 0, 0]);
                }
                code.push(0xe8);
                code.extend((4096 - code.len() as u32 - 4).to_le_bytes());
            }
        }
        code
    }

    #[test]
    fn cleanup_profile_requires_four_complete_matching_pairs() {
        let old = cleanup_pairs(101, false);
        let mut new = cleanup_pairs(111, true);
        assert_eq!(weather_slots_in_code(&old), Some(101));
        assert_eq!(weather_slots_in_code(&new), Some(111));
        assert_eq!(weather_slots_in_code(&[&old[..], &new[..]].concat()), None);
        assert_eq!(weather_slots_in_code(&new[..new.len() - 1]), None);
        *new.last_mut().unwrap() ^= 1;
        assert_eq!(weather_slots_in_code(&new), None);
    }

    #[test]
    fn cleanup_only_removes_active_edition_pair() {
        for op in [52, 81, 83, 85, 87] {
            let mut script = Script::new(
                [
                    NEKO_HEADER.to_vec(),
                    1u32.to_le_bytes().to_vec(),
                    crate::tests::node(2, 3, op, b""),
                ]
                .concat(),
            )
            .unwrap();
            for base in [101, 111] {
                let mut s = State {
                    pc: 2,
                    ..Default::default()
                };
                let idx = if op == 52 { -1 } else { (op as i32 - 81) / 2 };
                for k in [101 + idx, 111 + idx, 9999 - idx, 9998 - idx] {
                    s.scene.pictures.insert(k, "example".into());
                }
                script.weather_base = None;
                if op != 52 {
                    assert!(script.step(&mut s).is_err());
                    s.pc = 2;
                }
                script.weather_base = Some(base);
                script.step(&mut s).unwrap();
                assert!(!s.scene.pictures.contains_key(&(9999 - idx)));
                assert!(s.scene.pictures.contains_key(&(9998 - idx)));
                assert_eq!(s.scene.pictures.contains_key(&(base + idx)), op == 52);
                assert!(s.scene.pictures.contains_key(&(212 - base + idx)));
            }
        }
    }
    #[test]
    #[ignore = "requires retail PE files supplied outside the repository"]
    fn installed_weather_slots() {
        for (name, expected) in [("NEKO_PLAYER_2007", 101), ("NEKO_PLAYER_2017", 111)] {
            let path = std::env::var_os(name).unwrap();
            assert_eq!(weather_slots(&std::fs::read(path).unwrap()), Some(expected));
        }
    }
}
