// SPDX-License-Identifier: MPL-2.0
//! Runs an IL2CPP standalone player by executing its own `GameAssembly.dll`
//! inside `crysirror-guest-x64` (Cranelift JIT) and connecting its managed
//! runtime bidirectionally to CrySirror's Unity native engine (`Session`).
use crate::{
    native::session::{Session, Setup},
    player::LegacyServices,
    player_bindings::{self, PlayerIdentity},
    player_init::Callback,
    player_scene::StartupScene,
};
use anyhow::{Result, anyhow};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::ClientStorage,
};
use crysirror_dotnet::clr::{ResourceLimits, Runtime, RuntimeConfig, SharedRuntime};
use crysirror_guest_x64::{Files, Machine, Out, Stat, Stop, il2cpp::Il2Cpp};
use std::{rc::Rc, sync::Arc};

mod engine_calls;
mod metadata;
mod player_loop;
#[cfg(test)]
mod tests;

pub(crate) use engine_calls::ActiveGuard;
use engine_calls::GuestBridge;
use player_loop::PlayerLoop;

struct Assets(Arc<dyn ClientStorage>);
impl Files for Assets {
    fn read(&self, path: &str) -> Option<Arc<Vec<u8>>> {
        let source = self
            .0
            .open_asset(&VfsPath::new(Mount::Asset, path).ok()?)
            .ok()?;
        crysirror_resource::io::read_all_checked(source.as_ref(), 512 << 20, &|| Ok(()))
            .ok()
            .map(Arc::new)
    }
    fn stat(&self, path: &str) -> Option<Stat> {
        let meta = self.0.metadata(Mount::Asset, path).ok()??;
        if meta.is_directory {
            Some(Stat::Directory)
        } else {
            meta.size
                .map(Stat::File)
                .or_else(|| self.read(path).map(|d| Stat::File(d.len() as u64)))
        }
    }
    fn list(&self, path: &str) -> Vec<String> {
        self.0.list(Mount::Asset, path).unwrap_or_default()
    }
}

pub(crate) fn selected() -> bool {
    std::env::var_os("CRYSIRROR_IL2CPP_GUEST").is_some_and(|v| v == "1")
}

/// Worker-prepared, `Send` state for booting an IL2CPP player on the guest x64 JIT.
pub(crate) struct PreparedGuest {
    pub(crate) setup: Setup,
    pub(crate) identity: PlayerIdentity,
    pub(crate) scene: StartupScene,
    pub(crate) build_scenes: Vec<String>,
    pub(crate) callbacks: Vec<Callback>,
    pub(crate) image: Vec<u8>,
    pub(crate) platform: i32,
}

/// Live IL2CPP guest bridge held by `Live` alongside Unity's `Session`.
pub(crate) struct GuestLive {
    bridge: Rc<GuestBridge>,
    player_loop: Option<Rc<PlayerLoop>>,
    connected_calls: usize,
    unbound_calls: usize,
    unconverted_calls: usize,
}

