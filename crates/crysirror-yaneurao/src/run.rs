// SPDX-License-Identifier: MPL-2.0
use super::*;
use display::choice_y;

fn asset(folder: &str, stem: &str, ext: &str) -> Result<String> {
    ensure!(
        !stem.is_empty() && !stem.contains(['/', '\\', ':', '\0']) && stem.len() < 256,
        "invalid SCR asset name"
    );
    Ok(format!("{folder}/{stem}.{ext}"))
}
impl Player {
    fn delay(&mut self, frames: i32) {
        self.state.wait = Wait::Until(
            self.state
                .tick
                .saturating_add(frames.max(0) as u64 * 1000 / 60),
        );
    }
    fn transition(&mut self, frames: i32) {
        self.dirty = true;
        self.delay(frames);
        self.transition_ms = frames.max(0) as u64 * 1000 / 60;
    }
    pub(super) fn map_input(
        &mut self,
        h: &mut dyn HostServices,
        keys: u64,
        [x, y]: [i32; 2],
    ) -> Result<bool> {
        if self.areas.is_none() {
            if self.mask_task.is_none() {
                let path = VfsPath::new(
                    Mount::Asset,
                    &asset("rdata", &self.state.scene.mask, "bmp")?,
                )?;
                let storage = h.storage(self.id)?;
                self.mask_task = Some(self.pool()?.spawn(move |cancel| {
                    let data = crysirror_resource::io::read_all_checked(
                        storage.open_asset(&path)?.as_ref(),
                        1 << 20,
                        &|| cancel.check(),
                    )?;
                    crysirror_image::indexed_plane::bmp_indices(&data, [640, 480])
                })?);
            }
            let Some(areas) = self.mask_task.as_mut().unwrap().poll_owner()? else {
                return Ok(false);
            };
            self.dirty = true;
            self.areas = Some(areas);
            self.mask_task = None;
        }
        if self.state.page == Page::Campus {
            let cal = &mut self.state.calendar;
            let old = cal.current;
            if keys & (buttons::DOWN | buttons::RIGHT) != 0 {
                cal.current = cal
                    .rooms
                    .keys()
                    .copied()
                    .find(|&k| k > old.unwrap_or(0))
                    .or_else(|| cal.rooms.keys().next().copied());
            } else if keys & (buttons::UP | buttons::LEFT) != 0 {
                cal.current = cal
                    .rooms
                    .keys()
                    .rev()
                    .copied()
                    .find(|&k| k < old.unwrap_or(0))
                    .or_else(|| cal.rooms.keys().next_back().copied());
            }
            if keys & buttons::MOUSE_LEFT != 0 && (0..640).contains(&x) && (0..480).contains(&y) {
                let id = self.areas.as_ref().unwrap()[y as usize * 640 + x as usize];
                if !cal.rooms.contains_key(&id) {
                    return Ok(false);
                }
                cal.current = Some(id);
            }
            self.dirty |= old != cal.current || self.state.painted.is_empty();
            if let Some(room) = cal.current
                && keys & ADVANCE != 0
            {
                self.choose_room(room)?;
            }
            return Ok(false);
        }
        if !(0..640).contains(&x) || !(0..480).contains(&y) {
            return Ok(false);
        }
        let id = self.areas.as_ref().unwrap()[y as usize * 640 + x as usize] as i32;
        if id == 0 || keys & ADVANCE == 0 {
            return Ok(false);
        }
        let Some(area) = self.state.scene.areas.get_mut(&id) else {
            return Ok(false);
        };
        ensure!(
            area.count > 0 && area.next < area.count,
            "invalid SCR area count"
        );
        self.state.cpu.pc = self
            .program
            .as_ref()
            .unwrap()
            .table_target(area.table, area.next)?;
        area.next = (area.next + 1).min(area.count - 1);
        Ok(true)
    }
    fn resume(
        &mut self,
        h: &mut dyn HostServices,
        keys: u64,
        p: [i32; 2],
        moved: bool,
    ) -> Result<bool> {
        match self.state.wait {
            Wait::Run => return Ok(true),
            Wait::Click => {
                let [x, y] = p;
                let standard = self.state.scene.mode == 0;
                let button = standard
                    && !self.state.scene.hidden
                    && keys & buttons::MOUSE_LEFT != 0
                    && (452..473).contains(&y);
                if button
                    && let Some(mode) = [444, 497, 550]
                        .iter()
                        .position(|&left| (left..left + 38).contains(&x))
                {
                    self.state.advance_mode = mode as u8;
                    self.file.set_mode(mode as u8);
                    self.dirty = true;
                    return Ok(false);
                }
                if keys & buttons::MOUSE_RIGHT != 0
                    || (button && self.state.advance_mode == 0 && (602..622).contains(&x))
                {
                    self.state.scene.hidden = !self.state.scene.hidden;
                    self.dirty = true;
                    return Ok(false);
                }
                if keys & ADVANCE == 0
                    && (self.state.scene.hidden
                        || (!standard || self.state.advance_mode != 2)
                            && self.state.scene.style != 1
                            && (!standard
                                || self.state.advance_mode != 1
                                || self.state.tick < self.state.auto_time
                                || self.audio.is_pending(2)
                                || h.audio_playing(self.id, 2)?))
                {
                    return Ok(false);
                }
                if self.state.scene.hidden {
                    self.state.scene.hidden = false;
                    self.dirty = true;
                    return Ok(false);
                }
            }
            Wait::Until(t) => {
                if self.state.tick < t && keys & ADVANCE == 0 {
                    return Ok(false);
                }
            }
            Wait::Sound(channel) => {
                if channel == 1 && keys & ADVANCE != 0 {
                    self.audio.stop(h, channel, 0.)?;
                } else if self.audio.is_pending(channel) || h.audio_playing(self.id, channel)? {
                    return Ok(false);
                }
            }
            Wait::Choice => {
                let s = &mut self.state.scene;
                let n = s.choices.len();
                ensure!(n > 0, "empty SCR selection");
                let [x, y] = p;
                let old = s.focus;
                if moved || keys & buttons::MOUSE_LEFT != 0 {
                    s.focus = (0..n).find(|&k| {
                        let top = choice_y(n) + 40 * k as i32;
                        (143..497).contains(&x) && (top..top + 34).contains(&y)
                    });
                }
                if keys & buttons::DOWN != 0 {
                    s.focus = Some(s.focus.map_or(0, |i| (i + 1) % n));
                }
                if keys & buttons::UP != 0 {
                    s.focus = Some((s.focus.unwrap_or(0) + n - 1) % n);
                }
                self.dirty |= old != s.focus;
                if keys & ADVANCE == 0 {
                    return Ok(false);
                }
                if keys & buttons::MOUSE_LEFT != 0 && s.focus.is_none() {
                    return Ok(false);
                }
                self.state.cpu.pc = s.choices[s.focus.unwrap_or(0)].1;
                s.focus = None;
                s.choices.clear();
                self.dirty = true;
                self.state.choices += 1;
            }
            Wait::Map => {
                if !self.map_input(h, keys, p)? {
                    return Ok(false);
                }
            }
        }
        self.state.wait = Wait::Run;
        Ok(true)
    }
    pub(super) fn run(
        &mut self,
        h: &mut dyn HostServices,
        keys: u64,
        p: [i32; 2],
        moved: bool,
        budget: u32,
    ) -> Result<()> {
        if !self.resume(h, keys, p, moved)? {
            return Ok(());
        }
        for _ in 0..budget {
            let pc = self.state.cpu.pc;
            let i = self.program.as_ref().unwrap().instruction(pc)?;
            self.state.cpu.pc = i.next;
            let [a, b, c, _] = i.n;
            let s = &mut self.state.scene;
            match i.op {
                0 | 5 => {
                    if let Some(target) = self.state.cpu.stack.pop() {
                        self.state.cpu.pc = target;
                    } else {
                        self.next_scene(h)?;
                        return Ok(());
                    }
                }
                1 => {
                    if !self.state.replaying {
                        self.catalog.mark(&mut self.file, &i.text, true);
                    }
                    self.state.label = i.text;
                }
                2 => {
                    if s.mode == 0 {
                        s.text.clear();
                    }
                    ensure!(s.text.len() + i.text.len() < 16384, "SCR text overflow");
                    let name = self
                        .state
                        .name
                        .split(|&b| b == 0)
                        .next()
                        .unwrap_or_default();
                    let (name, _) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(name);
                    s.text.push_str(&i.text.replace("?0", &name));
                    s.clear = false;
                    s.hidden = false;
                    s.speaker = s.next_speaker.take();
                    self.state.auto_time = self
                        .state
                        .tick
                        .saturating_add(900 + 40 * s.text.chars().count() as u64);
                    self.state.lines += 1;
                    self.dirty = true;
                    self.state.wait = Wait::Click;
                }
                3 => {
                    s.mode = 0;
                    s.style = 0;
                    s.large = false;
                    s.text.clear();
                    self.dirty = true;
                    return Ok(());
                }
                4 | 6..=10 | 0x28..=0x2e => self.state.cpu.control(&i)?,
                11 => match a {
                    0 => self.delay(b * 2),
                    1 => self.state.wait = Wait::Sound(1),
                    2 => self.state.wait = Wait::Sound(2),
                    _ => bail!("unknown SCR wait {a}"),
                },
                12 | 0x32 | 0x33 => {} // explicit fall-through arms in 0x40f860
                13 => s.clear = true,
                14 => {
                    s.mode = a;
                    s.large = false;
                }
                15 => s.style = a,
                16 => {
                    s.text.clear();
                    s.clear = false;
                    self.dirty = true;
                }
                17 => s.large = a != 0,
                18 => {
                    ensure!((0..9).contains(&a), "invalid speaker");
                    s.next_speaker = Some(a as u8);
                }
                19 | 22 => {
                    if !self.state.replaying {
                        self.catalog.mark(&mut self.file, &i.text, false);
                    }
                    s.bg = if i.text.eq_ignore_ascii_case("none") {
                        None
                    } else {
                        Some(asset("data/bg", &i.text, "bmp")?)
                    };
                    s.shift = [0; 2];
                    s.zoom = 0;
                    self.transition(if i.op == 19 { 0 } else { 32 });
                }
                20 | 21 => {
                    s.bg = None;
                    s.color = if i.op == 20 { 0 } else { 255 };
                    self.transition(a);
                }
                23 => {
                    match a {
                        0 | 1 => s.zoom = b,
                        2 | 3 => s.shift[(a - 2) as usize] = -b,
                        4 => {
                            s.shift = [0; 2];
                            s.zoom = 0;
                        }
                        _ => bail!("unknown SCR movement {a}"),
                    }
                    self.transition(c);
                }
                24 | 25 | 27 => {
                    let slot = s
                        .actors
                        .get_mut(a as usize)
                        .context("invalid SCR portrait")?;
                    *slot = if i.text.eq_ignore_ascii_case("none") {
                        None
                    } else {
                        Some(asset("data/chr", &i.text, "yga")?)
                    };
                    self.transition(if i.op == 24 { 0 } else { 32 });
                }
                26 | 28 => {
                    if a < 0 {
                        s.actors.fill(None);
                    } else {
                        *s.actors
                            .get_mut(a as usize)
                            .context("invalid SCR portrait")? = None;
                    }
                    self.transition(if i.op == 28 { 0 } else { 32 });
                }
                29 => {
                    s.choices.clear();
                    s.focus = None;
                }
                30 => {
                    ensure!(s.choices.len() < 32, "too many SCR choices");
                    s.choices.push((i.text, i.target));
                }
                31 => {
                    ensure!(!s.choices.is_empty(), "empty SCR choice");
                    self.state.wait = Wait::Choice;
                    self.dirty = true;
                }
                32 | 33 => {
                    if i.op == 33 {
                        s.text.clear();
                    }
                    self.fade = Some(if i.op == 32 { 0 } else { b.clamp(0, 255) as u8 });
                    self.transition(a.max(1));
                }
                34 => {
                    self.shake = Some(a.unsigned_abs().min(32) as u8);
                    self.transition(b.max(1));
                }
                35 => {
                    let name = self.tables.as_ref().unwrap().music(a as usize)?;
                    self.play(h, 0, name)?;
                    self.state.music = Some(a as usize);
                }
                36 => {
                    self.audio.stop(h, 0, 0.)?;
                    self.state.music = None;
                }
                37 => self.play(h, 1, format!("data/se/{a:04}.wav"))?,
                38 => self.audio.stop(h, 1, 0.)?,
                39 => self.play(h, 2, asset("vdata", &i.text, "ogg")?)?,
                47 => {
                    s.mask = i.text;
                    s.areas.clear();
                    self.areas = None;
                    self.mask_task = None;
                }
                48 => {
                    ensure!((0..16).contains(&a) && c > 0, "invalid SCR hotspot");
                    s.areas.insert(
                        a,
                        Area {
                            cursor: b,
                            table: i.target,
                            count: c as usize,
                            next: 0,
                        },
                    );
                }
                49 => {
                    self.state.cpu.call(i.next)?;
                    self.state.wait = Wait::Map;
                }
                52 => {
                    ensure!((0..42).contains(&a), "invalid room preview");
                    self.state.cpu.global.insert(94, a);
                    self.state.panel_until = Some(self.state.tick.saturating_add(68 * 1000 / 60));
                    self.dirty = true;
                    return Ok(());
                }
                _ => bail!("unknown SCR instruction at {pc:#x}"),
            }
            if !matches!(self.state.wait, Wait::Run) {
                if self.state.scene.clear {
                    self.state.scene.text.clear();
                    self.state.scene.clear = false;
                    self.dirty = true;
                }
                return Ok(());
            }
        }
        Ok(())
    }
}
