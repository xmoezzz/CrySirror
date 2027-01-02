// SPDX-License-Identifier: MPL-2.0
//! Ikura GDL for Windows. The VM owns only script and semantic state.
mod animation;
mod capture;
mod dialogs;
mod drawing;
mod machine;
mod menu;
mod message_ui;
mod regions;
mod script;
mod services;
mod sound;
mod voices;
mod windows;
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{AssetReader, HostServices, InputFrame, PreparedAudioChannels, buttons},
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_resource::io::read_all;
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use crysirror_tasks::{Task, TaskPool};
use machine::Machine;
use script::{Args, Op, Script, sjis};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    /// Startup member under the mounted ISF volume.
    pub entry: String,
}
fn open_script(
    name: &str,
    raw: Arc<dyn AssetReader>,
    check: &dyn Fn() -> Result<()>,
) -> Result<Script> {
    let limit = script::MAX_SCRIPT as u64;
    let source = crysirror_formats_arc::protected::open("ikura", name, raw, limit, check)?;
    Script::parse(crysirror_resource::io::read_all_checked(
        source.as_ref(),
        limit,
        check,
    )?)
}
/// Validate a raw START.ISF member from the project's DRS volume.
pub fn validate_entry(reader: &dyn AssetReader) -> Result<()> {
    // The detection API borrows its reader. Keep the common opening path
    // for both launch-time validation and later asynchronous file switches.
    let bytes = read_all(reader, script::MAX_SCRIPT as u64)?;
    let raw = Arc::new(crysirror_core::service::MemoryAssetReader(bytes.into()));
    open_script("START.ISF", raw, &|| Ok(())).map(drop)
}

