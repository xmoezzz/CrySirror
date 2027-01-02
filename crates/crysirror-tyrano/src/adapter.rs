// SPDX-License-Identifier: MPL-2.0
//! The TyranoScript VM adapter. The VM (with its Boa context) lives on a
//! script thread; the owner indexes the game files on a worker, starts
//! the thread and exchanges one tick per host frame: time, pointer and
//! finished audio channels go in; retained layers, audio commands and
//! save writes come back.
use crate::files::Files;
use crate::profile::Profiles;
use crate::vm::Vm;
use crysirror_core::{
    Error, Result,
    path::{Mount, VfsPath},
    service::{AudioAsset, AudioParameters, AudioRequest, HostServices, InputFrame, PcmAudio, PcmBus, TextInputSessionHandle, TextInputSessionSpec, buttons},
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use serde::Deserialize;
use crysirror_scene::frame_changes::ShownLayers;
use serde_json::{Value as J, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{
    Arc,
    mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
};
use std::time::Duration;

pub const ENGINE_ID: &str = "tyrano";
const SCRIPT_STACK: usize = 256 << 20;
const TICK_WAIT: Duration = Duration::from_millis(12);
pub const SF_FILE: &str = "tyrano/sf.json";
/// The page's `localStorage` (save slots live there, as in browsers).
pub const LOCAL_STORAGE: &str = "tyrano/localStorage.json";

#[derive(Clone, Deserialize)]
pub struct Config {
    /// TyranoScript release (selects the tag profile), e.g. "5.20".
    pub version: String,
    /// Project directory inside the game directory ("" or a subfolder).
    #[serde(default)]
    pub root: String,
    /// `scWidth`/`scHeight` from Config.tjs.
    pub canvas: [u32; 2],
    /// First scenario (`index.html #first_scenario_file`, else first.ks).
    #[serde(default = "first")]
    pub first: String,
}

fn first() -> String {
    "first.ks".into()
}

struct Tick {
    now_ms: u64,
    input: InputFrame,
    finished: Vec<u32>,
    /// Movie surfaces started last frame and movies that ended.
    surfaces: Vec<(u32, String)>,
    ended: Vec<u32>,
    /// Held keys outside the buttons mask (`extended_keys`).
    extended: u64,
    /// The window's inner size (`innerWidth`/`innerHeight`).
    window: Option<[u32; 2]>,
    /// Text committed to the focused `[edit]` box, and Backspace.
    text: String,
    backspace: bool,
}

#[derive(Default)]
struct Output {
    toggle_fullscreen: bool,
    layers: Option<Vec<J>>,
    audio: Vec<crate::audio::Command>,
    movies: Vec<crate::movie::Command>,
    saves: Vec<(String, Vec<u8>)>,
    log: Vec<String>,
    /// The focused text box (canvas rectangle) taking keyboard text.
    text_area: Option<[i32; 4]>,
    /// The 3D scene's World commands and GLB uploads.
    three: crate::three_world::ThreeOut,
}

enum FromScript {
    Frame(Output),
    Exit(Output, std::result::Result<(), String>),
}

struct Factory;

impl VmFactory for Factory {
    fn create(&self, client: ClientId, spec: &ClientSpec) -> anyhow::Result<Box<dyn VmAdapter>> {
        let config: Config = serde_json::from_value(spec.config.clone())?;
        anyhow::ensure!(config.canvas.iter().all(|s| (64..=8192).contains(s)), "TyranoScript canvas size");
        Profiles::builtin().select(&config.version)?;
        Ok(Box::new(Adapter::new(client, config)))
    }
}

pub fn register(registry: &mut AdapterRegistry) -> anyhow::Result<()> {
    registry.register(ENGINE_ID, Arc::new(Factory))
}

struct Session {
    to_script: SyncSender<Tick>,
    from_script: Receiver<FromScript>,
    thread: Option<std::thread::JoinHandle<()>>,
}

struct Adapter {
    client: ClientId,
    config: Config,
    session: Option<Session>,
    preparing: Option<Receiver<std::result::Result<Files, String>>>,
    halted: bool,
    awaiting: bool,
    layers: ShownLayers,
    log: VecDeque<String>,
    audio_tickets: BTreeMap<u32, u64>,
    playing: BTreeSet<u32>,
    movies: BTreeSet<u32>,
    surfaces: Vec<(u32, String)>,
    text_session: Option<(TextInputSessionHandle, [i32; 4])>,
    /// GLB uploads of the 3D scene by VM id.
    models: BTreeMap<u32, VfsPath>,
}

/// Put host paths for the VM's upload placeholders.
fn resolve_uploads(v: &mut J, models: &BTreeMap<u32, VfsPath>) {
    match v {
        J::String(s) => {
            if let Some(id) = s.strip_prefix("\u{1}upload:").and_then(|i| i.parse::<u32>().ok())
                && let Some(p) = models.get(&id)
            {
                *s = p.relative().to_owned();
            }
        }
        J::Array(a) => a.iter_mut().for_each(|x| resolve_uploads(x, models)),
        J::Object(o) => o.values_mut().for_each(|x| resolve_uploads(x, models)),
        _ => {}
    }
}

/// The page's `[tyrano='config']` elements (`key` → `value`), outside comments.
fn page_config(html: &str) -> Vec<(String, String)> {
    let mut clean = String::new();
    let mut rest = html;
    while let Some(p) = rest.find("<!--") {
        clean.push_str(&rest[..p]);
        rest = rest[p..].find("-->").map_or("", |e| &rest[p + e + 3..]);
    }
    clean.push_str(rest);
    let attr = |tag: &str, name: &str| -> Option<String> {
        let at = tag.find(&format!("{name}="))? + name.len() + 1;
        let v = &tag[at..];
        let q = v.chars().next()?;
        if q == '"' || q == '\'' {
            v[1..].find(q).map(|e| v[1..1 + e].to_string())
        } else {
            Some(v.chars().take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/').collect())
        }
    };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(p) = clean[at..].find('<') {
        let start = at + p;
        let end = clean[start..].find('>').map_or(clean.len(), |e| start + e);
        let tag = &clean[start..end];
        at = end;
        if attr(tag, "tyrano").as_deref() == Some("config")
            && let Some(k) = attr(tag, "key")
        {
            out.push((k, attr(tag, "value").unwrap_or_default()));
        }
    }
    out
}

/// Start the VM: Config.tjs, style sheets, sf, the first scenario.
fn boot(config: &Config, files: Files, images: Arc<dyn crysirror_core::service::ImageMetadata>, fonts: Option<Arc<dyn crysirror_core::service::FontLibrary>>) -> anyhow::Result<Vm> {
    let profile = Profiles::builtin().select(&config.version)?;
    let cfg_text = files.read_text("data/system/Config.tjs").unwrap_or_default();
    let mut cfg = crysirror_kag::tyrano::config(&cfg_text);
    cfg.entry("scWidth".into()).or_insert_with(|| config.canvas[0].to_string());
    cfg.entry("scHeight".into()).or_insert_with(|| config.canvas[1].to_string());
    // `<input type="hidden" tyrano="config" key=… value=…>` in index.html.
    cfg.extend(page_config(&files.read_text("index.html").unwrap_or_default()));
    let storage = files.storage().clone();
    let files = Arc::new(files);
    let mut vm = Vm::new(profile, files.clone(), cfg)?;
    vm.images = crate::images::Images::new(Some(images), files.clone());
    vm.fonts = fonts;
    vm.load_sheets();
    vm.load_fonts();
    vm.load_page_scripts();
    let sf = VfsPath::new(Mount::Save, SF_FILE).ok().and_then(|p| storage.read(&p).ok());
    if let Some(sf) = sf.and_then(|b| serde_json::from_slice::<J>(&b).ok()) {
        vm.js.set_json("TYRANO.kag.variable.sf", &sf)?;
    }
    let ls = VfsPath::new(Mount::Save, LOCAL_STORAGE).ok().and_then(|p| storage.read(&p).ok());
    if let Some(ls) = ls.and_then(|b| serde_json::from_slice::<J>(&b).ok()) {
        vm.js.set_storage(&ls);
        vm.local_storage = Some(ls);
    }
    vm.init_stage()?;
    if vm.cfg("vchat") == "true" {
        vm.error("the page enables visual chat (vchat): its log beside the game frame is not implemented; messages use the message layer");
    }
    vm.init_text();
    // Test aid: start another scenario (`CRYSIRROR_TYRANO_START=file.ks`).
    let first = std::env::var("CRYSIRROR_TYRANO_START").unwrap_or_else(|_| config.first.clone());
    vm.start(&first)?;
    Ok(vm)
}

fn run_script(config: Config, files: Files, images: Arc<dyn crysirror_core::service::ImageMetadata>, fonts: Option<Arc<dyn crysirror_core::service::FontLibrary>>, ticks: Receiver<Tick>, out: SyncSender<FromScript>) {
    let result = (|| -> anyhow::Result<()> {
        let storage = files.storage().clone();
        let mut vm = boot(&config, files, images.clone(), fonts.clone())?;
        let mut was_down = false;
        let mut prev_buttons = 0u64;
        let mut prev_extended = 0u64;
        let mut last_pointer = (f32::NAN, f32::NAN);
        let autoplay: Option<u64> = std::env::var("CRYSIRROR_TYRANO_AUTOPLAY").ok().and_then(|v| v.parse().ok());
        // Autoplay ends after this many ms (`CRYSIRROR_TYRANO_AUTOPLAY_FOR`, or `goto`: after
        // the `CRYSIRROR_TYRANO_GOTO` jump), leaving the input track.
        let autoplay_for: u64 = std::env::var("CRYSIRROR_TYRANO_AUTOPLAY_FOR").ok().and_then(|v| v.parse().ok()).unwrap_or(u64::MAX);
        let mut start: Option<u64> = None;
        loop {
            let Ok(tick) = ticks.recv() else { return Ok(()) };
            let t0 = *start.get_or_insert(tick.now_ms);
            vm.audio_finished(tick.finished);
            vm.movie_events(tick.surfaces, tick.ended);
            vm.text_input(&tick.text, tick.backspace);
            let (px, py) = (tick.input.pointer_x as f32, tick.input.pointer_y as f32);
            vm.three.window = tick.window.map(|w| [w[0] as f32, w[1] as f32]);
            vm.three_pointer(px, py, tick.input.buttons_down, prev_buttons, (px, py) != last_pointer)?;
            vm.three_keys(tick.input.buttons_down, prev_buttons);
            vm.gizmo_keys(tick.input.buttons_down, prev_buttons, tick.extended, prev_extended);
            prev_extended = tick.extended;
            prev_buttons = tick.input.buttons_down;
            last_pointer = (px, py);
            let down = tick.input.buttons_down & buttons::MOUSE_LEFT != 0;
            if !down && !was_down && tick.input.buttons_pressed & buttons::MOUSE_LEFT != 0 {
                // A short tap went down and up between two frames.
                vm.pointer(px, py, true, false)?;
                was_down = true;
            }
            vm.pointer(px, py, down, was_down)?;
            was_down = down;
            vm.buttons(tick.input.buttons_down, tick.input.buttons_pressed)?;
            vm.tick(tick.now_ms - t0)?;
            if let Some(ms) = autoplay.filter(|_| tick.now_ms - t0 < autoplay_for) {
                vm.autoplay(ms)?;
                vm.run()?;
            }
            if vm.restart {
                // `backTitle`: the page reloads; sf survives.
                let sf = vm.sf_json();
                let gone = vm.three.reset_out();
                let files = Files::index(storage.clone(), &config.root)?;
                vm = boot(&config, files, images.clone(), fonts.clone())?;
                // The old page's 3D entities leave the World.
                let _ = out.send(FromScript::Frame(Output { three: gone, ..Default::default() }));
                vm.js.set_json("TYRANO.kag.variable.sf", &sf)?;
                start = Some(tick.now_ms);
            }
            let layers = vm.draw();
            let three = vm.three_frame();
            let mut saves = std::mem::take(&mut vm.saves);
            if vm.sf_dirty {
                vm.sf_dirty = false;
                saves.push((SF_FILE.into(), serde_json::to_vec(&vm.sf_json())?));
            }
            let output = Output {
                toggle_fullscreen: std::mem::take(&mut vm.ui.toggle_fullscreen),
                layers: Some(layers),
                audio: std::mem::take(&mut vm.audio.out),
                movies: std::mem::take(&mut vm.movies.out),
                saves,
                log: std::mem::take(&mut vm.log),
                text_area: vm.text_area(),
                three,
            };
            if let Some(e) = vm.halted.take() {
                let _ = out.send(FromScript::Exit(output, Err(e)));
                return Ok(());
            }
            if out.send(FromScript::Frame(output)).is_err() {
                return Ok(());
            }
        }
    })();
    let _ = out.send(FromScript::Exit(Output::default(), result.map_err(|e| format!("{e:#}"))));
}

impl Adapter {
    fn new(client: ClientId, config: Config) -> Self {
        Adapter {
            client,
            config,
            session: None,
            preparing: None,
            halted: false,
            awaiting: false,
            layers: ShownLayers::default(),
            log: VecDeque::new(),
            audio_tickets: BTreeMap::new(),
            playing: BTreeSet::new(),
            movies: BTreeSet::new(),
            surfaces: Vec::new(),
            text_session: None,
            models: BTreeMap::new(),
        }
    }

    fn note(&mut self, msg: String) {
        if std::env::var_os("CRYSIRROR_TYRANO_TRACE").is_some() {
            eprintln!("tyrano: {msg}");
        }
        if self.log.len() >= 256 {
            self.log.pop_front();
        }
        self.log.push_back(msg);
    }

    fn start(&mut self, host: &mut dyn HostServices) -> Result<bool> {
        if self.preparing.is_none() {
            let storage = host.storage(self.client)?;
            let root = self.config.root.clone();
            let (tx, rx) = mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("tyrano-index".into())
                .spawn(move || {
                    let _ = tx.send(Files::index(storage, &root).map_err(|e| format!("{e:#}")));
                })
                .map_err(|e| Error::Io(format!("tyrano index thread: {e}")))?;
            self.preparing = Some(rx);
            return Ok(false);
        }
        let files = match self.preparing.as_ref().expect("preparing").try_recv() {
            Ok(Ok(f)) => f,
            Ok(Err(e)) => return Err(Error::Io(format!("tyrano: {e}"))),
            Err(mpsc::TryRecvError::Empty) => return Ok(false),
            Err(mpsc::TryRecvError::Disconnected) => return Err(Error::Io("tyrano index thread ended".into())),
        };
        self.preparing = None;
        let images = host.image_metadata(self.client)?;
        let fonts = host.font_library(self.client).ok();
        let (to_script, ticks) = mpsc::sync_channel::<Tick>(1);
        let (out, from_script) = mpsc::sync_channel::<FromScript>(1);
        let config = self.config.clone();
        let thread = std::thread::Builder::new()
            .name("tyrano-script".into())
            .stack_size(SCRIPT_STACK)
            .spawn(move || run_script(config, files, images, fonts, ticks, out))
            .map_err(|e| Error::Io(format!("tyrano script thread: {e}")))?;
        self.session = Some(Session { to_script, from_script, thread: Some(thread) });
        Ok(true)
    }

    /// Opens, moves or releases the host text-input session to follow the
    /// focused `[edit]` box.
    fn sync_text_session(&mut self, host: &mut dyn HostServices, area: Option<[i32; 4]>) -> Result<()> {
        let spec = |r: [i32; 4]| TextInputSessionSpec { capture: true, ime_allowed: true, cursor_area: Some(r), ..Default::default() };
        match (area, self.text_session) {
            (Some(r), None) => {
                if let Ok(h) = host.open_text_input_session(self.client, spec(r)) {
                    self.text_session = Some((h, r));
                } else {
                    self.note("[edit]: the host has no text input; the box takes no typing".into());
                }
            }
            (Some(r), Some((h, old))) if r != old => {
                host.configure_text_input_session(self.client, h, spec(r))?;
                self.text_session = Some((h, r));
            }
            (None, Some((h, _))) => {
                self.text_session = None;
                host.release_text_input_session(self.client, h)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn apply(&mut self, host: &mut dyn HostServices, out: Output) -> Result<()> {
        self.sync_text_session(host, out.text_area)?;
        let mut world = out.three.world;
        for (id, glb) in out.three.uploads {
            match host.upload_model(self.client, 0x7000_0000 + id, &glb) {
                Ok(p) => {
                    self.models.insert(id, p);
                }
                Err(e) => self.note(format!("3D model upload: {e}")),
            }
        }
        for w in &mut world {
            resolve_uploads(w, &self.models);
        }
        let releases = out.three.releases;
        // The VM printed its own notes when tracing.
        for l in out.log {
            if self.log.len() >= 256 {
                self.log.pop_front();
            }
            self.log.push_back(l);
        }
        let layers = out.layers.map_or_else(Vec::new, |frame| {
            if let Some(path) = std::env::var_os("CRYSIRROR_TYRANO_DUMP_FRAME") {
                let _ = std::fs::write(path, serde_json::to_vec_pretty(&frame).unwrap_or_default());
            }
            self.layers.changes(frame)
        });
        let mut ui = Vec::new();
        if out.toggle_fullscreen {
            match host.window_fullscreen(self.client)? {
                Some(enabled) => ui.push(crysirror_scene::ui::UiCommand::SetFullscreen { enabled: !enabled }),
                None => self.note("fullscreen unavailable on this host".into()),
            }
        }
        if !layers.is_empty() || !world.is_empty() || !ui.is_empty() {
            host.submit_engine(self.client, 1, json!({"layers": layers, "world": world, "ui": ui}).to_string().as_bytes())?;
        }
        for id in releases {
            if let Some(p) = self.models.remove(&id) {
                let _ = host.release_model(self.client, &p);
            }
        }
        for c in out.audio {
            if let Err(e) = self.audio(host, c) {
                self.note(format!("audio: {e}"));
            }
        }
        for m in out.movies {
            match m {
                crate::movie::Command::Play { id, asset, looping, gain } => match host.media_request(self.client, crysirror_core::service::MediaRequest::Play { id, asset: asset.clone(), looping, audio: true, gain }) {
                    Ok(path) => {
                        self.movies.insert(id);
                        self.surfaces.push((id, path.relative().to_owned()));
                    }
                    Err(e) => {
                        self.note(format!("movie {asset}: {e}"));
                        eprintln!("tyrano: ERROR movie {asset}: {e}");
                        self.surfaces.push((id, String::new()));
                        self.movies.insert(id);
                    }
                },
                crate::movie::Command::Stop { id } => {
                    if self.movies.remove(&id) {
                        let _ = host.media_request(self.client, crysirror_core::service::MediaRequest::Stop { id });
                        let _ = host.media_request(self.client, crysirror_core::service::MediaRequest::Remove { id });
                    }
                }
            }
        }
        if !out.saves.is_empty() {
            let storage = host.storage(self.client)?;
            for (name, bytes) in out.saves {
                let path = VfsPath::new(Mount::Save, &name)?;
                if let Err(e) = storage.write_atomic(&path, &bytes) {
                    self.note(format!("save {name}: {e}"));
                }
            }
        }
        Ok(())
    }

    fn audio(&mut self, host: &mut dyn HostServices, c: crate::audio::Command) -> Result<()> {
        use crate::audio::Command;
        match c {
            Command::Play { channel, file, looping, gain, fade_ms } => {
                let Some(real) = Some(file.clone()) else { return Ok(()) };
                let path = VfsPath::new(Mount::Asset, &real)?;
                let bus = if channel >= crate::audio::SE_BASE { PcmBus::Sfx } else { PcmBus::Music };
                let parameters = AudioParameters { gain: if fade_ms > 0. { 0. } else { gain }, looping, bus, ..AudioParameters::default() };
                let ticket = host.begin_audio(self.client, AudioRequest::PlayAsset { channel, source: AudioAsset { path, frame_limit: None }, intro: None, parameters })?;
                if let Some(old) = self.audio_tickets.insert(channel, ticket) {
                    host.release_audio(self.client, old)?;
                }
                if fade_ms > 0. {
                    host.submit_audio(self.client, AudioRequest::SetGain { channel, gain, fade_ms })?;
                }
                self.playing.insert(channel);
            }
            Command::Stop { channel, fade_ms } => {
                if let Some(t) = self.audio_tickets.remove(&channel) {
                    host.release_audio(self.client, t)?;
                }
                self.playing.remove(&channel);
                host.submit_audio(self.client, AudioRequest::Stop { channel, fade_ms })?;
            }
            Command::Pause { channel, paused } => host.submit_audio(self.client, AudioRequest::Pause { channel, paused, fade_ms: 0. })?,
            Command::Gain { channel, gain, fade_ms } => host.submit_audio(self.client, AudioRequest::SetGain { channel, gain, fade_ms })?,
            Command::PlaySpatial { channel, file, looping, gain, position, distance } => {
                let path = VfsPath::new(Mount::Asset, &file)?;
                let spatial_distance = Some(crysirror_core::service::SpatialDistance { min: distance[0], max: distance[1], model: crysirror_core::service::SpatialDistanceModel::InverseClamped { rolloff: distance[2] } });
                let parameters = AudioParameters { gain, looping, bus: PcmBus::Sfx, spatial_position: Some(position), spatial_distance, ..AudioParameters::default() };
                let ticket = host.begin_audio(self.client, AudioRequest::PlayAsset { channel, source: AudioAsset { path, frame_limit: None }, intro: None, parameters })?;
                if let Some(old) = self.audio_tickets.insert(channel, ticket) {
                    host.release_audio(self.client, old)?;
                }
                self.playing.insert(channel);
            }
            Command::Spatial { channel, position } => host.submit_audio(self.client, AudioRequest::SetChannelSpatial { channel, position: Some(position) })?,
            Command::Pcm { channel, frames } => {
                let source = PcmAudio::new(crate::popopo::RATE, frames)?;
                let parameters = AudioParameters { bus: PcmBus::Sfx, ..AudioParameters::default() };
                host.submit_audio(self.client, AudioRequest::PlayPcm { channel, source, parameters })?;
            }
        }
        Ok(())
    }

    fn finished(&mut self, host: &mut dyn HostServices) -> Vec<u32> {
        let mut out = Vec::new();
        for c in self.playing.clone() {
            if host.audio_playing(self.client, c).is_ok_and(|p| !p) && host.audio_info(self.client, c).is_ok_and(|i| i.is_none()) {
                self.playing.remove(&c);
                out.push(c);
            }
        }
        out
    }

    fn shutdown(&mut self) {
        if let Some(mut s) = self.session.take() {
            drop(s.to_script);
            while s.from_script.recv_timeout(Duration::from_millis(200)).is_ok() {}
            if let Some(t) = s.thread.take() {
                let _ = t.join();
            }
        }
    }
}

impl VmAdapter for Adapter {
    fn engine_id(&self) -> &'static str {
        ENGINE_ID
    }
    fn snapshot_schema(&self) -> u32 {
        1
    }
    fn snapshot(&self) -> Result<Vec<u8>> {
        Err(Error::Unsupported("TyranoScript runtime snapshot (games keep their own save slots)"))
    }
    fn restore(&mut self, _: &[u8]) -> Result<()> {
        Err(Error::Unsupported("TyranoScript runtime snapshot (games keep their own save slots)"))
    }
    fn preparation_pending(&self) -> bool {
        self.session.is_none() && !self.halted
    }

    fn step(&mut self, host: &mut dyn HostServices, input: InputFrame, _budget: u32) -> Result<VmYield> {
        if self.halted {
            return Ok(VmYield::Halted);
        }
        if self.session.is_none() {
            self.start(host)?;
            return Ok(VmYield::BudgetExhausted);
        }
        if !self.awaiting {
            let finished = self.finished(host);
            let mut ended = Vec::new();
            for id in self.movies.clone() {
                let failed_start = self.surfaces.iter().any(|(i, p)| *i == id && p.is_empty());
                let done = failed_start || host.media_info(self.client, id).map_or(true, |i| matches!(i.phase, crysirror_core::service::MediaPhase::Ended | crysirror_core::service::MediaPhase::Stopped | crysirror_core::service::MediaPhase::Failed));
                if done {
                    ended.push(id);
                }
            }
            let surfaces = std::mem::take(&mut self.surfaces).into_iter().filter(|(_, p)| !p.is_empty()).collect();
            let text = match self.text_session {
                Some((h, _)) => host.take_text_input_committed(self.client, h).map(|t| (*t).clone()).unwrap_or_default(),
                None => String::new(),
            };
            let backspace = self.text_session.is_some() && input.buttons_pressed & buttons::BACKSPACE != 0;
            let extended = host.input_sources(self.client).map_or(0, |o| o.sources.extended_keys);
            let window = host.window_geometry(self.client).ok().flatten().map(|g| g.inner_size).filter(|s| s[0] > 0 && s[1] > 0);
            let tick = Tick { now_ms: host.now_ms(), input, finished, surfaces, ended, text, backspace, extended, window };
            let s = self.session.as_ref().expect("session");
            if s.to_script.send(tick).is_err() {
                self.halted = true;
                return Err(Error::Io("the TyranoScript script thread ended unexpectedly".into()));
            }
            self.awaiting = true;
        }
        let s = self.session.as_ref().expect("session");
        match s.from_script.recv_timeout(TICK_WAIT) {
            Ok(FromScript::Frame(out)) => {
                self.awaiting = false;
                self.apply(host, out)?;
                Ok(VmYield::BudgetExhausted)
            }
            Ok(FromScript::Exit(mut out, result)) => {
                out.text_area = None;
                self.apply(host, out)?;
                self.halted = true;
                self.shutdown();
                match result {
                    Ok(()) => Ok(VmYield::Halted),
                    Err(e) => {
                        self.note(e.clone());
                        Err(Error::Io(format!("tyrano: {e}")))
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => Ok(VmYield::BudgetExhausted),
            Err(RecvTimeoutError::Disconnected) => {
                self.halted = true;
                Err(Error::Io("the TyranoScript script thread ended unexpectedly".into()))
            }
        }
    }

    fn diagnostics(&self) -> Vec<u8> {
        json!({"version": self.config.version, "running": self.session.is_some(), "log": self.log.iter().rev().take(64).collect::<Vec<_>>()}).to_string().into_bytes()
    }
}

impl Drop for Adapter {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::service::FileSystem;
    use crysirror_scene::{ServiceBatch, ui::UiCommand};

    #[derive(Default)]
    struct Window {
        fullscreen: Option<bool>,
        requested: Vec<bool>,
    }

    impl FileSystem for Window {
        fn read(&mut self, _: ClientId, _: &VfsPath) -> Result<Vec<u8>> {
            Err(Error::NotFound)
        }
        fn write_atomic(&mut self, _: ClientId, _: &VfsPath, _: &[u8]) -> Result<()> {
            Err(Error::Unsupported("test storage"))
        }
    }

    impl HostServices for Window {
        fn submit(&mut self, _: ClientId, _: &[crysirror_core::state::Command]) -> Result<()> {
            unreachable!()
        }
        fn now_ms(&self) -> u64 {
            0
        }
        fn window_fullscreen(&self, client: ClientId) -> Result<Option<bool>> {
            assert_eq!(client, ClientId(7));
            Ok(self.fullscreen)
        }
        fn submit_engine(&mut self, client: ClientId, schema: u32, data: &[u8]) -> Result<()> {
            assert_eq!((client, schema), (ClientId(7), 1));
            let batch: ServiceBatch = serde_json::from_slice(data).unwrap();
            let [UiCommand::SetFullscreen { enabled }] = batch.ui.as_slice() else {
                panic!("expected one fullscreen request")
            };
            self.requested.push(*enabled);
            Ok(())
        }
    }

    #[test]
    fn fullscreen_uses_current_host_mode_even_without_new_layers() {
        let config = Config {
            version: "6.00".into(),
            root: String::new(),
            canvas: [800, 600],
            first: first(),
        };
        let mut adapter = Adapter::new(ClientId(7), config);
        let mut host = Window::default();
        for mode in [None, Some(false), Some(true)] {
            host.fullscreen = mode;
            adapter
                .apply(
                    &mut host,
                    Output {
                        toggle_fullscreen: true,
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        assert_eq!(host.requested, [true, false]);
    }
}
