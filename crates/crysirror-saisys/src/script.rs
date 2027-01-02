// SPDX-License-Identifier: MPL-2.0
//! TScenario dispatch: '!!' invokes the form's command callback at +0x38.
//! The callback strips the verb plus a delimiter and trims comma operands.
use super::*;
use definitions::{Area, Definitions};
use std::collections::BTreeMap;

fn scenario(
    storage: &dyn crysirror_core::service::ClientStorage,
    path: &VfsPath,
    check: &dyn Fn() -> Result<()>,
) -> Result<Vec<u8>> {
    const LIMIT: u64 = 2 << 20;
    check()?;
    let file = storage.open_asset(path)?;
    let reader =
        crysirror_formats_arc::protected::open("saisys", path.relative(), file, LIMIT, check)?;
    crysirror_resource::io::read_all_checked(reader.as_ref(), LIMIT, check)
}

pub(super) struct Program {
    pub(super) source: String,
    lines: Vec<String>,
    defs: Definitions,
    credits: staff::Credits,
    hud: hud::Hud,
    labels: BTreeMap<String, usize>,
}
impl Program {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let (text, _, bad) = encoding_rs::SHIFT_JIS.decode(bytes);
        ensure!(
            !bad && !text.contains('\0'),
            "expected readable CP932 scenario"
        );
        let mut lines = Vec::new();
        let mut labels = BTreeMap::<String, usize>::new();
        let mut repeated = Vec::new();
        for row in text.lines() {
            let row = row.trim();
            ensure!(
                row.len() <= 8192 && lines.len() < 65536,
                "scenario size limit"
            );
            if let Some(tag) = row
                .strip_prefix("**")
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Some(&previous) = labels.get(tag) {
                    repeated.push((previous, lines.len()));
                } else {
                    labels.insert(tag.to_string(), lines.len());
                }
            }
            lines.push(row.to_string());
        }
        // Some album entries share a return tag. Only identical direct
        // transfers have an unambiguous continuation at either definition.
        for (a, b) in repeated {
            let next = lines.get(a + 1).context("duplicate tag")?;
            ensure!(
                next.starts_with(">>") && !next.contains(',') && lines.get(b + 1) == Some(next),
                "duplicate tag"
            );
        }
        ensure!(
            lines
                .iter()
                .any(|l| ["!!", "@@", "((", "))", ":(", "==", "!=", ">>"]
                    .iter()
                    .any(|prefix| l.starts_with(prefix))),
            "no readable TScenario commands"
        );
        Ok(Self {
            source: String::new(),
            lines,
            labels,
            defs: Default::default(),
            credits: Default::default(),
            hud: Default::default(),
        })
    }
    fn bind(&mut self, mut defs: Definitions) -> Result<()> {
        for line in &mut self.lines {
            if defs.local(line)? {
                line.clear();
            }
        }
        self.defs = defs;
        Ok(())
    }
    fn expand<'a>(&self, row: &'a str, state: &State) -> Result<std::borrow::Cow<'a, str>> {
        let mut text = std::borrow::Cow::Borrowed(row);
        for (key, default) in &self.defs.replacements {
            if text.contains(key) {
                let value = state.replacements.get(key).unwrap_or(default);
                let n = text.matches(key).count();
                ensure!(
                    text.len() + n * value.len().saturating_sub(key.len()) <= 8192,
                    "scenario expansion limit"
                );
                text = std::borrow::Cow::Owned(text.replace(key, value));
            }
        }
        Ok(text)
    }
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct State {
    pub(super) pc: usize,
    registers: registers::Registers,
    returns: Vec<usize>,
    waiting: bool,
    #[serde(default)]
    line: Option<String>,
    #[serde(default)]
    reveal: Option<dialogue::Reveal>,
    speaker: String,
    voice: Option<String>,
    choices: Vec<dialogue::Choice>,
    choosing: bool,
    highlight: Option<usize>,
    skip: Option<u64>,
    load_disabled: bool,
    pub(super) music: Option<(String, bool)>,
    initialized: bool,
    pub(super) target: Option<String>,
    enter: bool,
    mode: u8,
    argument: String,
    replacements: BTreeMap<String, String>,
    areas: Vec<Area>,
    battle: String,
    last_page: u64,
    frame: u8,
    cursor: [i32; 2],
    navigation: navigation::Navigation,
    scene: scene::Scene,
    #[serde(default)]
    phase: Option<effect::Phase>,
}
impl State {
    pub(super) fn message_visible(&self) -> bool {
        self.waiting && self.line.is_some() && !self.scene.window_off
    }
    pub(super) fn can_skip(&self) -> bool {
        self.waiting && !self.stop_skipping()
    }
    pub(super) fn slot_allowed(&self) -> bool {
        self.waiting && !self.load_disabled && !matches!(self.mode, 15..=17) && self.can_resume()
    }
    pub(super) fn stop_skipping(&self) -> bool {
        self.choosing || !self.areas.is_empty() || matches!(self.mode, 7 | 10 | 15..=17)
    }
    pub(super) fn popup_allowed(&self) -> bool {
        self.phase.is_none()
            && !self.enter
            && (self.waiting || self.choosing || matches!(self.mode, 7 | 10))
    }
    pub(super) fn choices(&self) -> Vec<bool> {
        self.choices.iter().map(dialogue::Choice::enabled).collect()
    }
    pub(super) fn can_resume(&self) -> bool {
        self.initialized
            && self.phase.is_none()
            && !self.enter
            && (!self.waiting || self.line.is_some() && self.reveal.is_none())
            && !self.choosing
            && self.choices.is_empty()
            && !matches!(self.mode, 7 | 10)
    }
    pub(super) fn rebase(&mut self, old: u64, now: u64) {
        self.skip = self.skip.map(|t| {
            if t <= old {
                0
            } else {
                now.saturating_add(t - old)
            }
        });
    }
    fn transfer(&mut self, key: &str, mode: u8) {
        self.target = Some(key.into());
        self.mode = mode;
        self.enter = true;
        self.pc = 0;
        self.returns.clear();
        self.areas.clear();
    }
    fn advance(&mut self, defs: &Definitions, id: u8, raw: &str) -> Result<bool> {
        self.scene.time(id, raw)?;
        self.registers.store("%日付%", self.scene.day)?;
        self.registers.store("%時間%", self.scene.minutes)?;
        self.registers.store("%曜日%", self.scene.day % 7)?;
        if let Some(key) = defs.clock_event(self.scene.day, self.scene.minutes, &self.registers)? {
            if defs.scenes.contains_key(key) {
                self.argument.clear();
                self.transfer(key, 8);
                return Ok(true);
            }
            let map = defs.moves.get(key).context("unknown clock event target")?;
            self.registers
                .store("%マップ%", defs.location(true, &map.1)?)?;
        }
        Ok(false)
    }
    fn travel(&mut self, defs: &Definitions, duration: i32) -> Result<bool> {
        ensure!(duration >= 0, "negative event duration");
        self.advance(defs, 38, &format!("{}:{}", duration / 60, duration % 60))
    }
    pub(super) fn valid(&self, root: &str) -> bool {
        matches!(self.mode, 0 | 7..=10 | 15..=17)
            && self
                .line
                .as_ref()
                .is_none_or(|s| self.waiting && s.len() <= 8704)
            && self
                .reveal
                .as_ref()
                .is_none_or(|r| self.line.as_ref().is_some_and(|s| r.valid(s)))
            && self.navigation.valid()
            && self.last_page <= 14
            && self.speaker.len() <= 261
            && self.voice.as_deref().is_none_or(definitions::valid_file)
            && self.choices.len() <= 16
            && self.choices.iter().all(dialogue::Choice::valid)
            && (!self.choosing || self.choices.iter().any(dialogue::Choice::enabled))
            && self.highlight.is_none_or(|i| i < self.choices.len())
            && self
                .music
                .as_ref()
                .is_none_or(|(s, _)| definitions::valid_file(s))
            && self.pc <= 65536
            && self
                .target
                .as_ref()
                .is_none_or(|name| !name.is_empty() && name.len() <= 255)
            && self.argument.len() <= 255
            && self.battle.len() <= 255
            && self.areas.len() <= 128
            && self.areas.iter().all(Area::valid)
            && self.replacements.len() <= 512
            && self
                .replacements
                .iter()
                .all(|(k, v)| !k.is_empty() && k.len() <= 128 && v.len() <= 128)
            && self.returns.len() <= 128
            && self.returns.iter().all(|&pc| pc <= 65536)
            && self.registers.valid()
            && self.scene.valid(root)
    }
}

