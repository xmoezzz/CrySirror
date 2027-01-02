// SPDX-License-Identifier: MPL-2.0
//! EAGLS event script dispatcher and client-owned execution state.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Directory containing original event scripts, loose or mounted.
    pub scripts: String,
    /// First event file relative to the script directory.
    pub entry: String,
    /// Logical width and height from the installation.
    pub canvas: [u32; 2],
}

mod controls;
mod coordinates;
mod dialogue;
mod event;
mod lettering;
mod movie;
mod pointer;
mod read_flags;
mod registers;
mod scene;
mod selection_mask;
mod settings;
mod vm;
mod wave;
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{HostServices, InputFrame, PreparedAudioChannels},
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use crysirror_tasks::{Task, TaskPool};
pub use event::{MAX_EVENT, check_boot};
use serde_json::json;
use std::sync::Arc;
use vm::{Action, State};

fn file_name(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 255
            && !name.contains(['/', '\\', ':', '\0'])
            && VfsPath::new(Mount::Asset, name)?.relative() == name,
        "invalid EAGLS filename"
    );
    Ok(())
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SceneMaskCopy {
    path: String,
    value: selection_mask::Map,
    copy: [i32; 9],
}
enum Destination {
    Gra(u8),
    Rule(u32),
}
struct Factory;
impl VmFactory for Factory {
    fn create(&self, client: ClientId, spec: &ClientSpec) -> Result<Box<dyn VmAdapter>> {
        ensure!(
            spec.program.is_empty(),
            "EAGLS requires original event data"
        );
        let config: Config = serde_json::from_value(spec.config.clone())?;
        file_name(&config.entry)?;
        file_name(&config.scripts)?;
        ensure!(
            config.canvas.iter().all(|x| (200..=8192).contains(x)),
            "invalid EAGLS canvas"
        );
        Ok(Box::new(Player {
            skins: Default::default(),
            system_job: None,
            system_shown: false,
            presenter: Default::default(),
            client,
            state: State::with_canvas(config.entry.clone(), config.canvas),
            picture: None,
            light_visible: false,
            presented: 0,
            message_visible: false,
            window: Default::default(),
            progress: Default::default(),
            movies: Default::default(),
            config,
            pending: None,
            sample: None,
            cached_map: None,
            masks: Default::default(),
            trail_layers: 0,
            warp: None,
            globals_ready: false,
            globals: None,
            sources: Default::default(),
            waves: None,
            loop_job: None,
            audio: PreparedAudioChannels::new(client),
            pool: TaskPool::new("eagls", 1, 2)?,
        }))
    }
}
pub fn register(r: &mut AdapterRegistry) -> Result<()> {
    r.register("eagls", Arc::new(Factory))
}

