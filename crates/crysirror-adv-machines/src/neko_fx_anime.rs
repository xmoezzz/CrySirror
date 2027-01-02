// SPDX-License-Identifier: MPL-2.0
//! CTalkCgImageEffect_Para (2017, vtable 69A7AC).
use super::*;

#[derive(Default)]
pub(crate) struct Sequences {
    main: Catalog,
    portrait: Catalog,
    origin: Option<[i32; 2]>,
}
#[derive(Default)]
struct Catalog {
    items: Vec<Entry>,
    problem: Option<String>,
}
struct Entry {
    name: String,
    prefix: String,
    suffix: String,
    count: i32,
    cue: i32,
    sound: String,
    gain: Option<i32>,
}
fn asset(path: &str) -> Result<String> {
    let normalized = path.replace('\\', "/");
    VfsPath::new(Mount::Asset, &normalized)?;
    Ok(normalized)
}
// Follow the player's ASCII case-insensitive lookup but stay inside
// the already selected asset mount. Never accept an ambient host path.
fn resolve(fs: &dyn ClientStorage, name: &str) -> Result<String> {
    if fs.exists(&VfsPath::new(Mount::Asset, name)?) {
        return Ok(name.to_owned());
    }
    let mut path = String::new();
    for component in name.split('/') {
        let entries = fs.list(Mount::Asset, &path)?;
        let actual = entries
            .into_iter()
            .find(|s| s.eq_ignore_ascii_case(component))
            .with_context(|| format!("missing Neko animation asset {name}"))?;
        if !path.is_empty() {
            path.push('/');
        }
        path.push_str(&actual);
    }
    Ok(path)
}
fn config(fs: &dyn ClientStorage, path: &str) -> Result<Vec<u8>> {
    let name = resolve(fs, path).or_else(|_| resolve(fs, &format!("__neko/{path}")))?;
    read(fs, &name)
}
// 47E07C, 47E323..47E4D2, 47E644..47E699. Collapse runs of
// spaces/tabs, but not commas. An empty column between two commas must
// survive: otherwise the sound filename becomes the numeric cue.
// None of these separators can be the trail byte of a valid CP932 pair.
pub(super) fn columns(mut line: &[u8]) -> impl Iterator<Item = &[u8]> {
    if let Some(i) = line.windows(2).position(|s| s == b"//") {
        line = &line[..i];
    }
    line = line.strip_suffix(b"\r").unwrap_or(line);
    let space = |c: &u8| matches!(*c, b' ' | b'\t');
    if line.starts_with(b" ") {
        line = &line[line.iter().take_while(|b| space(b)).count()..];
    }
    std::iter::from_fn(move || {
        if line.is_empty() {
            return None;
        }
        let n = line
            .iter()
            .position(|c| space(c) || *c == b',')
            .unwrap_or(line.len());
        let field = &line[..n];
        line = &line[n..];
        if let Some(tail) = line.strip_prefix(b",") {
            line = tail;
        } else {
            line = &line[line.iter().take_while(|b| space(b)).count()..];
        }
        Some(field)
    })
    .take(10)
}

