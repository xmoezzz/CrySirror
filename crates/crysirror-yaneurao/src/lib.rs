// SPDX-License-Identifier: MPL-2.0
mod calendar;
mod catalog;
mod script;
pub use script::valid_header;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    pub script: String,
    pub executable: String,
    pub system: Option<String>,
    pub movie: Option<String>,
}

mod display;
mod early;
mod run;
mod save;
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{
        AudioAsset, AudioParameters, AudioRequest, HostServices, InputFrame, MediaPhase,
        MediaRequest, PcmBus, PreparedAudioChannels, buttons,
    },
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use crysirror_tasks::{Task, TaskPool};
use script::{Cpu, Program};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

const ADVANCE: u64 = buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE;
struct Factory;
impl VmFactory for Factory {
    fn create(&self, id: ClientId, spec: &ClientSpec) -> Result<Box<dyn VmAdapter>> {
        ensure!(
            spec.program.is_empty(),
            "SCR programs come from the mounted game"
        );
        let cfg: Config = serde_json::from_value(spec.config.clone())?;
        if cfg.script.eq_ignore_ascii_case("sc.dat") || cfg.script.eq_ignore_ascii_case("scn.dat") {
            return early::create(id, cfg);
        }
        ensure!(
            cfg.script.eq_ignore_ascii_case("scr.scd")
                && !cfg.executable.contains(['/', '\\'])
                && cfg.executable.to_ascii_lowercase().ends_with(".exe")
                && cfg
                    .system
                    .as_ref()
                    .is_none_or(|s| s.eq_ignore_ascii_case("user.dat"))
                && cfg
                    .movie
                    .as_ref()
                    .is_none_or(|s| s.eq_ignore_ascii_case("sdata/m00t.avi")
                        || s.eq_ignore_ascii_case("sdata/m00t.ogv")),
            "invalid SCR configuration"
        );
        Ok(Box::new(Player {
            id,
            cfg,
            state: Default::default(),
            program: None,
            tables: None,
            file: Default::default(),
            catalog: Default::default(),
            pending: None,
            pool: None,
            loading: None,
            audio: PreparedAudioChannels::new(id),
            movie: None,
            endings: [None, None],
            dirty: true,
            transition_ms: 0,
            shake: None,
            fade: None,
            areas: None,
            mask_task: None,
        }))
    }
}
pub fn register(registry: &mut AdapterRegistry) -> Result<()> {
    registry.register("yaneurao", Arc::new(Factory))
}

#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Page {
    #[default]
    Boot,
    Intro,
    EndingMovie,
    Title,
    Campus,
    Gallery,
    Replay,
    Game,
    Quit,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
