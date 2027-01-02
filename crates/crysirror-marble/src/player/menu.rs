// SPDX-License-Identifier: MPL-2.0
//! Scenario selector 00431b24 and guarded switch 00433dbc scan the same
//! brace records. The load/save opcodes call 0042d33c with mode 0/1.
use super::*;
use crysirror_core::image_processing::{ImageInput, ImageJob, ImageProcessState, ImageResource};
use std::sync::Arc;

// 00433760 / 00435f1c read BGR24 at the pointer from the first parts
// sheet. Rebuild the client-owned resource after restore, never serialize it.
#[derive(Default)]
pub(super) struct Palette {
    job: Option<ImageJob>,
    plane: Option<Arc<dyn ImageResource>>,
}
impl Palette {
    pub(super) fn pending(&self) -> bool {
        self.job.is_some()
    }
    fn sample(&self, x: i32, y: i32) -> Result<Option<[u8; 3]>> {
        let Some(plane) = &self.plane else {
            return Ok(None);
        };
        if x < 0 || y < 0 {
            return Ok(None);
        }
        Ok(plane
            .pixel_at([x as u32, y as u32])?
            .map(|[r, g, b, _]| [r & 240, g & 240, b & 240]))
    }
}
impl Player {
    pub(super) fn prepare_palette(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        let needs = matches!(&self.state.menu,Some(Menu::Map{entries,..}) if entries.iter().any(|r|r.palette.is_some()));
        if !needs {
            self.palette = Palette::default();
            return Ok(true);
        }
        if self.palette.plane.is_some() {
            return Ok(true);
        }
        let sheet = self.state.sheets[0]
            .as_ref()
            .context("clickmap palette requires partsload")?;
        let size = sheet.size.map(|n| n as u32);
        if self.palette.job.is_none() {
            let input = ImageInput::Asset {
                path: sheet.name.clone(),
                size,
                fingerprint: None,
            };
            self.palette.job = Some(
                h.image_metadata(self.id)?
                    .begin_process(input, b"[]".as_slice().into())?,
            );
        }
        match self.palette.job.as_mut().unwrap().poll()? {
            ImageProcessState::Pending => Ok(false),
            ImageProcessState::Failed(error) => bail!("Marble clickmap palette: {error}"),
            ImageProcessState::Ready(image) => {
                ensure!(
                    image.size() == size && image.client() == self.id,
                    "invalid Marble palette image"
                );
                self.palette.plane = Some(image);
                self.palette.job = None;
                Ok(true)
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) enum Menu {
    Catalogue(catalogue::Catalogue),
    Board(map::Board),
    Map {
        entries: Vec<Region>,
        timeout: Option<(u64, usize)>,
    },
    Branches(Vec<(String, usize)>),
    Slots {
        save: bool,
        occupied: [bool; 10],
        #[serde(default)]
        page: usize,
    },
}
pub(super) enum Receipt {
    Script(sidecar::Action, Script),
    Slots(bool, usize, Box<[Option<records::Details>; 10]>),
    Refresh(bool, usize),
    Empty,
    Saved,
    Viewer(Box<viewer::Viewer>),
    Gallery { names: Vec<String>, unlock: bool },
    Cleared(i32),
    Loaded(Vec<u8>),
}

pub(super) fn slot(i: usize) -> Result<VfsPath> {
    Ok(VfsPath::new(
        Mount::Save,
        &format!("marble-slot-{:02}.json", i + 1),
    )?)
}

impl Menu {
    fn len(&self) -> usize {
        match self {
            Self::Branches(entries) => entries.len(),
            Self::Catalogue(c) => c.len(),
            Self::Board(board) => board.points.len(),
            Self::Map { entries, .. } => entries.len(),
            Self::Slots { page, save, .. } => records::rows(*save, *page) + 1,
        }
    }
    pub(super) fn valid(&self, selected: usize) -> bool {
        if let Self::Slots { page, .. } = self {
            return *page < 10 && selected < self.len();
        }
        if let Self::Catalogue(c) = self {
            return c.valid() && selected < c.len();
        }
        if let Self::Map { entries, timeout } = self {
            return entries.len() < 32
                && entries.iter().all(Region::valid)
                && timeout.is_none_or(|(_, pc)| pc <= 65536)
                && (selected < entries.len()
                    || selected == 0 && entries.is_empty() && timeout.is_some());
        }
        self.len() <= 32
            && selected < self.len()
            && match self {
                Self::Board(board) => board.valid(),
                Self::Branches(entries) => {
                    entries.iter().all(|(s, pc)| s.len() < 192 && *pc <= 65536)
                }
                _ => true,
            }
    }
    fn caption(&self, i: usize) -> String {
        match self {
            Self::Branches(entries) => entries[i].0.clone(),
            Self::Catalogue(c) => c.caption(i),
            Self::Board(_) => String::new(),
            Self::Map { entries, .. } => entries[i].caption.clone(),
            Self::Slots { .. } if i + 1 == self.len() => "Cancel".into(),
            Self::Slots { page, .. } if page * 10 + i == records::QUICK => "Quick".into(),
            Self::Slots {
                save,
                occupied,
                page,
            } => format!(
                "{} {:02}{}",
                if *save { "Save" } else { "Load" },
                page * 10 + i + 1,
                if occupied[i] { "" } else { "   (empty)" }
            ),
        }
    }
    fn rect(&self, i: usize) -> [i32; 4] {
        if let Self::Map { entries, .. } = self {
            return entries[i].rect;
        }
        if let Self::Board(board) = self {
            return board.points[i].rect;
        }
        if matches!(self, Self::Slots { .. }) {
            return [58, 82 + i as i32 * 36, 684, 34];
        }
        let height = (560 / self.len() as i32).min(42);
        [
            100,
            300 - height * self.len() as i32 / 2 + height * i as i32,
            600,
            height - 1,
        ]
    }
    pub(super) fn highlights(
        &self,
        selected: usize,
        ops: &mut Vec<serde_json::Value>,
        offset: [i32; 2],
    ) {
        if let Self::Map { entries, .. } = self
            && let Some(active) = entries.get(selected)
        {
            for (i, part) in active.artwork.iter().enumerate() {
                ops.push(part.layer(380 + i as u32, offset));
            }
        }
    }
    pub(super) fn draw(
        &self,
        selected: usize,
        put: &mut impl FnMut(u32, [i32; 4], Option<serde_json::Value>),
    ) {
        if let Self::Board(board) = self {
            return board.draw(selected, put);
        }
        for i in 0..self.len() {
            if let Self::Map { entries, .. } = self
                && (!entries[i].artwork.is_empty() || entries[i].palette.is_some())
            {
                continue;
            }
            let mut r = self.rect(i);
            let id = 300 + 2 * i as u32;
            let color = if i == selected {
                [27, 84, 166, 245]
            } else {
                [12, 21, 36, 225]
            };
            put(id, r, Some(json!({"kind":"solid","color":color})));
            if r[2] <= 20 || r[3] <= 4 || self.caption(i).is_empty() {
                continue;
            }
            r[0] += 10;
            r[2] -= 20;
            put(
                id + 1,
                r,
                Some(
                    json!({"kind":"text","font":"default","color":[255,255,255,255],"size":(r[3]-3).min(24),"text":self.caption(i)}),
                ),
            );
        }
    }
}
impl State {
    // 00433dbc / 00436458 test guards in order, then run the
    // selected body. An unguarded row supplies the default branch.
    pub(super) fn named_switch(&mut self, script: &Script, name: &str) -> Result<()> {
        let end = script.group_end(self.cursor.line, name)?;
        for i in self.cursor.line..end - 1 {
            let Some(tail) = script.lines[i]
                .strip_prefix("{:")
                .and_then(|s| s.strip_prefix(name))
            else {
                continue;
            };
            if !tail.is_empty() {
                let Some(guard) = tail.strip_prefix('(') else {
                    continue;
                };
                let test = guard
                    .strip_suffix(')')
                    .context("unterminated named switch guard")?;
                if !self.vars.condition(test)? {
                    continue;
                }
            }
            self.cursor.line = i + 1;
            return Ok(());
        }
        self.cursor.line = end;
        Ok(())
    }
    pub(super) fn branches(&mut self, script: &Script, select: bool) -> Result<()> {
        let mut entries = vec![];
        for (i, line) in script.lines.iter().enumerate().skip(self.cursor.line) {
            if line.starts_with('}') {
                self.cursor.line = i + 1;
                if !entries.is_empty() {
                    self.menu = Some(Menu::Branches(entries));
                    self.selected = 0;
                }
                return Ok(());
            }
            let Some(mut caption) = line.strip_prefix('{') else {
                continue;
            };
            if let Some(rest) = caption.strip_prefix('(') {
                let (guard, body) = rest
                    .split_once(')')
                    .context("unterminated branch condition")?;
                if !self.vars.condition(guard)? {
                    continue;
                }
                caption = body;
            }
            if !select {
                if caption.is_empty() {
                    self.cursor.line = i + 1;
                    return Ok(());
                }
                continue;
            }
            if let Some(index) = caption.strip_prefix('$') {
                let n = index.parse::<usize>()?;
                caption = self.strings.get(n).context("invalid choice string slot")?;
            }
            ensure!(
                entries.len() < 32 && encoding_rs::SHIFT_JIS.encode(caption).0.len() < 64,
                "selection exceeds Marble limits"
            );
            entries.push((caption.to_owned(), i + 1));
        }
        bail!("unterminated Marble branch group")
    }
}
impl Player {
    pub(super) fn select(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        edges: u64,
    ) -> Result<Option<VmYield>> {
        let s = &mut self.state;
        let Some(menu) = &s.menu else { return Ok(None) };
        let n = menu.len();
        let wait = if let Menu::Map {
            timeout: Some((deadline, pc)),
            ..
        } = menu
        {
            if h.now_ms() >= *deadline {
                self.palette = Palette::default();
                s.cursor.line = *pc;
                s.menu = None;
                self.dirty = true;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            VmYield::WaitUntil(*deadline)
        } else {
            VmYield::WaitForInput
        };
        if n == 0 {
            return Ok(Some(wait));
        }
        let mut confirmed = edges & (buttons::ENTER | buttons::SPACE) != 0;
        let old = s.selected;
        let missed = self.pointer_missed;
        if edges & (buttons::UP | buttons::DOWN | buttons::ENTER | buttons::SPACE) != 0 {
            self.pointer_missed = false;
        }
        if edges & buttons::UP != 0 {
            s.selected = (old + n - 1) % n;
        } else if edges & buttons::DOWN != 0 {
            s.selected = (old + 1) % n;
        } else if edges & buttons::MOUSE_LEFT != 0
            || (edges == 0
                && matches!(menu, Menu::Map { .. } | Menu::Board(_))
                && self.hover != [input.pointer_x, input.pointer_y])
        {
            self.hover = [input.pointer_x, input.pointer_y];
            let pixel = self.palette.sample(input.pointer_x, input.pointer_y)?;
            if let Some(index) = (0..n).find(|&i| {
                if let Menu::Map { entries, .. } = menu
                    && let Some((key, _)) = entries[i].palette
                {
                    return pixel == Some(key);
                }
                let [x, y, w, h] = menu.rect(i);
                if let Menu::Map { entries, .. } = menu
                    && !entries[i].artwork.is_empty()
                {
                    return (x + 1..x + w - 1).contains(&input.pointer_x)
                        && (y + 1..y + h - 1).contains(&input.pointer_y);
                }
                (x..x + w).contains(&input.pointer_x) && (y..y + h).contains(&input.pointer_y)
            }) {
                s.selected = index;
                confirmed = edges & buttons::MOUSE_LEFT != 0
                    && (!matches!(menu, Menu::Slots { .. }) || index == n - 1);
                self.pointer_missed = false;
            } else {
                self.pointer_missed = matches!(menu, Menu::Map { .. });
            }
        } else if matches!(menu, Menu::Slots { .. } | Menu::Catalogue(_))
            && edges & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0
        {
            s.selected = n - 1;
            confirmed = true;
        }
        self.dirty |= s.selected != old || missed != self.pointer_missed;
        if !confirmed {
            return Ok(Some(wait));
        }
        let index = s.selected;
        self.dirty = true;
        match menu {
            Menu::Board(_) => {
                self.choose_map(h, index)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            Menu::Catalogue(_) => {
                self.choose_catalogue(index)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            Menu::Map { entries, .. } => {
                self.palette = Palette::default();
                s.cursor.line = entries[index].target;
                s.vars.system[10] = 0;
                s.menu = None;
            }
            Menu::Branches(entries) => {
                s.cursor.line = entries[index].1;
                s.vars.system[10] = 0;
                s.menu = None;
            }
            Menu::Slots { save, page, .. } if index < n - 1 => {
                let slot = page * 10 + index;
                let save = *save;
                if !save && self.records.info[index].is_none() {
                    return Ok(Some(VmYield::WaitForInput));
                }
                s.menu = None;
                s.selected = 0;
                self.slot_action(h, slot, save)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            Menu::Slots { .. } => s.menu = None,
        }
        s.selected = 0;
        Ok(None)
    }
}

// 00432ce8 / 004354a4 read MAP.S. The following brace headers use
// one-based row numbers even when a guard hides the preceding entry.
#[derive(Serialize, Deserialize)]
pub(super) struct Region {
    caption: String,
    target: usize,
    rect: [i32; 4],
    #[serde(default)]
    artwork: Vec<Part>,
    #[serde(default)]
    palette: Option<([u8; 3], i16)>,
}
impl Region {
    fn valid(&self) -> bool {
        let [x, y, w, h] = self.rect;
        self.palette
            .is_none_or(|(rgb, _)| self.artwork.is_empty() && rgb.iter().all(|v| v & 15 == 0))
            && self.artwork.len() <= 2
            && self.artwork.iter().all(Part::valid)
            && self.caption.len() <= 192
            && self.target <= 65536
            && (-32768..=32767).contains(&x)
            && (-32768..=32767).contains(&y)
            && (1..=65536).contains(&w)
            && (1..=65536).contains(&h)
    }
    fn parse(row: &str, caption: &str, target: usize, sheet: Option<&Image>) -> Result<Self> {
        let mut fields = row.split(',').map(str::trim);
        let name = fields.next().unwrap_or("");
        if let Some(key) = name.strip_prefix('$') {
            let sheet = sheet.context("clickmap palette requires partsload")?;
            ensure!(
                key.len() == 3 && key.bytes().all(|c| c.is_ascii_hexdigit()),
                "invalid Marble palette key"
            );
            let rgb = std::array::from_fn(|i| {
                (key.as_bytes()[i] as char).to_digit(16).unwrap() as u8 * 16
            });
            let cursor = fields
                .next()
                .context("missing Marble cursor")?
                .parse::<i16>()?;
            let region = Self {
                caption: caption.to_owned(),
                target,
                rect: [0, 0, sheet.size[0], sheet.size[1]],
                palette: Some((rgb, cursor)),
                artwork: vec![],
            };
            ensure!(
                fields.next().is_none() && region.valid(),
                "invalid Marble palette row"
            );
            return Ok(region);
        }
        let mut coord = || -> Result<i32> {
            Ok(fields
                .next()
                .context("missing clickmap corner")?
                .parse::<i16>()?
                .into())
        };
        let (x, y, right, bottom) = (coord()?, coord()?, coord()?, coord()?);
        let rect = [
            x.min(right),
            y.min(bottom),
            (right - x).abs() + 1,
            (bottom - y).abs() + 1,
        ];
        let mut artwork = Vec::new();
        if matches!(name, "*" | "#") {
            let sheet = sheet.context("clickmap artwork requires partsload")?;
            let [x, y, w, h] = rect;
            artwork.push(Part {
                image: sheet.clone(),
                coords: [x, y, x + w - 1, y + h - 1, x, y],
            });
            if name == "#" {
                let [l, t, r, b] = [coord()?, coord()?, coord()?, coord()?];
                let (dx, dy) = if fields.clone().next().is_none() {
                    (l, t)
                } else {
                    let dx = fields
                        .next()
                        .context("missing clickmap X")?
                        .parse::<i16>()?;
                    let dy = fields
                        .next()
                        .context("missing clickmap Y")?
                        .parse::<i16>()?;
                    (dx.into(), dy.into())
                };
                artwork.push(Part {
                    image: sheet.clone(),
                    coords: [l, t, r, b, dx, dy],
                });
            }
        }
        let caption = if caption.is_empty() { name } else { caption };
        let region = Self {
            palette: None,
            artwork,
            rect,
            caption: caption.to_owned(),
            target,
        };
        ensure!(
            fields.next().is_none() && region.valid(),
            "invalid Marble map region"
        );
        Ok(region)
    }
}
impl State {
    pub(super) fn click_map(
        &mut self,
        map: &Script,
        name: &str,
        caller: &Script,
        now: u64,
    ) -> Result<()> {
        let mut rows = map.lines.iter().skip(map.label(name)?);
        let n = rows
            .next()
            .context("missing Marble map count")?
            .trim()
            .parse::<usize>()?;
        ensure!((1..32).contains(&n), "Marble clickmap row count");
        let mut enabled = Vec::new();
        let mut timeout = None;
        let mut index = 0;
        for (pc, line) in caller.lines.iter().enumerate().skip(self.cursor.line) {
            if line.starts_with('}') {
                self.cursor.line = pc + 1;
                self.selected = 0;
                if !enabled.is_empty() || timeout.is_some() {
                    self.menu = Some(Menu::Map {
                        entries: enabled,
                        timeout,
                    });
                }
                return Ok(());
            }
            let Some(mut caption) = line.strip_prefix('{') else {
                continue;
            };
            let mut visible = true;
            if let Some(rest) = caption.strip_prefix('(') {
                let (condition, body) =
                    rest.split_once(')').context("missing clickmap guard end")?;
                visible = self.vars.condition(condition)?;
                caption = body;
            }
            if let Some(ticks) = caption.strip_prefix('@') {
                if visible {
                    let ms = u64::from(ticks.parse::<u32>()?) * 20;
                    timeout = Some((now.saturating_add(ms), pc + 1));
                }
                continue;
            }
            index += 1;
            ensure!(index <= n, "clickmap exceeds {n} regions");
            let row = rows.next().context("missing Marble clickmap row")?;
            if visible {
                enabled.push(Region::parse(
                    row,
                    caption,
                    pc + 1,
                    self.sheets[0].as_ref(),
                )?);
            }
        }
        bail!("unterminated Marble clickmap")
    }
}