// 47CF00: an empty string yields zero. A present decimal column is
// scanned with %d, including sign and optional trailing non-digits.
pub(super) fn decimal(field: Option<&[u8]>) -> Result<i32> {
    let Some(bytes) = field.filter(|c| !c.is_empty()) else {
        return Ok(0);
    };
    let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let n = sign
        + bytes[sign..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
    Ok(std::str::from_utf8(&bytes[..n])?.parse()?)
}
impl Catalog {
    fn read(fs: &dyn ClientStorage, path: &str) -> Self {
        // A missing optional table must not disable an unrelated scene
        // reached before, or instead of, the corresponding effect.
        match config(fs, path).and_then(|b| Self::parse(&b)) {
            Ok(v) => v,
            Err(e) => Self {
                items: Vec::new(),
                problem: Some(format!("{path}: {e:#}")),
            },
        }
    }
    // 4E4992..4E4A63: append a 0x48-byte record on tag changes;
    // #anime increments the tag, even for consecutive definitions.
    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut out = Self::default();
        let mut tag = -1i32;
        for line in bytes.split(|&b| b == b'\n') {
            let mut cols = columns(line);
            let Some(head) = cols.next() else { continue };
            let next = match head {
                b"#teishi" => 0,
                b"#kaijo" => 1,
                b"#anime" => tag + 1,
                _ => continue,
            };
            if tag == next {
                continue;
            }
            tag = next;
            ensure!(out.items.len() < 4096, "oversized Neko animation catalog");
            let count = decimal(cols.next())?;
            let template = cols.next().context("missing animation template")?;
            let offset = usize::try_from(decimal(cols.next())?)?;
            ensure!(
                (1..=1000).contains(&count)
                    && template.len() <= 2048
                    && offset <= template.len().saturating_sub(3)
                    && template.len() >= 3,
                "invalid Neko animation range"
            );
            // The position is a CP932 *byte* offset in the string. 41ACE0
            // replaces exactly three bytes, not the final numeric suffix.
            let prefix = sjis(&template[..offset])?.replace('\\', "/");
            let suffix = sjis(&template[offset + 3..])?.replace('\\', "/");
            asset(&format!("{prefix}000{suffix}"))?;
            let cue = decimal(cols.next())?;
            let sound = sjis(cols.next().unwrap_or_default())?;
            // Some anime_cfg files carry an explicit seventh column.
            let gain = cols
                .next()
                .filter(|v| !v.is_empty())
                .map(|v| decimal(Some(v)))
                .transpose()?;
            out.items.push(Entry {
                name: sjis(template)?,
                prefix,
                suffix,
                count,
                cue,
                sound,
                gain,
            });
        }
        Ok(out)
    }
    fn find(&self, op: u32, name: &str) -> Result<&Entry> {
        if let Some(problem) = &self.problem {
            anyhow::bail!("Neko animation catalog unavailable: {problem}");
        }
        // 5B3FD4..5B4011: compare against the full file template.
        // Native lookup falls back to the first record when unmatched.
        let index = match op {
            117 => 0,
            118 => 1,
            _ => self
                .items
                .iter()
                .position(|row| row.name == name)
                .unwrap_or(0),
        };
        self.items
            .get(index)
            .with_context(|| format!("missing Neko animation entry {index} for opcode {op}"))
    }
}

