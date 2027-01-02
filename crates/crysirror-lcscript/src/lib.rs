// SPDX-License-Identifier: MPL-2.0
//! LC-Script Engine LikeC record VM for loose or mounted SNX scripts.
mod cpu;
mod dialogue;
mod dispatch;
mod graphics;
mod hud;
mod memory;
mod movie;
mod progress;
mod snx;
mod sound;
mod stage;
mod strings;
mod text;
mod transfer;
use dispatch::Wait;
use transfer::{Frame, Transfer};

use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{HostServices, InputFrame, PreparedAudioChannels, buttons},
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use crysirror_tasks::{Task, TaskPool};
use serde::{Deserialize, Serialize};
use serde_json::json;
pub use snx::valid_size;
use snx::{Instruction, MAX_STACK, Operand, Script};
use std::sync::Arc;

pub const ENGINE_ID: &str = "lcscript";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    /// Client-relative path of the plain binary SNX entry.
    pub entry: String,
    /// Logical dimensions of the text presentation in pixels.
    pub canvas: [u32; 2],
}

struct Factory;
impl VmFactory for Factory {
    fn create(&self, id: ClientId, spec: &ClientSpec) -> Result<Box<dyn VmAdapter>> {
        ensure!(spec.program.is_empty(), "LC-Script requires SNX bytecode");
        let config: Config = serde_json::from_value(spec.config.clone())?;
        Ok(Box::new(Vm::new(id, config)?))
    }
}

pub fn register(registry: &mut AdapterRegistry) -> Result<()> {
    registry.register(ENGINE_ID, Arc::new(Factory))
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
struct State {
    pc: usize,
    #[serde(default)]
    dialogue: dialogue::Dialogue,
    #[serde(default)]
    hud: hud::Hud,
    #[serde(default)]
    movie: movie::Movie,
    #[serde(default)]
    progress: progress::Data,
    stack: Vec<Operand>,
    wait: Wait,
    font: Option<String>,
    // Older snapshots recorded only the presence of layer 1.
    text_visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    loose_line: Option<Box<text::Style>>,
    #[serde(default)]
    text_slots: text::TextSlots,
    title: Option<String>,
    fade_end: Option<u64>,
    regs: cpu::Registers,
    #[serde(default)]
    strings: strings::Strings,
    graphics: graphics::Graphics,
    sound: sound::Sound,
    marker: Option<u32>,
    label: Option<u32>,
    dialog_seq: u16,
    menu: Vec<(String, String)>,
    active: Option<String>,
    callers: Vec<Frame>,
    held: u64,
}

struct Vm {
    id: ClientId,
    config: Config,
    state: State,
    boot: Option<(Task<Script>, TaskPool)>,
    script: Option<Script>,
    transfer: Option<Transfer>,
    rclick: Option<Box<State>>,
    rclick_fingerprint: Option<[u8; 32]>,
    restored: Option<[u8; 32]>,
    audio: PreparedAudioChannels,
    progress: progress::Progress,
}

impl Vm {
    fn new(id: ClientId, config: Config) -> Result<Self> {
        ensure!(
            VfsPath::new(Mount::Asset, &config.entry)?.relative() == config.entry
                && config.entry.to_ascii_lowercase().ends_with(".snx"),
            "invalid SNX entry"
        );
        ensure!(
            config.canvas.iter().all(|v| (200..=8192).contains(v)),
            "invalid SNX canvas"
        );
        Ok(Self {
            id,
            config,
            state: State::default(),
            boot: None,
            script: None,
            transfer: None,
            rclick: None,
            rclick_fingerprint: None,
            restored: None,
            audio: PreparedAudioChannels::new(id),
            progress: Default::default(),
        })
    }

    fn tick(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        if !self.prepare(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(error) = self.audio.poll(h)?.first() {
            bail!("SNX audio failed: {error:?}");
        }
        if self.audio_pending() {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(result) = self.poll_movie(h, input)? {
            return Ok(result);
        }
        if let Some(result) = self.poll_progress(h, input)? {
            return Ok(result);
        }
        self.execute(h, input, budget)
    }
}

impl VmAdapter for Vm {
    fn engine_id(&self) -> &'static str {
        ENGINE_ID
    }
    fn snapshot_schema(&self) -> u32 {
        2
    }
    fn preparation_pending(&self) -> bool {
        self.script.is_none() || self.transfer.is_some()
    }
    fn step(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> crysirror_core::Result<VmYield> {
        let result = self.tick(h, input, budget);
        if matches!(&result, Ok(VmYield::Halted) | Err(_)) {
            let cleanup = self.audio.shutdown(h);
            if result.is_ok() {
                cleanup?;
            }
        }
        result.map_err(|e| {
            Error::Io(format!(
                "{} SNX record {}: {e:#}",
                self.entry(),
                self.state.pc
            ))
        })
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        if self.state.movie.active() {
            return Err(Error::Unsupported("SNX active media"));
        }
        if self.rclick.is_some() {
            return Err(Error::Unsupported("SNX system menu"));
        }
        if self.progress.pending() {
            return Err(Error::Unsupported("SNX progress operation"));
        }
        if self.transfer.is_some() {
            return Err(Error::Unsupported("SNX script transfer"));
        }
        if self.audio_pending() {
            return Err(Error::Unsupported("SNX audio preparation"));
        }
        let script = self
            .script
            .as_ref()
            .ok_or(Error::Unsupported("SNX loading"))?;
        let data = serde_json::to_vec(&(&self.config, script.fingerprint, &self.state))
            .map_err(|_| Error::CorruptSnapshot)?;
        if data.len() > 2 << 20 {
            return Err(Error::Unsupported("SNX snapshot size"));
        }
        Ok(data)
    }
    fn restore(&mut self, bytes: &[u8]) -> crysirror_core::Result<()> {
        if bytes.len() > 2 << 20
            || self.progress.pending()
            || self.state.movie.active()
            || self.rclick.is_some()
            || self.boot.is_some()
            || self.transfer.is_some()
            || self.audio_pending()
        {
            return Err(Error::CorruptSnapshot);
        }
        let (config, fingerprint, state): (Config, [u8; 32], State) =
            serde_json::from_slice(bytes).map_err(|_| Error::CorruptSnapshot)?;
        if state.movie.active()
            || self.config != config
            || state.pc > snx::MAX_SCRIPT / 12
            || state.stack.len() > MAX_STACK
            || state.check_limits().is_err()
            || (state.wait != Wait::None && state.pc == 0)
        {
            return Err(Error::CorruptSnapshot);
        }
        if let Some(script) = &self.script
            && self.state.active == state.active
        {
            if fingerprint != script.fingerprint {
                return Err(Error::SnapshotMismatch("SNX script"));
            }
            state.validate(script).map_err(|_| Error::CorruptSnapshot)?;
        } else {
            self.script = None;
            self.restored = Some(fingerprint);
        }
        self.state = state;
        Ok(())
    }
    fn diagnostics(&self) -> Vec<u8> {
        json!({
            "entry": self.entry(),
            "pc": self.state.pc,
            "marker": self.state.marker,
            "label": self.state.label,
            "call_depth": self.state.callers.len(),
            "window_title": self.state.title,
            "ready_choices": self.state.menu.len(),
            "stack_depth": self.state.stack.len(),
            "wait": self.state.wait,
            "inventory": self.script.as_ref().map(|s| &s.counts)
        })
        .to_string()
        .into_bytes()
    }
}

#[cfg(test)]
mod tests;
