// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_core::service::{MediaPhase, MediaRequest};

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Services {
    pub capture: capture::Capture,
    pub animation: animation::Animation,
    pub dialogs: dialogs::Dialogs,
    pub drawing: drawing::Drawing,
    pub windows: windows::Windows,
    pub sound: sound::Sound,
    hot: BTreeMap<u8, ([i32; 4], u8, u16, [u8; 3])>,
    cursors: BTreeMap<u8, String>,
    cursor: u8,
    focus: Option<u8>,
    pub regions: regions::Regions,
    neighbors: BTreeMap<u8, [i32; 8]>,
    text_state: i32,
    seen: Vec<u8>,
    active_read: Option<usize>,
    read_marks: Vec<u8>,
    pointer_clip: Option<[i32; 4]>,
    pub chapter: String,
    pub wait_voice: bool,
    settings: BTreeMap<u32, u32>,
    menu: menu::Options,
    save: Vec<Vec<i32>>,
    pub text_focus: bool,
    pub menu_focus: bool,
    movie: Option<(String, [i32; 4], bool)>,
}

pub(crate) fn layer(id: ClientId, h: &mut dyn HostServices, op: Value) -> Result<()> {
    h.submit_engine(id, 1, &serde_json::to_vec(&json!({"layers":[op]}))?)?;
    Ok(())
}
impl Services {
    fn pointer(&self, x: i32, y: i32) -> [i32; 2] {
        if let Some([left, top, right, bottom]) = self.pointer_clip
            && right > left
            && bottom > top
        {
            [x.clamp(left, right - 1), y.clamp(top, bottom - 1)]
        } else {
            [x, y]
        }
    }
    pub fn poll_media(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        skip: bool,
    ) -> Result<bool> {
        let Some((surface, rect, shown)) = &mut self.movie else {
            return Ok(false);
        };
        let info = h.media_info(id, 1)?;
        if !skip {
            match info.phase {
                MediaPhase::Failed => bail!("movie decoding failed"),
                MediaPhase::Playing | MediaPhase::Loading => {
                    if !*shown && info.published_frames > 0 {
                        layer(
                            id,
                            h,
                            json!({"op":"put","layer":{"id":9000,"order":[9000,9000],"rect":rect,"paint":{"kind":"image","asset":surface}}}),
                        )?;
                        *shown = true;
                    }
                    return Ok(true);
                }
                MediaPhase::Ended | MediaPhase::Stopped => {}
            }
        }
        if *shown {
            layer(id, h, json!({"op":"remove","id":9000}))?;
        }
        h.media_request(id, MediaRequest::Remove { id: 1 })?;
        self.movie = None;
        Ok(false)
    }

