// SPDX-License-Identifier: MPL-2.0
//! Wish title, message controls and numbered save records.
use super::*;
use crate::display::{image, solid, text, wrap};
use crysirror_core::service::{
    CivilTime, CivilTimeQuery, CivilTimeState, StorageWrite, StorageWriteState, civil_weekday,
};
use view::inside;

const SIZE: usize = 0x1600;
const SLOTS: usize = 30;
const Y: i32 = 338;
const BUTTONS: [[i32; 4]; 9] = [
    [2, Y + 7, 33, 27],
    [2, Y + 36, 33, 26],
    [2, Y + 64, 33, 26],
    [2, Y + 92, 33, 25],
    [606, Y + 11, 28, 18],
    [606, Y + 33, 28, 18],
    [606, Y + 55, 28, 18],
    [606, Y + 77, 28, 18],
    [606, Y + 99, 28, 18],
];
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Controls {
    pub menu: Option<Menu>,
    selected: usize,
    #[serde(skip)]
    overwrite: Option<usize>,
    hover: Option<usize>,
    pub history: Vec<String>,
    pub back: usize,
    pub fast: bool,
    pub auto: bool,
    pub next: u64,
    plain: bool,
    pub no_fx: bool,
}
#[derive(Copy, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(super) enum Menu {
    Save,
    Load,
    Options,
}
pub(super) enum Pending {
    Clock(usize, Box<dyn CivilTimeQuery>),
    Write(usize, Vec<u8>, Box<dyn StorageWrite>),
}
fn file(n: usize) -> String {
    format!("data/usersavefile{n:2}.sav")
}
fn signature(n: usize) -> [u8; 4] {
    format!("SW{n:2}").as_bytes().try_into().unwrap()
}
fn word(d: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([d[i], d[i + 1]])
}
fn integer(d: &[u8], i: usize) -> i32 {
    i32::from_le_bytes(d[i..i + 4].try_into().unwrap())
}
fn encode(s: &Session, n: usize, t: CivilTime) -> Result<Vec<u8>> {
    ensure!(
        n < SLOTS && s.playing && !s.line.is_empty() && s.pc > 0,
        "not at a Wish line"
    );
    let mut d = vec![0; SIZE];
    d[..4].copy_from_slice(&signature(n));
    d[SIZE - 4..].copy_from_slice(&signature(n));
    let date = [
        u16::try_from(t.year)?,
        t.month.into(),
        civil_weekday(t.year, t.month, t.day)
            .context("bad date")?
            .into(),
        t.day.into(),
        t.hour.into(),
        t.minute.into(),
        t.second.into(),
        t.millisecond,
        s.scene,
    ];
    for (i, v) in date.iter().enumerate() {
        d[6 + 2 * i..8 + 2 * i].copy_from_slice(&v.to_le_bytes());
    }
    d[24..28].copy_from_slice(&u32::try_from(s.pc - 1)?.to_le_bytes());
    for (&k, v) in s.flags.range(..256) {
        let at = 28 + 4 * k as usize;
        d[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, pic) in s.pictures.iter().enumerate() {
        let Some((x, path)) = pic else { continue };
        let layer = if i == 4 { 3 } else { i };
        let at = 0x41c + layer * 32;
        ensure!(
            path.len() < 32
                && path.is_ascii()
                && path.starts_with("gr/")
                && !path[3..].contains(['/', '\\', ':', '\0']),
            "invalid Wish layer name"
        );
        d[at..at + path.len()].copy_from_slice(path.as_bytes());
        if (1..=2).contains(&i) {
            d[0x4dc + i - 1] = match x {
                160 => 2,
                320 => 3,
                480 => 4,
                _ => bail!("invalid Wish anchor"),
            };
        }
    }
    d[0x4e0] = s.cd.unwrap_or_default();
    for (i, line) in s.ui.history.iter().rev().take(16).enumerate() {
        let at = 0x4f9 + i * 0x110 + 16;
        let (bytes, _, errors) = encoding_rs::SHIFT_JIS.encode(line);
        if !errors && bytes.len() < 256 {
            d[at..at + bytes.len()].copy_from_slice(&bytes);
        }
    }
    Ok(d)
}
fn decode_slot(book: &Book, n: usize, d: &[u8]) -> Result<Session> {
    ensure!(
        n < SLOTS && d.len() == SIZE && d[..4] == signature(n) && d[SIZE - 4..] == signature(n),
        "invalid Wish slot"
    );
    let scene = word(d, 22);
    let pc = usize::try_from(integer(d, 24))?;
    let script = book.code.get(&scene).context("unknown Wish scene")?;
    ensure!(pc < script.len(), "invalid Wish save PC");
    let mut s = Session {
        playing: true,
        scene,
        pc,
        cd: (d[0x4e0] != 0).then_some(d[0x4e0]),
        ..Default::default()
    };
    for k in 0..256 {
        let v = integer(d, 28 + 4 * k);
        if v != 0 {
            s.flags.insert(k as u16, v);
        }
    }
    for layer in 0..4 {
        let at = 0x41c + 32 * layer;
        let name = &d[at..at + 32];
        let end = name
            .iter()
            .position(|&v| v == 0)
            .context("unterminated Wish asset")?;
        if end == 0 {
            continue;
        }
        let key = decode(&name[..end])?.replace('\\', "/");
        ensure!(
            key.to_ascii_lowercase().starts_with("gr/") && !key[3..].contains(['/', '\\', ':']),
            "invalid Wish image"
        );
        let x = if (1..=2).contains(&layer) {
            match d[0x4dc + layer - 1] {
                2 => 160,
                4 => 480,
                _ => 320,
            }
        } else {
            320
        };
        s.pictures[if layer == 3 { 4 } else { layer }] = Some((x, key));
    }
    for i in (1..16).rev() {
        let at = 0x4f9 + i * 0x110 + 16;
        let text = d[at..at + 256]
            .split(|&x| x == 0)
            .next()
            .unwrap_or_default();
        if !text.is_empty()
            && let Ok(line) = decode(text)
        {
            s.ui.history.push(line);
        }
    }
    Ok(s)
}
pub(super) fn slots(
    book: &Book,
    fs: &dyn ClientStorage,
    check: &dyn Fn() -> Result<()>,
) -> Result<BTreeMap<usize, Vec<u8>>> {
    let mut out = BTreeMap::new();
    for n in 0..SLOTS {
        check()?;
        let name = file(n);
        let reader = if fs.metadata(Mount::Save, &name)?.is_some() {
            fs.open_read(&VfsPath::new(Mount::Save, &name)?)?
        } else if fs.metadata(Mount::Asset, &name)?.is_some() {
            fs.open_asset(&VfsPath::new(Mount::Asset, &name)?)?
        } else {
            continue;
        };
        if reader.len()? != SIZE as u64 {
            continue;
        }
        let data = crysirror_resource::io::read_all_checked(reader.as_ref(), SIZE as u64, check)?;
        if decode_slot(book, n, &data).is_ok() {
            out.insert(n, data);
        }
    }
    Ok(out)
}
fn cell(menu: Menu, n: usize) -> [i32; 4] {
    if menu == Menu::Options {
        [136, 140 + n as i32 * 52, 368, 42]
    } else {
        [28 + n as i32 % 3 * 196, 48 + n as i32 / 3 * 38, 190, 34]
    }
}
const CLOSE: [i32; 4] = [236, 432, 168, 36];
impl Controls {
    pub fn preferences(&self) -> Self {
        Self {
            plain: self.plain,
            no_fx: self.no_fx,
            auto: self.auto,
            ..Default::default()
        }
    }
    pub fn open(&mut self, menu: Menu) {
        self.menu = Some(menu);
        self.selected = 0;
        self.overwrite = None;
        self.fast = false;
        self.hover = None;
    }
    pub fn valid(&self) -> bool {
        self.history.len() <= 16
            && self.back <= self.history.len().saturating_sub(1)
            && self.selected < SLOTS
            && self.hover.is_none_or(|v| v < BUTTONS.len())
    }
    pub fn message(&self, book: &Book, ops: &mut Vec<Value>, line: &str) -> Result<()> {
        let path = book.path(if self.plain { "gr/i0.yga" } else { "gr/i1.yga" })?;
        let mut panel = image(10, path, [0, Y, 640, 132]);
        panel["layer"]["uv"] = json!([0., 0., 1., 132. / 480.]);
        ops.push(panel);
        let shown = if self.back > 0 {
            &self.history[self.history.len() - 1 - self.back]
        } else {
            line
        };
        ops.push(text(14, &wrap(shown, 540, 20), [50, Y + 18, 544, 108], 20));
        for (i, [x, y, w, h]) in BUTTONS.into_iter().enumerate() {
            if self.hover != Some(i) && !(i == 8 && self.fast) {
                continue;
            }
            let (u, v) = if i < 4 {
                (x, 136 + y - Y)
            } else {
                (x - 560, 136 + y - Y)
            };
            let mut item = image(30 + i as u32, path, [x, y, w, h]);
            item["layer"]["uv"] = json!([
                u as f32 / 640.,
                v as f32 / 480.,
                (u + w) as f32 / 640.,
                (v + h) as f32 / 480.
            ]);
            ops.push(item);
        }
        Ok(())
    }
    pub fn overlay(&self, b: &Book, ops: &mut Vec<Value>) {
        let Some(menu) = self.menu else { return };
        ops.push(solid(50, [0, 0, 640, 480], [10, 14, 28, 255]));
        ops.push(text(
            51,
            match menu {
                Menu::Options => "Options",
                Menu::Save => "Save",
                Menu::Load => "Load",
            },
            [278, 12, 220, 32],
            24,
        ));
        let options = [
            ("Auto advance", self.auto),
            ("Plain message box", self.plain),
            ("Disable effects", self.no_fx),
        ];
        for n in 0..if menu == Menu::Options { 3 } else { SLOTS } {
            let [x, y, w, h] = cell(menu, n);
            let caption = if menu == Menu::Options {
                let (label, v) = options[n];
                format!("{label}   {}", if v { "On" } else { "Off" })
            } else if self.overwrite == Some(n) {
                format!("{:02} Overwrite?", n + 1)
            } else if let Some(d) = b.slots.get(&n) {
                format!(
                    "{:02}  {:02}/{:02} {:02}:{:02}",
                    n + 1,
                    word(d, 8),
                    word(d, 12),
                    word(d, 14),
                    word(d, 16)
                )
            } else {
                format!("{:02}  ---", n + 1)
            };
            let id = 52 + 2 * n as u32;
            ops.push(solid(id, [x, y, w, h], view::button(n == self.selected)));
            ops.push(text(id + 1, &caption, [x + 12, y + 5, w - 18, h - 4], 18));
        }
        ops.push(solid(112, CLOSE, view::button(false)));
        ops.push(text(113, "Back", [295, 436, 100, 30], 20));
    }
}
impl Machine {
    pub(super) fn poll_write(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        match self.pending.as_mut() {
            None => return Ok(false),
            Some(Pending::Clock(n, query)) => match query.poll()? {
                CivilTimeState::Pending => {}
                CivilTimeState::Failed(e) => bail!("Wish time: {e}"),
                CivilTimeState::Ready(t) => {
                    let data = encode(&self.s, *n, t)?;
                    let path = VfsPath::new(Mount::Save, &file(*n))?;
                    let write = h
                        .storage(self.id)?
                        .begin_write_atomic(&path, Arc::from(data.as_slice()))?;
                    self.pending = Some(Pending::Write(*n, data, write));
                }
            },
            Some(Pending::Write(n, data, write)) => match write.poll()? {
                StorageWriteState::Pending => {}
                StorageWriteState::Failed(e) => bail!("Wish save: {e}"),
                StorageWriteState::Ready => {
                    self.book
                        .as_mut()
                        .unwrap()
                        .slots
                        .insert(*n, std::mem::take(data));
                    self.pending = None;
                    self.s.ui.menu = None;
                    self.dirty = true;
                    return Ok(false);
                }
            },
        }
        Ok(true)
    }
    pub(super) fn menu_input(
        &mut self,
        h: &mut dyn HostServices,
        keys: u64,
        p: [i32; 2],
        moved: bool,
    ) -> Result<bool> {
        let s = &mut self.s;
        let menu = s.ui.menu.unwrap();
        let click = keys & buttons::MOUSE_LEFT != 0;
        self.dirty |= moved || keys != 0;
        if keys & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0 || click && inside(CLOSE, p) {
            s.ui.menu = None;
            return Ok(false);
        }
        let n = if menu == Menu::Options { 3 } else { SLOTS };
        let stride = if n == 3 { 1 } else { 3 };
        let hit = (0..n).find(|&i| inside(cell(menu, i), p));
        if moved && let Some(i) = hit {
            s.ui.selected = i
        }
        for (key, d) in [
            (buttons::UP, n - stride),
            (buttons::DOWN, stride),
            (buttons::LEFT, n - 1),
            (buttons::RIGHT, 1),
        ] {
            if keys & key != 0 {
                s.ui.selected = (s.ui.selected + d) % n;
            }
        }
        if s.ui.overwrite != Some(s.ui.selected) {
            s.ui.overwrite = None;
        }
        let Some(i) = (if click {
            hit
        } else if keys & ADVANCE != 0 {
            Some(s.ui.selected)
        } else {
            None
        }) else {
            return Ok(false);
        };
        match menu {
            Menu::Save => {
                if self.book.as_ref().unwrap().slots.contains_key(&i) && s.ui.overwrite != Some(i) {
                    s.ui.selected = i;
                    s.ui.overwrite = Some(i);
                } else {
                    s.ui.overwrite = None;
                    self.pending = Some(Pending::Clock(i, h.begin_civil_time(self.id)?));
                }
            }
            Menu::Load => {
                let b = self.book.as_ref().unwrap();
                let Some(data) = b.slots.get(&i) else {
                    return Ok(false);
                };
                let mut loaded = decode_slot(b, i, data)?;
                loaded
                    .flags
                    .extend(s.flags.range(256..).map(|(&k, &v)| (k, v)));
                loaded.held = s.held;
                loaded.ui.auto = s.ui.auto;
                loaded.ui.plain = s.ui.plain;
                loaded.ui.no_fx = s.ui.no_fx;
                for channel in 0..3 {
                    self.audio.stop(h, channel, 0.)?;
                }
                if let Some(track) = loaded.cd
                    && let Some(path) = b.cd_track(track)
                {
                    self.audio.begin(h, sound(0, path, true)?)?;
                }
                loaded.painted = std::mem::take(&mut s.painted);
                *s = loaded;
                return Ok(true);
            }
            Menu::Options => match i {
                0 => s.ui.auto = !s.ui.auto,
                1 => s.ui.plain = !s.ui.plain,
                _ => s.ui.no_fx = !s.ui.no_fx,
            },
        }
        Ok(false)
    }
    pub(super) fn message_input(s: &mut Session, dirty: &mut bool, keys: u64, p: [i32; 2]) -> bool {
        let hit = BUTTONS.iter().position(|&r| inside(r, p));
        if hit != s.ui.hover {
            s.ui.hover = hit;
            *dirty = true;
        }
        let item = if keys & buttons::F5 != 0 {
            Some(0)
        } else if keys & buttons::F9 != 0 {
            Some(1)
        } else if keys & buttons::UP != 0 {
            Some(4)
        } else if keys & buttons::DOWN != 0 {
            Some(5)
        } else if keys & buttons::MOUSE_LEFT != 0 {
            hit
        } else {
            None
        };
        if item.is_none() && s.ui.back > 0 && keys & ADVANCE != 0 {
            s.ui.back = 0;
            *dirty = true;
            return true;
        }
        let Some(i) = item else { return false };
        *dirty = true;
        match i {
            0 => s.ui.open(Menu::Save),
            1 => s.ui.open(Menu::Load),
            2 => s.ui.open(Menu::Options),
            3 | 7 => {
                s.hidden = true;
                s.ui.fast = false
            }
            4 => s.ui.back = (s.ui.back + 1).min(s.ui.history.len().saturating_sub(1)),
            5 => s.ui.back = s.ui.back.saturating_sub(1),
            6 => {
                s.ui.back = 0;
                return false;
            }
            _ => {
                s.ui.back = 0;
                s.ui.fast = !s.ui.fast;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wish_title_hit_regions_match_sheet() {
        for n in 0..4 {
            let rect = view::row(false, false, 4, n);
            let y = 320 + n as i32 * 32;
            assert!(inside(rect, [216, y]) && inside(rect, [423, y + 31]));
            assert!(!inside(rect, [320, y + 32]) && !inside(rect, [424, y + 16]));
        }
    }
    #[test]
    fn message_controls_consume_navigation_before_advance() {
        let mut s = Session::default();
        s.ui.history = vec!["a".into(), "b".into()];
        let mut dirty = false;
        for (i, expected) in [(4, 1), (5, 0)] {
            let [x, y, _, _] = BUTTONS[i];
            assert!(Machine::message_input(
                &mut s,
                &mut dirty,
                buttons::MOUSE_LEFT,
                [x + 3, y + 3]
            ));
            assert_eq!(s.ui.back, expected);
        }
        assert!(!Machine::message_input(
            &mut s,
            &mut dirty,
            buttons::MOUSE_LEFT,
            [320, 412]
        ));
        assert!(Machine::message_input(
            &mut s,
            &mut dirty,
            buttons::MOUSE_LEFT,
            [14, 354]
        ));
        assert_eq!(s.ui.menu, Some(Menu::Save));
    }
    #[test]
    fn wish_slot_roundtrip_and_reject_invalid_pc() {
        let mut book = Book::default();
        book.code
            .insert(8, vec![Op::ClearText, Op::Line("A".into())]);
        let mut s = Session {
            scene: 8,
            playing: true,
            pc: 2,
            line: "A".into(),
            cd: Some(7),
            ..Default::default()
        };
        s.pictures[1] = Some((480, "gr/actor.yga".into()));
        s.pictures[4] = Some((320, "gr/event.jpg".into()));
        s.flags.insert(255, -3);
        s.ui.history = vec!["B".into(), "A".into()];
        for n in [0, 29] {
            let stamp = CivilTime {
                client: ClientId(1),
                unix_ms: 0,
                utc_offset_seconds: 0,
                year: 2002,
                month: 3,
                day: 15,
                hour: 17,
                minute: 55,
                second: 42,
                millisecond: 18,
            };
            let mut data = encode(&s, n, stamp).unwrap();
            assert_eq!(data.len(), 0x1600);
            let restored = decode_slot(&book, n, &data).unwrap();
            assert_eq!(restored.pc, 1);
            assert_eq!(restored.cd, s.cd);
            assert_eq!(restored.pictures, s.pictures);
            assert_eq!(restored.flags, s.flags);
            assert_eq!(restored.ui.history, ["B"]);
            assert!(decode_slot(&book, 1, &data).is_err());
            data[24..28].fill(0xff);
            assert!(decode_slot(&book, n, &data).is_err());
        }
    }
}
