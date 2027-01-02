// SPDX-License-Identifier: MPL-2.0
//! Hot Soup Processor 3 AX interpreter. The host owns storage, input,
//! drawing, font layout, the clock and audio channels.
mod automation;
mod ax;
mod command;
mod desktop;
mod expr;
mod files;
mod gp;
mod http;
mod imports;
mod internal;
mod memory;
mod modules;
mod notes;
mod obaq;
mod options;
mod pointers;
mod screen;
mod sockets;
mod sprites;
mod value;
mod vector;
use anyhow::{Context, Result, bail, ensure};
use ax::{Program, Token};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{
        AssetReader, AudioAsset, AudioParameters, AudioRequest, CivilTimeQuery, CivilTimeState,
        HostServices, InputFrame, PcmBus, PreparedAudioChannels, buttons,
    },
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use crysirror_tasks::{Task, TaskPool};
use expr::take;
use screen::Windows as Screen;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};
use value::{Array, V, arg, string};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Client-relative AX object, including the pack mount when present.
    pub entry: String,
    /// Initial width and height in HSP screen pixels.
    pub canvas: [u32; 2],
}
/// Verify the code and data ranges and return the initial screen dimensions.
pub fn inspect(reader: &dyn AssetReader) -> Result<[u32; 2]> {
    inspect_with_ini(reader, &[])
}
/// Inspect an AX object with optional hsp3dish.ini bytes. Only Dish and GP
/// use the settings, and a leading explicit screen still takes precedence.
pub fn inspect_with_ini(reader: &dyn AssetReader, ini: &[u8]) -> Result<[u32; 2]> {
    Ok(Program::parse(&crysirror_resource::io::read_all(reader, ax::MAX)?)?.canvas(ini))
}
fn asset(root: &str, name: &str) -> Result<String> {
    let name = name.replace('\\', "/");
    let name = name.strip_prefix("./").unwrap_or(&name);
    let path = VfsPath::new(Mount::Asset, name)?;
    ensure!(
        !name.is_empty() && path.relative() == name,
        "invalid HSP asset name"
    );
    Ok(format!("{root}{name}"))
}
pub fn register(r: &mut AdapterRegistry) -> Result<()> {
    r.register("hsp", Arc::new(Factory))
}
struct Factory;
impl VmFactory for Factory {
    fn create(&self, id: ClientId, s: &ClientSpec) -> Result<Box<dyn VmAdapter>> {
        let cfg: Config = serde_json::from_value(s.config.clone())?;
        ensure!(
            s.program.is_empty()
                && asset("", &cfg.entry)? == cfg.entry
                && cfg.canvas.iter().all(|v| (1..=8192).contains(v)),
            "bad HSP configuration"
        );
        Ok(Box::new(Player {
            id,
            state: Machine::new(&cfg),
            cfg,
            pool: TaskPool::new("hsp", 1, 2)?,
            clock: None,
            loading: None,
            io: None,
            program: None,
            audio: PreparedAudioChannels::new(id),
            editor: None,
        }))
    }
}
#[derive(Serialize, Deserialize)]
struct Repeat {
    start: u32,
    cnt: i32,
    end: Option<i32>,
}
#[derive(Serialize, Deserialize)]
struct Track {
    name: String,
    mode: i32,
    volume: i32,
    pan: i32,
}
#[derive(Serialize, Deserialize)]
struct Machine {
    #[serde(skip)]
    civil: Option<crysirror_core::service::CivilTime>,
    #[serde(skip)]
    pending: Option<files::Request>,
    #[serde(default)]
    web: http::Web,
    #[serde(default)]
    sockets: sockets::Sockets,
    pc: u32,
    vars: Vec<Array>,
    #[serde(skip)]
    cells: usize,
    #[serde(skip)]
    string_bytes: usize,
    loops: Vec<Repeat>,
    calls: Vec<u32>,
    internal: internal::Internals,
    modules: modules::State,
    selection: notes::Selection,
    stat: i32,
    refstr: String,
    refdval: f64,
    seed: u32,
    halted: bool,
    stopped: bool,
    deadline: Option<u64>,
    last_await: Option<u64>,
    gfx: Screen,
    sprites: sprites::Sprites,
    #[serde(default)]
    gp: gp::Scene,
    #[serde(default)]
    obaq: obaq::World,
    #[serde(default)]
    media_disabled: bool,
    tracks: BTreeMap<u32, Track>,
    held: u64,
    #[serde(skip)]
    input: InputFrame,
}
impl Machine {
    fn new(c: &Config) -> Self {
        Self {
            pc: 0,
            civil: None,
            pending: None,
            web: Default::default(),
            sockets: Default::default(),
            vars: vec![],
            cells: 0,
            string_bytes: 0,
            loops: vec![],
            calls: vec![],
            internal: Default::default(),
            modules: Default::default(),
            selection: Default::default(),
            stat: 0,
            refstr: String::new(),
            refdval: 0.,
            seed: 1,
            halted: false,
            stopped: false,
            deadline: None,
            last_await: None,
            sprites: Default::default(),
            gp: Default::default(),
            obaq: Default::default(),
            gfx: Screen::new(c.canvas.map(|x| x as i32)),
            tracks: BTreeMap::new(),
            media_disabled: false,
            held: 0,
            input: InputFrame::default(),
        }
    }
    fn valid(&self, c: &Config) -> bool {
        let root = c.entry.rsplit_once('/').map_or("", |(r, _)| r);
        let valid_entry = |path: &str| path.to_ascii_lowercase().ends_with(".ax");
        let scoped = |path: &str| {
            valid_entry(path)
                && asset("", path).as_deref().ok() == Some(path)
                && (root.is_empty() || path.strip_prefix(root).is_some_and(|s| s.starts_with('/')))
        };
        self.internal.media.len() <= 32
            && self.internal.media.values().all(desktop::Device::valid)
            && self
                .internal
                .media
                .values()
                .map(|d| d.channel)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.internal.media.len()
            && self.web.valid()
            && self.internal.addresses.valid(&self.vars)
            && self.internal.automation.valid(&self.vars)
            && self.internal.pack.len() <= 64
            && self.internal.pack.iter().all(|path| {
                asset("", path).as_deref().ok() == Some(path.as_str())
                    && (root.is_empty()
                        || path.strip_prefix(root).is_some_and(|s| s.starts_with('/')))
            })
            && self.internal.entry.as_deref().is_none_or(scoped)
            && self
                .internal
                .next
                .as_ref()
                .is_none_or(|(path, cmd)| scoped(path) && cmd.len() <= 4096)
            && self
                .internal
                .properties
                .iter()
                .all(|(&id, &f)| id < self.vars.len() && (1..=3).contains(&f))
            && self.sprites.valid()
            && self.gp.valid()
            && self.gp.scoped(root)
            && self.obaq.valid()
            && self
                .internal
                .memory
                .as_ref()
                .is_none_or(|b| b.len() <= memory::MAX)
            && (self.internal.directory.is_empty() || asset("", &self.internal.directory).is_ok())
            && self.loops.len() <= 32
            && self.calls.len() <= 256
            && self.vars.len() <= 65536
            && self.vars.iter().all(|a| {
                a.capacity <= memory::MAX
                    && a.raw.iter().all(|(i, b)| {
                        matches!(a.cells.get(*i), Some(V::S(_))) && b.len() <= memory::MAX
                    })
                    && !a.cells.is_empty()
                    && a.cells.len() <= 65536
                    && a.dim.iter().all(|d| *d <= 65536)
                    && a.dim[0] > 0
                    && a.dim
                        .iter()
                        .try_fold(1usize, |n, d| n.checked_mul((*d).max(1)))
                        == Some(a.cells.len())
            })
            && self.gfx.valid(c.canvas.map(|n| n as i32))
            && (!self.media_disabled || self.tracks.is_empty())
            && self.tracks.iter().all(|(i, t)| {
                *i < 256
                    && asset("", &t.name).is_ok()
                    && (-1000..=0).contains(&t.volume)
                    && (-1000..=1000).contains(&t.pan)
            })
    }
}
#[derive(Debug)]
struct GuestFault(i32, &'static str);
impl std::fmt::Display for GuestFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HSP error {} ({})", self.0, self.1)
    }
}
impl std::error::Error for GuestFault {}
struct Player {
    id: ClientId,
    cfg: Config,
    state: Machine,
    program: Option<Program>,
    pool: TaskPool,
    clock: Option<Box<dyn CivilTimeQuery>>,
    loading: Option<Task<Program>>,
    io: Option<Task<files::Completion>>,
    audio: PreparedAudioChannels,
    editor: Option<(crysirror_core::service::TextInputSessionHandle, [i32; 4])>,
}
impl Player {
    fn sync_editor(&mut self, h: &mut dyn HostServices) -> Result<()> {
        use crysirror_core::service::TextInputSessionSpec;
        let rect = if self.state.halted || self.state.internal.dialog {
            None
        } else {
            self.state.gfx.edit_rect()
        };
        if self.editor.map(|(_, r)| r) == rect {
            return Ok(());
        }
        if let Some((handle, _)) = self.editor.take() {
            h.release_text_input_session(self.id, handle)?;
        }
        if let Some(area) = rect {
            let spec = TextInputSessionSpec {
                capture: true,
                cursor_area: Some(area),
                ..Default::default()
            };
            self.editor = Some((h.open_text_input_session(self.id, spec)?, area));
        }
        Ok(())
    }
    fn ready(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        if self.program.is_some() {
            return Ok(true);
        }
        if let Some(task) = &mut self.loading {
            if let Some(p) = task.poll_owner()? {
                if self.state.vars.is_empty() && self.state.pc == 0 {
                    self.state.vars.resize_with(p.vars, Array::default);
                    self.state.cells = p.vars;
                    for (&id, v) in &p.options.fixed {
                        self.state.vars[id].cells[0] = v.clone();
                        self.state.internal.properties.insert(id, 1);
                    }
                    self.state.gfx.initialize(p.dish)?;
                    self.state.internal.clear = [1, 0];
                }
                ensure!(
                    self.state
                        .modules
                        .valid(p.vars, &self.state.vars, self.state.calls.len()),
                    "HSP variable count mismatch"
                );
                self.program = Some(p);
                self.loading = None;
                return Ok(true);
            }
        } else {
            let fs = h.storage(self.id)?;
            let path = VfsPath::new(
                Mount::Asset,
                self.state
                    .internal
                    .entry
                    .as_deref()
                    .unwrap_or(&self.cfg.entry),
            )?;
            self.loading = Some(self.pool.spawn(move |cancel| {
                cancel.check()?;
                let reader = fs.open_asset(&path)?;
                let bytes =
                    crysirror_resource::io::read_all_checked(reader.as_ref(), ax::MAX, &|| {
                        cancel.check()
                    })?;
                Program::parse(&bytes)
            })?);
        }
        Ok(false)
    }
    fn tick(
        &mut self,
        h: &mut dyn HostServices,
        mut input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        if self.state.halted {
            return Ok(VmYield::Halted);
        }
        if !self.ready(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(e) = self.audio.poll(h)?.first() {
            bail!("HSP audio {e:?}")
        }
        let p = self.program.as_ref().unwrap();
        let s = &mut self.state;
        if let Some(job) = s.internal.external.as_mut() {
            use crysirror_core::service::{DesktopRequestState, DesktopResponse};
            match job.poll() {
                Ok(DesktopRequestState::Pending) => return Ok(VmYield::BudgetExhausted),
                Ok(DesktopRequestState::Ready(DesktopResponse::Opened)) => {}
                _ => {
                    s.internal.external = None;
                    if let Some((target, call, true)) = s.internal.error_handler
                        && s.internal.error == 0
                    {
                        s.internal.error = 14;
                        s.internal.irq = [0, 14, -1];
                        s.jump(target, call)?;
                    } else {
                        bail!(GuestFault(14, "external execution failed"))
                    }
                }
            }
            s.internal.external = None;
        }
        if !s.poll_socket(p.utf8)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(task) = &mut self.io {
            let Some(done) = task.poll_owner()? else {
                return Ok(VmYield::BudgetExhausted);
            };
            self.io = None;
            done.apply(s, p.utf8)?;
        }
        if !s
            .gfx
            .poll_image(h, self.id, &mut s.stat, &mut self.io, &self.pool)?
        {
            return Ok(VmYield::BudgetExhausted);
        }
        if s.internal.dialog {
            let events: Vec<Value> = serde_json::from_slice(
                &h.query_engine(self.id, crysirror_core::service::EngineQuery::DialogEvents)?,
            )?;
            let Some(result) = events.iter().find(|e| {
                e["kind"] == "dialog_result"
                    && e["widget"]["id"] == 1
                    && e["widget"]["owner"] == self.id.0
            }) else {
                return Ok(VmYield::WaitForInput);
            };
            s.stat = result["value"].as_f64().context("invalid dialog result")? as i32;
            s.internal.dialog = false;
            s.held = input.buttons_down;
            input.buttons_pressed = 0;
        }
        let released = s.held & !input.buttons_down;
        input.buttons_pressed |= input.buttons_down & !s.held;
        s.held = input.buttons_down;
        let extended = h
            .input_sources(self.id)
            .map(|frame| frame.sources.extended_keys)
            .unwrap_or_default();
        s.internal.extended_pressed = extended & !s.internal.extended;
        s.internal.extended = extended;
        s.input = input;
        if p.dish && (input.buttons_pressed | input.buttons_down) & buttons::MOUSE_LEFT != 0 {
            s.internal.touch = Some(s.gfx.mouse(input));
        }
        let now = h.now_ms();
        if p.gp {
            s.gp.advance_physics(self.id, now)?;
            s.gp.advance_clips(now)?;
        }
        if let Some((handle, _)) = self.editor {
            let text = h.take_text_input_committed(self.id, handle)?;
            if (!text.is_empty()
                || input.buttons_pressed & (buttons::BACKSPACE | buttons::ENTER) != 0)
                && let Some(((id, at), v)) = s
                    .gfx
                    .editor()
                    .and_then(|c| c.commit(input.buttons_pressed, &text))
            {
                s.set(id, at, vec![v])?;
            }
        }
        match s.gfx.input(input) {
            Some(screen::Event::Automation(handle, x, y, down, click)) => {
                let root = self
                    .cfg
                    .entry
                    .rsplit_once('/')
                    .map_or(String::new(), |(r, _)| format!("{r}/"));
                let mut host = command::Host {
                    id: self.id,
                    h,
                    audio: &mut self.audio,
                    root: &root,
                    now,
                };
                s.button_event(p, &mut host, handle, x, y, down, click)?;
            }
            Some(screen::Event::Jump(idx, target, call)) => {
                s.stat = idx;
                s.jump(target, call)?;
                s.stopped = false;
                s.deadline = None;
            }
            Some(screen::Event::Change((id, at), v)) => s.set(id, at, vec![V::I(v)])?,
            None if !s.window_event(input, released)?
                && (input.buttons_pressed != 0 || s.internal.extended_pressed != 0) =>
            {
                s.interrupt(input)?
            }
            _ => (),
        }
        if input.buttons_pressed != 0 || s.gfx.overlay_dirty() {
            s.gfx.flush_tick(h, self.id)?;
        }
        if s.stopped {
            return Ok(VmYield::WaitForInput);
        }
        if let Some(d) = s.deadline.take() {
            if now < d {
                s.deadline = Some(d);
                return Ok(VmYield::WaitUntil(d));
            }
            if s.last_await.is_some() {
                s.last_await = Some(now);
            }
        }
        if p.needs_clock {
            if self.clock.is_none() {
                self.clock = Some(h.begin_civil_time(self.id)?);
            }
            match self.clock.as_mut().unwrap().poll()? {
                CivilTimeState::Pending => return Ok(VmYield::BudgetExhausted),
                CivilTimeState::Failed(e) => bail!("HSP clock failed {e}"),
                CivilTimeState::Ready(t) => {
                    ensure!(t.client == self.id, "clock client mismatch");
                    s.civil = Some(t);
                    self.clock = None;
                }
            }
        }
        let root = self
            .cfg
            .entry
            .rsplit_once('/')
            .map_or(String::new(), |(r, _)| format!("{r}/"));
        let mut host = command::Host {
            id: self.id,
            h,
            audio: &mut self.audio,
            root: &root,
            now,
        };
        let mut status = VmYield::BudgetExhausted;
        s.modules.fuel = 32768;
        for _ in 0..budget.min(8192) {
            let l = p.lines.get(s.pc as usize).context("HSP PC outside CS")?;
            s.pc += 1;
            if let Err(e) = s.run(p, l, &mut host) {
                if let (Some(GuestFault(number, _)), Some((target, call, true))) =
                    (e.downcast_ref::<GuestFault>(), s.internal.error_handler)
                    && s.modules.depth == 0
                    && s.internal.error == 0
                {
                    s.internal.error = *number;
                    s.internal.irq = [0, *number, -1];
                    s.jump(target, call)?;
                    continue;
                }
                return Err(e).with_context(|| {
                    format!("CS word {} ({}:0x{:x})", l.pc, l.op.kind, l.op.value)
                });
            }
            if s.internal.dialog {
                status = VmYield::WaitForInput;
                break;
            }
            if s.gfx.preparing() || s.sockets.waiting() || s.internal.external.is_some() {
                break;
            }
            if let Some(req) = s.pending.take() {
                let fs = host.h.storage(self.id)?;
                self.io = Some(
                    self.pool
                        .spawn(move |cancel| req.execute(fs.as_ref(), &|| cancel.check()))?,
                );
                break;
            }
            if s.halted {
                if s.internal.display.is_some() {
                    s.display(&mut host, 0, [0, 0])?;
                }
                if let Some((entry, command_line)) = s.internal.next.take() {
                    host.audio.shutdown(host.h)?;
                    s.gfx.detach(host.h, self.id)?;
                    let directory = std::mem::take(&mut s.internal.directory);
                    let mut next = Machine::new(&self.cfg);
                    next.gfx.take_uploads(&mut s.gfx);
                    *s = next;
                    s.internal.entry = Some(entry);
                    s.internal.command_line = command_line;
                    s.internal.directory = directory;
                    self.program = None;
                    return Ok(VmYield::BudgetExhausted);
                }
                s.sockets = Default::default();
                status = VmYield::Halted;
                break;
            }
            if s.stopped {
                status = VmYield::WaitForInput;
                break;
            }
            if let Some(t) = s.deadline {
                status = VmYield::WaitUntil(t);
                break;
            }
        }
        s.gfx.flush_tick(h, self.id)?;
        Ok(status)
    }
}
impl VmAdapter for Player {
    fn engine_id(&self) -> &'static str {
        "hsp"
    }
    fn snapshot_schema(&self) -> u32 {
        4
    }
    fn preparation_pending(&self) -> bool {
        self.state.gfx.preparing()
            || self.state.internal.external.is_some()
            || self.clock.is_some()
            || self.io.is_some()
            || self.loading.is_some()
            || self
                .state
                .internal
                .media
                .values()
                .any(|d| self.audio.is_pending(d.channel))
            || self.state.tracks.keys().any(|&i| self.audio.is_pending(i))
    }
    fn step(
        &mut self,
        h: &mut dyn HostServices,
        f: InputFrame,
        budget: u32,
    ) -> crysirror_core::Result<VmYield> {
        self.tick(h, f, budget)
            .and_then(|status| {
                self.sync_editor(h)?;
                Ok(status)
            })
            .map_err(|e| Error::Io(format!("HSP {}: {e:#}", self.cfg.entry)))
    }
    fn request_close(&mut self) -> bool {
        let s = &mut self.state;
        if !s.halted && matches!(s.internal.exit_handler, Some((_, _, true))) {
            s.internal.close_pending = true;
            return true;
        }
        false
    }
    fn visit_snapshot_uploads(&self, visit: &mut dyn FnMut(&str)) {
        self.state.gfx.visit_uploads(visit)
    }
    fn restore_resources(&mut self, h: &mut dyn HostServices) -> crysirror_core::Result<()> {
        self.state.gfx.rebuild(h, self.id)
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        if self.state.gfx.busy()
            || self.preparation_pending()
            || self.state.web.busy()
            || self.state.sockets.active()
        {
            return Err(Error::Unsupported("HSP preparation or redraw pending"));
        }
        let b =
            serde_json::to_vec(&(&self.cfg, &self.state)).map_err(|_| Error::CorruptSnapshot)?;
        if b.len() > 16 << 20 {
            return Err(Error::Unsupported("large HSP snapshot"));
        }
        Ok(b)
    }
    fn restore(&mut self, b: &[u8]) -> crysirror_core::Result<()> {
        if b.len() > 16 << 20 {
            return Err(Error::CorruptSnapshot);
        }
        let (c, mut s): (Config, Machine) =
            serde_json::from_slice(b).map_err(|_| Error::CorruptSnapshot)?;
        if c != self.cfg {
            return Err(Error::SnapshotMismatch("HSP configuration"));
        }
        s.cells = s.vars.iter().map(|a| a.cells.len()).sum();
        s.string_bytes = s.vars.iter().map(|a| value::bytes(&a.cells)).sum();
        if s.cells > 262144 || s.string_bytes > 8 << 20 || !s.valid(&c) {
            return Err(Error::CorruptSnapshot);
        }
        if self.io.is_some()
            || self.state.internal.external.is_some()
            || self.state.sockets.active()
        {
            return Err(Error::Unsupported("HSP I/O pending"));
        }
        self.loading = None;
        self.program = None;
        self.clock = None;
        self.audio = PreparedAudioChannels::from_replacement(
            self.id,
            s.tracks
                .keys()
                .copied()
                .chain(s.internal.media.values().map(|d| d.channel)),
        );
        self.editor = None;
        self.state = s;
        Ok(())
    }
}

#[cfg(test)]
mod conformance;
#[cfg(test)]
mod tests;