    pub fn dispatch(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        audio: &mut PreparedAudioChannels,
        vm: &mut Machine,
        op: Op<'_>,
        script: &Script,
        input: InputFrame,
        keys: u64,
    ) -> Result<Option<VmYield>> {
        let modern = script.modern;
        let mut a = Args(op.args);
        match op.code {
            0x5c | 0x5d | 0x65 | 0x69 => return self.animation.command(id, h, vm, op.code, &mut a),
            0x09 => bail!(
                "external Windows program {}.EXE has no client-scoped launch capability",
                a.name()?
            ),
            0xb2 | 0xfd => {
                self.capture.start(op.code, vm, &mut a, &mut self.dialogs)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            0xf0 => vm.switch(id, h, &mut a)?,
            0x24 | 0xb0 | 0xb1 | 0xb3 => return self.dialogs.start(vm, op.code, &mut a),
            0x10..=0x18
            | 0x1a
            | 0x1b
            | 0x20
            | 0x21
            | 0x22
            | 0x23
            | 0x25..=0x2e
            | 0xa0
            | 0xa1
            | 0xa2
            | 0xa5
            | 0xae
            | 0xaf
            | 0xd6
            | 0xf8
            | 0xf9 => {
                if op.code == 0xa5 {
                    let n = Args(op.args).dword()? as usize;
                    ensure!(n <= 8 * 1024 * 1024, "history bank too large");
                    self.seen = vec![0; n.div_ceil(8)];
                }
                let mut meta = windows::MessageInfo::default();
                let result = self
                    .windows
                    .execute(id, h, vm, op.code, &mut a, &mut meta)?;
                if let Some(name) = meta.voice {
                    self.sound.inline_voice(h, audio, vm, &name)?;
                }
                if let Some(index) = meta.line {
                    let known = self
                        .seen
                        .get(index / 8)
                        .is_some_and(|v| v & (1 << (index % 8)) != 0);
                    let status = self.settings.entry(14).or_default();
                    *status = (*status & !1) | u32::from(known);
                }
                if matches!(op.code, 0x2b | 0x2c | 0xd6) {
                    self.text_state = self.windows.length()
                }
                return Ok(result);
            }
            0x50..=0x5b | 0x60..=0x63 => {
                return self.drawing.execute(id, h, vm, op.code, &mut a);
            }
            0x70..=0x7e | 0x90..=0x92 | 0x9f | 0xd7 | 0xda => {
                if op.code != 0x7a {
                    self.sound.execute(id, h, audio, vm, op.code, &mut a)?;
                }
                if op.code == 0x7a || (op.code == 0x77 && op.args.last() != Some(&1)) {
                    self.wait_voice = true;
                    return Ok(Some(VmYield::BudgetExhausted));
                }
            }
            0x5e | 0x5f => {
                // The drawing prefix and the sound tail share a deadline.
                let len = match a.0.first() {
                    Some(15..=18) => 41,
                    Some(28..=29) => 49,
                    Some(2..=14 | 19 | 24..=27) => 33,
                    _ => bail!("unsupported combined transition"),
                };
                let args = a.take(len)?;
                let mut prefix = Args(args);
                let result = self.drawing.execute(id, h, vm, 0x57, &mut prefix)?;
                let fade = match result {
                    Some(VmYield::WaitUntil(t)) => t.saturating_sub(h.now_ms()) as i32,
                    _ => 0,
                };
                if op.code == 0x5f {
                    audio.stop(h, 0, fade as f32)?;
                } else {
                    let repeat = vm.value(&mut a)? == 0;
                    let track = vm.value(&mut a)?;
                    if track > 0 {
                        self.sound.cd(id, h, audio, vm, track, repeat, fade)?;
                    } else {
                        self.sound.execute(
                            id,
                            h,
                            audio,
                            vm,
                            0x71,
                            &mut Args(&[u8::from(repeat), 0, 0, 0, 0]),
                        )?;
                    }
                }
                return Ok(result);
            }
            0x37 => {
                let (key, val) = if modern {
                    (a.dword()?, a.dword()?)
                } else {
                    (u32::from(a.byte()?), u32::from(a.byte()?))
                };
                ensure!(key < 256, "invalid ISF switch");
                self.settings.insert(key, val);
            }
            // 00411E20 stores a length and a densely packed inclusive
            // range. Keep the bank separate from the Windows save container.
            0x38 | 0x39 => {
                let lo = a.word()?;
                let hi = a.word()?;
                let count = (lo..=hi).count();
                let fs = h.storage(id)?;
                let path = VfsPath::new(Mount::Save, "ikura-flags.bin")?;
                if op.code == 0x38 {
                    let mut bytes = vec![0; 4 + count.div_ceil(8)];
                    bytes[..4].copy_from_slice(&(count as u32).to_le_bytes());
                    for (i, k) in (lo..=hi).enumerate() {
                        bytes[4 + i / 8] |= u8::from(vm.flag(k)) << (i % 8);
                    }
                    fs.write_atomic(&path, &bytes)?;
                } else {
                    let bytes = if fs.exists(&path) {
                        read_all(fs.open_read(&path)?.as_ref(), 8196)?
                    } else {
                        vec![0; 4]
                    };
                    ensure!(bytes.len() >= 4, "short packed flags");
                    let n = u32::from_le_bytes(bytes[..4].try_into()?) as usize;
                    ensure!(
                        n <= 65536 && bytes.len() == 4 + n.div_ceil(8),
                        "invalid packed flags"
                    );
                    for (i, k) in (lo..=hi).enumerate() {
                        vm.set_flag(k, i < n && bytes[4 + i / 8] & (1 << (i % 8)) != 0);
                    }
                }
            }
            0x3a => {
                let key = u32::from(a.byte()?);
                let rhs = u32::from(a.byte()?);
                let target = a.word()?;
                let v = self.settings.get(&key).copied().unwrap_or(0);
                let yes = match key {
                    0 | 14 => v == rhs,
                    13 => self.windows.status() == if rhs == 0 { 2 } else { 1 },
                    2..=7 | 9 | 12 | 15 => (v != 0) == (rhs != 0),
                    8 => (v != 1) == (rhs == 0),
                    10 => rhs != 0,
                    _ => bail!("unsupported switch comparison {key}"),
                };
                if yes {
                    vm.pc = script.label(target)?;
                }
            }
            0x4b => {
                let target = a.word()?;
                let selector = a.byte()?;
                let value = match selector {
                    0 => i32::from(h.now_ms() >= vm.deadline),
                    5 => i32::from(!audio.is_pending(1) && !h.audio_playing(id, 1)?),
                    10 => i32::from((keys | input.buttons_down) & buttons::CTRL != 0),
                    20 => self.text_state,
                    1..=3 | 6 | 7 | 11..=15 | 17..=19 => return Ok(None),
                    _ => bail!("unsupported status query {selector}"),
                };
                vm.set(target, value);
            }
            0x4c => {
                let source = a.word()?;
                let selector = a.byte()?;
                if selector == 20 {
                    self.text_state = vm.get(source);
                }
            }
            0x48 => {
                let size = [usize::from(a.word()?), usize::from(a.word()?)];
                let path = VfsPath::new(Mount::Save, "ikura-common.json")?;
                let fs = h.storage(id)?;
                self.save = if fs.exists(&path) {
                    let raw = read_all(fs.open_read(&path)?.as_ref(), 2 << 20)?;
                    serde_json::from_slice(&raw)?
                } else {
                    vec![vec![], vec![]]
                };
                ensure!(self.save.len() == 2, "invalid common state layout");
                for (values, count) in self.save.iter_mut().zip(size) {
                    values.resize(count, 0);
                }
            }
            0x49 | 0x4a => {
                let base = vm.value(&mut a)? as usize;
                let target = vm.value(&mut a)? as usize;
                let count = vm.value(&mut a)? as usize;
                let bank = a.byte()?;
                let group = self
                    .save
                    .get_mut(bank as usize)
                    .context("invalid common bank")?;
                ensure!(
                    target <= 65535 && count <= 65536 - target,
                    "invalid ISF transfer"
                );
                for (j, v) in group.iter_mut().skip(base).take(count).enumerate() {
                    let key = (target + j) as u16;
                    if op.code == 0x49 {
                        *v = if bank == 0 {
                            i32::from(vm.flag(key))
                        } else {
                            vm.get(key)
                        };
                    } else if bank == 0 {
                        vm.set_flag(key, *v != 0);
                    } else {
                        vm.set(key, *v);
                    }
                }
                if op.code == 0x49 {
                    h.storage(id)?.write_atomic(
                        &VfsPath::new(Mount::Save, "ikura-common.json")?,
                        &serde_json::to_vec(&self.save)?,
                    )?;
                }
            }
            0x80 => {
                self.cursors.insert(a.byte()?, a.name()?);
            }
            0x81 => {
                self.cursor = if modern {
                    vm.value(&mut a)? as u8
                } else {
                    a.byte()?
                }
            }
            0x82 => {
                let rect = drawing::rect(vm, &mut a)?;
                if rect == [0; 4] {
                    self.pointer_clip = None
                } else {
                    ensure!(rect[2] > rect[0] && rect[3] > rect[1], "empty pointer clip");
                    self.pointer_clip = Some(rect);
                }
            }
            0x83 => {
                let [x, y] = self.pointer(vm.value(&mut a)?, vm.value(&mut a)?);
                h.warp_pointer(id, x, y)?;
            }
            0x84 => {
                let index = a.byte()?;
                let r = drawing::rect(vm, &mut a)?;
                let enabled = a.byte()?;
                let condition = a.word()?;
                let data = a.take(3)?.try_into()?;
                self.hot.insert(index, (r, enabled, condition, data));
            }
            0x85 => {
                let mut input = input;
                let [x, y] = self.pointer(input.pointer_x, input.pointer_y);
                if x != input.pointer_x || y != input.pointer_y {
                    h.warp_pointer(id, x, y)?;
                    input.pointer_x = x;
                    input.pointer_y = y;
                }
                let hover = a.word()?;
                let click = a.word()?;
                let n = a.byte()?;
                let mode = a.byte()?;
                let valid = |index: u8| {
                    index < n
                        && self.hot.get(&index).is_some_and(|(_, kind, flag, _)| {
                            if *kind != 0 {
                                vm.get(*flag) != 0
                            } else {
                                vm.flag(*flag)
                            }
                        })
                };
                let region = self.regions.sample(id, input)?;
                let pointer = self
                    .hot
                    .iter()
                    .find_map(|(&index, &([x, y, r, b], _, _, _))| {
                        (valid(index)
                            && (region == Some(index)
                                || (input.pointer_x >= x
                                    && input.pointer_x < r
                                    && input.pointer_y >= y
                                    && input.pointer_y < b)))
                            .then_some(index)
                    });
                if let Some(arrow) = [buttons::UP, buttons::DOWN, buttons::LEFT, buttons::RIGHT]
                    .iter()
                    .position(|bit| keys & bit != 0)
                {
                    if let Some(selected) = self.focus.and_then(|index| self.neighbors.get(&index))
                    {
                        self.focus = selected
                            .iter()
                            .cycle()
                            .skip(arrow)
                            .step_by(4)
                            .take(2)
                            .filter_map(|&n| u8::try_from(n).ok())
                            .find(|&v| valid(v));
                    }
                } else if pointer.is_some() {
                    self.focus = pointer;
                }
                let selected = self.focus.filter(|&v| valid(v));
                vm.set(hover, selected.map_or(-1, i32::from));
                // 00426C20 returns -1 for cancel, 1 outside the current
                // target and 2 on confirmation. Mode 4 uses latched clicks.
                let pressed = if mode & 4 == 0 {
                    keys | input.buttons_down
                } else {
                    keys
                };
                let button = if pressed & buttons::MOUSE_LEFT != 0 {
                    if pointer.is_some() && pointer == selected {
                        2
                    } else {
                        1
                    }
                } else if pressed & (buttons::ENTER | buttons::SPACE) != 0 {
                    2
                } else if mode & 1 != 0 && pressed & buttons::MOUSE_RIGHT != 0 {
                    -1
                } else {
                    0
                };
                vm.set(click, button);
                if button == 0 && mode & 2 != 0 {
                    // Short and extended ISF headers have different sizes.
                    vm.pc = op.pc;
                }
                if n != 0 {
                    return Ok(Some(VmYield::BudgetExhausted));
                }
            }
            0x86 => {
                self.focus = None;
            }
            0x87 => {
                self.hot.clear();
                self.neighbors.clear();
            }
            0x88 => {
                let index = a.byte()? % 64;
                let mut values = [0; 8];
                for x in &mut values {
                    *x = vm.value(&mut a)? % 64;
                }
                self.neighbors.insert(index, values);
            }
            0x89 => self.focus = u8::try_from(vm.value(&mut a)?).ok(),
            0x8a => {
                let asset = drawing::graphic(vm, &a.name()?);
                let at = [vm.value(&mut a)?, vm.value(&mut a)?];
                self.regions.push(asset, at)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            0x8b => self.regions = Default::default(),
            0x8c => {
                self.regions.mask(&self.drawing, vm, &mut a)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            0x8f => self.neighbors.clear(),
            0x8d if modern => {
                // CLK is a separate wait following the message. Mode 1
                // carries the line index previously queried through A7.
                if !a.0.is_empty() {
                    let mode = a.byte()?;
                    ensure!(mode == 1, "unsupported click wait mode {mode}");
                    let index = vm.value(&mut a)? as usize;
                    ensure!(a.0.is_empty(), "unexpected click wait operands");
                    ensure!(index < self.seen.len() * 8, "read marker outside history");
                    self.seen[index / 8] |= 1 << (index % 8);
                }
                return Ok(Some(VmYield::WaitForInput));
            }
            0xa3 => {
                let i = a.dword()? as usize;
                ensure!(i < 8 * 1024 * 1024, "read marker exceeds budget");
                if self.active_read.is_none() {
                    self.active_read = Some(i);
                    let known = self
                        .read_marks
                        .get(i / 8)
                        .is_some_and(|b| b & (1 << (i % 8)) != 0);
                    let status = self.settings.entry(14).or_default();
                    *status = (*status & !2) | (u32::from(known) << 1);
                    if known {
                        self.settings.insert(8, 0);
                    }
                }
            }
            0xa4 => {
                if let Some(i) = self.active_read.take() {
                    ensure!(i < 8 * 1024 * 1024, "read marker exceeds budget");
                    if self.read_marks.len() <= i / 8 {
                        self.read_marks.resize(i / 8 + 1, 0);
                    }
                    self.read_marks[i / 8] |= 1 << (i % 8);
                }
            }
            0xa7 => {
                let var = a.word()?;
                let index = vm.value(&mut a)? as usize;
                let known = self
                    .seen
                    .get(index / 8)
                    .is_some_and(|v| v & (1 << (index % 8)) != 0);
                let status = (self.settings.get(&14).copied().unwrap_or(0) & 2) | u32::from(known);
                self.settings.insert(14, status);
                vm.set(var, status as i32);
            }
            0xa6 => {
                let volume = a.byte()?;
                let channel = a.word()?;
                let kind = a.word()?;
                ensure!(volume <= 100, "out-of-range audio gain");
                self.settings.insert(
                    0x10000 + u32::from(channel) * 256 + u32::from(kind),
                    u32::from(volume),
                );
            }
            0xe0..=0xe4 | 0xe7 | 0xe8 => self.menu.define(vm, op.code, &mut a)?,
            0xe5 => self.menu_focus = a.byte()? != 0,
            0xe6 if self.sound.open_options() => return Ok(Some(VmYield::BudgetExhausted)),
            0xe6 => self.menu_focus = false,
            0xf4 => self.text_focus = a.byte()? != 0,
            0xf5 => self.menu_focus = a.byte()? != 0,
            0xf7 => {
                let n =
                    a.0.iter()
                        .position(|b| *b == 0)
                        .unwrap_or(a.0.len())
                        .min(79);
                self.chapter = sjis(a.take(n)?)?;
            }
            0xf3 => {
                let mut rect = [0; 4];
                for v in &mut rect {
                    *v = vm.value(&mut a)?;
                }
                let name = a.name()?;
                let asset = h
                    .storage(id)?
                    .list(Mount::Asset, "")?
                    .into_iter()
                    .find(|f| {
                        f.eq_ignore_ascii_case(&name)
                            || ["avi", "mpg", "mpeg"]
                                .iter()
                                .any(|ext| f.eq_ignore_ascii_case(&format!("{name}.{ext}")))
                    })
                    .with_context(|| format!("missing movie {name}"))?;
                let surface = h.media_request(
                    id,
                    MediaRequest::Play {
                        id: 1,
                        asset,
                        looping: false,
                        audio: true,
                        gain: 1.0,
                    },
                )?;
                self.movie = Some((surface.relative().to_owned(), rect, false));
                return Ok(Some(VmYield::BudgetExhausted));
            }
            0xef if modern => self.sound.configure_voices(&mut a)?,
            _ => bail!("unsupported Ikura service"),
        }
        Ok(None)
    }
}
