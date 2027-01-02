// SPDX-License-Identifier: MPL-2.0
//! Early Aqua House TScenario profile. No host binaries are loaded.
mod commands;
mod definitions;
mod dialogue;
mod effect;
mod gallery;
mod hud;
mod navigation;
mod popup;
mod progress;
mod registers;
mod scene;
mod script;
mod slots;
mod staff;
mod title;
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{
        AudioAsset, AudioParameters, AudioRequest, HostServices, InputFrame, PcmBus,
        PreparedAudioChannels, buttons,
    },
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use crysirror_tasks::{Task, TaskPool};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use title::Page;

/// Match the native TScenario command dictionary and Windows executable format.
pub fn matches_executable(bytes: &[u8]) -> bool {
    commands::matches(bytes)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    /// Client-relative SCN folder.
    pub scenarios: String,
    /// Directory containing extensionless PNGs.
    pub graphics: String,
    /// Directory containing standard MIDI files.
    pub music: String,
    /// Directory containing waveform assets and voice subfolders.
    pub sounds: String,
    /// Scenario source extension, without the dot.
    pub extension: String,
    /// Optional filename containing the original staff labels.
    #[serde(default)]
    pub executable: Option<String>,
}

struct Factory;
impl VmFactory for Factory {
    fn create(&self, id: ClientId, spec: &ClientSpec) -> Result<Box<dyn VmAdapter>> {
        ensure!(spec.program.is_empty(), "SaiSys needs a native scenario");
        let cfg: Config = serde_json::from_value(spec.config.clone())?;
        for path in [&cfg.scenarios, &cfg.graphics, &cfg.music, &cfg.sounds] {
            ensure!(
                VfsPath::new(Mount::Asset, path)?.relative() == path,
                "noncanonical SaiSys root"
            );
        }
        ensure!(
            matches!(cfg.extension.as_str(), "txt" | "scn"),
            "unsupported SaiSys extension"
        );
        if let Some(file) = &cfg.executable {
            ensure!(
                !file.contains(['/', '\\'])
                    && file.to_ascii_lowercase().ends_with(".exe")
                    && definitions::valid_file(file),
                "invalid SaiSys executable name"
            );
        }
        Ok(Box::new(Player {
            id,
            cfg,
            audio: PreparedAudioChannels::new(id),
            state: State::default(),
            pool: None,
            profile: None,
            loading: None,
            saving: None,
            restoring: None,
            album_job: None,
            program: None,
            shown: None,
        }))
    }
}
pub fn register(registry: &mut AdapterRegistry) -> Result<()> {
    registry.register("saisys", Arc::new(Factory))
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    page: Page,
    painted: std::collections::BTreeSet<u32>,
    clock: Option<u64>,
    held: u64,
    hover: Option<u8>,
    slots: u8,
    script: script::State,
    progress: Option<progress::Progress>,
    #[serde(default)]
    album: gallery::Album,
    #[serde(default)]
    menu: popup::Menu,
}
struct Player {
    id: ClientId,
    cfg: Config,
    audio: PreparedAudioChannels,
    state: State,
    pool: Option<TaskPool>,
    profile: Option<Task<progress::Progress>>,
    loading: Option<Task<script::Program>>,
    saving: Option<Box<dyn crysirror_core::service::StorageWrite>>,
    restoring: Option<Task<slots::Slot>>,
    album_job: Option<Task<gallery::Album>>,
    program: Option<script::Program>,
    shown: Option<(Page, Option<u8>)>,
}

fn image(id: u32, asset: &str, clip: Option<[i32; 4]>) -> Value {
    json!({"op":"put","layer":{"id":id,"rect":[0,0,640,480],"clip":clip,"order":[id,0],
        "paint":{"kind":"image","asset":asset,"tint":[255,255,255,255]}}})
}
impl Player {
    fn layers(&mut self, h: &mut dyn HostServices, ops: Vec<Value>) -> Result<()> {
        self.replace_layers(h, ops, 0)
    }

