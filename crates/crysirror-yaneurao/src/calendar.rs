// SPDX-License-Identifier: MPL-2.0
//! The original executable drives days and room visits outside the SCR VM.
//! Its data/rdata RVAs equal raw file offsets for this specific Windows build.
use super::*;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) enum Stage {
    #[default]
    Prologue,
    Morning,
    Fixed,
    Room,
    Evening,
    LastAm,
    LastPm,
    Search(usize),
    Ending(Option<String>),
    Movie(usize, String),
    Credits,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Calendar {
    pub stage: Stage,
    pub counters: [u32; 12],
    pub rooms: BTreeMap<u8, Visit>,
    pub current: Option<u8>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Visit {
    person: usize,
    slot: usize,
    sequence: u32,
    label: String,
}
pub(super) struct Tables(Vec<u8>);
impl Tables {
    pub fn read(bytes: Vec<u8>) -> Result<Self> {
        ensure!(
            bytes.starts_with(b"MZ") && bytes.len() >= 0xc3400,
            "unsupported SCR executable layout"
        );
        let tables = Self(bytes);
        ensure!(
            tables.name(0xc02e8)? == "ST04" && tables.name(0xbf3c8)? == "sdata/bgm/dummy.ogg",
            "unknown SCR calendar profile"
        );
        Ok(tables)
    }
    pub(super) fn word(&self, offset: usize) -> Result<u32> {
        let b = self
            .0
            .get(offset..)
            .and_then(|b| b.get(..4))
            .context("short calendar field")?;
        Ok(u32::from_le_bytes(b.try_into()?))
    }
    pub fn music(&self, id: usize) -> Result<String> {
        ensure!(id < 23, "invalid SCR music id");
        let name = self.name(0xbf3c8 + 4 * id)?;
        let stem = name
            .strip_prefix("sdata/bgm/")
            .and_then(|s| s.strip_suffix(".ogg"))
            .context("invalid SCR music path")?;
        ensure!(
            !stem.is_empty() && !stem.contains(['/', '\\', ':']),
            "invalid SCR music name"
        );
        Ok(name)
    }
    fn pointer(&self, at: usize) -> Result<usize> {
        let value = self.word(at)?;
        ensure!(
            (0x4b5000..0x4c5000).contains(&value),
            "invalid SCR table reference"
        );
        Ok((value - 0x400000) as usize)
    }
    pub(super) fn caption(&self, at: usize) -> Result<String> {
        if self.word(at)? == 0 {
            return Ok(String::new());
        }
        let bytes = self
            .0
            .get(self.pointer(at)?..)
            .context("invalid replay title")?;
        let n = bytes
            .iter()
            .take(128)
            .position(|&c| c == 0)
            .context("unterminated replay title")?;
        let (s, bad) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&bytes[..n]);
        ensure!(!bad, "invalid replay title");
        Ok(s.into_owned())
    }
    pub(super) fn name(&self, at: usize) -> Result<String> {
        if self.word(at)? == 0 {
            return Ok(String::new());
        }
        let value = self.0.get(self.pointer(at)?..).context("SCR table name")?;
        let n = value
            .iter()
            .take(64)
            .position(|&c| c == 0)
            .context("unterminated table name")?;
        Ok(std::str::from_utf8(&value[..n])?.to_owned())
    }
    fn rooms(&self, base: usize, calendar: &mut Calendar) -> Result<()> {
        calendar.rooms.clear();
        // 0x408a30 alternates the two event banks in actor order.
        for actor in 0..6 {
            for slot in [actor, actor + 6] {
                let mut at = base + 12 + slot * 12;
                let count = self.0[at] as usize;
                if count != 0 {
                    let n = (calendar.counters[slot] as usize) % count;
                    at = self.pointer(at + 4)? + 12 * n;
                }
                let field = self.word(at)?;
                let room = (field >> 8) as u8;
                if room == 0 {
                    continue;
                }
                ensure!(room < 42, "invalid SCR room");
                calendar.rooms.insert(
                    room,
                    Visit {
                        person: actor,
                        slot,
                        sequence: field & 255,
                        label: self.name(at + 4)?,
                    },
                );
            }
        }
        Ok(())
    }
}
impl Player {
    pub(super) fn label(&mut self, label: &str) -> Result<()> {
        self.state.cpu.pc = *self
            .program
            .as_ref()
            .unwrap()
            .labels
            .get(label)
            .with_context(|| format!("missing SCR label {label}"))?;
        self.state.cpu.stack.clear();
        self.state.scene = Scene::default();
        self.state.wait = Wait::Run;
        self.state.page = Page::Game;
        self.dirty = true;
        self.fade = None;
        Ok(())
    }
    fn day(&self) -> i32 {
        self.state.cpu.global.get(&0).copied().unwrap_or(3)
    }
    fn best(&self) -> usize {
        let mut high = -1;
        let mut best = 0;
        for n in 0..4 {
            let score = *self.state.cpu.global.get(&(10 + n)).unwrap_or(&0);
            if score > high {
                high = score;
                best = n as usize;
            }
        }
        best
    }
    fn campus(&mut self, last: bool) -> Result<()> {
        self.state.page = Page::Campus;
        self.state.scene = Scene {
            mask: "map_map0".into(),
            ..Default::default()
        };
        self.areas = None;
        self.mask_task = None;
        self.fade = None;
        self.dirty = true;
        let calendar = &mut self.state.calendar;
        if last {
            calendar.rooms.clear();
            for room in 1..42 {
                let label = self.tables.as_ref().unwrap().name(0xc12c8 + 4 * room)?;
                if !label.is_empty() {
                    calendar.rooms.insert(
                        room as u8,
                        Visit {
                            label,
                            person: 0,
                            slot: 0,
                            sequence: 0,
                        },
                    );
                }
            }
            if let Stage::Search(route) = calendar.stage {
                let goal = self.tables.as_ref().unwrap().0[0xc1235 + route * 12];
                calendar.rooms.entry(goal).or_insert(Visit {
                    label: String::new(),
                    person: 0,
                    slot: 0,
                    sequence: 0,
                });
            }
        }
        calendar.current = calendar.rooms.keys().next().copied();
        Ok(())
    }
    pub(super) fn next_scene(&mut self, h: &mut dyn HostServices) -> Result<()> {
        use Stage::*;
        if self.state.replaying {
            self.audio.shutdown(h)?;
            self.state.replaying = false;
            self.state.page = Page::Replay;
            self.state.wait = Wait::Run;
            self.fade = None;
            self.dirty = true;
            return Ok(());
        }
        for _ in 0..12 {
            let day = self.day();
            ensure!((3..=28).contains(&day), "invalid SCR day {day}");
            let base = 0xc02e8 + 156 * day.saturating_sub(4).max(0) as usize;
            let t = self.tables.as_ref().unwrap();
            let name = match self.state.calendar.stage.clone() {
                Prologue | Evening => {
                    if day == 28 {
                        self.state.calendar.stage = LastAm;
                        if self.best() == 0
                            && self.state.cpu.global.get(&14).copied().unwrap_or(0) >= 20
                        {
                            "EVE28AM".into()
                        } else {
                            continue;
                        }
                    } else {
                        return self.start_day(day + 1);
                    }
                }
                Morning => {
                    let label = t.name(base + 4)?;
                    if label.is_empty() {
                        self.state.calendar.stage = Room;
                        continue;
                    }
                    self.state.calendar.stage = Fixed;
                    label
                }
                Room if !self.state.calendar.rooms.is_empty() => return self.campus(false),
                Room | Fixed => {
                    self.state.calendar.stage = Evening;
                    t.name(base + 8)?
                }
                LastAm => {
                    self.state.calendar.stage = LastPm;
                    "EVE28PM".into()
                }
                LastPm => {
                    let route = [0, 1, 2, 5][self.best()];
                    self.state.cpu.global.insert(2, 3);
                    self.state.cpu.global.insert(94, 10);
                    self.state.calendar.stage = Search(route);
                    return self.campus(true);
                }
                Search(_) => return self.campus(true),
                Movie(index, epilogue) => {
                    self.state.calendar.stage = Ending(Some(epilogue));
                    self.audio.shutdown(h)?;
                    if let Some(path) = self.endings[index].clone()
                        && self.begin_movie(h, path, Page::EndingMovie)
                    {
                        return Ok(());
                    }
                    continue;
                }
                Ending(Some(epilogue)) => {
                    self.state.calendar.stage = Credits;
                    epilogue
                }
                Ending(None) | Credits => {
                    self.finish(h)?;
                    return self.enter_title(h);
                }
            };
            if !name.is_empty() {
                return self.label(&name);
            }
        }
        bail!("empty SCR schedule")
    }
    pub(super) fn start_day(&mut self, day: i32) -> Result<()> {
        ensure!((4..=28).contains(&day), "invalid SCR day");
        let base = 0xc02e8 + 156 * (day - 4) as usize;
        self.state.cpu.global.insert(0, day);
        self.checkpoint();
        self.state.cpu.global.insert(2, 3);
        self.state.cpu.global.insert(94, 14);
        self.state.calendar.stage = Stage::Morning;
        let t = self.tables.as_ref().unwrap();
        t.rooms(base, &mut self.state.calendar)?;
        let label = t.name(base)?;
        if !label.is_empty() {
            self.label(&label)
        } else {
            let fixed = t.name(base + 4)?;
            ensure!(!fixed.is_empty(), "missing SCR day entry");
            self.state.calendar.stage = Stage::Fixed;
            self.label(&fixed)
        }
    }
    pub(super) fn choose_room(&mut self, room: u8) -> Result<()> {
        let cal = &mut self.state.calendar;
        let Some(visit) = cal.rooms.get(&room).cloned() else {
            return Ok(());
        };
        self.state
            .cpu
            .global
            .insert(94, if room == 11 { 10 } else { room as i32 });
        let mut name = visit.label;
        if let Stage::Search(route) = cal.stage {
            let t = self.tables.as_ref().unwrap();
            let base = 0xc1370 + 24 * route;
            if room == t.0[0xc1235 + 12 * route] {
                let score = self
                    .state
                    .cpu
                    .global
                    .get(&(t.word(base)? as i32))
                    .copied()
                    .unwrap_or(0);
                let flag = self.state.cpu.global.get(&22).copied().unwrap_or(0);
                let variant = if flag != [0, 0, 1, 1, 1, 0][route] {
                    2
                } else if score >= t.word(base + 4)? as i32 {
                    0
                } else {
                    1
                };
                name = t.name(base + 8 + variant * 4)?;
                cal.stage = if variant == 0 {
                    Stage::Movie(usize::from(route != 0), t.name(base + 20)?)
                } else {
                    Stage::Ending(None)
                };
            } else {
                let remaining = self.state.cpu.global.entry(2).or_default();
                *remaining -= 1;
                if *remaining <= 0 {
                    name = t.name(base + 16)?;
                    cal.stage = Stage::Ending(None);
                }
            }
        } else {
            cal.counters[visit.slot] = visit.sequence;
            cal.rooms.retain(|_, other| {
                other.person != visit.person
                    && !(matches!(other.person, 3 | 4) && matches!(visit.person, 3 | 4))
            });
            if visit.slot >= 6 {
                let remaining = self.state.cpu.global.entry(2).or_default();
                *remaining -= 1;
                if *remaining <= 0 {
                    cal.rooms.retain(|_, other| other.slot < 6);
                }
            }
            if self.state.cpu.global.get(&0) == Some(&28) {
                cal.rooms.clear();
            }
        }
        self.label(&name)
    }
}

impl Calendar {
    pub fn valid(&self) -> bool {
        !matches!(self.stage,Stage::Search(i) if i>=6)
            && !matches!(self.stage,Stage::Movie(i,_) if i>=2)
            && self
                .rooms
                .iter()
                .all(|(&room, v)| room < 42 && v.slot < 12 && v.person < 6)
    }
}

#[cfg(test)]
impl Tables {
    pub fn check_schedule(&self, p: &Program) -> Result<()> {
        for day in 0..25 {
            let base = 0xc02e8 + 156 * day;
            for offset in [0, 4, 8] {
                let label = self.name(base + offset)?;
                ensure!(
                    label.is_empty() || p.labels.contains_key(&label),
                    "unknown day label {label}"
                );
            }
            let mut cal = Calendar::default();
            for n in 0..=12 {
                cal.counters.fill(n);
                self.rooms(base, &mut cal)?;
                for visit in cal.rooms.values() {
                    ensure!(
                        p.labels.contains_key(&visit.label),
                        "unknown room label {}",
                        visit.label
                    );
                }
            }
        }
        Ok(())
    }
}