struct Factory;
pub fn register(registry: &mut AdapterRegistry) -> Result<()> {
    registry.register("ikura", Arc::new(Factory))
}
impl VmFactory for Factory {
    fn create(&self, id: ClientId, spec: &ClientSpec) -> Result<Box<dyn VmAdapter>> {
        ensure!(spec.program.is_empty(), "Ikura requires native ISF files");
        let config: Config = serde_json::from_value(spec.config.clone())?;
        check_member(&config.entry)?;
        Ok(Box::new(Player {
            id,
            state: State {
                vm: Machine::new(config.entry.clone()),
                services: Default::default(),
                down: 0,
                halted: false,
                until: 0,
                click: false,
                ui: Default::default(),
            },
            entry: config.entry,
            pool: TaskPool::new("ikura", 1, 2)?,
            loading: None,
            program: None,
            audio: PreparedAudioChannels::new(id),
        }))
    }
}
fn check_member(name: &str) -> Result<()> {
    ensure!(
        !name.contains(['/', '\\', ':']) && name.to_ascii_lowercase().ends_with(".isf"),
        "invalid ISF path"
    );
    VfsPath::new(Mount::Asset, name)?;
    Ok(())
}
#[derive(Serialize, Deserialize)]
struct State {
    vm: Machine,
    services: services::Services,
    down: u64,
    halted: bool,
    until: u64,
    click: bool,
    #[serde(default)]
    ui: message_ui::Controls,
}
struct Player {
    id: ClientId,
    entry: String,
    state: State,
    audio: PreparedAudioChannels,
    pool: TaskPool,
    loading: Option<Task<Script>>,
    program: Option<(String, Script)>,
}
impl Player {
    fn decode_snapshot(&self, bytes: &[u8]) -> crysirror_core::Result<State> {
        if bytes.len() > 24 << 20 {
            return Err(Error::CorruptSnapshot);
        }
        let (entry, state): (String, State) =
            serde_json::from_slice(bytes).map_err(|_| Error::CorruptSnapshot)?;
        if entry != self.entry
            || !state.ui.checked()
            || (state.ui.active && (!state.click || state.services.windows.toolbar().is_none()))
            || !state.services.drawing.checked()
            || !state.services.sound.checked()
            || !state.vm.checked()
            || check_member(&state.vm.script).is_err()
        {
            return Err(Error::CorruptSnapshot);
        }
        Ok(state)
    }
    fn install_snapshot(&mut self, mut state: State) {
        state
            .services
            .dialogs
            .retire(&mut self.state.services.dialogs);
        self.state = state;
        self.loading = None;
        self.program = None;
        self.audio = PreparedAudioChannels::new(self.id);
    }
    fn load(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        if self
            .program
            .as_ref()
            .is_some_and(|(name, _)| self.state.vm.is_current_member(name))
        {
            return Ok(true);
        }
        self.program = None;
        if let Some(job) = &mut self.loading {
            if let Some(script) = job.poll_owner()? {
                self.program = Some((self.state.vm.member(), script));
                self.loading = None;
                return Ok(true);
            }
        } else {
            check_member(&self.state.vm.script)?;
            let name = self.state.vm.member();
            let fs = h.storage(self.id)?;
            self.loading = Some(self.pool.spawn(move |cancel| {
                cancel.check()?;
                let path = VfsPath::new(Mount::Asset, &name)?;
                let file = fs.open_asset(&path).with_context(|| name.clone())?;
                open_script(&name, file, &|| cancel.check())
            })?);
        }
        Ok(false)
    }
    fn tick(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        if self.state.halted {
            return Ok(VmYield::Halted);
        }
        if self.state.ui.consume_release(input) {
            self.state.down = input.buttons_down;
            return Ok(VmYield::BudgetExhausted);
        }
        // A skip-cancelling click can arrive between the message opcode
        // and CLK, or while a transition is still playing.
        if self.state.ui.interrupt(input, self.state.down) {
            self.state.down = input.buttons_down;
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(err) = self.audio.poll(h)?.first() {
            bail!("audio preparation: {err:?}");
        }
        if self.state.ui.paused() {
            let keys = input.buttons_pressed | (input.buttons_down & !self.state.down);
            self.state.down = input.buttons_down;
            return Ok(self
                .poll_message(h, input, keys)?
                .unwrap_or(VmYield::BudgetExhausted));
        }
        if !self
            .state
            .services
            .drawing
            .poll_invert(self.id, h, &self.pool)?
        {
            return Ok(VmYield::BudgetExhausted);
        }
        if !self.state.services.animation.tick(
            self.id,
            h,
            &self.pool,
            &self.state.services.sound,
            &mut self.audio,
        )? {
            return Ok(VmYield::BudgetExhausted);
        }
        if self.state.services.wait_voice {
            if self.audio.is_pending(1) || h.audio_playing(self.id, 1)? {
                return Ok(VmYield::BudgetExhausted);
            }
            self.state.services.wait_voice = false;
        }
        if self.state.vm.parked {
            return Ok(VmYield::WaitForInput);
        }
        let now = h.now_ms();
        let keys = input.buttons_pressed | (input.buttons_down & !self.state.down);
        self.state.down = input.buttons_down;
        if self
            .state
            .services
            .sound
            .poll_options(self.id, h, input, keys)?
        {
            return Ok(VmYield::BudgetExhausted);
        }
        if self
            .state
            .services
            .dialogs
            .poll(self.id, h, &mut self.state.vm, input, keys)?
        {
            return Ok(VmYield::BudgetExhausted);
        }
        if !self.state.services.capture.tick(
            self.id,
            h,
            &self.pool,
            &self.state.services.drawing,
            &mut self.state.services.dialogs,
        )? {
            return Ok(VmYield::BudgetExhausted);
        }
        if self
            .state
            .services
            .windows
            .poll(self.id, h, &mut self.state.vm, input, keys)?
        {
            return Ok(VmYield::BudgetExhausted);
        }
        let classic = self
            .program
            .as_ref()
            .is_some_and(|(name, s)| !s.modern && self.state.vm.is_current_member(name));
        if classic && self.state.services.text_focus && keys & buttons::MOUSE_RIGHT != 0 {
            self.state
                .ui
                .open_popup(self.id, h, &self.state.services, input)?;
            return Ok(VmYield::BudgetExhausted);
        }
        let advance = keys & (buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE) != 0
            || (classic && self.state.click && self.state.ui.classic_advance(now));
        if self.state.click && self.state.ui.active {
            if !self.load(h)? {
                return Ok(VmYield::BudgetExhausted);
            }
            if let Some(wait) = self.poll_message(h, input, keys)? {
                return Ok(wait);
            }
        } else if self.state.click && !advance {
            return Ok(VmYield::WaitForInput);
        }
        self.state.click = false;
        if now < self.state.until {
            return Ok(VmYield::WaitUntil(self.state.until));
        }
        self.state.services.drawing.finish(self.id, h)?;
        if !self
            .state
            .services
            .regions
            .prepare(self.id, h, &self.pool)?
        {
            return Ok(VmYield::BudgetExhausted);
        }
        if self.state.services.poll_media(self.id, h, advance)? {
            return Ok(VmYield::BudgetExhausted);
        }
        for _ in 0..budget {
            if !self.load(h)? {
                return Ok(VmYield::BudgetExhausted);
            }
            let (_, s) = self.program.as_ref().unwrap();
            let state = &mut self.state;
            let pc = state.vm.pc;
            let op = s.fetch(pc)?;
            if !s.modern && pc == 0 {
                state.ui.mark_title(&state.vm);
            }
            let dialogue_poll = !s.modern
                && op.code == 0x85
                && state.services.text_focus
                && state.services.windows.dialogue_visible()
                && op.args.get(4) == Some(&1);
            if dialogue_poll && state.ui.classic_auto_wait(now) {
                return Ok(VmYield::WaitUntil(state.ui.next_auto()));
            }
            if matches!(op.code, 0x16 | 0x18) || op.code == 0x85 && !dialogue_poll {
                state.ui.stop();
            }
            if op.code == 0 {
                state.halted = true;
                state.services.drawing.collect(self.id, h)?;
                state.services.animation.release(self.id, h)?;
                self.audio.shutdown(h)?;
                return Ok(VmYield::Halted);
            }
            if state
                .vm
                .dispatch(s, op, now)
                .with_context(|| format!("ISF at {pc:#x}, opcode {:#04x}", op.code))?
            {
                continue;
            }
            if op.code == 0xff {
                // 00435F80 advances the PC but leaves the callback latched.
                // The clock (0042D510) resumes F2 only. No key clears FF.
                state.vm.parked = true;
                return Ok(VmYield::WaitForInput);
            }
            if op.code == 0xf2 {
                state.until = state.vm.deadline;
                if now < state.until {
                    return Ok(VmYield::WaitUntil(state.until));
                }
                continue;
            }
            // Classic games poll for a single target from a script subroutine.
            // Inject confirmation only into that poll, never into a choice.
            let keys = if dialogue_poll && state.ui.classic_advance(now) {
                keys | buttons::ENTER
            } else {
                keys
            };
            if !s.modern && matches!(op.code, 0x2b | 0x2c) {
                state.ui.classic_line(&state.vm, pc, now);
            }
            if let Some(y) = state
                .services
                .dispatch(
                    self.id,
                    h,
                    &mut self.audio,
                    &mut state.vm,
                    op,
                    s,
                    input,
                    keys,
                )
                .with_context(|| format!("ISF at {pc:#x}, opcode {:#04x}", op.code))?
            {
                match y {
                    VmYield::WaitForInput => {
                        state.click = true;
                        if s.modern && state.services.windows.toolbar().is_some() {
                            state
                                .ui
                                .begin(self.id, h, &self.pool, &state.services, now)?;
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    VmYield::WaitUntil(t) => state.until = t,
                    VmYield::Halted => state.halted = true,
                    VmYield::BudgetExhausted => {}
                }
                return Ok(y);
            }
        }
        Ok(VmYield::BudgetExhausted)
    }
}
impl VmAdapter for Player {
    fn engine_id(&self) -> &'static str {
        "ikura"
    }
    fn snapshot_schema(&self) -> u32 {
        1
    }
    fn preparation_pending(&self) -> bool {
        !self.state.halted
            && (self.state.ui.pending()
                || self.state.services.drawing.inverting()
                || self.state.services.capture.pending()
                || self.state.services.animation.pending()
                || self.state.services.regions.pending()
                || self
                    .program
                    .as_ref()
                    .is_none_or(|(name, _)| !self.state.vm.is_current_member(name)))
    }
    fn step(
        &mut self,
        h: &mut dyn HostServices,
        f: InputFrame,
        budget: u32,
    ) -> crysirror_core::Result<VmYield> {
        self.tick(h, f, budget).map_err(|err| {
            let _ = self.state.services.animation.release(self.id, h);
            let _ = self.state.services.dialogs.release(self.id, h);
            let _ = self.audio.shutdown(h);
            Error::Io(format!("Ikura {}: {err:#}", self.state.vm.script))
        })
    }
    fn visit_snapshot_uploads(&self, f: &mut dyn FnMut(&str)) {
        self.state.services.drawing.visit(f)
    }
    fn restore_resources(&mut self, h: &mut dyn HostServices) -> crysirror_core::Result<()> {
        self.state.services.drawing.restore_resources(self.id, h)
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        serde_json::to_vec(&(&self.entry, &self.state)).map_err(|_| Error::CorruptSnapshot)
    }
    fn restore(&mut self, bytes: &[u8]) -> crysirror_core::Result<()> {
        let state = self.decode_snapshot(bytes)?;
        self.install_snapshot(state);
        Ok(())
    }
    fn diagnostics(&self) -> Vec<u8> {
        json!({"chapter":self.state.services.chapter,"script":self.state.vm.script,"pc":self.state.vm.pc,"waiting":self.state.click||self.state.vm.parked,"deadline":self.state.until,"missing_cd_track":self.state.services.sound.missing_cd}).to_string().into_bytes()
    }
}

#[cfg(test)]
mod tests;