    fn replace_layers(
        &mut self,
        h: &mut dyn HostServices,
        mut ops: Vec<Value>,
        first: u32,
    ) -> Result<()> {
        let mut next: std::collections::BTreeSet<u32> =
            self.state.painted.range(..first).copied().collect();
        for op in &ops {
            if op["op"] == "transition" {
                continue;
            }
            let id = u32::try_from(op["layer"]["id"].as_u64().context("missing layer ID")?)?;
            ensure!(
                id >= first && id < popup::END && next.insert(id),
                "invalid layer ID"
            );
        }
        for id in self.state.painted.difference(&next) {
            ops.push(json!({"op":"remove","id":id}));
        }
        h.submit_engine(self.id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        self.state.painted = next;
        Ok(())
    }
    fn sound(
        &mut self,
        h: &mut dyn HostServices,
        music: bool,
        name: &str,
        looping: bool,
    ) -> Result<()> {
        self.audio_asset(
            h,
            if music { PcmBus::Music } else { PcmBus::Sfx },
            name,
            looping,
        )
    }
    fn audio_asset(
        &mut self,
        h: &mut dyn HostServices,
        bus: PcmBus,
        name: &str,
        looping: bool,
    ) -> Result<()> {
        let (folder, channel) = match bus {
            PcmBus::Music => (&self.cfg.music, 0),
            PcmBus::Voice => (&self.cfg.sounds, 2),
            _ => (&self.cfg.sounds, 1),
        };
        if !self.options().audio[channel as usize] {
            return Ok(());
        }
        let path = VfsPath::new(Mount::Asset, &format!("{folder}/{name}"))?;
        self.audio.begin(
            h,
            AudioRequest::PlayAsset {
                channel,
                source: AudioAsset {
                    path,
                    frame_limit: None,
                },
                intro: None,
                parameters: AudioParameters {
                    bus,
                    looping,
                    ..Default::default()
                },
            },
        )?;
        Ok(())
    }
    fn tick(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        let keys = input.buttons_pressed | (input.buttons_down & !self.state.held);
        self.state.held = input.buttons_down;
        if let Some(failure) = self.audio.poll(h)?.first() {
            bail!("SaiSys audio {failure:?}");
        }
        if !self.profile_ready(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if self.restoring.is_some() {
            self.poll_slot(h)?;
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(result) = self.menu_tick(h, input, keys)? {
            return Ok(result);
        }
        match self.state.page {
            Page::Play => {
                if let Some(yielded) = self.panel(h, input, keys)? {
                    return Ok(yielded);
                }

                if self.hud_tick(h, input, keys)? || self.reveal_tick(h, keys)? {
                    return Ok(VmYield::BudgetExhausted);
                }
                if keys & buttons::MOUSE_LEFT != 0 {
                    self.area_click(input.pointer_x, input.pointer_y)?;
                }
                self.play(h, keys, budget)
            }
            Page::Album => self.gallery(h, input, keys),
            Page::Quit => Ok(VmYield::Halted),
            _ => self.title(h, input, keys),
        }
    }
}
impl VmAdapter for Player {
    fn engine_id(&self) -> &'static str {
        "saisys"
    }
    fn snapshot_schema(&self) -> u32 {
        2
    }
    fn preparation_pending(&self) -> bool {
        self.profile.is_some()
            || self.loading.is_some()
            || self.saving.is_some()
            || self.restoring.is_some()
            || self.album_job.is_some()
            || self.audio.is_pending(0)
            || self.audio.is_pending(1)
            || self.audio.is_pending(2)
    }
    fn step(
        &mut self,
        h: &mut dyn HostServices,
        f: InputFrame,
        budget: u32,
    ) -> crysirror_core::Result<VmYield> {
        self.tick(h, f, budget).map_err(|err| {
            let _ = self.audio.shutdown(h);
            Error::Io(format!(
                "SaiSys {:?} {} line {}: {err:#}",
                self.state.page,
                self.program.as_ref().map_or("", |p| p.source.as_str()),
                self.state.script.pc.max(1)
            ))
        })
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        if self.saving.is_some() || self.restoring.is_some() || self.album_job.is_some() {
            return Err(Error::Unsupported("pending SaiSys storage operation"));
        }
        serde_json::to_vec(&(&self.cfg, &self.state)).map_err(|_| Error::CorruptSnapshot)
    }
    fn restore(&mut self, b: &[u8]) -> crysirror_core::Result<()> {
        if b.len() > 4 << 20 {
            return Err(Error::CorruptSnapshot);
        }
        let (cfg, state): (Config, State) =
            serde_json::from_slice(b).map_err(|_| Error::CorruptSnapshot)?;
        if cfg != self.cfg {
            return Err(Error::SnapshotMismatch("SaiSys configuration"));
        }
        if state.painted.iter().any(|&id| {
            !matches!(id,1|2|10..=14|16|17|20..=27|30|100..=431)
                && !(popup::FIRST..popup::END).contains(&id)
        }) || !state.menu.valid(&state.script)
            || !state.album.valid()
            || !state.script.valid(&self.cfg.graphics)
            || state.progress.as_ref().is_some_and(|p| !p.valid())
            || state.hover.is_some_and(|n| n >= 9)
        {
            return Err(Error::CorruptSnapshot);
        }
        self.state = state;
        self.profile = None;
        self.loading = None;
        self.saving = None;
        self.restoring = None;
        self.album_job = None;
        self.program = None;
        self.shown = None;
        self.audio = PreparedAudioChannels::new(self.id);
        Ok(())
    }
    fn diagnostics(&self) -> Vec<u8> {
        serde_json::to_vec(
            &json!({"page":self.state.page,"line":self.state.script.pc,"hover":self.state.hover,"slots":self.state.slots,
                "menu":self.state.menu, "options":self.options(),
                "script":self.program.as_ref().map(|p|p.source.as_str()),"choices":self.state.script.choices()}),
        )
        .unwrap_or_default()
    }
}