enum Wait {
    #[default]
    Run,
    Click,
    Until(u64),
    Sound(u32),
    Choice,
    Map,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Scene {
    bg: Option<String>,
    color: u8,
    actors: [Option<String>; 3],
    shift: [i32; 2],
    zoom: i32,
    mode: i32,
    style: i32,
    speaker: Option<u8>,
    next_speaker: Option<u8>,
    large: bool,
    text: String,
    choices: Vec<(String, usize)>,
    focus: Option<usize>,
    hidden: bool,
    mask: String,
    areas: BTreeMap<i32, Area>,
    clear: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct Area {
    cursor: i32,
    table: usize,
    count: usize,
    next: usize,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct State {
    page: Page,
    cpu: Cpu,
    calendar: calendar::Calendar,
    scene: Scene,
    wait: Wait,
    tick: u64,
    held: u64,
    mouse: Option<[i32; 2]>,
    menu: Option<usize>,
    painted: Vec<u32>,
    label: String,
    music: Option<usize>,
    checkpoint: Vec<u8>,
    name: [u8; 8],
    slots: Option<(bool, usize)>,
    panel_until: Option<u64>,
    selected: usize,
    preview: bool,
    replaying: bool,
    advance_mode: u8,
    auto_time: u64,
    lines: u32,
    choices: u32,
}
struct Prepared {
    program: Program,
    tables: calendar::Tables,
    file: save::File,
    catalog: catalog::Catalog,
    endings: [Option<String>; 2],
}
struct Player {
    cfg: Config,
    id: ClientId,
    state: State,
    program: Option<Program>,
    pool: Option<TaskPool>,
    file: save::File,
    catalog: catalog::Catalog,
    pending: Option<save::Pending>,
    loading: Option<Task<Prepared>>,
    tables: Option<calendar::Tables>,
    audio: PreparedAudioChannels,
    movie: Option<(String, bool)>,
    endings: [Option<String>; 2],
    dirty: bool,
    transition_ms: u64,
    shake: Option<u8>,
    fade: Option<u8>,
    areas: Option<Vec<u8>>,
    mask_task: Option<Task<Vec<u8>>>,
}
impl Player {
    fn has_slots(&self) -> bool {
        (0..10).any(|n| self.file.occupied(n))
    }
    fn pool(&mut self) -> Result<&TaskPool> {
        if self.pool.is_none() {
            self.pool = Some(TaskPool::new("yaneurao", 1, 2)?);
        }
        Ok(self.pool.as_ref().unwrap())
    }
    fn ready(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        if self.program.is_some() {
            return Ok(true);
        }
        if self.loading.is_none() {
            let storage = h.storage(self.id)?;
            let path = VfsPath::new(Mount::Asset, &self.cfg.script)?;
            let exe = VfsPath::new(Mount::Asset, &self.cfg.executable)?;
            let original = self.cfg.system.clone();
            self.loading = Some(self.pool()?.spawn(move |cancel| {
                let bytes = crysirror_resource::io::read_all_checked(
                    storage.open_asset(&path)?.as_ref(),
                    2 << 20,
                    &|| cancel.check(),
                )?;
                let program = Program::parse(bytes)?;
                ensure!(program.labels.contains_key("PR00"), "SCR prologue missing");
                let bytes = crysirror_resource::io::read_all_checked(
                    storage.open_asset(&exe)?.as_ref(),
                    16 << 20,
                    &|| cancel.check(),
                )?;
                let reader = if storage.metadata(Mount::Save, "user.dat")?.is_some() {
                    Some(storage.open_read(&VfsPath::new(Mount::Save, "user.dat")?)?)
                } else if let Some(name) = original {
                    Some(storage.open_asset(&VfsPath::new(Mount::Asset, &name)?)?)
                } else {
                    None
                };
                let file = match reader {
                    Some(reader) => save::File::read(crysirror_resource::io::read_all_checked(
                        reader.as_ref(),
                        4416,
                        &|| cancel.check(),
                    )?)?,
                    None => save::File::default(),
                };
                let tables = calendar::Tables::read(bytes)?;
                let catalog = catalog::Catalog::read(&tables)?;
                let mut endings = [None, None];
                for (i, stem) in ["m00c", "m00o"].iter().enumerate() {
                    for ext in ["ogv", "avi"] {
                        let path = format!("sdata/{stem}.{ext}");
                        if storage.metadata(Mount::Asset, &path)?.is_some() {
                            endings[i] = Some(path);
                            break;
                        }
                    }
                }
                Ok(Prepared {
                    program,
                    tables,
                    file,
                    catalog,
                    endings,
                })
            })?);
        }
        let Some(Prepared {
            program: p,
            tables,
            file,
            catalog,
            endings,
        }) = self.loading.as_mut().unwrap().poll_owner()?
        else {
            return Ok(false);
        };
        self.loading = None;
        if self.state.page == Page::Game {
            let s = &self.state;
            ensure!(
                p.contains(s.cpu.pc)
                    && s.cpu
                        .stack
                        .iter()
                        .chain(s.scene.choices.iter().map(|c| &c.1))
                        .all(|&pc| p.contains(pc)),
                "invalid saved SCR address"
            );
        }
        self.file = file;
        self.catalog = catalog;
        self.endings = endings;
        if self.state.page == Page::Boot {
            self.state.advance_mode = self.file.mode();
        }
        self.tables = Some(tables);
        self.program = Some(p);
        Ok(true)
    }
    fn play(&mut self, h: &mut dyn HostServices, channel: u32, path: String) -> Result<()> {
        let bus = match channel {
            0 => PcmBus::Music,
            1 => PcmBus::Sfx,
            2 => PcmBus::Voice,
            _ => PcmBus::Ui,
        };
        self.audio.begin(
            h,
            AudioRequest::PlayAsset {
                channel,
                source: AudioAsset {
                    path: VfsPath::new(Mount::Asset, &path)?,
                    frame_limit: None,
                },
                intro: None,
                parameters: AudioParameters {
                    bus,
                    looping: channel == 0,
                    ..Default::default()
                },
            },
        )?;
        Ok(())
    }
    fn begin_movie(&mut self, h: &mut dyn HostServices, asset: String, page: Page) -> bool {
        match h.media_request(
            self.id,
            MediaRequest::Play {
                id: 1,
                asset: asset.clone(),
                looping: false,
                audio: true,
                gain: 1.,
            },
        ) {
            Ok(path) => {
                self.movie = Some((path.relative().into(), false));
                self.state.page = page;
                self.fade = None;
                self.dirty = true;
                true
            }
            Err(e) => {
                log::warn!("Yaneurao movie {asset}: {e}");
                false
            }
        }
    }
    fn enter_title(&mut self, h: &mut dyn HostServices) -> Result<()> {
        if self.movie.take().is_some() {
            h.media_request(self.id, MediaRequest::Remove { id: 1 })?;
        }
        self.audio.shutdown(h)?;
        self.fade = None;
        self.shake = None;
        self.transition_ms = 0;
        self.state.page = Page::Title;
        self.state.preview = false;
        self.state.replaying = false;
        self.state.selected = 0;
        self.state.menu = None;
        self.state.mouse = None;
        self.state.scene = Scene::default();
        self.state.music = None;
        self.state.wait = Wait::Run;
        self.dirty = true;
        self.areas = None;
        self.mask_task = None;
        Ok(())
    }
    fn tick(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        if !self.ready(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        let keys = input.buttons_pressed | (input.buttons_down & !self.state.held);
        self.state.held = input.buttons_down;
        self.state.tick = h.now_ms();
        for failure in self.audio.poll(h)? {
            log::warn!("Yaneurao audio: {failure:?}");
        }
        let pointer = [input.pointer_x, input.pointer_y];
        let moved = self.state.mouse != Some(pointer);
        self.state.mouse = Some(pointer);
        if !self.poll_save(h)? {
            if self.dirty {
                self.paint(h)?;
                self.dirty = false;
            }
            return Ok(VmYield::BudgetExhausted);
        }
        if self.state.slots.is_some() {
            self.slots_input(h, keys, pointer, moved)?;
        } else if matches!(self.state.page, Page::Game | Page::Campus)
            && !self.state.replaying
            && keys & (buttons::F5 | buttons::F9) != 0
        {
            self.state.slots = Some((keys & buttons::F5 != 0, 0));
            self.dirty = true;
        } else if self
            .state
            .panel_until
            .is_some_and(|t| self.state.tick < t && keys & ADVANCE == 0)
        {
            return Ok(VmYield::BudgetExhausted);
        } else {
            self.dirty |= self.state.panel_until.take().is_some();
            match self.state.page {
                Page::Boot => {
                    if let Some(asset) = self.cfg.movie.clone()
                        && self.begin_movie(h, asset, Page::Intro)
                    {
                        return Ok(VmYield::BudgetExhausted);
                    }
                    self.enter_title(h)?;
                }
                Page::Intro | Page::EndingMovie => {
                    let info = h.media_info(self.id, 1)?;
                    if info.phase == MediaPhase::Failed {
                        log::warn!("Yaneurao movie could not be decoded");
                    }
                    if keys & (ADVANCE | buttons::ESCAPE) != 0
                        || matches!(
                            info.phase,
                            MediaPhase::Failed | MediaPhase::Stopped | MediaPhase::Ended
                        )
                    {
                        if self.state.page == Page::EndingMovie {
                            self.movie = None;
                            h.media_request(self.id, MediaRequest::Remove { id: 1 })?;
                            self.next_scene(h)?;
                        } else {
                            self.enter_title(h)?;
                        }
                    } else if info.published_frames > 0
                        && let Some((_, shown)) = &mut self.movie
                        && !*shown
                    {
                        *shown = true;
                        self.dirty = true;
                    }
                }
                Page::Title => {
                    let prev = self.state.menu;
                    if moved || keys & buttons::MOUSE_LEFT != 0 {
                        self.state.menu = title_hit(pointer).filter(|&i| self.enabled(i));
                    }
                    if keys & (buttons::DOWN | buttons::UP) != 0 {
                        let step = if keys & buttons::DOWN != 0 { 1 } else { 3 };
                        self.state.menu = (1..=4)
                            .map(|i| (prev.unwrap_or((4 - step) % 4) + i * step) % 4)
                            .find(|&n| self.enabled(n));
                    }
                    if keys & buttons::ESCAPE != 0 {
                        self.state.page = Page::Quit;
                        return Ok(VmYield::Halted);
                    }
                    if prev != self.state.menu {
                        self.dirty = true;
                    }
                    if keys & ADVANCE != 0 && matches!(self.state.menu, Some(2 | 3)) {
                        self.state.page = if self.state.menu == Some(2) {
                            Page::Gallery
                        } else {
                            Page::Replay
                        };
                        self.state.selected = 0;
                        self.state.preview = false;
                        self.dirty = true;
                    } else if keys & ADVANCE != 0 && self.state.menu == Some(1) && self.has_slots()
                    {
                        self.state.slots = Some((false, 0));
                        self.dirty = true;
                    } else if keys & ADVANCE != 0
                        && (self.state.menu == Some(0)
                            || keys & (buttons::ENTER | buttons::SPACE) != 0)
                    {
                        self.state.calendar = Default::default();
                        self.state.cpu = Cpu::default();
                        self.state.cpu.global.insert(0, 3);
                        self.state.name = [0; 8];
                        self.checkpoint();
                        self.label("PR00")?;
                        self.state.page = Page::Game;
                        self.state.menu = None;
                        self.state.lines = 0;
                        self.state.choices = 0;
                        self.dirty = true;
                        self.run(h, 0, pointer, false, budget)?;
                    }
                }
                Page::Gallery | Page::Replay => self.browse(h, keys, pointer)?,
                Page::Campus => {
                    if keys & buttons::ESCAPE != 0 {
                        self.enter_title(h)?;
                    } else {
                        self.map_input(h, keys, pointer)?;
                    }
                }
                Page::Game => {
                    if keys & buttons::ESCAPE != 0 {
                        self.enter_title(h)?;
                    } else {
                        self.run(h, keys, pointer, moved, budget)?;
                    }
                }
                Page::Quit => return Ok(VmYield::Halted),
            }
        }
        if self.dirty {
            self.paint(h)?;
            self.dirty = false;
        }
        Ok(VmYield::BudgetExhausted)
    }
}
// The original title checks a whole row, not just the opaque label pixels.
fn title_hit([x, y]: [i32; 2]) -> Option<usize> {
    (0..4).find(|&i| {
        let top = 288 + 36 * i as i32;
        x > 0 && x < 640 && y > top && y < top + 34
    })
}
impl VmAdapter for Player {
    fn engine_id(&self) -> &'static str {
        "yaneurao"
    }
    fn snapshot_schema(&self) -> u32 {
        1
    }
    fn preparation_pending(&self) -> bool {
        self.pending.is_some()
            || self.loading.is_some()
            || self.mask_task.is_some()
            || (0..4).any(|n| self.audio.is_pending(n))
    }
    fn step(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> crysirror_core::Result<VmYield> {
        self.tick(h, input, budget).map_err(|e| {
            Error::Io(format!(
                "Yaneurao {:?} SCR PC {:#x}: {e:#}",
                self.state.page, self.state.cpu.pc
            ))
        })
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        if self.pending.is_some() {
            return Err(Error::Unsupported("Yaneurao save pending"));
        }
        if self.movie.is_some() {
            return Err(Error::Unsupported("Yaneurao movie is playing"));
        }
        serde_json::to_vec(&(&self.cfg, &self.state)).map_err(|_| Error::CorruptSnapshot)
    }
    fn restore(&mut self, bytes: &[u8]) -> crysirror_core::Result<()> {
        if bytes.len() > 2 << 20 {
            return Err(Error::CorruptSnapshot);
        }
        let (cfg, state): (Config, State) =
            serde_json::from_slice(bytes).map_err(|_| Error::CorruptSnapshot)?;
        if cfg != self.cfg {
            return Err(Error::SnapshotMismatch("Yaneurao configuration"));
        }
        if self.pending.is_some()
            || state.slots.is_some_and(|(_, n)| n >= 10)
            || state.selected >= 512
            || state.scene.speaker.is_some_and(|n| n >= 9)
            || state.scene.next_speaker.is_some_and(|n| n >= 9)
            || state.panel_until.is_some() && !state.cpu.global.contains_key(&94)
            || state.scene.zoom.unsigned_abs() > 32768
            || state.scene.shift.iter().any(|v| v.unsigned_abs() > 32768)
            || !state.calendar.valid()
            || (!state.checkpoint.is_empty() && state.checkpoint.len() != 428)
            || !state.cpu.valid()
            || matches!(state.page, Page::Intro | Page::EndingMovie)
            || state.scene.choices.len() > 32
            || state.painted.iter().any(|&id| id > 122)
            || state
                .scene
                .focus
                .is_some_and(|n| n >= state.scene.choices.len())
            || state.scene.areas.len() > 16
        {
            return Err(Error::CorruptSnapshot);
        }
        self.state = state;
        self.movie = None;
        self.loading = None;
        self.program = None;
        self.mask_task = None;
        self.areas = None;
        self.dirty = true;
        self.audio = PreparedAudioChannels::new(self.id);
        Ok(())
    }
    fn diagnostics(&self) -> Vec<u8> {
        serde_json::to_vec(&json!({"page":self.state.page,"pc":self.state.cpu.pc,"scene":self.state.label,"lines":self.state.lines,"branches":self.state.choices,"choices":self.state.scene.choices.len(),"wait":self.state.wait,"hover":self.state.menu,"day":self.state.cpu.global.get(&0),"slots":self.state.slots,"saved":(0..10).filter(|&n|self.file.occupied(n)).count()})).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_hit_checks_gaps_and_edges() {
        for i in 0..4 {
            let top = 288 + i as i32 * 36;
            assert_eq!(title_hit([1, top + 1]), Some(i));
            assert_eq!(title_hit([0, top + 1]), None);
            assert_eq!(title_hit([320, top]), None);
            assert_eq!(title_hit([639, top + 34]), None);
        }
    }
    #[test]
    #[ignore = "requires matching Windows SCR installation"]
    fn installed_day_and_catalog_tables() -> Result<()> {
        let path = std::path::PathBuf::from(std::env::var("YANE_SCR")?);
        let p = Program::parse(std::fs::read(&path)?)?;
        let t = calendar::Tables::read(std::fs::read(path.with_file_name("it.exe"))?)?;
        let catalog = catalog::Catalog::read(&t)?;
        let mut file = save::File::read(std::fs::read(path.with_file_name("user.dat"))?)?;
        catalog.mark(&mut file, "PR00", true);
        assert!(
            catalog
                .items(&file, true)
                .iter()
                .any(|(name, _)| *name == "PR00")
        );
        t.check_schedule(&p)
    }
}
