// SPDX-License-Identifier: MPL-2.0
//! Per-installation read, replay and preference state is independent of the
//! scenario save. Only the serial I/O worker opens or replaces save files.
use super::menu::slot;
use super::*;
use crysirror_core::service::{
    CivilTimeQuery, CivilTimeState, ClientStorage, TextInputSessionHandle, TextInputSessionSpec,
};
use std::collections::BTreeMap;

// 00449002..00449026 enumerate 1..=98 for save and 1..=99 for load.
// Both quick-save handlers (00430a94 and 00432fdc) write file 99.
pub(super) const QUICK: usize = 98;
pub(super) fn rows(save: bool, page: usize) -> usize {
    if page == 9 {
        if save { 8 } else { 9 }
    } else {
        10
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub volume: [u8; 3],
    pub master: u8,
    pub mute: [bool; 3],
    pub swap: bool,
    pub fast_graphics: bool,
    pub speakers: BTreeMap<String, u8>,
    pub keep_voice: bool,
    pub stop_unread: bool,
    pub stop_choice: bool,
    pub suppress: bool,
    pub speed: u8,
    pub right: u8,
    pub wheel_rewind: bool,
    pub font: u16,
    pub bold: bool,
    pub pace: Option<u32>,
    pub tint: [u8; 4],
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            volume: [100; 3],
            master: 100,
            mute: [false; 3],
            swap: false,
            fast_graphics: false,
            speakers: Default::default(),
            keep_voice: true,
            stop_unread: false,
            stop_choice: true,
            suppress: true,
            speed: 4,
            right: 0,
            wheel_rewind: false,
            font: 19,
            bold: false,
            pace: None,
            tint: [255; 4],
        }
    }
}
impl Preferences {
    pub fn gain(&self, ch: u32, speaker: &str) -> f32 {
        let bus = ch.min(2) as usize;
        if self.mute[bus] {
            return 0.0;
        }
        let volume = f32::from(self.volume[bus]) * f32::from(self.master) / 10000.;
        if ch == 1 {
            volume * f32::from(*self.speakers.get(speaker).unwrap_or(&100)) / 100.
        } else {
            volume
        }
    }
}
#[derive(Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Global {
    seen: BTreeSet<String>,
    visited: BTreeSet<String>,
    marks: BTreeSet<u32>,
    events: BTreeSet<usize>,
    prefs: Preferences,
}
impl Global {
    fn path() -> Result<VfsPath> {
        Ok(VfsPath::new(Mount::Save, "marble-system.json")?)
    }
    pub fn read(fs: &dyn ClientStorage) -> Result<Option<Self>> {
        let path = Self::path()?;
        if !fs.exists(&path) {
            return Ok(None);
        }
        let f = fs.open_read(&path)?;
        let bytes = crysirror_resource::io::read_all_checked(f.as_ref(), 2 << 20, &|| Ok(()))?;
        let data: Self = serde_json::from_slice(&bytes)?;
        let p = &data.prefs;
        ensure!(
            data.seen.len() <= 4000
                && data.visited.len() <= 2000
                && data
                    .seen
                    .iter()
                    .chain(&data.visited)
                    .all(|n| component(n).is_ok())
                && data.marks.last().is_none_or(|n| *n <= 80000)
                && data.events.last().is_none_or(|n| *n < 1000)
                && (1..=16).contains(&p.speed)
                && (1..=512).contains(&p.font)
                && p.master <= 100
                && p.right <= 4
                && p.pace.is_none_or(|n| n <= 10)
                && p.speakers.len() <= 256
                && p.speakers.keys().all(|k| k.len() <= 192)
                && p.volume
                    .iter()
                    .chain(p.speakers.values())
                    .all(|v| *v <= 100),
            "invalid Marble system data"
        );
        Ok(Some(data))
    }
    pub fn merge(&self, s: &mut State) {
        s.seen.extend(self.seen.iter().cloned());
        s.visited.extend(self.visited.iter().cloned());
        s.marks.extend(&self.marks);
        s.vars.merge_events(&self.events);
    }
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub(super) struct Details {
    pub title: String,
    pub date: String,
    pub comment: String,
    pub music_frame: Option<u64>,
}
fn inspect(bytes: &[u8]) -> Result<Details> {
    #[derive(Deserialize)]
    struct Header {
        #[serde(default)]
        details: Details,
    }
    let (_, header): (serde::de::IgnoredAny, Header) = serde_json::from_slice(bytes)?;
    let d = header.details;
    ensure!(
        d.comment.chars().count() <= 15 && d.title.len() <= 192 && d.date.len() <= 48,
        "invalid Marble save details"
    );
    Ok(d)
}
fn read_slot(fs: &dyn ClientStorage, i: usize) -> Result<Vec<u8>> {
    let f = fs.open_read(&slot(i)?)?;
    Ok(crysirror_resource::io::read_all_checked(
        f.as_ref(),
        2 << 20,
        &|| Ok(()),
    )?)
}
#[derive(Default)]
pub(super) struct Records {
    pub global: Option<Global>,
    pub writer: Option<Task<()>>,
    pub changed: bool,
    pub info: [Option<Details>; 10],
    pub editing: Option<(TextInputSessionHandle, String)>,
    pub delete: bool,
    pub overwrite: bool,
    pub refresh: bool,
    pub date: Option<(usize, Box<dyn CivilTimeQuery>)>,
}
impl Player {
    pub fn sync_progress(&mut self, h: &mut dyn HostServices) -> Result<()> {
        if let Some(task) = &mut self.records.writer {
            if task.poll_owner()?.is_none() {
                return Ok(());
            }
            self.records.writer = None;
        }
        if !self.records.changed || !self.state.progress_loaded {
            return Ok(());
        }
        self.records.changed = false;
        let next = Global {
            seen: self.state.seen.clone(),
            visited: self.state.visited.clone(),
            marks: self.state.marks.clone(),
            events: self.state.vars.events(),
            prefs: self.ui.prefs.clone(),
        };
        if self.records.global.as_ref() == Some(&next) {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&next)?;
        ensure!(bytes.len() <= 2 << 20, "Marble system data limit");
        let fs = h.storage(self.id)?;
        self.records.writer = Some(self.progress_pool.spawn(move |cancel| {
            cancel.check()?;
            fs.write_atomic(&Global::path()?, &bytes)?;
            Ok(())
        })?);
        self.records.global = Some(next);
        Ok(())
    }
    pub(super) fn install_progress(&mut self, global: Global) {
        global.merge(&mut self.state);
        self.ui.prefs = global.prefs.clone();
        self.text_settings.normal = self.ui.prefs.font;
        self.records.global = Some(global);
    }
    pub fn open_slots(&mut self, h: &mut dyn HostServices, save: bool) -> Result<()> {
        let page = self.ui.slot_focus.unwrap_or(0) / 10;
        ensure!(page < 10, "Marble save page");
        let fs = h.storage(self.id)?;
        self.records.delete = false;
        self.records.overwrite = false;
        self.slots = Some(self.pool.spawn(move |cancel| {
            let mut info = std::array::from_fn(|_| None);
            for (row, detail) in info.iter_mut().take(rows(save, page)).enumerate() {
                let i = page * 10 + row;
                cancel.check()?;
                if fs.exists(&slot(i)?) {
                    *detail = Some(inspect(&read_slot(fs.as_ref(), i)?)?);
                }
            }
            Ok(Receipt::Slots(save, page, Box::new(info)))
        })?);
        Ok(())
    }
    pub fn slot_action(&mut self, h: &mut dyn HostServices, i: usize, save: bool) -> Result<()> {
        ensure!(i <= QUICK, "Marble save index");
        if save {
            match h.begin_civil_time(self.id) {
                Ok(q) => {
                    ensure!(q.client() == self.id, "foreign Marble clock");
                    self.records.date = Some((i, q));
                    return Ok(());
                }
                Err(Error::Unsupported(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
        self.finish_slot(h, i, save, String::new())
    }
    pub(super) fn poll_date(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        let Some((i, q)) = &mut self.records.date else {
            return Ok(false);
        };
        let date = match q.poll()? {
            CivilTimeState::Pending => return Ok(true),
            CivilTimeState::Ready(d) => {
                ensure!(d.client == self.id, "foreign Marble date");
                format!(
                    "{:04}/{:02}/{:02} {:02}:{:02}",
                    d.year, d.month, d.day, d.hour, d.minute
                )
            }
            CivilTimeState::Failed(e) => bail!("Marble save clock: {e}"),
        };
        let i = *i;
        self.records.date = None;
        self.finish_slot(h, i, true, date)?;
        Ok(true)
    }
    pub(super) fn music_position(&self, h: &dyn HostServices) -> Result<Option<u64>> {
        Ok(if self.state.music > 0 {
            match h.audio_info(self.id, 0) {
                Ok(v) => v.map(|a| a.position_frames),
                Err(Error::Unsupported(_)) => None,
                Err(e) => return Err(e.into()),
            }
        } else {
            None
        })
    }
    fn finish_slot(
        &mut self,
        h: &mut dyn HostServices,
        i: usize,
        save: bool,
        date: String,
    ) -> Result<()> {
        let path = slot(i)?;
        let fs = h.storage(self.id)?;
        let snapshot = if save {
            self.state.details = Details {
                title: self.state.title.clone(),
                date,
                comment: if i == QUICK {
                    "Quick Save".into()
                } else {
                    self.records.info[i % 10]
                        .as_ref()
                        .map(|d| d.comment.clone())
                        .unwrap_or_default()
                },
                music_frame: self.music_position(h)?,
            };
            Some(self.snapshot()?)
        } else {
            None
        };
        self.slots = Some(self.pool.spawn(move |cancel| {
            cancel.check()?;
            if let Some(data) = snapshot {
                fs.write_atomic(&path, &data)?;
                Ok(Receipt::Saved)
            } else if fs.exists(&path) {
                Ok(Receipt::Loaded(read_slot(fs.as_ref(), i)?))
            } else {
                Ok(Receipt::Empty)
            }
        })?);
        Ok(())
    }
    pub fn slot_controls(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        keys: &mut u64,
    ) -> Result<bool> {
        let edges = *keys;
        let Some(Menu::Slots { save, page, .. }) = self.state.menu else {
            return Ok(false);
        };
        let row = self.state.selected;
        let i = page * 10 + row;
        let click = edges & buttons::MOUSE_LEFT != 0;
        let hit = |x, y, w, h| click && interface::inside(input, [x, y, w, h]);
        let cancel = edges & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0;
        let confirm = edges & buttons::SPACE != 0 && self.records.editing.is_none()
            || edges & buttons::ENTER != 0
            || hit(508, 530, 115, 36);
        if let Some((handle, value)) = &mut self.records.editing {
            if edges & buttons::BACKSPACE != 0 {
                value.pop();
            }
            for c in h
                .take_text_input_committed(self.id, *handle)?
                .chars()
                .filter(|c| !c.is_control())
            {
                if value.chars().count() < 15 {
                    value.push(c)
                }
            }
            self.dirty = true;
            if confirm || cancel || hit(636, 530, 115, 36) {
                let (handle, comment) = self.records.editing.take().unwrap();
                h.release_text_input_session(self.id, handle)?;
                if confirm {
                    let fs = h.storage(self.id)?;
                    self.slots = Some(self.pool.spawn(move |cancel| {
                        cancel.check()?;
                        let mut raw: serde_json::Value =
                            serde_json::from_slice(&read_slot(fs.as_ref(), i)?)?;
                        raw[1]["details"]["comment"] = json!(comment);
                        let bytes = serde_json::to_vec(&raw)?;
                        ensure!(bytes.len() <= 2 << 20, "Marble slot exceeds limit");
                        fs.write_atomic(&slot(i)?, &bytes)?;
                        Ok(Receipt::Refresh(save, i))
                    })?);
                }
            }
            return Ok(true);
        }
        if self.records.delete {
            if cancel || hit(636, 530, 115, 36) || confirm {
                self.records.delete = false;
                self.dirty = true;
                if confirm {
                    let fs = h.storage(self.id)?;
                    self.slots = Some(self.pool.spawn(move |cancel| {
                        cancel.check()?;
                        fs.remove(&slot(i)?)?;
                        Ok(Receipt::Refresh(save, i))
                    })?);
                }
            }
            return Ok(true);
        }
        if self.records.overwrite {
            if confirm || cancel || hit(636, 530, 115, 36) {
                self.records.overwrite = false;
                self.dirty = true;
                if confirm {
                    *keys = buttons::ENTER;
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        let prev = edges & (buttons::PAGE_UP | buttons::WHEEL_UP | buttons::LEFT) != 0
            || hit(491, 480, 100, 36);
        let next = edges & (buttons::PAGE_DOWN | buttons::WHEEL_DOWN | buttons::RIGHT) != 0
            || hit(615, 480, 124, 36);
        if prev || next {
            let page = if prev {
                (page + 9) % 10
            } else {
                (page + 1) % 10
            };
            self.ui.slot_focus = Some(page * 10);
            self.open_slots(h, save)?;
            return Ok(true);
        }
        if hit(636, 530, 115, 36) {
            *keys = buttons::ESCAPE;
            return Ok(false);
        }
        if confirm {
            *keys = buttons::ENTER;
        }
        if row < rows(save, page) && self.records.info[row].is_some() {
            if confirm && save {
                self.records.overwrite = true;
                self.dirty = true;
                return Ok(true);
            }
            if hit(60, 530, 152, 36) || edges & buttons::DELETE != 0 {
                self.records.delete = true;
                self.dirty = true;
                return Ok(true);
            }
            if hit(224, 530, 174, 36) || edges & buttons::TAB != 0 {
                let handle = h.open_text_input_session(
                    self.id,
                    TextInputSessionSpec {
                        capture: true,
                        max_committed_bytes: 128,
                        cursor_area: Some([70, 528, 410, 34]),
                        ..Default::default()
                    },
                )?;
                self.records.editing = Some((
                    handle,
                    self.records.info[row].as_ref().unwrap().comment.clone(),
                ));
                self.dirty = true;
                return Ok(true);
            }
        }
        Ok(false)
    }
}