impl GuestLive {
    /// Boots `GameAssembly.dll` in `crysirror-guest-x64`, reflects its types
    /// into metadata-only CLR assemblies, connects every bound Unity engine
    /// call, and starts the full Unity `Session` (startup callbacks + first scene).
    pub(crate) fn start(
        mut prepared: PreparedGuest,
        now: u64,
        services: Option<Arc<dyn LegacyServices>>,
    ) -> Result<(Session, SharedRuntime, Self)> {
        let guest_err = |e: Stop| anyhow!("GameAssembly.dll: {e}");
        let jit = !cfg!(target_os = "ios") && std::env::var_os("CRYSIRROR_NO_JIT").is_none();
        let mut machine =
            Machine::new(Box::new(Assets(prepared.setup.storage.clone())), jit)
                .map_err(guest_err)?;
        machine
            .load(&prepared.image, "GameAssembly.dll")
            .map_err(guest_err)?;
        let guest = Arc::new(
            Il2Cpp::start(&mut machine, &prepared.setup.data_dir).map_err(guest_err)?,
        );

        let mut limits = ResourceLimits::default();
        limits.max_loaded_assemblies = Some(1024);
        limits.max_metadata_bytes = Some(512 << 20);
        limits.heap.max_live_payload_bytes = None;
        limits.heap.max_object_payload_bytes = None;
        limits.max_native_buffer_bytes = Some(128 << 20);
        limits.max_native_allocation_bytes = Some(64 << 20);
        limits.max_guest_threads = Some(4096);
        limits.max_running_guest_threads = Some(32);
        limits.max_queued_pool_work = Some(256);
        limits.heap.max_array_elements = Some(16 << 20);

        let mut vm = Runtime::with_game_config(RuntimeConfig {
            max_steps: Some(1 << 62),
            ..Default::default()
        });
        vm.set_resource_limits(limits)?;

        let metadata = metadata::populate(&mut machine, &guest, &mut vm).map_err(guest_err)?;
        eprintln!(
            "unity il2cpp-guest: reflected {} assemblies, {} types, {} methods from GameAssembly.dll (jit={jit})",
            metadata.assembly_count, metadata.type_count, metadata.method_count
        );

        player_bindings::install_platform(&mut vm, prepared.platform);
        crate::player_prefs::install(
            &mut vm,
            prepared.setup.storage.clone(),
            &prepared.identity.company_name,
            &prepared.identity.product_name,
        )?;
        prepared.setup.catalog = crate::player_paths::install(
            &mut vm,
            &prepared.setup.data_dir,
            prepared.setup.storage.clone(),
        );
        crate::burst::install(&mut vm);
        crate::scene_utility::install(&mut vm, prepared.build_scenes.clone());

        // Filter out callbacks stripped from the IL2CPP build so Session startup
        // only invokes methods that exist in the reflected metadata.
        let active_callbacks: Vec<Callback> = prepared
            .callbacks
            .iter()
            .filter(|c| has_callback(&vm, c))
            .cloned()
            .collect();

        let data_dir = prepared.setup.data_dir.clone();
        let unity_version = prepared.identity.unity_version.clone();
        let image = prepared.image;

        let mut machine_opt = Some(machine);
        let mut metadata_opt = Some(metadata);
        let mut built: Option<(Rc<GuestBridge>, Option<Rc<PlayerLoop>>, engine_calls::Coverage)> =
            None;

        let session = Session::start_with_hook(
            &mut vm,
            prepared.setup,
            &active_callbacks,
            now,
            services,
            |engine, vm| {
                let machine = machine_opt
                    .take()
                    .ok_or_else(|| anyhow!("IL2CPP guest machine already consumed"))?;
                let metadata = metadata_opt
                    .take()
                    .ok_or_else(|| anyhow!("IL2CPP metadata already consumed"))?;
                let (bridge, coverage) = GuestBridge::new(
                    machine,
                    guest.clone(),
                    engine.clone(),
                    metadata,
                    vm,
                    &image,
                )
                .map_err(guest_err)?;
                eprintln!(
                    "unity il2cpp-guest: connected {} engine calls ({} unbound, {} unconverted)",
                    coverage.connected,
                    coverage.unbound.len(),
                    coverage.unconverted.len()
                );
                install_host_overrides(&bridge, &data_dir, &unity_version).map_err(guest_err)?;
                let player_loop = PlayerLoop::install(&bridge).map_err(guest_err)?;
                GuestBridge::install_clr_fallback(vm);
                let guard = ActiveGuard::enter(&bridge);
                built = Some((bridge, player_loop, coverage));
                Ok(guard)
            },
        )?;

        let (bridge, player_loop, coverage) =
            built.ok_or_else(|| anyhow!("IL2CPP guest hook did not initialize"))?;
        Ok((
            session,
            vm.into_shared(),
            Self {
                bridge,
                player_loop,
                connected_calls: coverage.connected,
                unbound_calls: coverage.unbound.len(),
                unconverted_calls: coverage.unconverted.len(),
            },
        ))
    }

    /// Activates this guest bridge on the current thread for CLR -> Guest callbacks.
    pub(crate) fn enter(&self) -> ActiveGuard {
        ActiveGuard::enter(&self.bridge)
    }

    /// Runs any custom guest `PlayerLoop` managed delegates for one frame.
    pub(crate) fn frame(&self, vm: &mut Runtime) -> Result<()> {
        let Some(player_loop) = &self.player_loop else {
            return Ok(());
        };
        let _active = ActiveGuard::enter(&self.bridge);
        // Park `vm` so guest PlayerLoop delegates can invoke Unity engine calls.
        let mut parked = Runtime::with_game_config(RuntimeConfig::default());
        std::mem::swap(vm, &mut parked);
        *self.bridge.runtime_slot.borrow_mut() = Some(parked);
        let mut failed = Vec::new();
        let res = player_loop.frame(&self.bridge, &mut failed);
        if let Some(mut real) = self.bridge.runtime_slot.borrow_mut().take() {
            std::mem::swap(vm, &mut real);
        }
        res.map_err(|e| anyhow!("GameAssembly.dll player loop: {e}"))?;
        for msg in failed {
            self.bridge.engine.warn(msg);
        }
        Ok(())
    }