impl Sequences {
    pub(crate) fn load(fs: &dyn ClientStorage, main: bool, bust: bool) -> Result<Self> {
        let mut tables = Self::default();
        if main {
            tables.main = Catalog::read(fs, "cfg/anime_cfg.ini");
        }
        if bust {
            tables.portrait = Catalog::read(fs, "cfg/anime_bustup_cfg.ini");
            if let Ok(init) = config(fs, "cfg/init.ini") {
                // 4746BD..47473D compares the key byte-for-byte. A
                // missing key is the empty string, converted to zero.
                let key = |name: &[u8]| -> Result<i32> {
                    for line in init.split(|&b| b == b'\n') {
                        let mut cols = columns(line);
                        if cols.next() == Some(name) {
                            return decimal(cols.next());
                        }
                    }
                    Ok(0)
                };
                if let (Ok(x), Ok(y)) = (key(b"MsgWinPosX"), key(b"MsgWinPosY")) {
                    tables.origin = Some([x, y]);
                }
            }
        }
        Ok(tables)
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Track {
    prefix: String,
    suffix: String,
    count: i32,
    #[serde(default)]
    fixed: bool,
    #[serde(skip)]
    refresh: bool,
    // Only header/asset metadata is transient. Do not serialize resource
    // cache entries or image bytes in a snapshot.
    #[serde(skip)]
    prepared: Vec<Frame>,
    frame: i32,
    reverse: bool,
    period: u32,
    elapsed: u32,
    repeats: bool,
    limit: i32,
    cycles: i32,
    cue: i32,
    sound: Option<(String, i32)>,
}
struct Frame {
    path: String,
    size: [i32; 2],
}
impl Track {
    pub(super) fn valid(&self) -> bool {
        (1..=1000).contains(&self.count)
            && (0..self.count).contains(&self.frame)
            && (1..=1000).contains(&self.period)
            && self.elapsed < self.period
            && self.limit >= 0
            && self.cycles >= 0
            && self.cue != i32::MIN
            && self.prefix.len() + self.suffix.len() <= 4096
            && VfsPath::new(Mount::Asset, &self.filename()).is_ok()
            && self
                .sound
                .as_ref()
                .is_none_or(|(p, v)| VfsPath::new(Mount::Asset, p).is_ok() && (0..=100).contains(v))
    }
    fn filename(&self) -> String {
        format!("{}{:03}{}", self.prefix, self.frame, self.suffix)
    }
    // Keep the VFS root and case resolved by Player::load_picture.
    fn update_path(&self, path: &mut String) {
        self.number(path, self.frame);
    }
    fn number(&self, path: &mut String, frame: i32) {
        let n = self.suffix.len();
        if let Some(index) = path.len().checked_sub(n + 3)
            && path.is_char_boundary(index)
            && path.is_char_boundary(index + 3)
            && (path[index + 3..].eq_ignore_ascii_case(&self.suffix)
                || (self.suffix.to_ascii_lowercase().ends_with(".bmp")
                    && path.ends_with(".alp")
                    && path[index + 3..path.len() - 4].eq_ignore_ascii_case(&self.suffix[..n - 4])))
        {
            path.replace_range(index..index + 3, &format!("{frame:03}"));
        } else {
            *path = format!("{}{frame:03}{}", self.prefix, self.suffix);
        }
    }
    fn resolve_frame(&self, fs: &dyn ClientStorage, source: &str, frame: i32) -> Result<Frame> {
        let mut path = source.to_string();
        self.number(&mut path, frame);
        // A previous ALP says nothing about this frame. The dimensions
        // always come from the colour stream, even for a masked bitmap.
        if self.suffix.to_ascii_lowercase().ends_with(".bmp") && path.ends_with(".alp") {
            path.replace_range(path.len() - 4.., ".bmp");
        }
        let path = resolve(fs, &path)?;
        let size = crate::neko::size(fs, &path)?;
        let path = ContextState::flow_image(fs, path)?;
        Ok(Frame { path, size })
    }
    // 5B2DF5..5B2ED7 updates last_time to *now* after each batch,
    // dropping the remainder. An overrun never skips into a second loop.
    fn tick(&mut self, dt: u32, slot: i32, cues: &mut Vec<Output>) -> bool {
        self.elapsed = self.elapsed.saturating_add(dt);
        let steps = (self.elapsed / self.period).min(i32::MAX as u32) as i32;
        if steps == 0 {
            return true;
        }
        self.elapsed = 0;
        if self.reverse {
            self.frame -= steps;
        } else {
            self.frame = self.frame.saturating_add(steps);
        }
        if let Some((path, gain)) = &self.sound
            && self.cue >= 0
            && self.frame >= self.cue
        {
            cues.push(Output::Sound(
                0x20000 + slot as u32,
                path.clone(),
                false,
                *gain,
                0,
                0,
            ));
            self.cue = -self.cue;
        }
        if self.frame < 0 || self.frame >= self.count {
            if !self.repeats || (self.limit > 0 && self.cycles >= self.limit - 1) {
                return false;
            }
            self.cycles = self.cycles.saturating_add(1);
            // Even in reverse the native repeat path writes zero.
            self.frame = 0;
            self.cue = -self.cue;
        }
        true
    }
}

pub(super) fn begin(script: &Script, node: &Node, s: &mut State) -> Result<Output> {
    let a = &node.args;
    let bust = node.op == 139;
    let fixed = matches!(node.op, 117 | 118);
    let catalog = if bust {
        &script.para.portrait
    } else {
        &script.para.main
    };
    let name = if fixed {
        String::new()
    } else {
        sjis(&script.bytes[node.strings[1].clone()])?
    };
    let entry = catalog.find(node.op, &name)?;
    let slot = if bust {
        ensure!(
            (0..4464).contains(&a[0]),
            "invalid Neko portrait animation layer"
        );
        65536 + a[0]
    } else {
        ensure!((0..=65535).contains(&a[0]), "invalid Neko animation layer");
        a[0]
    };
    let mut cue = entry.cue;
    let mut sound = entry.sound.clone();
    // 40ADF0 sets cue=-1, gain=100 and an empty override. Only
    // 4E346A..4E348A overwrites these fields. 4E3E45..4E40E0 (139)
    // passes the constructor defaults straight to 5B41AA.
    let mut gain = if bust { 100 } else { a[18] };
    let mut period = 33;
    let mut pose = [0, 0, 1000, 1000, 256];
    let mut pivot = [Some(0); 2];
    if !fixed {
        // CTransEffect_ParaAnime 4E343D..4E3549. The portrait variant
        // addresses a different manager and uses its message-window origin.
        ensure!(
            (1..=1000).contains(&a[16]),
            "invalid Neko sequence fps {}",
            a[16]
        );
        ensure!(a[15] >= 0, "invalid Neko repeat count");
        period = 1000 / a[16] as u32;
        let origin = if bust {
            script
                .para
                .origin
                .context("missing Neko message-window origin")?
        } else {
            [0, 0]
        };
        for i in 0..2 {
            pose[i] = a[i + 2]
                .checked_add(origin[i])
                .context("Neko sequence position overflow")?;
            ensure!(a[i + 6].unsigned_abs() <= 65536, "invalid Neko scale pivot");
            if bust {
                // 5B3EF2 stores the authored factors separately at +26C.
                // The draw call reads +130/+134 (506E3D), initialized to
                // unit scale in 5B436F. Only 121 calls 462A4A to change it.
                pivot[i] = Some(a[i + 6]);
            } else {
                pose[i + 2] = a[i + 4];
                pivot[i] = (a[i + 8] == 0).then_some(a[i + 6]);
            }
        }
        if !bust {
            let custom = sjis(&script.bytes[node.strings[2].clone()])?;
            if !custom.is_empty() {
                sound = custom;
            }
            if a[17] != -1 {
                cue = a[17];
            }
        }
        // 5B41ED uses record +44 when +44 of the override is zero.
        // 4E4A50 only initializes through +40 in this build. Use an
        // authored gain when present, never uninitialized record bytes.
        if gain == 0 && !sound.is_empty() {
            gain = entry.gain.context("missing Neko sequence sound gain")?;
        }
    } else {
        // 5B3E2B multiplies by 500, compared to gain * 10 at 5B427B.
        // The fixed constructor leaves +268 unset. Use the authored cue
        // with the same first-advance convention as 5B4222.
        gain = 50;
    }
    if cue == 0 {
        cue = 1;
    }
    ensure!(
        cue != i32::MIN && (sound.is_empty() || (0..=100).contains(&gain)),
        "invalid Neko animation cue or gain"
    );
    let reverse = !fixed && a[1] != 0;
    let track = Track {
        prefix: entry.prefix.clone(),
        suffix: entry.suffix.clone(),
        count: entry.count,
        fixed,
        refresh: false,
        prepared: Vec::new(),
        frame: if reverse { entry.count - 1 } else { 0 },
        reverse,
        period,
        elapsed: 0,
        repeats: !fixed && a[14] >= 1,
        limit: if fixed { 0 } else { a[15] },
        cycles: 0,
        cue,
        sound: if sound.is_empty() {
            None
        } else {
            Some((asset(&sound)?, gain))
        },
    };
    ensure!(track.valid(), "invalid Neko sequence state");
    let fx = &mut s.neko.fx;
    ensure!(
        fx.tracks.len() < 128 || fx.tracks.contains_key(&slot),
        "Neko sequence layer budget"
    );
    ensure!(
        pose[..2].iter().all(|v| v.unsigned_abs() <= 65536)
            && pose[2..4].iter().all(|v| (1..=16000).contains(v)),
        "invalid Neko sequence pose"
    );
    fx.forget(slot);
    s.neko.actions.forget(slot);
    s.scene.set_sprite(slot, pose[0], pose[1]);
    let sp = s.scene.sprites.get_mut(&slot).unwrap();
    sp.animate(pose, 0)?;
    sp.scale_anchor = pivot;
    let path = track.filename();
    fx.tracks.insert(slot, track);
    Ok(Output::Picture(slot, path))
}

impl Effects {
    pub(crate) fn is_sequence(&self, slot: i32) -> bool {
        self.tracks.contains_key(&slot)
    }
    pub(crate) fn has_sequences(&self) -> bool {
        !self.tracks.is_empty()
    }
    pub(crate) fn sequence_dirty(&self) -> bool {
        self.has_sequences() && self.tracks.values().any(|t| t.refresh)
    }
    pub(crate) fn bind_sequence(
        &mut self,
        slot: i32,
        fs: &dyn ClientStorage,
        source: &str,
    ) -> Result<String> {
        let track = self
            .tracks
            .get_mut(&slot)
            .context("missing Neko animation track")?;
        if !track.fixed {
            // 5B4047 / 5B40EE open only the starting frame.
            return ContextState::flow_image(fs, source.to_string());
        }
        // 5B3CF3..5B3DA2: missing *any* frame rejects a fixed effect.
        // Check headers in reverse order, retaining only descriptors.
        let mut prepared = Vec::with_capacity(track.count as usize);
        for index in (0..track.count).rev() {
            prepared.push(track.resolve_frame(fs, source, index)?);
        }
        prepared.reverse();
        let path = prepared[track.frame as usize].path.clone();
        track.prepared = prepared;
        Ok(path)
    }
    pub(crate) fn refresh_sequences(
        &mut self,
        scene: &mut Scene,
        fs: &dyn ClientStorage,
    ) -> Result<()> {
        for (&slot, track) in self.tracks.iter_mut().filter(|(_, t)| t.refresh) {
            let source = scene
                .pictures
                .get_mut(&slot)
                .context("missing Neko sequence image")?;
            let sprite = scene
                .sprites
                .get_mut(&slot)
                .context("missing Neko sequence sprite")?;
            // 5B2F72 replaces the image handle. The next frame may
            // have a new extent or a different pair of colour/mask files.
            let loaded;
            let frame = if let Some(f) = track.prepared.get(track.frame as usize) {
                f
            } else {
                loaded = track.resolve_frame(fs, source, track.frame)?;
                &loaded
            };
            source.clone_from(&frame.path);
            sprite.size = Some(frame.size);
            scene.dirty = true;
            track.refresh = false;
        }
        Ok(())
    }
    pub(crate) fn take_sounds(&mut self) -> Vec<Output> {
        std::mem::take(&mut self.sequence_cues)
    }
    pub(super) fn advance_tracks(&mut self, scene: &mut Scene, dt: u32) {
        self.tracks.retain(|slot, track| {
            if !scene.sprites.contains_key(slot) {
                return false;
            }
            let Some(path) = scene.pictures.get_mut(slot) else {
                return true;
            };
            let before = track.frame;
            if !track.tick(dt, *slot, &mut self.sequence_cues) {
                scene.remove(*slot);
                return false;
            }
            if before != track.frame {
                track.update_path(path);
                track.refresh = true;
                scene.dirty = true;
            }
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TABLE:&[u8]=b"#teishi 3 anime/stop000.bmp 10 // fixed\r\n#kaijo 4 anime/free000.bmp 10\n#anime 3 anime/wind000.bmp 10 2 se/clock.ogg\n";
    fn run(s: &mut State, op: u32, a: &[i32], sound: &[u8]) -> Result<Output> {
        let table = if op == 139 {
            b"#anime 3 face/head000.bmp 9".as_slice()
        } else {
            TABLE
        };
        with_table(s, op, a, sound, table)
    }
    fn with_table(s: &mut State, op: u32, a: &[i32], sound: &[u8], table: &[u8]) -> Result<Output> {
        let mut record = crate::tests::node(7, 8, op, sound);
        for (arg, field) in a.iter().zip(record[16..144].chunks_exact_mut(4)) {
            field.copy_from_slice(&arg.to_le_bytes());
        }
        let name = b"anime/wind000.bmp";
        record[216..220].copy_from_slice(&(name.len() as u32).to_le_bytes());
        record.splice(220..222, name.iter().copied());
        let mut script = Script::new([NEKO_HEADER, &1u32.to_le_bytes(), &record].concat())?;
        script.para.main = Catalog::parse(table)?;
        script.para.portrait = Catalog::parse(table)?;
        script.para.origin = Some([-30, 440]);
        s.pc = 7;
        let result = script.step(s)?;
        if let Output::Picture(id, name) = &result {
            let sp = s.scene.sprites.get_mut(id).unwrap();
            sp.size = Some([20, 12]);
            s.neko.sized(*id, sp)?;
            s.scene.pictures.insert(*id, format!("__neko/{name}"));
        }
        Ok(result)
    }
    fn path(s: &State, id: i32) -> String {
        s.scene.layers([1280, 720])[&layer(id)]["paint"]["asset"]
            .as_str()
            .unwrap()
            .into()
    }
    #[test]
    fn fixed_animations_have_independent_33ms_clocks_and_expire() -> Result<()> {
        let mut s = State::default();
        run(&mut s, 117, &[3], b"")?;
        run(&mut s, 118, &[4], b"")?;
        s.neko.advance(&mut s.scene, 32);
        assert_eq!(path(&s, 3), "__neko/anime/stop000.bmp");
        assert_eq!(path(&s, 4), "__neko/anime/free000.bmp");
        s.neko.advance(&mut s.scene, 39);
        assert_eq!(path(&s, 3), "__neko/anime/stop002.bmp");
        s.neko.advance(&mut s.scene, 31);
        assert_eq!(path(&s, 4), "__neko/anime/free002.bmp");
        s.neko.advance(&mut s.scene, 2);
        assert!(!s.scene.pictures.contains_key(&3));
        assert_eq!(path(&s, 4), "__neko/anime/free003.bmp");
        s.neko.advance(&mut s.scene, 33);
        assert!(s.neko.fx.tracks.is_empty());
        Ok(())
    }
    #[test]
    fn para_scale_mask_cue_repeat_and_snapshot() -> Result<()> {
        let mut s = State::default();
        run(
            &mut s,
            121,
            &[
                2, 0, 90, 7, 2000, 1000, 8, 0, 1, 0, 0, 0, 0, 0, 1, 2, 24, 0, 64,
            ],
            b"se/change.ogg",
        )?;
        s.scene
            .pictures
            .insert(2, "__neko/Anime/Wind000.alp".into());
        let v = s.scene.layers([1280, 720]);
        assert_eq!(v[&layer(2)]["rect"], json!([80, 7, 40, 12]));
        s.neko.advance(&mut s.scene, 40);
        assert!(s.neko.fx.take_sounds().is_empty());
        let mut copy: State = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        assert!(copy.neko.fx.valid());
        for s in [&mut copy, &mut s] {
            for _ in 0..2 {
                s.neko.advance(&mut s.scene, 1);
                assert_eq!(path(s, 2), "__neko/Anime/Wind001.alp");
                assert!(
                    matches!(s.neko.fx.take_sounds().as_slice(),[Output::Sound(0x20002,name,false,64,0,0)] if name=="se/change.ogg")
                );
                s.neko.advance(&mut s.scene, 82);
                assert!(s.neko.fx.take_sounds().is_empty());
                s.neko.advance(&mut s.scene, 40);
            }
            assert!(!s.scene.pictures.contains_key(&2));
        }
        Ok(())
    }
    #[test]
    fn reverse_default_cue_and_portrait_bank() -> Result<()> {
        let mut s = State::default();
        let mut args = [0; 19];
        args[0] = 3;
        args[1] = 1;
        args[2] = 40;
        args[3] = 2;
        args[4] = 1000;
        args[5] = 1000;
        args[16] = 20;
        args[17] = -1;
        args[18] = 60;
        run(&mut s, 121, &args, b"")?;
        run(&mut s, 139, &args, b"")?;
        assert_eq!(path(&s, 3), "__neko/anime/wind002.bmp");
        assert_eq!(path(&s, 65539), "__neko/face/head002.bmp");
        assert_eq!(
            s.scene.layers([1280, 720])[&layer(65539)]["rect"],
            json!([10, 442, 20, 12])
        );
        s.neko.advance(&mut s.scene, 50);
        assert_eq!(path(&s, 65539), "__neko/face/head001.bmp");
        assert!(s.neko.fx.take_sounds().is_empty());
        s.neko.fx.clear_scene();
        assert!(!s.neko.fx.is_sequence(3));
        assert!(s.neko.fx.is_sequence(65539));
        s.neko.advance(&mut s.scene, 100);
        assert!(!s.neko.fx.is_sequence(65539));
        Ok(())
    }
    #[test]
    fn fixed_and_parallel_sound_use_catalog_cues_and_distinct_gain_rules() -> Result<()> {
        let table = b"#anime 4 anime/wind000.bmp 10 2 se/one.ogg 80
#anime 4 anime/free000.bmp 10 0 se/two.ogg 90";
        let mut s = State::default();
        with_table(&mut s, 117, &[2], b"", table)?;
        with_table(&mut s, 118, &[3], b"", table)?;
        let mut a = [0; 19];
        a[0] = 4;
        a[4..6].fill(1000);
        a[16] = 30;
        a[17] = -1;
        with_table(&mut s, 121, &a, b"", table)?;
        assert!(s.neko.fx.take_sounds().is_empty());
        s.neko.advance(&mut s.scene, 33);
        assert!(matches!(s.neko.fx.take_sounds().as_slice(),
            [Output::Sound(0x20003, p, false, 50, 0, 0)] if p == "se/two.ogg"));
        s.neko.advance(&mut s.scene, 33);
        assert!(matches!(s.neko.fx.take_sounds().as_slice(),
            [Output::Sound(0x20002, p, false, 50, 0, 0),
             Output::Sound(0x20004, q, false, 80, 0, 0)] if p == "se/one.ogg" && q == p));
        s.neko.advance(&mut s.scene, 33);
        assert!(s.neko.fx.take_sounds().is_empty());
        assert!(with_table(&mut s, 121, &a, b"", TABLE).is_err());
        assert_eq!(path(&s, 4), "__neko/anime/wind003.bmp");
        Ok(())
    }
    #[test]
    fn offset_counts_cp932_bytes_invalid_inputs_preserve_previous_sprite() -> Result<()> {
        let table = Catalog::parse(b"#anime 6 a/\x82\xa0_000_333.bmp 5")?;
        let first = table.find(121, "missing")?;
        assert_eq!(first.prefix, "a/あ_");
        assert_eq!(first.suffix, "_333.bmp");
        assert!(Catalog::parse(b"#anime 2 a.bmp 77").is_err());
        assert!(Catalog::parse(b"#anime 3 ../000.bmp 3").is_err());
        let mut s = State::default();
        run(&mut s, 117, &[2], b"")?;
        assert!(run(&mut s, 121, &[2], b"").is_err());
        assert_eq!(path(&s, 2), "__neko/anime/stop000.bmp");
        Ok(())
    }

    use crysirror_core::{Error, Result as IoResult};
    #[derive(Default)]
    struct Assets(BTreeMap<&'static str, Vec<u8>>);
    impl Assets {
        fn bmp(&mut self, path: &'static str, w: u32, h: u32) {
            let mut header = vec![0; 26];
            header[..2].copy_from_slice(b"BM");
            header[18..22].copy_from_slice(&w.to_le_bytes());
            header[22..].copy_from_slice(&h.to_le_bytes());
            self.0.insert(path, header);
        }
    }
    impl ClientStorage for Assets {
        fn read(&self, path: &VfsPath) -> IoResult<Vec<u8>> {
            assert_eq!(path.mount(), Mount::Asset);
            self.0.get(path.relative()).cloned().ok_or(Error::NotFound)
        }
        fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> IoResult<()> {
            unreachable!()
        }
        fn remove(&self, _: &VfsPath) -> IoResult<()> {
            unreachable!()
        }
        fn list(&self, mount: Mount, dir: &str) -> IoResult<Vec<String>> {
            assert_eq!(mount, Mount::Asset);
            let prefix = if dir.is_empty() {
                String::new()
            } else {
                format!("{dir}/")
            };
            Ok(self
                .0
                .keys()
                .filter_map(|name| Some(name.strip_prefix(&prefix)?.split('/').next()?.to_owned()))
                .collect())
        }
    }
    #[test]
    fn fixed_requires_all_frames_and_rebinds_after_restore() -> Result<()> {
        let mut fs = Assets::default();
        let mut s = State::default();
        run(&mut s, 117, &[3], b"")?;
        let source = "__neko/anime/stop000.bmp";
        fs.bmp(source, 20, 12);
        fs.bmp("__neko/anime/stop002.bmp", 32, 18);
        assert!(s.neko.fx.bind_sequence(3, &fs, source).is_err());
        fs.bmp("__neko/anime/Stop001.bmp", 22, 16);
        fs.0.insert("__neko/anime/Stop001.alp", vec![0; 22 * 16]);
        assert_eq!(s.neko.fx.bind_sequence(3, &fs, source)?, source);
        assert!(!s.neko.fx.sequence_dirty());
        s.neko.advance(&mut s.scene, 33);
        assert!(s.neko.fx.sequence_dirty());
        s.neko.fx.refresh_sequences(&mut s.scene, &fs)?;
        assert_eq!(path(&s, 3), "__neko/anime/Stop001.alp");
        assert_eq!(
            s.scene.layers([1280, 720])[&layer(3)]["rect"],
            json!([0, 0, 22, 16])
        );
        let mut loaded: State = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        assert!(!loaded.neko.fx.sequence_dirty());
        loaded.neko.advance(&mut loaded.scene, 33);
        loaded.neko.fx.refresh_sequences(&mut loaded.scene, &fs)?;
        assert_eq!(path(&loaded, 3), "__neko/anime/stop002.bmp");
        assert_eq!(loaded.scene.sprites[&3].size, Some([32, 18]));
        Ok(())
    }
    #[test]
    fn cfg_empty_cue_column_triggers_first_advance_not_first_draw() -> Result<()> {
        let mut fs = Assets::default();
        let table = b"#anime,3frames,anime/wind000.bmp,+10,,se/chime.ogg// comment\r\n";
        fs.0.insert("__neko/CFG/Anime_CFG.ini", table.to_vec());
        let loaded = Sequences::load(&fs, true, false)?;
        let entry = loaded.main.find(121, "anime/wind000.bmp")?;
        assert_eq!(entry.cue, 0);
        assert_eq!(entry.sound, "se/chime.ogg");
        let mut s = State::default();
        let args = [
            3, 0, 0, 0, 1000, 1000, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 25, -1, 67,
        ];
        with_table(&mut s, 121, &args, b"", table)?;
        let source = "__neko/anime/wind000.bmp";
        fs.bmp(source, 20, 12);
        // Dynamic setup only opens frame zero, unlike the fixed classes.
        assert_eq!(s.neko.fx.bind_sequence(3, &fs, source)?, source);
        s.neko.advance(&mut s.scene, 39);
        assert!(!s.neko.fx.sequence_dirty());
        assert!(s.neko.fx.take_sounds().is_empty());
        s.neko.advance(&mut s.scene, 1);
        assert!(s.neko.fx.refresh_sequences(&mut s.scene, &fs).is_err());
        fs.bmp("__neko/anime/wind001.bmp", 26, 12);
        s.neko.fx.refresh_sequences(&mut s.scene, &fs)?;
        assert_eq!(s.scene.sprites[&3].size, Some([26, 12]));
        assert!(
            matches!(s.neko.fx.take_sounds().as_slice(),[Output::Sound(0x20003,name,false,67,0,0)] if name=="se/chime.ogg")
        );
        s.neko.advance(&mut s.scene, 40);
        assert!(s.neko.fx.take_sounds().is_empty());
        Ok(())
    }

    #[test]
    fn portrait_keeps_catalog_sound_and_initial_draw_scale() -> Result<()> {
        let mut fs = Assets::default();
        fs.0.insert("cfg/init.ini", b"msgwinposx 40\nMsgWinPosY 412\n".to_vec());
        assert_eq!(Sequences::load(&fs, false, true)?.origin, Some([0, 412]));
        let mut s = State::default();
        let args = [
            3, 0, 50, 7, 2000, 2500, 7, 6, 1, 1, 0, 0, 0, 0, 0, 0, 25, 1, 12,
        ];
        with_table(&mut s, 139, &args, b"se/not-used.ogg", TABLE)?;
        assert_eq!(
            s.scene.layers([1280, 720])[&layer(65539)]["rect"],
            json!([20, 447, 20, 12])
        );
        s.neko.advance(&mut s.scene, 40);
        assert!(s.neko.fx.take_sounds().is_empty());
        s.neko.advance(&mut s.scene, 40);
        assert!(matches!(s.neko.fx.take_sounds().as_slice(),
            [Output::Sound(0x30003,name,false,100,0,0)] if name=="se/clock.ogg"));
        Ok(())
    }
}
