// SPDX-License-Identifier: MPL-2.0
//! CHANGE.exe system dispatcher 0042b39d–0042bd40. Native routines own
//! synchronous windows. The host keeps the script suspended between ticks
//! and performs file operations on its serial storage worker.
use crate::{
    Player,
    movie::Movie,
    vm::{Action, State},
};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::{HostServices, InputFrame, buttons},
    vm::VmYield,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::VecDeque;

mod skin;
pub(super) use skin::Skins;

const LIMIT: usize = 8 << 20;
const MENU: u32 = 5350;
#[derive(Default, Serialize, Deserialize)]
pub(super) struct System {
    // The selection snapshot (opcode 75) is a separate bank. Neither
    // pending UI nor the fast slot belongs to a saved continuation.
    #[serde(skip)]
    quick: Option<Vec<u8>>,
    #[serde(skip)]
    panel: Option<Panel>,
    #[serde(skip)]
    preview: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    saved_at: Option<String>,
    lines: VecDeque<String>,
    #[serde(default)]
    details: VecDeque<LineDetails>,
    #[serde(default)]
    pub(super) cue: Option<String>,
}
#[derive(Default, Serialize, Deserialize)]
struct LineDetails {
    speaker: bool,
    voice: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    Menu,
    ClearSave,
    Extra(Page),
    Calendar {
        henshin: bool,
        alternate: bool,
    },
    Route {
        available: u8,
    },
    Preview {
        group: u8,
        item: u8,
    },
    ClosePreview,
    Config,
    Options,
    Save,
    Load,
    Title,
    Quit,
    ExitReplay,
    History,
    // 0042b641 and 0042b87b both show a 700 ms status rectangle.
    Quick {
        load: bool,
        rect: [i32; 4],
        until: u64,
    },
}
const GROUPS: [(&str, i32); 8] = [
    ("A", 12),
    ("B", 16),
    ("C", 14),
    ("D", 20),
    ("E2", 7),
    ("F", 13),
    ("E1", 5),
    ("G", 28),
];
const FILMS: [&str; 9] = [
    "a08", "a17", "b06", "b15", "b17", "c03", "c16", "d17", "d18",
];
#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Hub,
    Groups,
    Items(u8),
    Movies,
    Versions(u8),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Select {
    Back,
    Open(Page),
    Card(u8, u8),
    Play(u8, &'static str),
    Calendar,
    Info,
}
struct Panel {
    saving: Option<(usize, Box<dyn crysirror_core::service::CivilTimeQuery>)>,
    view: skin::View,
    form: Form,
    row: usize,
    message: String,
    destination: Option<String>,
    choices: Vec<(String, Select)>,
    media: Option<u32>,
    card: bool,
    calendar_until: Option<u64>,
}
pub(super) enum Receipt {
    Skins(Skins),
    Slots(Vec<Option<skin::Summary>>),
    Deleted,

    Saved,
    Loaded(Vec<u8>),
    Empty,
    Calendar(Vec<u8>),
    Preview {
        asset: String,
        movie: Option<String>,
    },
}
impl System {
    pub(super) fn preparing(&self) -> bool {
        self.panel
            .as_ref()
            .is_some_and(|p| p.view.map.pending() || p.saving.is_some())
    }
    pub(super) fn description(&self) -> Option<String> {
        self.panel.as_ref().map(|p| format!("{:?}", p.form))
    }
    pub(super) fn pending(&self) -> bool {
        self.panel.is_some()
    }
    pub(super) fn blocks_snapshot(&self) -> bool {
        self.pending() || self.preview.is_some()
    }
    pub(super) fn validate(&self) -> Result<()> {
        ensure!(
            self.lines.len() <= 500 && self.lines.iter().map(String::len).sum::<usize>() <= 1 << 20,
            "invalid EAGLS history"
        );
        ensure!(
            self.details.len() <= self.lines.len(),
            "invalid EAGLS voice history"
        );
        for name in self
            .details
            .iter()
            .filter_map(|d| d.voice.as_ref())
            .chain(self.cue.iter())
        {
            crate::file_name(name)?;
        }
        ensure!(
            self.quick.as_ref().is_none_or(|q| q.len() <= LIMIT),
            "invalid EAGLS quick snapshot"
        );
        Ok(())
    }
    pub(super) fn clear_history(&mut self) {
        self.lines.clear();
        self.details.clear();
    }
    #[cfg(test)]
    fn record(&mut self, text: &str) {
        self.record_line(text, false)
    }
    pub(super) fn record_line(&mut self, text: &str, speaker: bool) {
        let voice = self.cue.take();
        if text.len() > 1 << 20 {
            return;
        }
        self.details
            .resize_with(self.lines.len(), LineDetails::default);
        self.details.push_back(LineDetails { speaker, voice });
        self.lines.push_back(text.to_owned());
        let mut size = self.lines.iter().map(String::len).sum::<usize>();
        while self.lines.len() > 500 || size > 1 << 20 {
            if let Some(line) = self.lines.pop_front() {
                self.details.pop_front();
                size -= line.len();
            }
        }
    }
}
impl State {
    pub(super) fn selection_snapshot(&mut self) -> Result<Vec<u8>> {
        let selected = self.quick.take();
        let bytes = serde_json::to_vec(&self);
        self.quick = selected;
        let data = bytes?;
        ensure!(data.len() <= LIMIT, "EAGLS state exceeds snapshot limit");
        Ok(data)
    }
    pub(super) fn stop_reading(&mut self) -> Result<()> {
        for key in [":AutoFlg", ":SkipFlg", ":SuperSkipFlg"] {
            self.regs.put(key, 0)?;
        }
        Ok(())
    }
    fn toggle_reading(&mut self, key: &str) -> Result<()> {
        let enabled = key == ":SuperSkipFlg" || self.regs.int(key)? != 1;
        self.stop_reading()?;
        self.regs.put(key, i32::from(enabled))
    }
    pub(super) fn dialogue_button(&mut self, label: u32, now: u64, [w, h]: [u32; 2]) -> Result<()> {
        let form = match label {
            100 => Form::Save,
            110 => Form::Load,
            120 => return self.toggle_reading(":AutoFlg"),
            130 => return self.toggle_reading(":SkipFlg"),
            150 => Form::Menu,
            160 | 170 => {
                let load = label == 160;
                if load && self.system.quick.is_none() {
                    return Ok(());
                }
                Form::Quick {
                    load,
                    rect: [
                        w as i32 / 3,
                        h as i32 / 2 - 24,
                        w as i32 * 2 / 3,
                        h as i32 / 2 + 24,
                    ],
                    until: now.saturating_add(700),
                }
            }
            180 => Form::History,
            // Other title-specific hotspots must not advance the line.
            _ => return Ok(()),
        };
        self.stop_reading()?;
        self.open_system(form)?;
        Ok(())
    }
    fn open_system(&mut self, form: Form) -> Result<Action> {
        ensure!(!self.system.pending(), "EAGLS nested system window");
        self.system.panel = Some(Panel {
            saving: None,
            view: Default::default(),
            form,
            row: 0,
            message: String::new(),
            destination: None,
            choices: vec![],
            media: None,
            card: false,
            calendar_until: None,
        });
        Ok(Action::System)
    }
    pub(super) fn settings(
        &mut self,
        id: u16,
        a: &[String],
        now: u64,
        _input: InputFrame,
    ) -> Result<Action> {
        let form = match id {
            113 if a.len() == 2 => {
                for v in a {
                    crate::scene::slot(self.regs.int(v)?)?;
                }
                // 0044cc64 suppresses the command while skip is active.
                if self.regs.int(":SkipFlg")? != 0 {
                    return Ok(Action::Run);
                }
                Form::Menu
            }
            142 if a.len() == 1 => {
                // 0044bda0 counts cleared routes. The mask returns the
                // zero-based choice. Cancel (-1 or 255) preserves the target.
                let mut available = 0u8;
                if self.regs.exists("_Advance") {
                    for i in 1..=6 {
                        if self.regs.int(&format!("_Advance[{i}]"))? == 3 {
                            available |= 1 << (i - 1);
                        }
                    }
                }
                ensure!(
                    (1..=4).contains(&available.count_ones()),
                    "EAGLS FPRS requires one to four cleared routes"
                );
                self.open_system(Form::Route { available })?;
                self.system.panel.as_mut().unwrap().destination = Some(a[0].clone());
                return Ok(Action::System);
            }
            // 0042b39d reads a discarded field then calls 00454c20.
            135 if a.len() <= 1 => Form::Config,
            // 0044b818 dispatch 3 = SAVE, 4 = LOAD. The third argument
            // supplies caller context, not a slot number.
            136 | 137 if a.len() == 1 => {
                let _caller = self.regs.int(&a[0])?;
                if id == 136 { Form::Save } else { Form::Load }
            }
            139 if (1..=2).contains(&a.len()) => {
                let _caller = a.get(1).map(|v| self.regs.int(v)).transpose()?.unwrap_or(1);
                // 0044b1d8 dispatches only 0 to 0044a430.
                if self.regs.int(&a[0])? != 0 {
                    return Ok(Action::Run);
                }
                Form::Options
            }
            143 if a.len() <= 1 => Form::Options,
            140 if a.len() <= 1 => {
                // 0042b515 tests the native scene replay bit. Only the
                // replay path calls 0043b870(0), which discards its stack.
                if self.regs.int(":SceneFlg")? == 0 {
                    return Ok(Action::Run);
                }
                Form::ExitReplay
            }
            144 | 145 if a.len() == 4 => {
                let load = id == 145;
                if load && self.system.quick.is_none() {
                    return Ok(Action::Run);
                }
                let mut rect = [0; 4];
                for (dst, src) in rect.iter_mut().zip(a) {
                    *dst = self.regs.int(src)?;
                }
                ensure!(
                    rect[2] > rect[0] && rect[3] > rect[1],
                    "invalid EAGLS quick status rectangle"
                );
                Form::Quick {
                    load,
                    rect,
                    until: now.saturating_add(700),
                }
            }
            146 if a.len() <= 1 => Form::Title,
            147 if (1..=3).contains(&a.len()) => return self.system_function(a),
            _ => bail!("invalid EAGLS system call {id} with {} fields", a.len()),
        };
        self.open_system(form)
    }
    pub(super) fn return_to(&mut self, file: &str, label: &str, canvas: [u32; 2]) {
        // The native controller reinitializes the main frame and all five
        // event stacks. Logical screen and register state survive the jump.
        let mut next = State::with_canvas(file.to_owned(), canvas);
        std::mem::swap(&mut next.scene, &mut self.scene);
        std::mem::swap(&mut next.regs, &mut self.regs);
        std::mem::swap(&mut next.system, &mut self.system);
        next.frame.label = Some(label.to_owned());
        next.system.panel = None;
        *self = next;
    }
    // HENSIN-PKP 0042ba19–0042bd35. Current and historical marks
    // have separate bases. [0] counts distinct marks, [1] all acquisitions.
    fn mark_item(&mut self) -> Result<Action> {
        let name = self.regs.string("_ItemName")?.to_ascii_lowercase();
        let max = GROUPS
            .iter()
            .find(|g| g.0.eq_ignore_ascii_case(&name))
            .with_context(|| format!("invalid EAGLS item group {name}"))?
            .1;
        let n = self.regs.int("_ItemGet[0]")?;
        ensure!((1..=max).contains(&n), "EAGLS item number out of range");
        let key = |i: i32| format!("_ItemOn{name}[{i}]");
        let total = self.regs.int(&key(1))?;
        self.regs.put(&key(n + 1), 1)?;
        self.regs.put(&key(n + 29), 1)?;
        let mut count = 0;
        for i in 2..max + 2 {
            count += i32::from(self.regs.int(&key(i))? != 0);
        }
        self.regs.put(&key(0), count)?;
        self.regs.put(&key(1), total.wrapping_add(1))?;
        Ok(Action::Run)
    }
    // 2011 and 2014 use different selectors in the same table. These
    // variable banks are declared by the original initialization scripts.
    pub(super) fn uses_combo(&self) -> bool {
        !self.regs.exists("_SystemCCS")
            && ["_Combo", "_ItemName", "_eligible", "@ItemOnA"]
                .iter()
                .any(|s| self.regs.exists(s))
    }
    // HENSIN-PKP 0044a956 copies the VM before copying the persistent
    // collection into a fresh continuation. It does not change live flags.
    fn clear_save(&self, canvas: [u32; 2]) -> Result<Vec<u8>> {
        let mut next = State::with_canvas("00Name.dat".into(), canvas);
        next.frame.label = Some("Name".into());
        let r = &mut next.regs;
        *r = self.regs.clone();
        for (i, (group, n)) in GROUPS.into_iter().enumerate() {
            let idx = i + 1;
            r.put(
                &format!("_CharFlg[{idx}]"),
                r.int(&format!("@CharFlg[{idx}]"))?,
            )?;
            let local = |n| format!("_ItemOn{group}[{n}]");
            r.put(&local(0), r.int(&format!("@ItemOn{group}[0]"))?)?;
            r.put(&local(1), 0)?;
            for n in 2..n + 2 {
                r.put(&local(n), r.int(&format!("@ItemOn{group}[{n}]"))?)?;
                r.put(&local(n + 28), 0)?;
            }
            for n in 0..40 {
                let value = if r.int(&format!("@Item{group}[{n}]"))? >= 1 {
                    2
                } else {
                    0
                };
                r.put(&format!("_Item{group}[{n}]"), value)?;
            }
        }
        next.selection_snapshot()
    }
    fn extra(&mut self, page: Page) -> Result<Action> {
        let mut choices = vec![];
        let r = &self.regs;
        let henshin = self.uses_combo();
        let mut row = 0;
        match page {
            Page::Hub => {
                choices.push(("Collection".into(), Select::Open(Page::Groups)));
                choices.push(("Calendar".into(), Select::Calendar));
            }
            Page::Groups => {
                // 004400d1 / 0043e1ed determine the selected character,
                // then filter by _eligible or _SystemCCS[4..7].
                let selected = r.int(if henshin {
                    "@MAPArmed[0]"
                } else {
                    "_SystemCCS[9]"
                })?;
                for (i, (name, _)) in GROUPS.iter().take(if henshin { 8 } else { 4 }).enumerate() {
                    let key = if henshin {
                        format!("_eligible[{}]", i + 1)
                    } else {
                        format!("_SystemCCS[{}]", i + 4)
                    };
                    if r.int(&key)? != 0 {
                        if selected == i as i32 + 1 {
                            row = choices.len();
                        }
                        choices.push((name.to_string(), Select::Open(Page::Items(i as u8))));
                    }
                }
            }
            Page::Items(i) if henshin => {
                // HENSIN-PKP 004406a6..0044081e reads current and new marks.
                let (name, n) = GROUPS[i as usize];
                let mut info = format!(
                    "{name}    {} / {n}    ({})",
                    r.int(&format!("_ItemOn{name}[0]"))?,
                    r.int(&format!("_ItemOn{name}[1]"))?
                );
                for j in 0..n {
                    let has = r.int(&format!("_ItemOn{name}[{}]", j + 2))? != 0;
                    let new = r.int(&format!("_ItemOn{name}[{}]", j + 30))? == 1;
                    if j % 7 == 0 {
                        info.push('\n');
                    }
                    if has {
                        info.push_str(&format!(" {:02}{}", j + 1, if new { '*' } else { ' ' }));
                    } else {
                        info.push_str(" -- ");
                    }
                }
                choices.push((info, Select::Info));
            }
            Page::Items(i) => {
                // CHANGE 0043dcc8..0043dce9, 0043ed62..0043edb2.
                for j in 0..12 {
                    if r.int(&format!("_SystemCCS[{}]", 11 + i * 20 + j))? != 0 {
                        choices.push((
                            format!("{} {:02}", GROUPS[i as usize].0, j + 1),
                            Select::Card(i + 1, j + 1),
                        ));
                    }
                }
            }
            Page::Movies | Page::Versions(_) => {
                // CHANGE 0043ba30 builds nine groups. 0043c30e tests the
                // existence of the flag, not the numeric value of the flag.
                for (i, stem) in FILMS.iter().enumerate() {
                    if let Page::Versions(group) = page
                        && group as usize != i
                    {
                        continue;
                    }
                    let flag = if *stem == "c16" { "mov_c16" } else { *stem };
                    for variant in ["", "1", "r1"] {
                        if (*stem == "b15" && variant == "r1")
                            || !r.exists(&format!("@{flag}{variant}"))
                        {
                            continue;
                        }
                        if page == Page::Movies {
                            choices.push((stem.to_string(), Select::Open(Page::Versions(i as u8))));
                            break;
                        }
                        choices.push((format!("{stem}{variant}"), Select::Play(i as u8, variant)));
                    }
                }
            }
        }
        if choices.is_empty() {
            choices.push(("No entries".into(), Select::Back));
        }
        self.open_system(Form::Extra(page))?;
        let p = self.system.panel.as_mut().unwrap();
        p.choices = choices;
        p.row = row;
        Ok(Action::System)
    }
    fn system_function(&mut self, a: &[String]) -> Result<Action> {
        let sub = self.regs.int(&a[0])?;
        let combo = self.uses_combo();
        match sub {
            1 => self.extra(Page::Groups),
            // 00451010[18] in HENSIN-PKP jumps straight to 00450cf1.
            3 if combo => Ok(Action::Run),
            2 | 3 => self.open_system(Form::Calendar {
                henshin: combo,
                alternate: sub == 3,
            }),
            4 if combo => self.open_system(Form::ClearSave),
            7 if combo => self.mark_item(),
            7 => self.extra(Page::Movies),
            8 if self.regs.exists("_SystemCCS") && self.regs.int("_SystemCCS[1]")? != 0 => {
                Ok(Action::Run)
            }
            4 => Ok(Action::Run), // 0042bb6d goes directly to the scheduler.
            // HENSIN-PKP 0042be07 resumes the scheduler after selector 9.
            // In particular it never evaluates CHANGE's preview arguments.
            10 | 11 if combo => Ok(Action::Run),
            5 | 6 | 10 | 11 => {
                // 00440620 changes CCS phase only when the prior phase
                // matches. 10 additionally starts a small CG/movie preview.
                let (key, off, value) = match sub {
                    // HENSIN-PKP 00442380 uses _Combo instead.
                    5 if combo => ("_Combo[0]", true, 4),
                    6 if combo => ("_Combo[0]", false, 5),
                    5 => ("_SystemCCS[0]", true, 4),
                    6 => ("_SystemCCS[0]", false, 5),
                    10 => ("_SystemCCS[1]", true, 1),
                    _ => ("_SystemCCS[1]", false, 2),
                };
                if sub == 10 {
                    ensure!(a.len() == 3, "EAGLS CCS preview requires two indices");
                }
                if (self.regs.int(key)? == 0) != off {
                    return Ok(Action::Run);
                }
                if sub == 10 {
                    let group = self.regs.int(&a[1])?;
                    let item = self.regs.int(&a[2])?;
                    ensure!(
                        (1..=4).contains(&group) && (1..=12).contains(&item),
                        "invalid EAGLS CCS preview"
                    );
                    return self.open_system(Form::Preview {
                        group: group as u8,
                        item: item as u8,
                    });
                }
                if sub == 11 {
                    return self.open_system(Form::ClosePreview);
                }
                self.regs.put(key, value)?;
                Ok(Action::Run)
            }
            9 => self.open_system(Form::History),
            8 => self.extra(Page::Hub),
            _ => bail!("unknown EAGLS system selector 147({sub})"),
        }
    }
}

fn calendar_marker(day: i32, henshin: bool) -> Result<([i32; 4], [i32; 2])> {
    ensure!(
        (if henshin { 0..=30 } else { 1..=30 }).contains(&day),
        "invalid EAGLS calendar day {day}"
    );
    if henshin {
        let i = day + 1;
        Ok(([64 + 128 * (i % 7), 128 + 112 * (i / 7), 112, 96], [0, 606]))
    } else {
        let i = day + 2;
        let x = 70 + 128 * (i % 7);
        let y = 103 + 127 * (i / 7);
        Ok(([x, y, 112, 112], [x, y]))
    }
}
impl Player {
    fn calendar(&mut self, host: &mut dyn HostServices, henshin: bool, alt: bool) -> Result<()> {
        let storage = host.storage(self.client)?;
        let images = host.image_metadata(self.client)?;
        let day = self.state.regs.int("_day")?;
        // CHANGE 0043f59d..0043f779 indexes day-1. HENSIN-PKP
        // 004423d0..004425d1 indexes the day directly, starting in column 1.
        // The 2014 title screen can display calendarB before day one.
        // There is then no active date to highlight.
        let blank = day == 0 && alt && !henshin;
        let (rect, src) = calendar_marker(if blank { 1 } else { day }, henshin)?;
        self.system_job = Some(self.pool.spawn(move |cancel| {
            cancel.check()?;
            let dir = storage.list(Mount::Asset, "")?.into_iter()
                .find(|s| s.eq_ignore_ascii_case("CG"))
                .context("missing EAGLS CG")?;
            let files = storage.list(Mount::Asset, &dir)?;
            let art = |stem: &str| -> Result<String> {
                let name = ["bmp", "gr"].iter().find_map(|ext| {
                    let name = format!("{stem}.{ext}");
                    files.iter().find(|f| f.eq_ignore_ascii_case(&name))
                }).with_context(|| format!("missing EAGLS calendar {stem}"))?;
                Ok(format!("{dir}/{name}"))
            };
            let bg = art(if alt { "calendarB" } else { "calendar" })?;
            let mark = art(if henshin { "chrmenuparts" } else { "calendarC" })?;
            let [w, h] = images.size(&mark)?.map(|n| n as f32);
            ensure!(w > 0.0 && h > 0.0, "empty EAGLS calendar marker");
            let [x, y] = src.map(|v| v as f32);
            let uv = [x / w, y / h, (x + rect[2] as f32) / w, (y + rect[3] as f32) / h];
            ensure!(uv[2] <= 1.0 && uv[3] <= 1.0, "invalid EAGLS calendar sprite sheet");
            cancel.check()?;
            let view = json!({"layers":[
                {"op":"put","layer":{"id":MENU,"order":[30,0],"rect":[0,0,1024,768],"paint":{"kind":"image","asset":bg}}},
                {"op":"put","layer":{"id":MENU+1,"order":[30,1],"rect":rect,"uv":uv,"opacity":if blank{0}else{255},"paint":{"kind":"image","asset":mark}}}
            ]});
            Ok(Receipt::Calendar(serde_json::to_vec(&view)?))
        })?);
        Ok(())
    }
    fn system_movie(&mut self, host: &mut dyn HostServices, action: Movie) -> Result<()> {
        if self.movies.detach(&mut self.state.scene, Some(&action)) {
            self.present(host)?;
        }
        self.movies
            .apply(host, self.client, &mut self.state.regs, action)
    }
    fn play_extra(
        &mut self,
        host: &mut dyn HostServices,
        name: String,
        slot: u32,
        rect: [i32; 4],
    ) -> Result<()> {
        for action in [
            Movie::Open {
                slot,
                name,
                rect,
                volume: 10000,
                plane: None,
            },
            Movie::Control(slot, 1, true),
        ] {
            if let Err(e) = self.system_movie(host, action) {
                self.system_movie(host, Movie::Close(slot))?;
                return Err(e);
            }
        }
        self.state
            .system
            .panel
            .as_mut()
            .context("missing EAGLS movie gallery")?
            .media = Some(slot);
        Ok(())
    }
    fn choose_extra(
        &mut self,
        host: &mut dyn HostServices,
        choice: Select,
        input: InputFrame,
    ) -> Result<VmYield> {
        let page = self.state.system.panel.as_ref().map(|p| p.form);
        match choice {
            Select::Open(target) => {
                if page == Some(Form::Extra(Page::Hub)) && self.state.uses_combo() {
                    // HENSIN-PKP 0044dddc selects the first character.
                    self.state.regs.put("@MAPArmed[0]", 1)?;
                }
                self.state.system.panel = None;
                self.state.extra(target)?;
            }
            Select::Calendar => {
                self.system_hide(host)?;
                self.state.open_system(Form::Calendar {
                    henshin: self.state.uses_combo(),
                    alternate: false,
                })?;
            }
            Select::Card(group, item) => {
                self.preview(host, group, item)?;
                return Ok(VmYield::BudgetExhausted);
            }
            Select::Play(i, suffix) => {
                self.hide_menu_layers(host)?;
                self.play_extra(
                    host,
                    format!("{}{suffix}.mpg", FILMS[i as usize]),
                    0,
                    [0, 0, 1024, 768],
                )?;
                return Ok(VmYield::BudgetExhausted);
            }
            Select::Info | Select::Back => {
                let parent = match page {
                    Some(Form::Extra(Page::Items(_))) => Page::Groups,
                    Some(Form::Extra(Page::Versions(_))) => Page::Movies,
                    _ => {
                        self.system_hide(host)?;
                        return Ok(VmYield::BudgetExhausted);
                    }
                };
                self.state.system.panel = None;
                self.state.extra(parent)?;
            }
        }
        self.system_step(
            host,
            InputFrame {
                buttons_down: input.buttons_down,
                ..InputFrame::default()
            },
        )
    }
    fn close_preview(&mut self, host: &mut dyn HostServices) -> Result<()> {
        if let Some(movie) = self.state.system.preview {
            if movie {
                self.system_movie(host, Movie::Close(2))?;
            }
            let ops = json!({"layers":[{"op":"remove","id":MENU+2}]});
            host.submit_engine(self.client, 1, &serde_json::to_vec(&ops)?)?;
            self.state.system.preview = None;
        }
        Ok(())
    }
    fn preview(&mut self, host: &mut dyn HostServices, group: u8, item: u8) -> Result<()> {
        let storage = host.storage(self.client)?;
        // 0043d530 selects a twelve-entry picture table. The flag at
        // offset 20 of each record controls the optional looping film.
        let stem = format!("sm{}{item:02}", char::from(b'a' + group - 1));
        let animated = matches!(
            (group, item),
            (1, 7 | 12) | (2, 1 | 9) | (3, 1 | 10) | (4, 10 | 12)
        );
        self.system_job = Some(self.pool.spawn(move |cancel| {
            cancel.check()?;
            let folder = storage
                .list(Mount::Asset, "")?
                .into_iter()
                .find(|s| s.eq_ignore_ascii_case("CG"))
                .context("missing EAGLS CG directory")?;
            let files = storage.list(Mount::Asset, &folder)?;
            cancel.check()?;
            let name = ["bmp", "gr"]
                .iter()
                .find_map(|ext| {
                    let file = format!("{stem}.{ext}");
                    files.iter().find(|s| s.eq_ignore_ascii_case(&file))
                })
                .with_context(|| format!("missing EAGLS preview {stem}"))?;
            Ok(Receipt::Preview {
                asset: format!("{folder}/{name}"),
                movie: animated.then(|| format!("{stem}.mpg")),
            })
        })?);
        Ok(())
    }
    pub(super) fn leave_event(&mut self, host: &mut dyn HostServices) -> Result<()> {
        self.system_hide(host)?;
        self.hide_message(host)?;
        self.window = Default::default();
        self.close_preview(host)?;
        self.presenter.shutdown(host, self.client)?;
        self.shutdown_movies(host)?;
        self.masks.cancel();
        self.release_masks(host, true)?;
        self.audio.shutdown(host)?;
        self.sources = Default::default();
        self.pending = None;
        self.picture = None;
        self.loop_job = None;
        self.sample = None;
        self.cached_map = None;
        Ok(())
    }
    fn return_to_title(&mut self, host: &mut dyn HostServices, replay: bool) -> Result<VmYield> {
        let (file, label) = if replay {
            ("00TitleSC.dat", "SceneStart")
        } else if self.state.regs.int(":SceneFlg")? != 0 {
            ("00Title.dat", "SceneStart")
        } else {
            ("00Init.dat", "INIT")
        };
        self.leave_event(host)?;
        self.state.return_to(file, label, self.config.canvas);
        self.present(host)?;
        Ok(VmYield::BudgetExhausted)
    }
    fn system_hide(&mut self, host: &mut dyn HostServices) -> Result<()> {
        self.hide_menu_layers(host)?;
        self.state.system.panel = None;
        Ok(())
    }
    fn hide_menu_layers(&mut self, host: &mut dyn HostServices) -> Result<()> {
        if self.system_shown {
            let mut layers = vec![];
            if let Some(p) = self.state.system.panel.as_mut() {
                p.view.clear(&mut layers);
            }
            // Text and calendar panels own two fixed layers. An artwork
            // panel only owns the layers recorded by its view.
            if layers.is_empty() {
                layers.push(json!({"op":"remove","id":MENU}));
                layers.push(json!({"op":"remove","id":MENU+1}));
            }
            let batch = json!({"layers":layers});
            host.submit_engine(self.client, 1, &serde_json::to_vec(&batch)?)?;
            self.system_shown = false;
        }
        Ok(())
    }
    fn install_system_slot(
        &mut self,
        host: &mut dyn HostServices,
        bytes: &[u8],
        held: u64,
    ) -> Result<()> {
        ensure!(bytes.len() <= LIMIT, "oversize EAGLS slot");
        let mut next: State = serde_json::from_slice(bytes)?;
        ensure!(next.quick.is_none(), "nested EAGLS save image");
        next.validate()?;
        next.scene.validate(self.config.canvas)?;
        self.leave_event(host)?;
        next.system.quick = self.state.system.quick.take();
        next.quick = self.state.quick.take();
        next.system.saved_at = None;
        next.previous = held;
        next.drawn = Default::default();
        self.state = next;
        self.present(host)?;
        if self.state.line.is_some() {
            self.show_message(host)?;
        }
        Ok(())
    }
    fn slot(&mut self, host: &mut dyn HostServices, save: bool, row: usize) -> Result<()> {
        if save {
            match host.begin_civil_time(self.client) {
                Ok(query) => {
                    ensure!(query.client() == self.client, "foreign slot clock");
                    self.state
                        .system
                        .panel
                        .as_mut()
                        .context("missing save panel")?
                        .saving = Some((row, query));
                    return Ok(());
                }
                Err(crysirror_core::Error::Unsupported(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
        self.store_slot(host, save, row)
    }
    fn store_slot(&mut self, host: &mut dyn HostServices, save: bool, row: usize) -> Result<()> {
        let store = host.storage(self.client)?;
        let path = skin::slot_path(row)?;
        let data = if save {
            Some(
                if self
                    .state
                    .system
                    .panel
                    .as_ref()
                    .is_some_and(|p| p.form == Form::ClearSave)
                {
                    self.state.clear_save(self.config.canvas)?
                } else {
                    self.state.selection_snapshot()?
                },
            )
        } else {
            None
        };
        self.system_job = Some(self.pool.spawn(move |cancel| {
            cancel.check()?;
            if let Some(data) = data {
                store.write_atomic(&path, &data)?;
                Ok(Receipt::Saved)
            } else {
                if !store.exists(&path) {
                    return Ok(Receipt::Empty);
                }
                let reader = store.open_read(&path)?;
                let data = crysirror_resource::io::read_all_checked(
                    reader.as_ref(),
                    LIMIT as u64,
                    &|| cancel.check(),
                )?;
                Ok(Receipt::Loaded(data))
            }
        })?);
        Ok(())
    }
    fn draw_system(
        &mut self,
        host: &mut dyn HostServices,
        rect: [i32; 4],
        size: i32,
        text: String,
    ) -> Result<()> {
        let [x, y, w, h] = rect;
        ensure!(
            w > 0 && h > 0 && w <= 8192 && h <= 8192,
            "invalid EAGLS system panel extent"
        );
        let batch = json!({"layers":[
            {"op":"put","layer":{"id":MENU,"order":[30,0],"rect":rect,"paint":{"kind":"solid","color":[11,20,36,235]}}},
            {"op":"put","layer":{"id":MENU+1,"order":[30,1],"rect":[x.saturating_add(6),y.saturating_add(3),(w-12).max(1),(h-6).max(1)],"paint":{"kind":"text","text":text,"font":"default","size":size,"color":[245,249,255,255]}}}
        ]});
        host.submit_engine(self.client, 1, &serde_json::to_vec(&batch)?)?;
        self.system_shown = true;
        Ok(())
    }
    pub(super) fn system_step(
        &mut self,
        host: &mut dyn HostServices,
        input: InputFrame,
    ) -> Result<VmYield> {
        use Form::*;
        use VmYield::*;
        let edges = input.buttons_pressed | (input.buttons_down & !self.state.previous);
        self.state.previous = input.buttons_down;
        if let Some(panel) = self.state.system.panel.as_mut() {
            if let Some((row, query)) = &mut panel.saving {
                use crysirror_core::service::CivilTimeState;
                let stamp = match query.poll()? {
                    CivilTimeState::Pending => return Ok(BudgetExhausted),
                    CivilTimeState::Ready(t) => {
                        ensure!(t.client == self.client, "foreign save time");
                        Some(format!(
                            "{:04}/{:02}/{:02} {:02}:{:02}",
                            t.year, t.month, t.day, t.hour, t.minute
                        ))
                    }
                    CivilTimeState::Failed(_) => None,
                };
                let row = *row;
                panel.saving = None;
                self.state.system.saved_at = stamp;
                let saved = self.store_slot(host, true, row);
                self.state.system.saved_at = None;
                saved?;
                return Ok(BudgetExhausted);
            }
            panel.view.latch(panel.form, edges, input);
        }
        if let Some(task) = &mut self.system_job {
            let Some(done) = task.poll_owner()? else {
                return Ok(BudgetExhausted);
            };
            self.system_job = None;
            match done {
                Receipt::Skins(skins) => self.skins = skins,
                Receipt::Slots(lines) => {
                    self.state
                        .system
                        .panel
                        .as_mut()
                        .context("missing slot panel")?
                        .view
                        .slots = Some(lines);
                }
                Receipt::Deleted => {
                    let view = &mut self
                        .state
                        .system
                        .panel
                        .as_mut()
                        .context("missing slot panel")?
                        .view;
                    view.slots = None;
                    view.delete = false;
                }
                Receipt::Calendar(data) => {
                    host.submit_engine(self.client, 1, &data)?;
                    self.system_shown = true;
                    let panel = self
                        .state
                        .system
                        .panel
                        .as_mut()
                        .context("missing EAGLS calendar panel")?;
                    if matches!(
                        panel.form,
                        Calendar {
                            alternate: true,
                            ..
                        }
                    ) {
                        // CHANGE 0043fb17 leaves the alternate calendar after 3000 ms.
                        let until = host.now_ms().saturating_add(3000);
                        panel.calendar_until = Some(until);
                        return Ok(WaitUntil(until));
                    }
                    return Ok(WaitForInput);
                }
                Receipt::Preview { asset, movie } => {
                    if self
                        .state
                        .system
                        .panel
                        .as_ref()
                        .is_some_and(|p| matches!(p.form, Extra(_)))
                    {
                        self.hide_menu_layers(host)?;
                        let ops = json!({"layers":[{"op":"put","layer":{"id":MENU+3,"order":[1,3],"rect":[344,99,336,570],"paint":{"kind":"image","asset":asset}}}]});
                        host.submit_engine(self.client, 1, &serde_json::to_vec(&ops)?)?;
                        self.state.system.panel.as_mut().unwrap().card = true;
                        if let Some(name) = movie {
                            self.play_extra(host, name, 3, [415, 297, 214, 294])?;
                        }
                        return Ok(BudgetExhausted);
                    }
                    self.close_preview(host)?;
                    // 004406db: the inset is 71 pixels from the card's left edge.
                    let ops = json!({"layers":[{"op":"put","layer":{"id":MENU+2,"order":[1,2],"rect":[688,0,336,570],"paint":{"kind":"image","asset":asset}}}]});
                    host.submit_engine(self.client, 1, &serde_json::to_vec(&ops)?)?;
                    self.state.system.preview = Some(movie.is_some());
                    if let Some(name) = movie {
                        for command in [
                            Movie::Open {
                                slot: 2,
                                name,
                                rect: [759, 198, 214, 294],
                                volume: 10000,
                                plane: None,
                            },
                            Movie::Control(2, 1, true),
                        ] {
                            if let Err(e) = self.system_movie(host, command) {
                                self.close_preview(host)?;
                                return Err(e);
                            }
                        }
                    }
                    self.state.regs.put("_SystemCCS[1]", 1)?;
                    self.system_hide(host)?;
                    return Ok(BudgetExhausted);
                }
                Receipt::Loaded(data) => {
                    self.install_system_slot(host, &data, input.buttons_down)?;
                    return Ok(BudgetExhausted);
                }
                Receipt::Saved => {
                    self.system_hide(host)?;
                    return Ok(BudgetExhausted);
                }
                Receipt::Empty => {
                    self.state
                        .system
                        .panel
                        .as_mut()
                        .context("EAGLS slot dialog missing")?
                        .message = "Empty slot".into();
                }
            }
        }
        let panel = self
            .state
            .system
            .panel
            .as_ref()
            .context("EAGLS system window missing")?;
        let form = panel.form;
        let mut row = panel.row;
        let dismiss = edges
            & (buttons::ENTER
                | buttons::SPACE
                | buttons::ESCAPE
                | buttons::MOUSE_RIGHT
                | buttons::MOUSE_LEFT)
            != 0;
        if let Calendar { henshin, alternate } = form {
            if !self.system_shown {
                self.calendar(host, henshin, alternate)?;
                return Ok(BudgetExhausted);
            }
            if !dismiss
                && let Some(until) = panel.calendar_until
                && host.now_ms() < until
            {
                return Ok(WaitUntil(until));
            }
            if dismiss || panel.calendar_until.is_some() {
                self.system_hide(host)?;
                return Ok(BudgetExhausted);
            }
            return Ok(WaitForInput);
        }
        if panel.card || panel.media.is_some() {
            let (card, media) = (panel.card, panel.media);
            self.state.previous = input.buttons_down;
            if !dismiss {
                if media.is_some() {
                    self.movies.poll(host, self.client)?;
                    return Ok(BudgetExhausted);
                }
                return Ok(WaitForInput);
            }
            if let Some(slot) = media {
                self.system_movie(host, Movie::Close(slot))?;
                self.state.system.panel.as_mut().unwrap().media = None;
            }
            if card {
                let batch = json!({"layers":[{"op":"remove","id":MENU+3}]});
                host.submit_engine(self.client, 1, &serde_json::to_vec(&batch)?)?;
                self.state.system.panel.as_mut().unwrap().card = false;
            }
            return Ok(BudgetExhausted);
        }
        if let Quick {
            load,
            rect: [l, t, r, b],
            until,
        } = form
        {
            if host.now_ms() < until {
                if !self.system_shown {
                    let text = if load { "Quick load" } else { "Quick save" };
                    self.draw_system(
                        host,
                        [l, t, r.saturating_sub(l), b.saturating_sub(t)],
                        20,
                        text.into(),
                    )?;
                }
                return Ok(WaitUntil(until));
            }
            if load {
                let bytes = self
                    .state
                    .system
                    .quick
                    .take()
                    .context("missing EAGLS quick slot")?;
                let result = self.install_system_slot(host, &bytes, input.buttons_down);
                self.state.system.quick = Some(bytes);
                result?;
            } else {
                let data = self.state.selection_snapshot()?;
                self.state.system.quick = Some(data);
                self.system_hide(host)?;
            }
            return Ok(BudgetExhausted);
        }
        if let Some(result) = self.skin_step(host, form, input)? {
            return Ok(result);
        }
        let panel = self
            .state
            .system
            .panel
            .as_ref()
            .context("missing EAGLS panel")?;
        let count = match form {
            Preview { group, item } => {
                self.preview(host, group, item)?;
                return Ok(BudgetExhausted);
            }
            ClosePreview => {
                self.state.regs.put("_SystemCCS[1]", 2)?;
                self.close_preview(host)?;
                // 00441b5c clears the phase after closing slot 2.
                self.state.regs.put("_SystemCCS[1]", 0)?;
                self.system_hide(host)?;
                return Ok(BudgetExhausted);
            }
            Menu => 4,
            Route { available } => available.count_ones() as usize,
            Extra(_) => panel.choices.len(),
            Calendar { .. } => unreachable!(),
            Save | Load | ClearSave => 10,
            History => self.state.system.lines.len().max(1),
            Config => 4,
            Options => 1,
            Title | Quit => 2,
            ExitReplay => return self.return_to_title(host, true),
            Quick { .. } => unreachable!(),
        };
        let [w, h] = self.config.canvas.map(|v| v as i32);
        let rect = [w / 8, h / 10, w * 3 / 4, h * 4 / 5];
        let [x, y, width, height] = rect;
        let line = (height / 14).clamp(11, 28);
        let dialog = skin::Dialog::new(form, [w, h]);
        let mut decrease = edges & buttons::LEFT != 0;
        let mut confirm = edges & (buttons::ENTER | buttons::SPACE) != 0;
        let mut cancel = edges & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0;
        if edges & (buttons::UP | buttons::WHEEL_UP) != 0 {
            row = (row + count - 1) % count;
        }
        if edges & (buttons::DOWN | buttons::WHEEL_DOWN) != 0 {
            row = (row + 1) % count;
        }
        if let Some(dlg) = &dialog {
            if edges & buttons::MOUSE_LEFT != 0
                && let Some((i, minus)) = dlg.hit([input.pointer_x, input.pointer_y])
            {
                if i == count {
                    cancel = true
                } else {
                    row = i;
                    confirm = true;
                    decrease = minus;
                }
            }
            if matches!(form, Quit | Title) && edges & (buttons::LEFT | buttons::RIGHT) != 0 {
                row = 1 - row
            }
        } else if edges & buttons::MOUSE_LEFT != 0
            && (x..x + width).contains(&input.pointer_x)
            && (y..y + height).contains(&input.pointer_y)
        {
            let n = (input.pointer_y - y - 3).div_euclid(line) - 1;
            if form == History {
                row = (row + 1) % count;
            } else if (0..count as i32).contains(&n) {
                row = n as usize;
                confirm = true;
            } else if n == count as i32 {
                cancel = true;
            }
        }
        if matches!(form, Extra(_)) && (cancel || confirm) {
            let choice = if cancel {
                Select::Back
            } else {
                panel.choices[row].1
            };
            return self.choose_extra(host, choice, input);
        }
        if cancel || confirm && (form == History || matches!(form, Title | Quit) && row == 0) {
            self.system_hide(host)?;
            return Ok(BudgetExhausted);
        }
        if confirm && let Route { available } = form {
            let route = (0..6)
                .filter(|i| available & (1 << i) != 0)
                .nth(row)
                .context("invalid EAGLS route")?;
            self.state.regs.put(
                panel
                    .destination
                    .as_deref()
                    .context("missing EAGLS route destination")?,
                route,
            )?;
            self.system_hide(host)?;
            return Ok(BudgetExhausted);
        }
        if confirm && form == Menu {
            return self.change_form(
                host,
                [Config, Options, Title, Quit][row],
                input.buttons_down,
            );
        }
        if confirm && form == Quit {
            self.leave_event(host)?;
            return Ok(Halted);
        }
        let fields = match form {
            Config => &[":MesSpeed", ":MouseAutoMoveFlg", ":EffectSpeedFlg"][..],
            Options => &[":OptionNum1"][..],
            _ => &[][..],
        };
        if confirm && form == Title {
            return self.return_to_title(host, false);
        }
        let change = confirm || edges & (buttons::LEFT | buttons::RIGHT) != 0;
        if form == Config && row == fields.len() && change {
            self.progress.toggle();
            if self.state.line.is_some() {
                self.show_message(host)?;
            }
        } else if !fields.is_empty() && change {
            let key = fields[row];
            let old = self.state.regs.int(key)?;
            let value = if key == ":MesSpeed" {
                let delta = if decrease { -1 } else { 1 };
                old.saturating_add(delta).clamp(0, 255)
            } else {
                i32::from(old == 0)
            };
            self.state.regs.put(key, value)?;
        }
        if confirm && matches!(form, Save | Load | ClearSave) {
            self.slot(host, form != Load, row)?;
            return Ok(BudgetExhausted);
        }
        if let Some(dlg) = dialog {
            self.state.system.panel.as_mut().unwrap().row = row;
            if !self.system_shown || edges != 0 {
                self.draw_dialog(host, dlg, form, row, fields)?;
            }
            return Ok(WaitForInput);
        }
        let mut text = match form {
            Menu => "Menu",
            Route { .. } => "Select a route",
            Preview { .. } | ClosePreview => unreachable!(),
            Extra(Page::Groups | Page::Items(_)) => "Collection",
            Extra(Page::Movies | Page::Versions(_)) => "Movies",
            Extra(Page::Hub) => "Map",
            Calendar { .. } => unreachable!(),
            ClearSave => "Save clear data",
            Save => "Save",
            Load => "Load",
            Config => "System",
            Options => "Options",
            Title => "タイトルに戻りますか？",
            Quit => "ゲームを終了しますか？",
            History => "History",
            ExitReplay | Quick { .. } => unreachable!(),
        }
        .to_owned();
        let panel = self.state.system.panel.as_mut().unwrap();
        if panel.row != row {
            panel.message.clear();
        }
        panel.row = row;
        if !panel.message.is_empty() {
            text.push_str("   ");
            text.push_str(&panel.message);
        }
        if form == History {
            let value = self
                .state
                .system
                .lines
                .iter()
                .rev()
                .nth(row)
                .map_or("No history", String::as_str);
            text.push_str(&format!(
                "   {} / {}\n{}\n\nEnter   Back",
                row + 1,
                count,
                value
            ));
        } else {
            for i in 0..count {
                text.push_str(if i == row { "\n>  " } else { "\n    " });
                match form {
                    Menu => {
                        text.push_str(["コンフィグ", "アニメ設定", "タイトルへ", "ゲーム終了"][i])
                    }
                    Route { available } => {
                        let route = (0..6).filter(|n| available & (1 << n) != 0).nth(i).unwrap();
                        text.push(char::from(b'A' + route));
                    }
                    Title | Quit => text.push_str(if i == 0 { "いいえ" } else { "はい" }),
                    Extra(_) => text.push_str(&panel.choices[i].0),
                    Config if i == fields.len() => text.push_str(if self.progress.enabled() {
                        "Read text color    On"
                    } else {
                        "Read text color    Off"
                    }),
                    Save | Load | ClearSave => text.push_str(&format!("Slot {:02}", i + 1)),
                    _ => text.push_str(&format!(
                        "{}    {}",
                        fields[i],
                        self.state.regs.int(fields[i])?
                    )),
                }
            }
            text.push_str("\n    Back");
        }
        self.draw_system(host, rect, (line * 4 / 5).max(8), text)?;
        Ok(WaitForInput)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(state: &mut State, id: u16, args: &[&str]) -> Result<Action> {
        state.settings(
            id,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            101,
            InputFrame::default(),
        )
    }

    #[test]
    fn window_buttons_dispatch_without_consuming_the_line() -> Result<()> {
        let mut s = State::new("main.dat".into());
        s.click = true;
        for (label, form) in [
            (150, Form::Menu),
            (100, Form::Save),
            (110, Form::Load),
            (180, Form::History),
        ] {
            s.dialogue_button(label, 20, [1024, 768])?;
            assert_eq!(s.system.panel.take().unwrap().form, form);
            assert!(s.click);
        }
        s.dialogue_button(160, 20, [1024, 768])?;
        assert!(!s.system.pending());
        s.system.quick = Some(s.selection_snapshot()?);
        for (label, expected) in [(170, false), (160, true)] {
            s.dialogue_button(label, 20, [1024, 768])?;
            assert!(
                matches!(s.system.panel.take().unwrap().form,Form::Quick{load,until:720,..} if load==expected)
            );
        }
        s.dialogue_button(120, 20, [1024, 768])?;
        assert_eq!(s.regs.int(":AutoFlg")?, 1);
        s.dialogue_button(130, 20, [1024, 768])?;
        assert_eq!(s.regs.int(":AutoFlg")?, 0);
        assert_eq!(s.regs.int(":SkipFlg")?, 1);
        assert!(s.interrupt_reading(InputFrame {
            buttons_down: buttons::MOUSE_LEFT,
            ..Default::default()
        })?);
        assert_eq!(s.regs.int(":SkipFlg")?, 0);
        assert!(s.click);
        Ok(())
    }

    #[test]
    fn dispatcher_obeys_caller_and_scene_flags() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        assert_eq!(call(&mut s, 139, &["1"])?, Action::Run);
        assert_eq!(call(&mut s, 140, &[])?, Action::Run);
        s.regs.put(":SceneFlg", 1)?;
        for (id, form) in [
            (135, Form::Config),
            (136, Form::Save),
            (137, Form::Load),
            (139, Form::Options),
            (140, Form::ExitReplay),
            (143, Form::Options),
            (146, Form::Title),
            (147, Form::History),
        ] {
            assert_eq!(
                call(&mut s, id, &[if id == 147 { "9" } else { "0" }])?,
                Action::System
            );
            assert!(call(&mut s, 135, &[]).is_err());
            assert_eq!(s.system.panel.take().unwrap().form, form);
        }
        assert!(call(&mut s, 136, &[]).is_err());
        assert!(call(&mut s, 147, &["12"]).is_err());
        Ok(())
    }

    #[test]
    fn quick_load_does_not_evaluate_without_a_slot() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        assert_eq!(
            call(&mut s, 145, &["_undefined", "0", "0", "0"])?,
            Action::Run
        );
        s.system.quick = Some(s.selection_snapshot()?);
        assert!(call(&mut s, 145, &["_undefined", "0", "0", "0"]).is_err());
        for id in [144, 145] {
            assert_eq!(call(&mut s, id, &["5", "6", "100", "90"])?, Action::System);
            assert_eq!(
                s.system.panel.take().unwrap().form,
                Form::Quick {
                    load: id == 145,
                    rect: [5, 6, 100, 90],
                    until: 801
                }
            );
        }
        Ok(())
    }

    #[test]
    fn slots_exclude_selection_quick_and_active_ui() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        s.system.record("Line");
        let baseline = s.selection_snapshot()?;
        s.quick = Some(baseline.clone());
        s.system.quick = Some(baseline.clone());
        call(&mut s, 136, &["1"])?;
        for _ in 0..10 {
            let snapshot = s.selection_snapshot()?;
            assert_eq!(snapshot, baseline);
            s.system.quick = Some(snapshot);
        }
        let loaded: State = serde_json::from_slice(&baseline)?;
        loaded.validate()?;
        assert!(
            loaded.quick.is_none() && loaded.system.quick.is_none() && !loaded.system.pending()
        );
        assert_eq!(loaded.system.lines[0], "Line");
        assert!(s.system.pending());
        assert_eq!(s.quick.as_ref(), Some(&baseline));
        assert_eq!(s.system.quick.as_ref(), Some(&baseline));
        Ok(())
    }

    #[test]
    fn history_bounds_both_lines_and_bytes() -> Result<()> {
        let mut s = System::default();
        for line in 0..501 {
            s.record(&line.to_string());
        }
        assert_eq!(s.lines.len(), 500);
        assert_eq!(s.lines[0], "1");
        s.record(&"x".repeat(1 << 20));
        s.validate()?;
        assert_eq!(s.lines.len(), 1);
        s.lines.push_back("overflow".into());
        assert!(s.validate().is_err());
        s.clear_history();
        s.validate()
    }

    #[test]
    fn ccs_phase_transitions_are_guarded() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        s.regs.declare("_SystemCCS", 0)?;
        for (sub, phase) in [("6", 0), ("5", 4), ("6", 5), ("5", 5)] {
            assert_eq!(call(&mut s, 147, &[sub])?, Action::Run);
            assert_eq!(s.regs.int("_SystemCCS[0]")?, phase);
        }
        assert!(call(&mut s, 147, &["10", "1", "13"]).is_err());
        assert!(call(&mut s, 147, &["10", "0", "2"]).is_err());
        assert!(call(&mut s, 147, &["10"]).is_err());
        Ok(())
    }

    #[test]
    fn henshin_preview_selectors_resume_without_ccs_or_operand_reads() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        s.regs.declare("_Combo", 0)?;
        s.regs.put("_Combo[0]", 4)?;
        assert_eq!(call(&mut s, 147, &["10", "_missing", "0"])?, Action::Run);
        assert_eq!(call(&mut s, 147, &["11"])?, Action::Run);
        assert!(!s.system.pending() && !s.regs.exists("_SystemCCS"));
        assert_eq!(s.regs.int("_Combo[0]")?, 4);
        Ok(())
    }

    #[test]
    fn henshin_item_marks_distinguish_repeats_from_distinct_items() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        s.regs.declare("_ItemName", 1)?;
        for key in ["_ItemGet", "_ItemOnA", "_Combo"] {
            s.regs.declare(key, 0)?;
        }
        s.regs.write("_ItemName", "a".into())?;
        for item in [1, 12, 1] {
            s.regs.put("_ItemGet[0]", item)?;
            assert_eq!(call(&mut s, 147, &["7"])?, Action::Run);
        }
        assert_eq!(s.regs.int("_ItemOnA[0]")?, 2);
        assert_eq!(s.regs.int("_ItemOnA[1]")?, 3);
        for i in [2, 13, 30, 41] {
            assert_eq!(s.regs.int(&format!("_ItemOnA[{i}]"))?, 1);
        }
        s.regs.put("_ItemGet[0]", 13)?;
        assert!(call(&mut s, 147, &["7"]).is_err());
        for (op, value) in [("5", 4), ("6", 5)] {
            call(&mut s, 147, &[op])?;
            assert_eq!(s.regs.int("_Combo[0]")?, value);
        }
        Ok(())
    }

    #[test]
    fn system_menu_and_route_filters() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        s.regs.put(":SkipFlg", 1)?;
        assert_eq!(call(&mut s, 113, &["2", "3"])?, Action::Run);
        s.regs.put(":SkipFlg", 0)?;
        assert_eq!(call(&mut s, 113, &["2", "3"])?, Action::System);
        assert_eq!(s.system.panel.take().unwrap().form, Form::Menu);
        s.regs.declare("_Advance", 0)?;
        assert!(call(&mut s, 142, &["_Advance[0]"]).is_err());
        s.regs.put("_Advance[1]", 3)?;
        s.regs.put("_Advance[2]", 1)?;
        s.regs.put("_Advance[6]", 3)?;
        assert_eq!(call(&mut s, 142, &["_Advance[0]"])?, Action::System);
        let panel = s.system.panel.take().unwrap();
        assert_eq!(panel.form, Form::Route { available: 33 });
        assert_eq!(panel.destination.as_deref(), Some("_Advance[0]"));
        Ok(())
    }

    #[test]
    fn preview_waits_for_host_and_ignores_second_open() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        s.regs.declare("_SystemCCS", 0)?;
        assert_eq!(call(&mut s, 147, &["10", "3", "10"])?, Action::System);
        assert!(s.system.blocks_snapshot());
        assert_eq!(
            s.system.panel.take().unwrap().form,
            Form::Preview { group: 3, item: 10 }
        );
        assert_eq!(s.regs.int("_SystemCCS[1]")?, 0);
        assert!(!s.system.blocks_snapshot());
        s.system.preview = Some(false);
        assert!(s.system.blocks_snapshot() && !s.system.pending());
        s.regs.put("_SystemCCS[1]", 1)?;
        assert_eq!(call(&mut s, 147, &["10", "2", "1"])?, Action::Run);
        assert_eq!(call(&mut s, 147, &["8"])?, Action::Run);
        assert_eq!(call(&mut s, 147, &["11"])?, Action::System);
        assert_eq!(s.system.panel.take().unwrap().form, Form::ClosePreview);
        Ok(())
    }

    #[test]
    fn ccs_hub_and_gallery_require_unlocked_flags() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        s.regs.declare("_SystemCCS", 0)?;
        s.regs.put("_SystemCCS[9]", 3)?;
        s.regs.put("_SystemCCS[4]", 1)?;
        s.regs.put("_SystemCCS[6]", 1)?;
        s.regs.put("_SystemCCS[62]", 1)?;
        call(&mut s, 147, &["8"])?;
        assert_eq!(s.system.panel.take().unwrap().form, Form::Extra(Page::Hub));
        call(&mut s, 147, &["1"])?;
        let panel = s.system.panel.take().unwrap();
        assert_eq!(panel.row, 1);
        assert_eq!(panel.choices.len(), 2);
        assert_eq!(panel.choices[1].1, Select::Open(Page::Items(2)));
        s.extra(Page::Items(2))?;
        let panel = s.system.panel.take().unwrap();
        assert_eq!(panel.choices.len(), 1);
        assert_eq!(panel.choices[0].1, Select::Card(3, 12));
        assert_eq!(call(&mut s, 147, &["4"])?, Action::Run);
        Ok(())
    }

    #[test]
    fn movie_gallery_uses_individual_register_names() -> Result<()> {
        let mut s = State::new("Main.dat".into());
        for key in ["@a08", "@a08r1", "@b15r1", "@mov_c16", "@d18"] {
            s.regs.declare(key, 0)?;
        }
        call(&mut s, 147, &["7"])?;
        let panel = s.system.panel.take().unwrap();
        assert_eq!(panel.choices.len(), 3);
        assert_eq!(panel.choices[1].1, Select::Open(Page::Versions(6)));
        s.extra(Page::Versions(0))?;
        let panel = s.system.panel.take().unwrap();
        assert_eq!(panel.choices.len(), 2);
        assert_eq!(panel.choices[1].1, Select::Play(0, "r1"));
        Ok(())
    }

    #[test]
    fn both_calendar_profiles_have_their_own_day_origin() -> Result<()> {
        assert_eq!(calendar_marker(1, false)?.0, [454, 103, 112, 112]);
        assert_eq!(calendar_marker(30, false)?.0, [582, 611, 112, 112]);
        assert_eq!(calendar_marker(0, true)?.0, [192, 128, 112, 96]);
        assert_eq!(calendar_marker(30, true)?.0, [448, 576, 112, 96]);
        assert!(calendar_marker(-1, true).is_err() && calendar_marker(31, false).is_err());
        let mut s = State::new("Main.dat".into());
        call(&mut s, 147, &["3"])?;
        assert_eq!(
            s.system.panel.take().unwrap().form,
            Form::Calendar {
                henshin: false,
                alternate: true
            }
        );
        s.regs.declare("_Combo", 0)?;
        assert_eq!(call(&mut s, 147, &["3"])?, Action::Run);
        call(&mut s, 147, &["2"])?;
        assert_eq!(
            s.system.panel.take().unwrap().form,
            Form::Calendar {
                henshin: true,
                alternate: false
            }
        );
        Ok(())
    }

    #[test]
    fn henshin_clear_data_does_not_change_the_running_game() -> Result<()> {
        let mut s = State::new("Ending.dat".into());
        for k in ["@CharFlg", "_CharFlg", "_eligible", "@MAPArmed"] {
            s.regs.declare(k, 0)?;
        }
        for (g, _) in GROUPS {
            for prefix in ["@ItemOn", "_ItemOn", "@Item", "_Item"] {
                s.regs.declare(&format!("{prefix}{g}"), 0)?;
            }
        }
        s.regs.put("@CharFlg[8]", 5)?;
        s.regs.put("_eligible[8]", 1)?;
        s.regs.put("@ItemOnG[29]", 1)?;
        s.regs.put("_ItemOnG[57]", 1)?;
        s.regs.put("@ItemG[39]", 1)?;
        call(&mut s, 147, &["1"])?;
        assert_eq!(
            s.system.panel.take().unwrap().choices[0].1,
            Select::Open(Page::Items(7))
        );
        call(&mut s, 147, &["4"])?;
        assert_eq!(s.system.panel.as_ref().unwrap().form, Form::ClearSave);
        let next: State = serde_json::from_slice(&s.clear_save([800, 600])?)?;
        next.validate()?;
        assert_eq!(next.frame.name, "00Name.dat");
        assert_eq!(next.frame.label.as_deref(), Some("Name"));
        assert_eq!(next.regs.int("_ItemOnG[29]")?, 1);
        assert_eq!(next.regs.int("_ItemOnG[57]")?, 0);
        assert_eq!(next.regs.int("_ItemG[39]")?, 2);
        assert_eq!(next.regs.int("_CharFlg[8]")?, 5);
        assert_eq!(s.frame.name, "Ending.dat");
        assert_eq!(s.regs.int("_ItemOnG[57]")?, 1);
        assert_eq!(s.regs.int("_ItemG[39]")?, 0);
        Ok(())
    }
}