    pub(crate) fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({
            "assemblies": self.bridge.metadata.assembly_count,
            "types": self.bridge.metadata.type_count,
            "methods": self.bridge.metadata.method_count,
            "connected_engine_calls": self.connected_calls,
            "unbound_engine_calls": self.unbound_calls,
            "unconverted_engine_calls": self.unconverted_calls,
        })
    }
}

fn has_callback(vm: &Runtime, c: &Callback) -> bool {
    let name = c.assembly.strip_suffix(".dll").unwrap_or(&c.assembly);
    let class = c.class.replace('/', "+");
    let ty_name = if c.namespace.is_empty() {
        class
    } else {
        format!("{}.{class}", c.namespace)
    };
    let Some((id, _)) = vm.assemblies().find(|(_, a)| a.name == name) else {
        return false;
    };
    let Ok(ty) = vm.find_type(id, &ty_name) else {
        return false;
    };
    let Ok(asm) = vm.assembly(id) else {
        return false;
    };
    let Ok(def) = asm.type_def(ty.token) else {
        return false;
    };
    def.methods.iter().any(|&t| {
        asm.method(t).is_ok_and(|m| {
            m.name == c.method && !m.signature.has_this && m.signature.params.is_empty()
        })
    })
}

/// Ensures logging and core path/version calls always have direct guest handlers.
fn install_host_overrides(bridge: &Rc<GuestBridge>, data: &str, version: &str) -> Result<(), Stop> {
    for (name, text) in [
        ("get_unityVersion", version.to_owned()),
        ("get_dataPath", format!("C:/game/{data}")),
        (
            "get_streamingAssetsPath",
            format!("C:/game/{data}/StreamingAssets"),
        ),
        ("get_persistentDataPath", "C:/game/UserData".to_owned()),
    ] {
        for suffix in ["", "()"] {
            let text = text.clone();
            bridge.register_custom(
                &format!("UnityEngine.Application::{name}{suffix}"),
                Rc::new(move |b| {
                    let mut m = b.machine.borrow_mut();
                    Ok(Out::Ret(b.guest.new_string(&mut m, &text)?))
                }),
            )?;
        }
    }
    for suffix in ["", "()"] {
        bridge.register_custom(
            &format!("UnityEngine.Debug::get_isDebugBuild{suffix}"),
            Rc::new(|_| Ok(Out::Ret(0))),
        )?;
    }
    for sig in [
        "UnityEngine.DebugLogHandler::Internal_Log",
        "UnityEngine.DebugLogHandler::Internal_Log(UnityEngine.LogType,UnityEngine.LogOption,System.String,UnityEngine.Object)",
        "UnityEngine.DebugLogHandler::Internal_Log(UnityEngine.LogType,System.String,UnityEngine.Object)",
    ] {
        let arg_index = if sig.contains("LogOption") { 2 } else { 1 };
        bridge.register_custom(
            sig,
            Rc::new(move |b| {
                let text = {
                    let mut m = b.machine.borrow_mut();
                    let ptr = m.arg(arg_index)?;
                    if ptr != 0 {
                        Some(b.guest.string(&mut m, ptr)?)
                    } else {
                        None
                    }
                };
                if let Some(msg) = text {
                    b.engine.warn(msg);
                }
                Ok(Out::Ret(0))
            }),
        )?;
    }
    for sig in [
        "UnityEngine.DebugLogHandler::Internal_LogException",
        "UnityEngine.DebugLogHandler::Internal_LogException(System.Exception,UnityEngine.Object)",
    ] {
        bridge.register_custom(
            sig,
            Rc::new(|b| {
                let text = {
                    let mut m = b.machine.borrow_mut();
                    let exc = m.arg(0)?;
                    if exc != 0 {
                        Some(b.guest.exception_text(&mut m, exc)?)
                    } else {
                        None
                    }
                };
                if let Some(msg) = text {
                    b.engine.warn(msg);
                }
                Ok(Out::Ret(0))
            }),
        )?;
    }
    Ok(())
}