struct Player {
    skins: settings::Skins,
    system_job: Option<crysirror_tasks::Task<settings::Receipt>>,
    system_shown: bool,
    presenter: controls::Presenter,
    client: ClientId,
    config: Config,
    state: State,
    picture: Option<Task<(Destination, String, String, [u32; 2])>>,
    light_visible: bool,
    presented: usize,
    message_visible: bool,
    window: dialogue::Window,
    progress: read_flags::Progress,
    sample: Option<(
        String,
        String,
        [i32; 2],
        Option<selection_mask::Map>,
        Box<dyn crysirror_core::region_map::RegionMapQuery>,
    )>,
    masks: selection_mask::Masks,
    trail_layers: usize,
    warp: Option<pointer::Warp>,
    cached_map: Option<(String, crysirror_core::region_map::RegionMap)>,
    globals_ready: bool,
    globals: Option<Task<Option<registers::Registers>>>,
    movies: movie::Movies,
    pending: Option<Task<(event::Event, Option<wave::Files>)>>,
    waves: Option<wave::Files>,
    loop_job: Option<Task<crysirror_core::service::AudioRequest>>,
    audio: PreparedAudioChannels,
    sources: [Option<event::Event>; 5],
    pool: TaskPool,
}
impl Player {
    fn shutdown_movies(&mut self, host: &mut dyn HostServices) -> Result<()> {
        if self.movies.detach(&mut self.state.scene, None) {
            self.present(host)?;
        }
        self.movies.shutdown(host, self.client)
    }
    fn ready(&mut self, host: &mut dyn HostServices) -> Result<bool> {
        if !self.mask_ready(host)? {
            return Ok(false);
        }
        if let Some((dest, path, at, transform, job)) = &mut self.sample {
            use crysirror_core::region_map::RegionMapState;
            match job.poll()? {
                RegionMapState::Pending => return Ok(false),
                RegionMapState::Failed(e) => return Err(e.into()),
                RegionMapState::Ready(map) => {
                    self.state.regs.put(
                        dest,
                        selection_mask::label(
                            *transform,
                            map.get(self.client.0, at.map(i64::from))? as u8,
                        ),
                    )?;
                    self.cached_map = Some((path.clone(), map));
                    self.sample = None;
                }
            }
        }
        if let Some(task) = &mut self.globals {
            let Some(loaded) = task.poll_owner()? else {
                return Ok(false);
            };
            self.globals = None;
            if let Some(regs) = loaded {
                self.state.regs = regs.persistent();
            }
            self.globals_ready = true;
        }
        if !self.globals_ready {
            let storage = host.storage(self.client)?;
            self.globals = Some(self.pool.spawn(move |cancel| {
                cancel.check()?;
                let path = VfsPath::new(Mount::Save, "eagls-globals.json")?;
                let data = match storage.read(&path) {
                    Ok(data) => data,
                    Err(Error::NotFound) => return Ok(None),
                    Err(e) => return Err(e.into()),
                };
                ensure!(data.len() <= 2 << 20, "invalid EAGLS globals");
                Ok(Some(serde_json::from_slice(&data)?))
            })?);
            return Ok(false);
        }
        if let Some(task) = &mut self.picture {
            let Some((id, name, path, size)) = task.poll_owner()? else {
                return Ok(false);
            };
            self.picture = None;
            match id {
                Destination::Gra(id) => {
                    self.state.scene.picture(id, name, path, size)?;
                    if id == 0 {
                        self.present(host)?;
                    }
                }
                Destination::Rule(ms) => {
                    self.state.effect = Some(json!({"kind":"mask","asset":path,"vague":64}));
                    self.state.scene.transition = ms;
                    self.state.wait = host.now_ms().saturating_add(u64::from(ms));
                    self.present(host)?;
                }
            }
        }
        if self.sources[self.state.current].is_some() {
            return Ok(true);
        }
        if let Some(job) = &mut self.pending {
            let Some((event, waves)) = job.poll_owner()? else {
                return Ok(false);
            };
            self.pending = None;
            self.sources[self.state.current] = Some(event);
            if waves.is_some() {
                self.waves = waves;
            }
            return Ok(true);
        }
        let storage = host.storage(self.client)?;
        let folder = self.config.scripts.clone();
        let name = self.state.frame.name.clone();
        let need_waves = self.waves.is_none();
        self.pending = Some(self.pool.spawn(move |cancel| {
            cancel.check()?;
            let actual = storage
                .list(Mount::Asset, &folder)?
                .into_iter()
                .find(|n| n.eq_ignore_ascii_case(&name))
                .with_context(|| format!("missing EAGLS event {name}"))?;
            let path = VfsPath::new(Mount::Asset, &format!("{folder}/{actual}"))?;
            let reader = storage.open_asset(&path)?;
            let event = event::Event::parse(crysirror_resource::io::read_all_checked(
                reader.as_ref(),
                MAX_EVENT as u64,
                &|| cancel.check(),
            )?)?;
            let mut index = None;
            if need_waves {
                let mut waves = wave::Files::new();
                if let Some(folder) = storage
                    .list(Mount::Asset, "")?
                    .into_iter()
                    .find(|n| n.eq_ignore_ascii_case("Wave"))
                {
                    let mut size = 0usize;
                    for name in storage.list(Mount::Asset, &folder)? {
                        cancel.check()?;
                        let key = name.to_ascii_lowercase();
                        if !key.ends_with(".wav") && !key.ends_with(".ogg") {
                            continue;
                        }
                        file_name(&name)?;
                        size = size.saturating_add(key.len() * 2 + 80);
                        ensure!(size <= 8 << 20, "EAGLS Wave catalog too large");
                        waves.insert(key, format!("{folder}/{name}"));
                    }
                }
                index = Some(waves);
            }
            Ok((event, index))
        })?);
        Ok(false)
    }
    fn present(&mut self, host: &mut dyn HostServices) -> Result<()> {
        self.state.layers.tick(host.now_ms());
        let (mut ops, count) = self
            .state
            .layers
            .operations(&self.state.scene, self.presented)?;
        if let Some(effect) = self
            .state
            .effect
            .as_ref()
            .filter(|_| self.state.scene.transition > 0)
        {
            let transition = ops.last_mut().context("EAGLS rule transition")?;
            ensure!(transition["op"] == "transition", "missing EAGLS transition");
            transition["transition"]["effect"] = effect.clone();
        }
        if !self.resolve_maps(host, &mut ops)? {
            return Ok(());
        }
        self.state.effect = None;
        if self.presented > 0 || count > 0 {
            let bytes = serde_json::to_vec(&json!({"layers":ops}))?;
            host.submit_engine(self.client, 1, &bytes)?;
        }
        self.state.scene.transition = 0;
        self.presented = count;
        self.release_masks(host, false)?;
        Ok(())
    }
    // 417565 and 41785f use saturated RGB addition/subtraction rather
    // than interpolation. Apply the shared filter once to the whole scene.
    fn update_light(&mut self, host: &mut dyn HostServices) -> Result<()> {
        let mut ops = Vec::new();
        if let Some(light) = &self.state.light {
            let (v, finished) = light.position(host.now_ms());
            let [w, h] = self.config.canvas;
            ops.push(json!({"op":"put","layer":{"id":15500,"order":[0,5000],"rect":[0,0,w,h],"paint":{"kind":"backdrop"},"filter":{"add":[v,v,v]}}}));
            self.light_visible = true;
            if finished {
                self.state.light = None;
            }
        } else if self.light_visible {
            ops.push(json!({"op":"remove","id":15500}));
            self.light_visible = false;
        }
        if !ops.is_empty() {
            host.submit_engine(self.client, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        Ok(())
    }
    fn advance(
        &mut self,
        host: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        if !self.poll_read_flags(host)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if self.message_visible && self.state.interrupt_reading(input)? {
            return Ok(VmYield::BudgetExhausted);
        }
        self.update_light(host)?;
        if let Some(warp) = &self.warp {
            let ([x, y], done) = warp.position(host.now_ms());
            host.warp_pointer(self.client, x, y)?;
            if done {
                self.warp = None;
            }
            return Ok(VmYield::BudgetExhausted);
        }
        if self.state.complete_blend(host.now_ms())? {
            self.present(host)?;
            return Ok(VmYield::BudgetExhausted);
        }
        if !self.movies.poll(host, self.client)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if self
            .movies
            .sync_planes(host, self.client, &mut self.state.scene)?
            || self.state.layers.tick(host.now_ms())
        {
            self.present(host)?;
        }
        if let Some(job) = &mut self.loop_job {
            self.state.capture_pointer(input);
            if let Some(request) = job.poll_owner()? {
                self.loop_job = None;
                self.audio.begin(host, request)?;
            }
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(failure) = self.audio.poll(host)?.first() {
            anyhow::bail!("EAGLS Wave preparation failed: {failure:?}")
        }
        if (0..=6).any(|ch| self.audio.is_pending(ch)) {
            self.state.capture_pointer(input);
            return Ok(VmYield::BudgetExhausted);
        }
        if self.state.system.pending() {
            return self.system_step(host, input);
        }
        if let Some(y) = self.controls_step(host, input)? {
            return Ok(y);
        }
        self.state
            .trail
            .tick(host, self.client, input, &mut self.trail_layers)?;
        if self.state.line.is_some() {
            if let Some(y) = self.dialogue_step(host, input)? {
                return Ok(y);
            }
        } else {
            self.state.accept_input(input);
        }
        if !self.masks.pending()
            && self.sample.is_none()
            && self.pending.is_none()
            && self.picture.is_none()
            && (self.state.concurrent() || self.state.suspended())
        {
            self.state.rotate(false)?;
        }
        if !self.ready(host)? {
            return Ok(VmYield::BudgetExhausted);
        }
        let now = host.now_ms();
        if self.state.wait > now {
            return Ok(VmYield::WaitUntil(self.state.wait));
        }
        self.state.wait = 0;
        if self.state.click {
            return Ok(VmYield::WaitForInput);
        }
        let quantum = if self.state.concurrent() {
            budget.min(128)
        } else {
            budget
        };
        for _ in 0..quantum {
            let source = self.sources[self.state.current]
                .as_ref()
                .context("missing event")?;
            let pc = self.state.frame.pc;
            let action = self
                .state
                .step(source, now, input)
                .with_context(|| format!("EAGLS {} + {pc:#x}", self.state.frame.name))?;
            match action {
                Action::Rotate(slot) => {
                    self.sources[slot] = None;
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::Halt if self.state.current != 0 => {
                    self.sources[self.state.current] = None;
                    self.state.rotate(true)?;
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::Controls => {
                    if let Some(y) = self.controls_step(host, input)? {
                        return Ok(y);
                    }
                }
                Action::Halt | Action::Exit => {
                    self.state.trail = Default::default();
                    self.state
                        .trail
                        .tick(host, self.client, input, &mut self.trail_layers)?;
                    self.presenter.shutdown(host, self.client)?;
                    self.shutdown_movies(host)?;
                    self.release_masks(host, true)?;
                    self.audio.shutdown(host)?;
                    return Ok(VmYield::Halted);
                }
                Action::Input => return Ok(VmYield::WaitForInput),
                Action::Movie(movie) => {
                    if self.movies.detach(&mut self.state.scene, Some(&movie)) {
                        self.present(host)?;
                    }
                    self.movies
                        .apply(host, self.client, &mut self.state.regs, movie)?;
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::StreamLoop(wave, offset) => {
                    let files = self.waves.as_ref().context("missing EAGLS wave catalog")?;
                    let mut request = wave.play_request(files, self.state.fade_ms)?;
                    let storage = host.storage(self.client)?;
                    self.loop_job = Some(self.pool.spawn(move |cancel| {
                        cancel.check()?;
                        let crysirror_core::service::AudioRequest::PlayAsset {
                            source,
                            parameters,
                            ..
                        } = &mut request
                        else {
                            anyhow::bail!("expected EAGLS streaming audio source")
                        };
                        let reader = storage.open_read(&source.path)?;
                        wave::stream_loop(reader.as_ref(), offset, parameters)
                            .with_context(|| format!("EAGLS loop in {}", source.path.relative()))?;
                        cancel.check()?;
                        Ok(request)
                    })?);
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::Audio(wave) => {
                    wave.submit(
                        host,
                        &mut self.audio,
                        self.waves.as_ref().context("missing wave catalog")?,
                        self.state.fade_ms,
                    )?;
                    return Ok(VmYield::BudgetExhausted);
                }
                action @ (Action::Picture(_, _) | Action::Rule(_, _)) => {
                    let (id, name) = match action {
                        Action::Picture(id, name) => (Destination::Gra(id), name),
                        Action::Rule(ms, name) => (Destination::Rule(ms), name),
                        _ => unreachable!(),
                    };
                    let storage = host.storage(self.client)?;
                    let images = host.image_metadata(self.client)?;
                    self.picture = Some(self.pool.spawn(move |cancel| {
                        cancel.check()?;
                        let folder = storage
                            .list(Mount::Asset, "")?
                            .into_iter()
                            .find(|s| s.eq_ignore_ascii_case("CG"))
                            .context("missing EAGLS CG directory")?;
                        let files = storage.list(Mount::Asset, &folder)?;
                        let actual = ["bmp", "gr"]
                            .iter()
                            .find_map(|ext| {
                                let file = format!("{name}.{ext}");
                                files.iter().find(|s| s.eq_ignore_ascii_case(&file))
                            })
                            .with_context(|| format!("missing EAGLS CG {name}"))?;
                        let path = format!("{folder}/{actual}");
                        cancel.check()?;
                        let size = images.size(&path)?;
                        Ok((id, name, path, size))
                    })?);
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::ClearMessage => self.hide_message(host)?,
                Action::ProbeDisplay(dest) => {
                    let available = host
                        .display_info()
                        .is_some_and(|d| d.screen.into_iter().all(|v| v != 0));
                    self.state.regs.put(&dest, i32::from(available))?;
                }
                Action::Masked(p) => {
                    self.draw_mask(host, p)?;
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::Sample(dest, path, at) => {
                    let (path, transform) = if path.starts_with(selection_mask::PREFIX) {
                        let (source, map) = selection_mask::recipe(&path)?;
                        (source, Some(map))
                    } else {
                        (path, None)
                    };
                    if let Some((_, map)) = self.cached_map.as_ref().filter(|(key, _)| key == &path)
                    {
                        self.state.regs.put(
                            &dest,
                            selection_mask::label(
                                transform,
                                map.get(self.client.0, at.map(i64::from))? as u8,
                            ),
                        )?;
                    } else {
                        let job = host
                            .image_metadata(self.client)?
                            .begin_region_map(&VfsPath::new(Mount::Asset, &path)?, None)?;
                        self.sample = Some((dest, path, at, transform, job));
                        return Ok(VmYield::BudgetExhausted);
                    }
                }
                Action::Warp(warp) => {
                    let ([x, y], done) = warp.position(now);
                    host.warp_pointer(self.client, x, y)?;
                    if !done {
                        self.warp = Some(warp);
                    }
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::SaveGlobals => {
                    let storage = host.storage(self.client)?;
                    let globals = self.state.regs.persistent();
                    self.globals = Some(self.pool.spawn(move |cancel| {
                        let path = VfsPath::new(Mount::Save, "eagls-globals.json")?;
                        let data = serde_json::to_vec(&globals)?;
                        ensure!(data.len() <= 2 << 20, "EAGLS global storage limit");
                        cancel.check()?;
                        storage.write_atomic(&path, &data)?;
                        Ok(None)
                    })?);
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::Present => {
                    self.present(host)?;
                    if self.state.light.is_some() {
                        self.update_light(host)?;
                    }
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::Load => {
                    self.sources[self.state.current] = None;
                    return Ok(VmYield::BudgetExhausted);
                }
                Action::Run if self.state.suspended() => return Ok(VmYield::BudgetExhausted),
                Action::Run => {}
                Action::Wait => return Ok(VmYield::WaitUntil(self.state.wait)),
                Action::System => {
                    self.state.previous = input.buttons_down;
                    return self.system_step(
                        host,
                        InputFrame {
                            buttons_down: input.buttons_down,
                            ..Default::default()
                        },
                    );
                }
                Action::Text(s) => {
                    let mut duration = 0;
                    if let Ok(Some(info)) = host.audio_info(self.client, 6) {
                        if let Some(frames) = info.source_frames.filter(|_| info.source_rate > 0) {
                            duration = frames
                                .saturating_sub(info.position_frames)
                                .saturating_mul(1000)
                                / u64::from(info.source_rate);
                            self.state.layers.voice_duration(
                                frames.saturating_mul(1000) / u64::from(info.source_rate),
                            );
                        }
                    }
                    self.state.system.record_line(
                        &s,
                        self.state
                            .line
                            .as_ref()
                            .is_some_and(|l| !l.speaker.is_empty()),
                    );
                    if let Some(line) = self.state.line.as_mut() {
                        line.auto_at = line.auto_at.max(now.saturating_add(duration));
                    }
                    self.show_message(host)?;
                    return Ok(VmYield::WaitForInput);
                }
            }
        }
        Ok(VmYield::BudgetExhausted)
    }
}
impl VmAdapter for Player {
    fn engine_id(&self) -> &'static str {
        "eagls"
    }
    fn snapshot_schema(&self) -> u32 {
        2
    }
    fn diagnostics(&self) -> Vec<u8> {
        json!({
            "script":self.state.frame.name,
            "pc":self.state.frame.pc,
            "thread":self.state.current,
            "deadline":self.state.wait,
            "waiting":self.state.click,
            "message_window":self.message_visible,
            "line_id":self.state.line.as_ref().and_then(|line|line.number),
            "read":self.state.line.as_ref().map(|line|self.progress.seen(line.number)),
            "message_button":self.window.hover,
            "auto":self.state.regs.int(":AutoFlg").ok(),
            "skip":self.state.regs.int(":SkipFlg").ok(),
            "dialogue_thread":self.state.line.as_ref().map(|l|l.owner),
            "system_menu":self.state.system.pending(),
            "panel":self.state.system.description(),
            "text_input":self.presenter.editing(),
            "movie":self.movies.active()
        })
        .to_string()
        .into_bytes()
    }
    fn preparation_pending(&self) -> bool {
        self.progress.pending()
            || self.window.pending()
            || self.state.system.preparing()
            || self.system_job.is_some()
            || self.globals.is_some()
            || self.masks.pending()
            || self.sample.is_some()
            || self.movies.loading()
            || self.picture.is_some()
            || self.loop_job.is_some()
            || self.sources[self.state.current].is_none()
            || (0..=6).any(|ch| self.audio.is_pending(ch))
    }
    fn step(
        &mut self,
        host: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> crysirror_core::Result<VmYield> {
        let result = self
            .advance(host, input, budget)
            .map_err(|e| Error::Io(format!("{e:#}")))?;
        if self.progress.pending() {
            self.poll_read_flags(host)
                .map_err(|e| Error::Io(format!("{e:#}")))?;
        }
        Ok(match result {
            VmYield::WaitUntil(_) | VmYield::WaitForInput
                if self.state.line.is_some()
                    || self.state.concurrent()
                    || self.movies.active()
                    || self.state.trail.active()
                    || self.state.layers.animated()
                    || self.light_visible
                    || self.state.light.is_some() =>
            {
                VmYield::BudgetExhausted
            }
            other => other,
        })
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        if self.warp.is_some() || self.state.blend.is_some() || self.light_visible {
            return Err(Error::Unsupported("EAGLS pending transition"));
        }
        if self.presenter.editing() || self.presenter.gallery_active() {
            return Err(Error::Unsupported("EAGLS modal session"));
        }
        if self.state.system.blocks_snapshot() || self.system_job.is_some() {
            return Err(Error::Unsupported("EAGLS pending system command"));
        }
        if self.movies.active() {
            return Err(Error::Unsupported("EAGLS snapshot during movie playback"));
        }
        if self.globals.is_some()
            || self.masks.pending()
            || self.sample.is_some()
            || self.picture.is_some()
            || self.loop_job.is_some()
            || (0..=6).any(|ch| self.audio.is_pending(ch))
        {
            return Err(Error::Unsupported(
                "EAGLS snapshot during asset preparation",
            ));
        }
        let bytes = serde_json::to_vec(&(
            &self.config,
            &self.state,
            self.presented,
            self.message_visible,
        ))
        .map_err(|_| Error::CorruptSnapshot)?;
        if bytes.len() > 8 << 20 {
            return Err(Error::Limit("EAGLS snapshot"));
        }
        Ok(bytes)
    }
    fn restore(&mut self, bytes: &[u8]) -> crysirror_core::Result<()> {
        if self.presenter.editing() || self.presenter.gallery_active() {
            return Err(Error::Unsupported("EAGLS modal session"));
        }
        if self.state.system.blocks_snapshot() || self.system_job.is_some() {
            return Err(Error::Unsupported("EAGLS pending system command"));
        }
        if self.movies.active() {
            return Err(Error::Unsupported("EAGLS restore during movie playback"));
        }
        if bytes.len() > 8 << 20 {
            return Err(Error::Limit("EAGLS snapshot"));
        }
        let (cfg, state, presented, message_visible): (Config, State, usize, bool) =
            serde_json::from_slice(bytes).map_err(|_| Error::CorruptSnapshot)?;
        if cfg != self.config {
            return Err(Error::SnapshotMismatch("EAGLS project"));
        }
        if presented > 4096 {
            return Err(Error::CorruptSnapshot);
        }
        state.validate().map_err(|_| Error::CorruptSnapshot)?;
        state
            .scene
            .validate(cfg.canvas)
            .map_err(|_| Error::CorruptSnapshot)?;
        self.globals = None;
        self.globals_ready = true;
        self.sample = None;
        self.masks.restore();
        self.warp = None;
        self.cached_map = None;
        self.sources = Default::default();
        self.picture = None;
        self.loop_job = None;
        self.pending = None;
        self.presented = presented;
        self.message_visible = message_visible;
        self.window = Default::default();
        self.audio = PreparedAudioChannels::from_replacement(self.client, 0..=6);
        self.state = state;
        Ok(())
    }
}