impl Player {
    pub(super) fn repaint_dialogue(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let state = &self.state.script;
        let text = state.line.as_deref().context("missing SaiSys message")?;
        let mut ops = state.scene.layers(self.id, h, text)?;
        if let Some(program) = &self.program {
            ops.extend(program.hud.draw(
                &state.scene,
                self.state.progress.as_ref(),
                state.registers.get("%カリスマ%").unwrap_or(0),
                state.frame,
                state.cursor[0],
                hud::hit(state.cursor[0], state.cursor[1]),
            )?);
        }
        self.layers(h, ops)
    }

    pub(super) fn reveal_tick(&mut self, h: &mut dyn HostServices, keys: u64) -> Result<bool> {
        let state = &mut self.state.script;
        let Some(reveal) = &mut state.reveal else {
            return Ok(false);
        };
        let finish = keys
            & (buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE | buttons::MOUSE_RIGHT)
            != 0;
        if reveal.advance(
            state.line.as_deref().context("missing message")?,
            h.now_ms(),
            finish,
        )? {
            let layers = state.scene.message(reveal.visible());
            h.submit_engine(self.id, 1, &serde_json::to_vec(&json!({"layers":layers}))?)?;
        }
        if reveal.done() {
            state.reveal = None;
        }
        Ok(true)
    }
    pub(super) fn profile_ready(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        if self.state.progress.is_none() {
            if let Some(job) = &mut self.profile {
                let Some(profile) = job.poll_owner()? else {
                    return Ok(false);
                };
                self.state.progress = Some(profile);
                self.profile = None;
            } else {
                let storage = h.storage(self.id)?;
                if self.pool.is_none() {
                    self.pool = Some(TaskPool::new("saisys", 1, 2)?);
                }
                self.profile = Some(self.pool.as_ref().unwrap().spawn(move |cancel| {
                    cancel.check()?;
                    progress::Progress::load(&*storage)
                })?);
                return Ok(false);
            }
        }
        if let Some(write) = &mut self.saving {
            use crysirror_core::service::StorageWriteState;
            match write.poll()? {
                StorageWriteState::Pending => return Ok(false),
                StorageWriteState::Failed(reason) => bail!("SaiSys save: {reason}"),
                StorageWriteState::Ready => self.saving = None,
            }
        }
        Ok(true)
    }
    fn ready(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        if self.program.is_some() {
            return Ok(true);
        }
        if let Some(job) = &mut self.loading {
            let Some(script) = job.poll_owner()? else {
                return Ok(false);
            };
            let state = &mut self.state.script;
            if !state.initialized {
                state.registers = script.defs.init()?;
                if let Some(p) = self.state.progress.as_ref() {
                    p.initialize(&mut state.registers)?;
                }
                state.initialized = true;
                if state.target.is_none() && script.defs.scenes.contains_key("ACT0/プロローグ")
                {
                    state.target = Some("ACT0/プロローグ".into());
                }
                state.enter = true;
            }
            if state.enter {
                if let Some(key) = &state.target {
                    let t = script.defs.scenes.get(key).context("missing entry scene")?;
                    if !matches!(t.entry.as_str(), "" | "なし") {
                        state.pc = *script
                            .labels
                            .get(&t.entry)
                            .with_context(|| format!("unknown entry tag {}", t.entry))?;
                    }
                }
                state.enter = false;
            }
            self.program = Some(script);
            self.loading = None;
            if self.state.script.waiting
                && self.state.script.line.is_some()
                && !self.state.painted.contains(&17)
            {
                self.repaint_dialogue(h)?;
            }
            return Ok(true);
        }
        let requested = self.state.script.target.clone();
        let launcher = self.cfg.executable.clone();
        let graphics = self.cfg.graphics.clone();
        let music = format!("{}/mmkend.mid", self.cfg.music);
        let ending = format!("{}/ending", self.cfg.graphics);
        let folder = self.cfg.scenarios.clone();
        let ext = self.cfg.extension.clone();
        let definitions = VfsPath::new(Mount::Asset, &format!("{folder}/define2.{ext}"))?;
        let storage = h.storage(self.id)?;
        if self.pool.is_none() {
            self.pool = Some(TaskPool::new("saisys", 1, 2)?);
        }
        self.loading = Some(self.pool.as_ref().unwrap().spawn(move |cancel| {
            let defs = if storage
                .metadata(Mount::Asset, definitions.relative())?
                .is_some()
            {
                let data = scenario(&*storage, &definitions, &|| cancel.check())?;
                Definitions::parse(&data).with_context(|| definitions.relative().to_owned())?
            } else {
                Definitions::default()
            };
            let key = requested.as_deref().or_else(|| {
                defs.scenes
                    .contains_key("ACT0/プロローグ")
                    .then_some("ACT0/プロローグ")
            });
            let name = if let Some(route) = key {
                defs.scenes
                    .get(route)
                    .with_context(|| format!("unknown scene {route}"))?
                    .file
                    .clone()
            } else {
                format!("main.{ext}")
            };
            // The scene table keeps source .txt names even in SCN builds.
            let name = if ext == "scn" && name.to_ascii_lowercase().ends_with(".txt") {
                format!("{}.scn", &name[..name.len() - 4])
            } else {
                name
            };
            let file = VfsPath::new(Mount::Asset, &format!("{folder}/{name}"))?;
            let data = scenario(&*storage, &file, &|| cancel.check())?;
            let mut program = Program::parse(&data).with_context(|| file.relative().to_owned())?;
            program.source = file.relative().into();
            program.bind(defs)?;
            program.hud = hud::Hud::open(&*storage, &graphics)?;
            let staff = program
                .lines
                .iter()
                .any(|line| line.strip_prefix("!!").is_some_and(|s| s.trim() == "staff"));
            if let Some(exe) = launcher.filter(|_| staff || program.hud.has_points()) {
                let reader = storage.open_asset(&VfsPath::new(Mount::Asset, &exe)?)?;
                let bytes = crysirror_resource::io::read_all_checked(&*reader, 8 << 20, &|| {
                    cancel.check()
                })?;
                ensure!(
                    matches_executable(&bytes),
                    "incompatible SaiSys UI resources"
                );
                if program.hud.has_points() {
                    program.hud.read_table(&bytes)?;
                }
                if staff {
                    program.credits = staff::Credits::parse(&bytes)?;
                    program.credits.music = storage.metadata(Mount::Asset, &music)?.is_some();
                    if storage.metadata(Mount::Asset, &ending)?.is_some() {
                        program.credits.ending = Some(ending);
                    }
                }
            }
            Ok(program)
        })?);
        Ok(false)
    }
    pub(super) fn panel(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        keys: u64,
    ) -> Result<Option<VmYield>> {
        if self.state.script.choosing {
            if !self.ready(h)? {
                return Ok(Some(VmYield::BudgetExhausted));
            }
            let state = &mut self.state.script;
            let hit = dialogue::hit(&state.choices, input.pointer_x, input.pointer_y);
            if let Some(n) = hit.filter(|_| keys & buttons::MOUSE_LEFT != 0) {
                state.pc = *self
                    .program
                    .as_ref()
                    .unwrap()
                    .labels
                    .get(&state.choices[n].label)
                    .context("unknown choice tag")?;
                state.choices.clear();
                state.choosing = false;
                state.highlight = None;
                self.replace_layers(h, vec![], 400)?;
                return Ok(Some(VmYield::BudgetExhausted));
            }
            if state.highlight != hit {
                state.highlight = hit;
                let layers = dialogue::layers(&state.choices, hit);
                self.replace_layers(h, layers, 400)?;
            }
            return Ok(Some(VmYield::WaitForInput));
        }
        let mode = self.state.script.mode;
        if !matches!(mode, 7 | 10) {
            return Ok(None);
        }
        if !self.ready(h)? {
            return Ok(Some(VmYield::BudgetExhausted));
        }
        let program = self.program.as_ref().context("missing active scenario")?;
        let state = &mut self.state.script;
        if mode == 10 {
            let index = staff::page(
                h.now_ms()
                    .saturating_sub(self.state.clock.context("missing staff clock")?),
            );
            if index > 14 {
                self.state.page = Page::Logo;
                self.state.clock = None;
                self.shown = None;
                self.audio.shutdown(h)?;
            } else if index != state.last_page {
                state.last_page = index;
                let mut layers = Vec::new();
                if let Some(path) = program.credits.ending.as_ref().filter(|_| index >= 10) {
                    layers.push(image(10, path, None));
                } else if let Some(bg) = &state.scene.background {
                    layers.push(image(10, bg, None));
                }
                if let Some(text) = program.credits.pages.get(index.saturating_sub(1) as usize) {
                    layers.push(json!({"op":"put","layer":{"id":17,"order":[17,0],"rect":[100,145,440,210],"paint":{"kind":"text","text":text,"size":20,"font":"default"}}}));
                }
                self.layers(h, layers)?;
            }
            return Ok(Some(VmYield::BudgetExhausted));
        }
        let map = state.registers.get("%マップ%")?;
        let hit = program
            .defs
            .places_on(map)
            .enumerate()
            .find(|(_, (_, _, [l, t, r, b]))| {
                (*l..*r).contains(&input.pointer_x) && (*t..*b).contains(&input.pointer_y)
            });
        if keys & buttons::MOUSE_LEFT != 0 {
            if let Some((_, (name, _, _))) = hit {
                let Some((key, _marker)) = program.defs.event(
                    name,
                    state.scene.day,
                    state.scene.minutes,
                    &state.registers,
                )?
                else {
                    return Ok(Some(VmYield::WaitForInput));
                };
                state
                    .registers
                    .store("%場所%", program.defs.location(false, name)?)?;
                if let Some(route) = program.defs.scenes.get(key) {
                    state.transfer(key, 8);
                    state.travel(&program.defs, route.duration)?;
                    self.program = None;
                } else {
                    let (duration, destination) =
                        program.defs.moves.get(key).context("unknown map move")?;
                    let dst = program.defs.location(true, destination)?;
                    state.registers.store("%マップ%", dst)?;
                    if state.travel(&program.defs, *duration)? {
                        self.program = None;
                        return Ok(Some(VmYield::BudgetExhausted));
                    }
                    let file = program
                        .defs
                        .map_image(state.registers.get("%マップ%")?, state.scene.minutes)?;
                    state.navigation = Default::default();
                    let mut ops = vec![image(10, &format!("{}/{file}", self.cfg.graphics), None)];
                    ops.extend(state.navigation.layers(
                        &program.defs,
                        &state.registers,
                        &state.scene,
                        &self.cfg.graphics,
                    )?);
                    self.layers(h, ops)?;
                }
                return Ok(Some(VmYield::BudgetExhausted));
            }
        }
        if state.navigation.update(hit.map(|(i, _)| i)) {
            let ops = state.navigation.layers(
                &program.defs,
                &state.registers,
                &state.scene,
                &self.cfg.graphics,
            )?;
            self.replace_layers(h, ops, 100)?;
            return Ok(Some(VmYield::BudgetExhausted));
        }
        Ok(Some(VmYield::WaitForInput))
    }
    pub(super) fn hud_tick(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        keys: u64,
    ) -> Result<bool> {
        let Some(program) = self.program.as_ref() else {
            return Ok(false);
        };
        let state = &mut self.state.script;
        state.cursor = [input.pointer_x, input.pointer_y];
        if !state.waiting || !program.hud.animated(&state.scene) {
            return Ok(false);
        }
        state.frame = state.frame.wrapping_add(1) & 15;
        let hover = hud::hit(input.pointer_x, input.pointer_y);
        let consumed = program.hud.has_points()
            && keys & buttons::MOUSE_LEFT != 0
            && (hover || state.scene.panel[3]);
        if consumed {
            state.scene.panel[3] = !state.scene.panel[3]
        }
        let overlays = program.hud.draw(
            &state.scene,
            self.state.progress.as_ref(),
            state.registers.get("%カリスマ%").unwrap_or(0),
            state.frame,
            input.pointer_x,
            hover,
        )?;
        self.replace_layers(h, overlays, 20)?;
        Ok(consumed)
    }
    pub(super) fn area_click(&mut self, x: i32, y: i32) -> Result<()> {
        let state = &mut self.state.script;
        if !state.waiting {
            return Ok(());
        }
        let Some(program) = &self.program else {
            return Ok(());
        };
        for area in &state.areas {
            if let Some(tag) = area.hit(x, y, &state.registers)? {
                state.pc = *program.labels.get(tag).context("missing area label")?;
                break;
            }
        }
        Ok(())
    }
    pub(super) fn play(
        &mut self,
        h: &mut dyn HostServices,
        keys: u64,
        budget: u32,
    ) -> Result<VmYield> {
        if !self.ready(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(phase) = self.state.script.phase.take() {
            if h.now_ms() < phase.until {
                self.state.script.phase = Some(phase);
                return Ok(VmYield::BudgetExhausted);
            }
            if phase.covered {
                let (ops, next) = effect::present(
                    &self.state.script.scene,
                    self.id,
                    h,
                    true,
                    self.options().effects,
                )?;
                self.state.script.phase = next;
                self.layers(h, ops)?;
                return Ok(VmYield::BudgetExhausted);
            }
        }
        if self.state.script.waiting {
            // 0x403E0A: strict comparison for a positive skip deadline.
            if !self.state.menu.skipping
                && keys & (buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE) == 0
            {
                match self.state.script.skip {
                    None => {
                        return Ok(
                            if self
                                .program
                                .as_ref()
                                .is_some_and(|p| p.hud.animated(&self.state.script.scene))
                            {
                                VmYield::BudgetExhausted
                            } else {
                                VmYield::WaitForInput
                            },
                        );
                    }
                    Some(t) if t > 0 && h.now_ms() <= t => return Ok(VmYield::BudgetExhausted),
                    _ => {}
                }
            }
            self.state.script.skip = None;
            self.state.script.areas.clear();
            self.state.script.waiting = false;
            self.state.script.line = None;
            self.state.script.reveal = None;
        }
        let options = self.options();
        for _ in 0..budget {
            let program = self.program.as_ref().unwrap();
            let state = &mut self.state.script;
            let Some(row) = program.lines.get(state.pc).map(String::as_str) else {
                bail!("scenario ended without a transfer")
            };
            state.pc += 1;
            if row.starts_with("**") {
                state.speaker.clear();
                continue;
            }
            if row.is_empty() || row.starts_with(';') {
                continue;
            }
            let expanded = if row.starts_with("!!regchg") {
                std::borrow::Cow::Borrowed(row)
            } else {
                program.expand(row, state)?
            };
            let row = expanded.as_ref();
            if let Some(name) = row.strip_prefix("@@") {
                state.speaker = dialogue::speaker(name)?;
            } else if let Some(name) = row.strip_prefix("((") {
                state.voice = Some(dialogue::wave(name)?);
            } else if row.starts_with("==") || row.starts_with("!=") {
                let mut parts = row[2..].splitn(4, ',').map(str::trim);
                let tag = parts.next().unwrap_or("");
                let pass = definitions::eligible(
                    0x7f00,
                    parts.next().unwrap_or(""),
                    parts.next().unwrap_or(""),
                    parts.next().unwrap_or(""),
                    state.scene.day,
                    state.scene.minutes,
                    &state.registers,
                )?;
                if pass == row.starts_with("==") {
                    state.pc = *program.labels.get(tag).context("unknown conditional tag")?;
                }
            } else if let Some(body) = row.strip_prefix(">>") {
                let body = body.trim();
                if let Some((tag, rest)) = body.split_once(',') {
                    let (caption, condition) = rest.split_once(',').unwrap_or((rest, ""));
                    let choice = dialogue::Choice::new(
                        tag.trim(),
                        caption.trim(),
                        condition,
                        &state.registers,
                    )?;
                    ensure!(
                        state.choices.len() < 16 && program.labels.contains_key(&choice.label),
                        "invalid choice tag or count"
                    );
                    state.choices.push(choice);
                    if !program
                        .lines
                        .get(state.pc)
                        .is_some_and(|next| next.starts_with(">>") && next.contains(','))
                    {
                        ensure!(
                            state.choices.iter().any(dialogue::Choice::enabled),
                            "no enabled choice"
                        );
                        self.state.menu.skipping = false;
                        state.choosing = true;
                        let ops = dialogue::layers(&state.choices, None);
                        self.replace_layers(h, ops, 400)?;
                        return Ok(VmYield::WaitForInput);
                    }
                } else if body.is_empty() {
                    state.pc = program
                        .labels
                        .values()
                        .copied()
                        .filter(|&pc| pc >= state.pc)
                        .min()
                        .context("no next tag")?;
                } else {
                    state.pc = *program.labels.get(body).context("unknown jump tag")?;
                }
            } else if let Some(midi) = row.strip_prefix("))") {
                let name = midi.trim().replace('\\', "/");
                ensure!(definitions::valid_file(&name), "invalid MIDI path");
                state.music = Some((name.clone(), true));
                self.sound(h, true, &name, true)?;
            } else if let Some(wave) = row.strip_prefix(":(") {
                let name = dialogue::wave(wave)?;
                self.sound(h, false, &name, false)?;
            } else if let Some(body) = row.strip_prefix("!!") {
                let (verb, args) = body
                    .trim()
                    .split_once([' ', ',', '\t'])
                    .unwrap_or((body.trim(), ""));
                let id =
                    commands::number(verb).with_context(|| format!("unknown command {verb}"))?;
                let args = args.trim();
                let a: Vec<_> = args.split(',').map(str::trim).collect();
                match id {
                    0..=18 | 21..=24 => {
                        state
                            .scene
                            .graphic(&self.cfg.graphics, id, &a, &state.registers)?
                    }
                    20 => {
                        let arg = program
                            .defs
                            .replacements
                            .get(&format!("${args}$"))
                            .map(String::as_str)
                            .unwrap_or(args);
                        let n = arg.parse::<i32>().context("invalid effect number")?;
                        if n < 0 {
                            continue;
                        }
                        state.scene.effect = n as u32;
                        let (ops, phase) =
                            effect::present(&state.scene, self.id, h, false, options.effects)?;
                        state.phase = phase;
                        let name = state
                            .scene
                            .background
                            .as_deref()
                            .and_then(|p| p.rsplit('/').next())
                            .filter(|n| gallery::valid_name(n))
                            .map(str::to_owned);
                        self.layers(h, ops)?;
                        if let Some(name) = name
                            && let Some(p) = self.state.progress.as_mut()
                            && p.seen.len() < 1024
                            && p.seen.insert(name)
                        {
                            self.saving = Some(h.storage(self.id)?.begin_write_atomic(
                                &progress::Progress::path()?,
                                serde_json::to_vec(p)?.into(),
                            )?);
                        }
                        return Ok(VmYield::BudgetExhausted);
                    }
                    31 => {
                        let n = args.parse::<i32>().context("invalid event number")?;
                        if n >= 0 {
                            state.scene.event = n as u32;
                        }
                    }
                    25..=28 => {
                        let music = id != 28;
                        if id == 27 || matches!(args, "なし" | "off" | "off.mid" | "off.wav") {
                            if music {
                                state.music = None;
                            }
                            self.audio.stop(h, u32::from(!music), 0.)?;
                        } else {
                            let mut name = args.replace('\\', "/");
                            let ext = if music { ".mid" } else { ".wav" };
                            if !name.to_ascii_lowercase().ends_with(ext) {
                                name.push_str(ext);
                            }
                            ensure!(definitions::valid_file(&name), "invalid sound path");
                            if music {
                                state.music = Some((name.clone(), id == 26));
                            }
                            self.sound(h, music, &name, id == 26)?;
                        }
                    }
                    32 => state.scene.select = args.parse().unwrap_or(0),
                    34 => {
                        state.skip = Some(if args.trim().is_empty() {
                            0
                        } else {
                            h.now_ms()
                                .saturating_add(args.trim().parse::<u32>()?.into())
                        })
                    }
                    35 | 98 => {
                        // Both commands request the map substate (TForm+350).
                        let map = state.registers.get("%マップ%")?;
                        // 0x405F0E opens sheet 0, 0x405FB3 opens sheet 1.
                        let asset = program.defs.map_sheet(map, 0)?;
                        state.mode = 7;
                        state.scene.select = 4;
                        state.navigation = Default::default();
                        let mut ops =
                            vec![image(10, &format!("{}/{asset}", self.cfg.graphics), None)];
                        ops.extend(state.navigation.layers(
                            &program.defs,
                            &state.registers,
                            &state.scene,
                            &self.cfg.graphics,
                        )?);
                        self.layers(h, ops)?;
                        return Ok(VmYield::WaitForInput);
                    }
                    36 | 37 => {
                        let n = program.defs.location(id == 36, args.trim())?;
                        state
                            .registers
                            .store(if id == 36 { "%マップ%" } else { "%場所%" }, n)?;
                    }
                    38 | 39 => {
                        if state.advance(&program.defs, id, args)? {
                            self.program = None;
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    40 | 45..=48 => {
                        let index = if id == 40 { 0 } else { usize::from(id - 44) };
                        if id == 48 && !matches!(args, "on" | "off" | "") {
                            state.scene.rank = args.into();
                        } else {
                            state.scene.panel[index] = args == "on";
                        }
                    }
                    41 => state.scene.window_off = args != "on",
                    42..=44 | 51 | 94..=96 => {
                        let key = if id == 42 {
                            let Some((k, _marker)) = program.defs.event(
                                a[0],
                                state.scene.day,
                                state.scene.minutes,
                                &state.registers,
                            )?
                            else {
                                continue;
                            };
                            k
                        } else if matches!(id, 43 | 44) && a[0].is_empty() {
                            state.target.as_deref().context("no active scene")?
                        } else {
                            a[0]
                        };
                        let target = program
                            .defs
                            .scenes
                            .get(key)
                            .with_context(|| format!("unknown scene {key}"))?;
                        if id == 51 {
                            state.battle = key.into();
                            continue;
                        }
                        if matches!(id, 43 | 44)
                            && a.len() > 1
                            && !definitions::eligible(
                                0x7f00,
                                a[1],
                                a.get(2).copied().unwrap_or(""),
                                &a.get(3..).unwrap_or(&[]).join(","),
                                state.scene.day,
                                state.scene.minutes,
                                &state.registers,
                            )?
                        {
                            continue;
                        }
                        let key = key.to_owned();
                        let mode = match id {
                            44 => 9,
                            94..=96 => id - 79,
                            _ => 8,
                        };
                        state.argument = if (94..=96).contains(&id) {
                            a.get(1).copied().unwrap_or("").into()
                        } else {
                            String::new()
                        };
                        ensure!(state.argument.len() <= 255, "transition argument limit");
                        state.transfer(&key, mode);
                        if id == 42 {
                            state.travel(&program.defs, target.duration)?;
                        }
                        self.program = None;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    49 | 50 => {
                        let dst = if id == 49 {
                            &mut state.scene.quiz
                        } else {
                            &mut state.scene.items
                        };
                        if args.is_empty() {
                            dst.clear()
                        } else {
                            ensure!(dst.len() < 4096 && args.len() < 256, "scenario list limit");
                            dst.push(args.into());
                        }
                    }
                    19 | 29 | 30 => bail!("native unsupported command {verb}"),
                    33 | 53 => {}
                    // 0x41E93C..0x41E98C resolves two operands and
                    // discards them without changing the comparison latch.
                    52 => {
                        state.registers.get(a[0])?;
                        state
                            .registers
                            .get(a.get(1).context("missing match operand")?)?;
                    }
                    54..=73 => state.registers.op(id, &a)?,
                    74..=84 => {
                        if id != 74 && !state.registers.branch(id) {
                            continue;
                        }
                        let label = if id == 74 {
                            state.scene.select_asset(id, &a, &state.registers)?
                        } else {
                            a[0]
                        };
                        let target = *program.labels.get(label).context("missing scenario tag")?;
                        if id == 84 {
                            ensure!(state.returns.len() < 128, "scenario call depth");
                            state.returns.push(state.pc);
                        }
                        state.pc = target;
                    }
                    85 => state.pc = state.returns.pop().context("empty return stack")?,
                    86 => state.returns.clear(),
                    87 => {
                        if program.defs.replacements.contains_key(a[0]) {
                            let value = a.get(1).copied().unwrap_or("");
                            ensure!(value.len() <= 128, "replacement size limit");
                            state.replacements.insert(a[0].into(), value.into());
                        }
                    }
                    88 => {
                        ensure!(program.labels.contains_key(a[0]), "missing area tag");
                        ensure!(state.areas.len() < 128, "area count limit");
                        state.areas.push(Area::parse(&a)?);
                    }
                    89 if state.load_disabled => {}
                    89 => {
                        self.load_slot(h, a[0].parse()?)?;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    90 => match a[0] {
                        "on" => state.load_disabled = false,
                        "off" => state.load_disabled = true,
                        slot => {
                            if (0..8).contains(&slot.parse::<i32>()?) {
                                self.save_slot(h, slot.parse()?)?;
                                return Ok(VmYield::BudgetExhausted);
                            }
                        }
                    },
                    91 => {
                        state.scene.select = 5;
                        self.scan_slots(h)?;
                    }
                    92 => {
                        self.state.page = Page::Menu;
                        self.state.clock = None;
                        self.state.hover = None;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    93 => {
                        self.state.page = Page::Logo;
                        self.state.clock = None;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    97 => {
                        ensure!(
                            program.credits.pages.len() == 10,
                            "missing PE staff strings"
                        );
                        state.mode = 10;
                        state.last_page = 0;
                        self.state.clock = Some(h.now_ms());
                        if program.credits.music {
                            self.sound(h, true, "mmkend.mid", false)?;
                        }
                        return Ok(VmYield::BudgetExhausted);
                    }
                    99 => {
                        state.registers = program.defs.init()?;
                        state.scene.day = 0;
                        state.scene.minutes = 0;
                    }
                    100..=104 => {
                        let p = self
                            .state
                            .progress
                            .as_mut()
                            .context("missing SaiSys profile")?;
                        if p.op(&mut state.registers, id, &a)? {
                            self.saving = Some(h.storage(self.id)?.begin_write_atomic(
                                &progress::Progress::path()?,
                                serde_json::to_vec(p)?.into(),
                            )?);
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    _ => bail!("unsupported selector {id} ({verb})"),
                }
            } else if row.starts_with(['@', '(', ')', '=', ':', '#', '>', '!', '$', '%']) {
                bail!("unsupported scenario directive")
            } else {
                let text = format!("{}{row}", state.speaker);
                // Retail speech cues follow their visible line and precede
                // the next ** paragraph. Start them with this line's wait.
                if let Some(cue) = program
                    .lines
                    .get(state.pc)
                    .and_then(|s| s.strip_prefix("(("))
                {
                    state.voice = Some(dialogue::wave(&program.expand(cue, state)?)?);
                    state.pc += 1;
                }
                if state.stop_skipping() {
                    self.state.menu.skipping = false;
                }
                state.reveal =
                    if state.scene.window_off || self.state.menu.skipping || state.skip.is_some() {
                        None
                    } else {
                        dialogue::Reveal::start(&text, options.speed, h.now_ms())?
                    };
                let mut ops = state.scene.layers(
                    self.id,
                    h,
                    state.reveal.as_ref().map_or(&text, |r| r.visible()),
                )?;
                state.line = Some(text);
                ops.extend(program.hud.draw(
                    &state.scene,
                    self.state.progress.as_ref(),
                    state.registers.get("%カリスマ%").unwrap_or(0),
                    state.frame,
                    state.cursor[0],
                    hud::hit(state.cursor[0], state.cursor[1]),
                )?);
                state.waiting = true;
                let timed = self.state.menu.skipping
                    || state.reveal.is_some()
                    || state.skip.is_some()
                    || program.hud.animated(&state.scene);
                if let Some(voice) = state.voice.take() {
                    self.audio_asset(h, PcmBus::Voice, &voice, false)?;
                }
                self.layers(h, ops)?;
                return Ok(if timed {
                    VmYield::BudgetExhausted
                } else {
                    VmYield::WaitForInput
                });
            }
        }
        Ok(VmYield::BudgetExhausted)
    }
}

#[test]
fn scenario_labels_and_invalid_input() {
    let p = Program::parse(b";comment\r\n**first\r\n!!jmp first\r\n").unwrap();
    assert_eq!(p.labels.get("first"), Some(&1));
    assert!(Program::parse(b"!!pause\r\n**x\r\n**x").is_err());
    assert!(Program::parse(b"\x81").is_err());
    assert!(Program::parse(b"!!exit\0").is_err());
}

#[cfg(test)]
mod vm_tests {
    use crysirror_core::service::{
        ClientStorage, StorageMetadata, StorageWrite, StorageWriteState,
    };
    #[derive(Default)]
    struct Files(std::sync::Mutex<BTreeMap<String, Vec<u8>>>);
    struct Write(bool);
    impl StorageWrite for Write {
        fn poll(&mut self) -> crysirror_core::Result<StorageWriteState> {
            Ok(if std::mem::replace(&mut self.0, true) {
                StorageWriteState::Ready
            } else {
                StorageWriteState::Pending
            })
        }
    }
    impl ClientStorage for Files {
        fn metadata(
            &self,
            _: Mount,
            name: &str,
        ) -> crysirror_core::Result<Option<StorageMetadata>> {
            Ok(self.0.lock().unwrap().get(name).map(|v| StorageMetadata {
                is_directory: false,
                size: Some(v.len() as u64),
                modified_ms: None,
                created_ms: None,
                accessed_ms: None,
            }))
        }
        fn read(&self, p: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
            self.0
                .lock()
                .unwrap()
                .get(p.relative())
                .cloned()
                .ok_or(Error::NotFound)
        }
        fn write_atomic(&self, p: &VfsPath, b: &[u8]) -> crysirror_core::Result<()> {
            assert_eq!(p.mount(), Mount::Save);
            self.0.lock().unwrap().insert(p.relative().into(), b.into());
            Ok(())
        }
        fn begin_write_atomic(
            &self,
            p: &VfsPath,
            b: Arc<[u8]>,
        ) -> crysirror_core::Result<Box<dyn StorageWrite>> {
            self.write_atomic(p, &b)?;
            Ok(Box::new(Write(false)))
        }
        fn remove(&self, _: &VfsPath) -> crysirror_core::Result<()> {
            Err(Error::ReadOnly)
        }
        fn list(&self, _: Mount, _: &str) -> crysirror_core::Result<Vec<String>> {
            Ok(vec![])
        }
    }

    use super::*;
    use crysirror_core::{service::FileSystem, state::Command};
    #[derive(Default)]
    struct Host {
        storage: Option<Arc<Files>>,
        now: u64,
        layers: Vec<Value>,
    }
    impl FileSystem for Host {
        fn read(&mut self, _: ClientId, _: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
            Err(Error::Unsupported("read"))
        }
        fn write_atomic(
            &mut self,
            _: ClientId,
            _: &VfsPath,
            _: &[u8],
        ) -> crysirror_core::Result<()> {
            Err(Error::ReadOnly)
        }
    }
    impl HostServices for Host {
        fn storage(&mut self, _: ClientId) -> crysirror_core::Result<Arc<dyn ClientStorage>> {
            Ok(self
                .storage
                .clone()
                .ok_or(Error::Unsupported("client storage handle"))?)
        }
        fn submit(&mut self, _: ClientId, _: &[Command]) -> crysirror_core::Result<()> {
            Err(Error::Unsupported("submit"))
        }
        fn now_ms(&self) -> u64 {
            self.now
        }
        fn submit_engine(
            &mut self,
            id: ClientId,
            schema: u32,
            data: &[u8],
        ) -> crysirror_core::Result<()> {
            assert_eq!((id.0, schema), (19, 1));
            self.layers.push(serde_json::from_slice(data).unwrap());
            Ok(())
        }
    }
    fn player(bytes: &[u8]) -> Player {
        let id = ClientId(19);
        let mut profile = progress::Progress::default();
        profile.options.speed = 0;
        Player {
            id,
            cfg: Config {
                scenarios: "scn".into(),
                graphics: "grd".into(),
                music: "midi".into(),
                sounds: "wav".into(),
                extension: "txt".into(),
                executable: None,
            },
            audio: PreparedAudioChannels::new(id),
            state: super::super::State {
                page: Page::Play,
                progress: Some(profile),
                ..Default::default()
            },
            pool: None,
            profile: None,
            loading: None,
            saving: None,
            restoring: None,
            album_job: None,
            program: Some(Program::parse(bytes).unwrap()),
            shown: None,
        }
    }
    fn input(x: i32, y: i32, keys: u64) -> InputFrame {
        InputFrame {
            pointer_x: x,
            pointer_y: y,
            buttons_pressed: keys,
            ..Default::default()
        }
    }
    #[test]
    fn popup_hide_pause_skip_and_stop_at_choice() -> Result<()> {
        let mut vm = player(b"!!back city\n!!skip 80\nFirst\nSecond\n>>end,Choice\n**end\n!!title");
        let mut h = Host {
            storage: Some(Arc::default()),
            ..Default::default()
        };
        vm.state.script.initialized = true;
        vm.tick(&mut h, InputFrame::default(), 100)?;
        for (x, y, k) in [
            (100, 100, buttons::MOUSE_RIGHT),
            (130, 118, buttons::MOUSE_LEFT),
        ] {
            vm.tick(&mut h, input(x, y, k), 100)?;
        }
        assert_eq!(vm.state.painted.iter().copied().collect::<Vec<_>>(), [10]);
        h.now = 1000;
        vm.tick(&mut h, input(200, 200, buttons::MOUSE_LEFT), 100)?;
        assert_eq!(vm.state.script.skip, Some(1080));
        assert_eq!(vm.state.script.line.as_deref(), Some("First"));
        assert!(vm.state.painted.contains(&17));
        for key in [
            buttons::MOUSE_RIGHT,
            buttons::DOWN,
            buttons::DOWN,
            buttons::ENTER,
        ] {
            vm.tick(&mut h, input(630, 479, key), 100)?;
        }
        assert!(vm.state.menu.skipping);
        vm.tick(&mut h, InputFrame::default(), 100)?;
        assert_eq!(vm.state.script.line.as_deref(), Some("Second"));
        vm.tick(&mut h, InputFrame::default(), 100)?;
        assert!(vm.state.script.choosing && !vm.state.menu.skipping);
        Ok(())
    }

    #[test]
    fn popup_slot_restores_same_message_with_no_click_through() -> Result<()> {
        let mut vm = player(b"!!back city\nFirst\nSecond\n!!title");
        let mut h = Host {
            storage: Some(Arc::default()),
            ..Default::default()
        };
        vm.state.script.initialized = true;
        vm.tick(&mut h, InputFrame::default(), 100)?;
        // Empty Load 1 stays disabled. Hovering Save opens its own list.
        for (x, y, k) in [
            (100, 100, buttons::MOUSE_RIGHT),
            (134, 200, 0),
            (375, 200, buttons::MOUSE_LEFT),
            (134, 175, 0),
            (375, 175, buttons::MOUSE_LEFT),
        ] {
            vm.tick(&mut h, input(x, y, k), 100)?;
        }
        assert!(vm.saving.is_some());
        assert!(vm.state.painted.last().copied().unwrap() < popup::FIRST);
        vm.tick(&mut h, input(1, 1, buttons::MOUSE_LEFT), 100)?;
        assert_eq!(vm.state.script.line.as_deref(), Some("First"));
        vm.tick(&mut h, input(1, 1, buttons::MOUSE_LEFT), 100)?;
        assert_eq!(vm.state.script.line.as_deref(), Some("Second"));
        for (x, y, k) in [
            (100, 100, buttons::MOUSE_RIGHT),
            (134, 200, 0),
            (375, 200, buttons::MOUSE_LEFT),
        ] {
            vm.tick(&mut h, input(x, y, k), 100)?;
        }
        assert!(vm.restoring.is_some());
        for _ in 0..1000 {
            vm.tick(&mut h, InputFrame::default(), 100)?;
            if vm.restoring.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(vm.restoring.is_none());
        assert_eq!(vm.state.script.line.as_deref(), Some("First"));
        assert!(vm.state.script.waiting);
        vm.repaint_dialogue(&mut h)?;
        assert!(vm.state.painted.contains(&17));
        Ok(())
    }

    #[test]
    fn popup_options_and_reveal_snapshot() -> Result<()> {
        let source = b"!!back city\nHello\nNext\n!!title";
        let mut vm = player(source);
        let mut h = Host {
            storage: Some(Arc::default()),
            ..Default::default()
        };
        vm.state.progress.as_mut().unwrap().options.speed = 2;
        vm.tick(&mut h, InputFrame::default(), 100)?;
        let snap = vm.snapshot()?;
        vm.restore(&snap)?;
        vm.program = Some(Program::parse(source)?);
        h.now = 40;
        vm.tick(&mut h, InputFrame::default(), 100)?;
        assert_eq!(
            h.layers.last().unwrap()["layers"][1]["layer"]["paint"]["text"],
            "He"
        );
        for (x, y, k) in [
            (100, 100, buttons::MOUSE_RIGHT),
            (150, 225, buttons::MOUSE_LEFT),
            (343, 160, buttons::MOUSE_LEFT),
            (340, 310, buttons::MOUSE_LEFT),
            (310, 380, buttons::MOUSE_LEFT),
        ] {
            vm.tick(&mut h, input(x, y, k), 100)?;
        }
        let saved = progress::Progress::load(h.storage.as_deref().unwrap())?;
        assert_eq!(saved.options.speed, 1);
        assert!(!saved.options.effects);
        assert_eq!(vm.state.script.line.as_deref(), Some("Hello"));
        assert!(vm.state.script.reveal.is_none());
        assert!(vm.state.painted.last().copied().unwrap() < popup::FIRST);
        Ok(())
    }
    #[test]
    fn popup_disabled_slots_cancel_and_confirm_exit() -> Result<()> {
        let mut vm = player(b"!!save off\nFirst\nSecond\n!!title");
        let mut h = Host::default();
        vm.state.script.initialized = true;
        vm.tick(&mut h, InputFrame::default(), 100)?;
        for (x, y, k) in [
            (100, 100, buttons::MOUSE_RIGHT),
            (130, 175, buttons::MOUSE_LEFT),
            (500, 180, buttons::MOUSE_LEFT),
            (100, 100, buttons::MOUSE_RIGHT),
            (160, 288, buttons::MOUSE_LEFT),
            (0, 0, buttons::ENTER),
        ] {
            vm.tick(&mut h, input(x, y, k), 100)?;
        }
        assert_eq!(vm.state.page, Page::Play);
        assert_eq!(vm.state.script.line.as_deref(), Some("First"));
        assert!(vm.state.painted.last().copied().unwrap() < popup::FIRST);
        for (x, y, k) in [
            (100, 100, buttons::MOUSE_RIGHT),
            (160, 311, buttons::MOUSE_LEFT),
            (0, 0, buttons::LEFT),
        ] {
            vm.tick(&mut h, input(x, y, k), 100)?;
        }
        assert_eq!(
            vm.tick(&mut h, input(0, 0, buttons::ENTER), 100)?,
            VmYield::Halted
        );
        assert_eq!(vm.state.page, Page::Quit);
        Ok(())
    }
    #[test]
    fn source_tables_paragraphs_and_inline_asset_replacements() -> Result<()> {
        let mut vm = player(b"**start\n**\n!!back\t\t$BG$\n@@Ann\nFirst\n**\nSecond\n!!title\n##REG $BG$,local\n##END");
        let defs =
            Definitions::parse(b"##START\n##VAL 1,x,3\n##VAL 2,x,3\n##REG $BG$,global\n##END")?;
        vm.program.as_mut().unwrap().bind(defs)?;
        let mut host = Host::default();
        vm.play(&mut host, 0, 100)?;
        assert_eq!(
            host.layers[0]["layers"][0]["layer"]["paint"]["asset"],
            "grd/local"
        );
        assert_eq!(
            host.layers[0]["layers"][2]["layer"]["paint"]["text"],
            "［Ann］First"
        );
        vm.play(&mut host, buttons::ENTER, 100)?;
        assert_eq!(
            host.layers[1]["layers"][2]["layer"]["paint"]["text"],
            "Second"
        );
        assert!(Definitions::parse(b"##VAL 1,x,1\n##VAL 2,x,2").is_err());
        assert!(Program::parse(b"**tag\n>>done\n**tag\n>>done\n**done\n!!title").is_ok());
        Ok(())
    }
    #[test]
    fn effect_submits_both_phases_before_dialogue() -> Result<()> {
        let mut vm = player(b"!!back photo\n!!effect $cover$\nhello\n!!title");
        vm.program
            .as_mut()
            .unwrap()
            .bind(Definitions::parse(b"##REG $cover$,8")?)?;
        vm.state
            .progress
            .as_mut()
            .unwrap()
            .seen
            .insert("photo".into());
        let mut host = Host::default();
        assert_eq!(vm.play(&mut host, 0, 100)?, VmYield::BudgetExhausted);
        assert_eq!(
            host.layers[0]["layers"][1]["layer"]["paint"]["kind"],
            "solid"
        );
        host.now = 119;
        vm.play(&mut host, 0, 100)?;
        assert_eq!(host.layers.len(), 1);
        host.now = 120;
        vm.play(&mut host, 0, 100)?;
        assert_eq!(
            host.layers[1]["layers"][1]["layer"]["paint"]["asset"],
            "grd/photo"
        );
        host.now = 240;
        assert_eq!(vm.play(&mut host, 0, 100)?, VmYield::WaitForInput);
        assert_eq!(
            host.layers[2]["layers"][2]["layer"]["paint"]["text"],
            "hello"
        );
        Ok(())
    }
    #[test]
    fn conditional_callbacks_and_choice_clicks() -> Result<()> {
        let mut vm = player(b"!!equ x,4\n==ok,,,x==4\n!!unknown\n**ok\n!=choices,,,x==0\n!!bad\n**choices\n>>wrong,First,x==0\n>>yes,Second,x==4\n**wrong\n!!unknown\n**yes\n@@Sam/Reading\nHello!\n!!title");
        let mut host = Host::default();
        assert_eq!(vm.play(&mut host, 0, 100)?, VmYield::WaitForInput);
        assert!(vm.state.script.choosing);
        let click = |y| InputFrame {
            pointer_x: 320,
            pointer_y: y,
            buttons_pressed: buttons::MOUSE_LEFT,
            ..Default::default()
        };
        vm.tick(&mut host, click(220), 100)?;
        assert!(vm.state.script.choosing);
        vm.tick(&mut host, click(250), 100)?;
        assert!(!vm.state.script.choosing);
        vm.tick(&mut host, InputFrame::default(), 100)?;
        assert_eq!(
            host.layers.last().unwrap()["layers"][1]["layer"]["paint"]["text"],
            "［Sam］Hello!"
        );
        Ok(())
    }
    #[test]
    fn resume_stack_and_relative_deadline() -> Result<()> {
        let mut vm = player(b"!!equ x,4\n!!skip 80\n!!function sub\n!!title\n**sub\n!!return");
        let mut host = Host::default();
        vm.state.script.initialized = true;
        vm.play(&mut host, 0, 3)?;
        let data = slots::Slot::encode(&vm.cfg, 30, &vm.state.script)?;
        let mut other = vm.cfg.clone();
        other.extension = "scn".into();
        assert!(slots::Slot::read(&data, &other).is_err());
        assert!(slots::Slot::read(&data[..data.len() - 1], &vm.cfg).is_err());
        vm.state.script = slots::Slot::read(&data, &vm.cfg)?.resume(500);
        assert_eq!(vm.state.script.skip, Some(550));
        assert_eq!(vm.state.script.registers.get("x")?, 4);
        assert_eq!(vm.state.script.returns, [3]);
        vm.play(&mut host, 0, 100)?;
        assert_eq!(vm.state.page, Page::Menu);
        Ok(())
    }
    #[test]
    fn call_compare_timed_skip_snapshot_and_return_to_menu() -> Result<()> {
        let source=b"!!equ x,3\n!!function times2\n!!cmp x,6\n!!jmp!= bad\n!!setreg 299\n!!getreg 299,x\n!!match 1,x\n!!save off\n!!load 0\n!!skip 50\n!!back sample\nA\nB\n!!title\n**times2\n!!mul x,2\n!!return\n";
        let mut vm = player(source);
        let mut host = Host {
            now: 200,
            ..Default::default()
        };
        assert_eq!(vm.play(&mut host, 0, 100)?, VmYield::BudgetExhausted);
        assert_eq!(vm.state.script.registers.get("x")?, 1);
        assert_eq!(
            host.layers[0]["layers"][0]["layer"]["paint"]["asset"],
            "grd/sample"
        );
        assert_eq!(vm.state.script.pc, 12);
        let saved = vm.snapshot()?;
        host.now = 250;
        vm.play(&mut host, 0, 1)?;
        assert_eq!(vm.state.script.pc, 12);
        host.now = 251;
        assert_eq!(vm.play(&mut host, 0, 1)?, VmYield::WaitForInput);
        assert_eq!(vm.state.script.pc, 13);
        vm.restore(&saved)?;
        assert_eq!(vm.state.script.pc, 12);
        vm.program = Some(Program::parse(source)?);
        assert_eq!(vm.play(&mut host, 0, 100)?, VmYield::WaitForInput);
        vm.play(&mut host, buttons::ENTER, 100)?;
        assert_eq!(vm.state.page, Page::Menu);
        Ok(())
    }

    #[test]
    fn bad_commands_fail_and_loops_obey_budget() -> Result<()> {
        let mut host = Host::default();
        for bad in [
            "!!face",
            "!!evnstart",
            "!!eveend",
            "!!unknown",
            "!!return",
            "!!jmp missing",
            "!!save 1",
            "!!load 2",
        ] {
            assert!(
                player(bad.as_bytes()).play(&mut host, 0, 1).is_err(),
                "{bad}"
            );
        }
        let mut vm = player(b"**loop\n!!pause\n!!result\n!!jmp loop");
        assert_eq!(vm.play(&mut host, 0, 99)?, VmYield::BudgetExhausted);
        assert_eq!(vm.state.script.pc, 3);
        Ok(())
    }
    const DATA: &[u8] = b"##MAP 4,town,0,0,0,0,base,h1,h2,h3
##PLC 8,gate,town,10,20,110,120
##SCN story,30,scene.txt,here
##VAL 1,x,2
##ALL story,gate,0,00:00,x==2
##REG TOKEN,first";
    fn configured(bytes: &[u8]) -> Result<Player> {
        let mut vm = player(bytes);
        vm.program.as_mut().unwrap().defs = Definitions::parse(DATA)?;
        Ok(vm)
    }
    #[test]
    fn enter_navigation_and_resolve_click() -> Result<()> {
        let mut host = Host::default();
        for cmd in ["nav", "exit"] {
            let mut vm = configured(
                format!(
                    "!!initial
!!map town
!!{cmd}"
                )
                .as_bytes(),
            )?;
            assert_eq!(vm.play(&mut host, 0, 100)?, VmYield::WaitForInput);
            assert_eq!(vm.state.script.mode, 7);
            vm.tick(
                &mut host,
                InputFrame {
                    buttons_pressed: buttons::MOUSE_LEFT,
                    pointer_x: 110,
                    pointer_y: 80,
                    ..Default::default()
                },
                100,
            )?;
            assert!(vm.state.script.target.is_none());
            vm.tick(
                &mut host,
                InputFrame {
                    buttons_pressed: buttons::MOUSE_LEFT,
                    pointer_x: 10,
                    pointer_y: 80,
                    ..Default::default()
                },
                100,
            )?;
            assert_eq!(vm.state.script.target.as_deref(), Some("story"));
            assert_eq!(vm.state.script.registers.get("%場所%")?, 8);
            assert_eq!(vm.state.script.scene.minutes, 30);
        }
        Ok(())
    }
    #[test]
    fn map_moves_and_clock_event_dispatch() -> Result<()> {
        let data = b"##MAP 4,town,0,0,0,0,a,b,c,d
##MAP 5,park,0,0,0,0,e,f,g,h
##PLC 8,gate,town,10,20,110,120
##PLC 5,bench,park,10,20,110,120
##MOV walk,20,park
##SCN story,30,scene.txt,here
##GTO 99,walk,gate,0,4:50,1==1
##GOD story,bench,0,5:10,x==1";
        for trigger in [0, 1] {
            let mut vm =
                player(format!("!!map town\n!!equ x,{trigger}\n!!time 4:50\n!!nav").as_bytes());
            let mut host = Host::default();
            let defs = Definitions::parse(data)?;
            assert_eq!(defs.map_image(4, 480)?, "b");
            assert_eq!(defs.map_image(4, 960)?, "c");
            assert_eq!(
                defs.event("gate", 0, 290, &vm.state.script.registers)?,
                Some(("walk", 99))
            );
            vm.program.as_mut().unwrap().defs = defs;
            assert_eq!(vm.play(&mut host, 0, 100)?, VmYield::WaitForInput);
            assert_eq!(
                host.layers[0]["layers"][0]["layer"]["paint"]["asset"],
                "grd/a"
            );
            let marker = &host.layers[0]["layers"][2]["layer"];
            assert_eq!(marker["paint"]["asset"], "grd/b");
            assert_eq!(marker["rect"], json!([10, 88, 32, 48]));
            assert_eq!(marker["id"], 120);
            let hover = InputFrame {
                pointer_x: 10,
                pointer_y: 20,
                ..Default::default()
            };
            for _ in 0..6 {
                assert_eq!(vm.tick(&mut host, hover, 100)?, VmYield::BudgetExhausted);
            }
            assert_eq!(vm.tick(&mut host, hover, 100)?, VmYield::WaitForInput);
            assert_eq!(
                host.layers.last().unwrap()["layers"][1]["layer"]["rect"],
                json!([-4, 120, 128, 24])
            );
            vm.tick(
                &mut host,
                InputFrame {
                    pointer_x: 10,
                    pointer_y: 20,
                    buttons_pressed: buttons::MOUSE_LEFT,
                    ..Default::default()
                },
                100,
            )?;
            let state = &vm.state.script;
            assert_eq!(state.registers.get("%マップ%")?, 5);
            assert_eq!(state.registers.get("%時間%")?, 310);
            if trigger == 1 {
                assert_eq!(state.target.as_deref(), Some("story"));
                assert_eq!(state.mode, 8);
            } else {
                assert_eq!(state.mode, 7);
                assert_eq!(
                    host.layers.last().unwrap()["layers"][0]["layer"]["paint"]["asset"],
                    "grd/e"
                );
            }
        }
        Ok(())
    }
    #[test]
    fn scene_modes_and_event_predicates() -> Result<()> {
        let mut host = Host::default();
        for (cmd, mode) in [
            ("scene story", 8),
            ("novel story", 9),
            ("opening story,track", 15),
            ("ending story", 16),
            ("next story", 17),
            ("evnchk gate", 8),
        ] {
            let mut vm = configured(
                format!(
                    "!!initial
!!place gate
!!battle story
!!{cmd}"
                )
                .as_bytes(),
            )?;
            vm.play(&mut host, 0, 100)?;
            assert_eq!(vm.state.script.target.as_deref(), Some("story"));
            assert_eq!(vm.state.script.battle, "story");
            assert_eq!(vm.state.script.mode, mode);
        }
        let mut bad = configured(b"!!scene missing")?;
        assert!(bad.play(&mut host, 0, 100).is_err());
        Ok(())
    }
    #[test]
    fn area_substitution_and_staff() -> Result<()> {
        let mut host = Host::default();
        let mut vm = configured(
            b"!!initial
!!regchg TOKEN,second
!!area tag,2,10,10,25,25,1,x>0
TOKEN
!!unknown
**tag
!!staff",
        )?;
        vm.program.as_mut().unwrap().credits.pages = vec!["credit".into(); 10];
        vm.play(&mut host, 0, 100)?;
        assert_eq!(
            host.layers[0]["layers"][1]["layer"]["paint"]["text"],
            "second"
        );
        vm.tick(
            &mut host,
            InputFrame {
                buttons_pressed: buttons::MOUSE_LEFT,
                pointer_x: 11,
                pointer_y: 11,
                ..Default::default()
            },
            100,
        )?;
        assert_eq!(vm.state.script.mode, 10);
        host.now = 1000;
        vm.tick(&mut host, InputFrame::default(), 100)?;
        assert_eq!(
            host.layers[1]["layers"][0]["layer"]["paint"]["text"],
            "credit"
        );
        host.now = 113000;
        vm.tick(&mut host, InputFrame::default(), 100)?;
        assert_eq!(vm.state.page, Page::Logo);
        Ok(())
    }
}
