// SPDX-License-Identifier: MPL-2.0
//! Bidirectional bridge between an x86-64 IL2CPP guest (`GameAssembly.dll`)
//! and CrySirror's Unity native engine + CLR handlers.
//!
//! - Guest -> Host: every `UnityEngine.*` / `Unity.*` internal call compiled
//!   into `GameAssembly.dll` is intercepted and routed to the handler bound on
//!   the CLR by `crate::native::bind::install`, with full Windows x64 ABI
//!   marshalling (including floating-point registers and hidden `sret` struct
//!   return buffers) and `UnityEngine.Object` identity matched through
//!   `Engine::world()` + `m_CachedPtr`.
//! - Host -> Guest: when the Unity native engine (`Session`, `lifecycle`,
//!   `loader`, `scenes`, `bind::*`) invokes a managed method on the metadata-
//!   only CLR, `Runtime`'s external-method fallback dispatches into this bridge
//!   via a thread-local RAII guard, swapping the `Runtime` into a reentrant
//!   slot so arbitrarily nested `Host -> Guest -> Host -> Guest` calls run
//!   synchronously without `unsafe` code or lock contention.
use super::metadata::{MetadataMap, guest_class_by_name};
use crate::native::Shared;
use crysirror_dotnet::clr::{
    Error as ClrError, MethodHandle, ObjectRef, Runtime, RuntimeConfig, TypeHandle, Value,
    runtime::HostCallback,
    value::{ManagedByRef, ObjectData},
};
use crysirror_guest_x64::{
    Machine, Out, Pause, Res, Stop,
    il2cpp::{Handle, Il2Cpp, InvokeArg, Outcome},
};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

thread_local! {
    static ACTIVE_BRIDGE: RefCell<Option<Rc<GuestBridge>>> = const { RefCell::new(None) };
}

/// Keeps `bridge` active on the current thread for CLR -> Guest callbacks.
pub(crate) struct ActiveGuard {
    previous: Option<Rc<GuestBridge>>,
}

impl ActiveGuard {
    pub(super) fn enter(bridge: &Rc<GuestBridge>) -> Self {
        let previous = ACTIVE_BRIDGE.with(|slot| slot.borrow_mut().replace(bridge.clone()));
        Self { previous }
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        let prev = self.previous.take();
        ACTIVE_BRIDGE.with(|slot| {
            *slot.borrow_mut() = prev;
        });
    }
}

/// Restores the real `Runtime` back into the caller's `&mut Runtime` on drop.
struct RuntimeSwapGuard<'a> {
    caller: &'a mut Runtime,
    slot: &'a RefCell<Option<Runtime>>,
}

impl<'a> RuntimeSwapGuard<'a> {
    fn park(caller: &'a mut Runtime, slot: &'a RefCell<Option<Runtime>>) -> Self {
        let mut parked = Runtime::with_game_config(RuntimeConfig::default());
        std::mem::swap(caller, &mut parked);
        let prev = slot.borrow_mut().replace(parked);
        debug_assert!(prev.is_none(), "nested RuntimeSwapGuard overwrote parked runtime");
        Self { caller, slot }
    }
}

impl Drop for RuntimeSwapGuard<'_> {
    fn drop(&mut self) {
        if let Some(mut real) = self.slot.borrow_mut().take() {
            std::mem::swap(self.caller, &mut real);
        }
    }
}

/// How one type crosses between the guest x64 ABI and the CLR.
#[derive(Clone)]
enum Shape {
    Void,
    /// Integers, enums, `bool` and `char`: bytes and signedness.
    Integer(u8, bool),
    F32,
    F64,
    Pointer,
    Text,
    SystemType,
    /// A reference-free value type of this byte size.
    Plain(TypeHandle, usize),
    PlainRef(TypeHandle, usize),
    /// Unity 2023.2–6000.7 `ManagedSpanWrapper&`, `BlittableArrayWrapper&`, `BlittableListWrapper&`.
    ManagedSpanRef(TypeHandle, usize),
    BlittableArrayRef(TypeHandle, usize),
    BlittableListRef(TypeHandle, usize),
    ScalarRef(u8, bool),
    F32Ref,
    F64Ref,
    PointerRef,
    PlainArray(TypeHandle, usize),
    StringArray,
    /// A `UnityEngine.Object` matched by instance id (`m_CachedPtr`).
    Engine(TypeHandle),
    EngineRef(TypeHandle),
    EngineArray(TypeHandle),
    /// A non-`UnityEngine.Object` wrapper backed by an `IntPtr` `m_Ptr` field.
    NativePtr {
        ty: TypeHandle,
        ptr_field: String,
        guest_offset: u64,
    },
}

impl Shape {
    /// Windows x64 ABI passes a hidden return-buffer pointer in `RCX` (arg 0)
    /// when a function returns an aggregate whose size is not 1, 2, 4 or 8.
    fn uses_sret(&self) -> bool {
        matches!(self, Shape::Plain(_, size) if !matches!(size, 1 | 2 | 4 | 8))
    }
}

struct Call {
    signature: String,
    short: String,
    owner: String,
    name: String,
    parameters: Vec<String>,
}

/// What `install` could and could not connect.
#[derive(Default)]
pub(super) struct Coverage {
    pub(super) connected: usize,
    /// Calls the engine does not implement.
    pub(super) unbound: Vec<String>,
    /// Calls whose types have no conversion yet.
    pub(super) unconverted: Vec<String>,
}

struct BoundCall {
    signature: String,
    shapes: Vec<Shape>,
    result: Shape,
    handler: HostCallback,
}

pub(super) type CustomHandler = Rc<dyn Fn(&GuestBridge) -> Res<Out>>;

pub(super) struct GuestBridge {
    pub(super) machine: RefCell<Machine>,
    pub(super) guest: Arc<Il2Cpp>,
    pub(super) engine: Shared,
    pub(super) metadata: MetadataMap,
    pub(super) runtime_slot: RefCell<Option<Runtime>>,
    wrappers: RefCell<HashMap<i32, Handle>>,
    native_wrappers: RefCell<HashMap<(u64, u64), Handle>>,
    synced_scripts: RefCell<HashSet<i32>>,
    cached_ptr: u64,
    handlers: RefCell<HashMap<String, BoundCall>>,
    custom_handlers: RefCell<HashMap<String, CustomHandler>>,
}

fn clr<T, E: std::fmt::Display>(r: Result<T, E>) -> Res<T> {
    r.map_err(|e| Stop::Error(format!("engine call: {e}")))
}

/// The `Type::Method(parameters)` names compiled into the image.
fn calls(image: &[u8]) -> Vec<Call> {
    let mut found = BTreeSet::new();
    for text in image.split(|b| *b == 0) {
        if (text.starts_with(b"UnityEngine") || text.starts_with(b"Unity."))
            && text.ends_with(b")")
            && let Ok(text) = std::str::from_utf8(text)
        {
            found.insert(text);
        }
    }
    found
        .into_iter()
        .filter_map(|text| {
            let (head, parameters) = text.strip_suffix(')')?.split_once('(')?;
            let (owner, name) = head.split_once("::")?;
            Some(Call {
                signature: text.to_owned(),
                short: head.to_owned(),
                owner: owner.to_owned(),
                name: name.to_owned(),
                parameters: split(parameters),
            })
        })
        .collect()
}

/// Splits at the commas outside generic argument lists.
fn split(list: &str) -> Vec<String> {
    let (mut out, mut depth, mut start) = (vec![], 0, 0);
    for (i, c) in list.char_indices() {
        match c {
            '<' | '[' => depth += 1,
            '>' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(list[start..i].to_owned());
                start = i + 1;
            }
            _ => {}
        }
    }
    if !list.is_empty() {
        out.push(list[start..].to_owned());
    }
    out
}

fn find(vm: &Runtime, name: &str) -> Option<TypeHandle> {
    let name = name.replace('/', "+");
    let ids: Vec<usize> = vm.assemblies().map(|(id, _)| id).collect();
    ids.into_iter().find_map(|id| vm.find_type(id, &name).ok())
}

fn shape(
    vm: &mut Runtime,
    guest: &Il2Cpp,
    m: &mut Machine,
    metadata: &MetadataMap,
    name: &str,
) -> Option<Shape> {
    let plain = |vm: &mut Runtime, name: &str| {
        let ty = match name.strip_prefix("System.") {
            Some(_) => vm.builtin(name),
            None => find(vm, name)?,
        };
        if !vm.value_type_handle(&ty).ok()? {
            return None;
        }
        let size = vm.unmanaged_size(&ty).ok()??;
        Some((ty, size))
    };
    Some(match name {
        "System.Void" => Shape::Void,
        "System.Boolean" | "System.Byte" => Shape::Integer(1, false),
        "System.SByte" => Shape::Integer(1, true),
        "System.Char" | "System.UInt16" => Shape::Integer(2, false),
        "System.Int16" => Shape::Integer(2, true),
        "System.Int32" => Shape::Integer(4, true),
        "System.UInt32" => Shape::Integer(4, false),
        "System.Int64" | "System.UInt64" => Shape::Integer(8, true),
        "System.Single" => Shape::F32,
        "System.Double" => Shape::F64,
        "System.IntPtr" | "System.UIntPtr" => Shape::Pointer,
        "System.String" => Shape::Text,
        "System.Type" => Shape::SystemType,
        _ if name.ends_with('*') => Shape::Pointer,
        _ if name.ends_with('&') => {
            let inner = name.trim_end_matches('&');
            match inner {
                "System.Boolean" | "System.Byte" => Shape::ScalarRef(1, false),
                "System.SByte" => Shape::ScalarRef(1, true),
                "System.Char" | "System.UInt16" => Shape::ScalarRef(2, false),
                "System.Int16" => Shape::ScalarRef(2, true),
                "System.Int32" => Shape::ScalarRef(4, true),
                "System.UInt32" => Shape::ScalarRef(4, false),
                "System.Int64" | "System.UInt64" => Shape::ScalarRef(8, true),
                "System.Single" => Shape::F32Ref,
                "System.Double" => Shape::F64Ref,
                "System.IntPtr" | "System.UIntPtr" => Shape::PointerRef,
                "UnityEngine.Bindings.ManagedSpanWrapper" => {
                    let (ty, size) = plain(vm, inner)?;
                    Shape::ManagedSpanRef(ty, size)
                }
                "UnityEngine.Bindings.BlittableArrayWrapper" => {
                    let (ty, size) = plain(vm, inner)?;
                    Shape::BlittableArrayRef(ty, size)
                }
                "UnityEngine.Bindings.BlittableListWrapper" => {
                    let (ty, size) = plain(vm, inner)?;
                    Shape::BlittableListRef(ty, size)
                }
                _ => {
                    if let Some((ty, size)) = plain(vm, inner) {
                        Shape::PlainRef(ty, size)
                    } else {
                        let ty = find(vm, inner)?;
                        if vm.value_type_handle(&ty).ok()? {
                            let underlying = vm.enum_underlying(&ty).ok()??;
                            let uname = vm.type_name(&underlying).ok()?;
                            return shape(vm, guest, m, metadata, &format!("{uname}&"));
                        }
                        let object = find(vm, "UnityEngine.Object")?;
                        if vm.type_assignable(&ty, &object).ok()? {
                            Shape::EngineRef(ty)
                        } else {
                            return None;
                        }
                    }
                }
            }
        }
        _ if name.ends_with("[]") => {
            let elem = name.trim_end_matches("[]");
            if elem == "System.String" {
                Shape::StringArray
            } else if let Some((ty, size)) = plain(vm, elem) {
                Shape::PlainArray(ty, size)
            } else {
                let ty = find(vm, elem)?;
                let object = find(vm, "UnityEngine.Object")?;
                if vm.type_assignable(&ty, &object).ok()? {
                    Shape::EngineArray(ty)
                } else {
                    return None;
                }
            }
        }
        _ => {
            let ty = find(vm, name)?;
            if vm.value_type_handle(&ty).ok()? {
                match vm.enum_underlying(&ty).ok()? {
                    Some(underlying) => {
                        let uname = vm.type_name(&underlying).ok()?;
                        return shape(vm, guest, m, metadata, &uname);
                    }
                    None => {
                        let (ty, size) = plain(vm, name)?;
                        Shape::Plain(ty, size)
                    }
                }
            } else {
                let object = find(vm, "UnityEngine.Object")?;
                if vm.type_assignable(&ty, &object).ok()? {
                    Shape::Engine(ty)
                } else if let Some(ptr_field) = native_ptr_field(vm, &ty)
                    && let Ok(Some(class)) = metadata.class_for_type(vm, guest, m, &ty)
                    && let Ok(Some(guest_offset)) = guest.field_offset_opt(m, class, &ptr_field)
                {
                    Shape::NativePtr {
                        ty,
                        ptr_field,
                        guest_offset,
                    }
                } else {
                    return None;
                }
            }
        }
    })
}

fn native_ptr_field(vm: &mut Runtime, ty: &TypeHandle) -> Option<String> {
    let fields = vm.instance_fields(ty).ok()?;
    for f in fields {
        let name = vm.assembly(f.assembly).ok()?.field(f.token).ok()?.name.clone();
        if name == "m_Ptr" {
            return Some(name);
        }
    }
    None
}

fn integer(bits: u64, size: u8, signed: bool) -> Value {
    match (size, signed) {
        (1, false) => Value::I32(i32::from(bits as u8)),
        (1, true) => Value::I32(i32::from(bits as i8)),
        (2, false) => Value::I32(i32::from(bits as u16)),
        (2, true) => Value::I32(i32::from(bits as i16)),
        (4, _) => Value::I32(bits as i32),
        _ => Value::I64(bits as i64),
    }
}

fn integer_bits(value: &Value) -> Res<u64> {
    match value {
        Value::I32(v) => Ok(i64::from(*v) as u64),
        Value::I64(v) => Ok(*v as u64),
        Value::NativeInt(v) => Ok(*v as u64),
        _ => Err(Stop::Error(format!(
            "engine call: expected integer value, got {value:?}"
        ))),
    }
}

fn integer_result(value: &Value, size: u8, signed: bool) -> Res<u64> {
    let bits = integer_bits(value)?;
    Ok(match (size, signed) {
        (1, false) => u64::from(bits as u8),
        (1, true) => i64::from(bits as i8) as u64,
        (2, false) => u64::from(bits as u16),
        (2, true) => i64::from(bits as i16) as u64,
        (4, false) => u64::from(bits as u32),
        (4, true) => i64::from(bits as i32) as u64,
        _ => bits,
    })
}

fn f32_bits(value: &Value) -> Res<u32> {
    match value {
        Value::F32(v) => Ok(v.to_bits()),
        Value::F64(v) => Ok((*v as f32).to_bits()),
        _ => Err(Stop::Error(format!(
            "engine call: expected Single value, got {value:?}"
        ))),
    }
}

fn f64_bits(value: &Value) -> Res<u64> {
    match value {
        Value::F64(v) => Ok(v.to_bits()),
        Value::F32(v) => Ok(f64::from(*v).to_bits()),
        _ => Err(Stop::Error(format!(
            "engine call: expected Double value, got {value:?}"
        ))),
    }
}

fn write_scalar(m: &mut Machine, to: u64, size: u8, value: &Value) -> Res<()> {
    let bits = integer_bits(value)?;
    let bytes = bits.to_le_bytes();
    m.write(to, &bytes[..usize::from(size)])
}

/// Work that remains after the CLR handler returns.
enum After {
    StorePlain {
        from: ManagedByRef,
        ty: TypeHandle,
        to: u64,
    },
    StoreManagedSpan {
        from: ManagedByRef,
        ty: TypeHandle,
        to: u64,
        temp_clr_ptr: usize,
        guest_orig_ptr: u64,
    },
    StoreBlittableWrapper {
        from: ManagedByRef,
        ty: TypeHandle,
        to: u64,
        temp_clr_ptr: usize,
        guest_orig_ptr: u64,
    },
    StoreScalar {
        from: ManagedByRef,
        size: u8,
        to: u64,
    },
    StoreF32 {
        from: ManagedByRef,
        to: u64,
    },
    StoreF64 {
        from: ManagedByRef,
        to: u64,
    },
    StorePointer {
        from: ManagedByRef,
        to: u64,
    },
    StoreEngine {
        from: ManagedByRef,
        to: u64,
    },
    Elements {
        array: Value,
        ty: TypeHandle,
        to: u64,
        size: usize,
    },
    AdoptEngine {
        object: Value,
        guest: u64,
    },
    AdoptNativePtr {
        object: Value,
        guest: u64,
        ptr_field: String,
        guest_offset: u64,
    },
}

impl GuestBridge {
    /// Creates a bridge over a booted guest machine, metadata-populated CLR,
    /// and Unity `Engine`, installing all matching engine calls.
    pub(super) fn new(
        mut machine: Machine,
        guest: Arc<Il2Cpp>,
        engine: Shared,
        metadata: MetadataMap,
        vm: &mut Runtime,
        image: &[u8],
    ) -> Res<(Rc<Self>, Coverage)> {
        let Some(object) = guest.class(&mut machine, "UnityEngine", "Object")? else {
            return Err(Stop::Error("the player has no UnityEngine.Object".into()));
        };
        let cached_ptr = guest.field_offset(&mut machine, object, "m_CachedPtr")?;
        let mut coverage = Coverage::default();
        let mut bound = HashMap::new();

        let found_calls = calls(image);
        let mut short_counts: HashMap<String, usize> = HashMap::new();
        for call in &found_calls {
            *short_counts.entry(call.short.clone()).or_default() += 1;
        }

        for call in found_calls {
            let Some(class) = guest_class_by_name(&guest, &mut machine, &call.owner)? else {
                continue;
            };
            let Some((is_static, result_name)) =
                guest.shape_for_params(&mut machine, class, &call.name, &call.parameters)?
            else {
                continue;
            };
            let owner_clr = call.owner.replace('/', "+");
            let param_clr: Vec<String> = call
                .parameters
                .iter()
                .map(|p| p.replace('/', "+"))
                .collect();
            let Some(handler) = vm.any_callback(&owner_clr, &call.name, &param_clr, is_static)
            else {
                coverage.unbound.push(call.signature);
                continue;
            };
            let receiver = if is_static {
                None
            } else {
                Some(call.owner.clone())
            };
            let shapes: Option<Vec<Shape>> = receiver
                .iter()
                .chain(&call.parameters)
                .map(|name| shape(vm, &guest, &mut machine, &metadata, name))
                .collect();
            let result = shape(vm, &guest, &mut machine, &metadata, &result_name);
            let (Some(shapes), Some(result)) = (shapes, result) else {
                coverage.unconverted.push(call.signature);
                continue;
            };

            guest.intercept(&mut machine, &call.signature)?;
            bound.insert(
                call.signature.clone(),
                BoundCall {
                    signature: call.signature.clone(),
                    shapes: shapes.clone(),
                    result: result.clone(),
                    handler: handler.clone(),
                },
            );
            // Also register the short `Type::Method` spelling when unambiguous.
            if short_counts.get(&call.short).copied() == Some(1) && !bound.contains_key(&call.short)
            {
                guest.intercept(&mut machine, &call.short)?;
                bound.insert(
                    call.short.clone(),
                    BoundCall {
                        signature: call.signature,
                        shapes,
                        result,
                        handler,
                    },
                );
            }
            coverage.connected += 1;
        }

        let bridge = Rc::new(Self {
            machine: RefCell::new(machine),
            guest,
            engine,
            metadata,
            runtime_slot: RefCell::new(None),
            wrappers: RefCell::new(HashMap::new()),
            native_wrappers: RefCell::new(HashMap::new()),
            synced_scripts: RefCell::new(HashSet::new()),
            cached_ptr,
            handlers: RefCell::new(bound),
            custom_handlers: RefCell::new(HashMap::new()),
        });
        Ok((bridge, coverage))
    }

    /// Registers an intercepted custom handler (e.g. `DebugLogHandler` or
    /// `PlayerLoop`) that runs without holding `machine` borrowed across calls.
    pub(super) fn register_custom(&self, name: &str, handler: CustomHandler) -> Res<()> {
        {
            let mut m = self.machine.borrow_mut();
            self.guest.intercept(&mut m, name)?;
        }
        self.custom_handlers
            .borrow_mut()
            .insert(name.to_owned(), handler);
        Ok(())
    }

    /// Installs the stateless CLR external-method fallback that routes
    /// `vm.invoke` on metadata-only IL2CPP methods into the active `GuestBridge`.
    pub(super) fn install_clr_fallback(vm: &mut Runtime) {
        vm.set_external_method_fallback(Some(Arc::new(|vm, method, args| {
            ACTIVE_BRIDGE.with(|slot| {
                let bridge = slot.borrow().clone().ok_or_else(|| {
                    ClrError::Host("IL2CPP guest method invoked with no active guest bridge".into())
                })?;
                bridge.invoke_guest_from_clr(vm, method, args)
            })
        })));
    }

    /// Drives a guest `il2cpp_runtime_invoke` call reentrantly, yielding out of
    /// `machine.borrow_mut()` on every intercepted import so handlers can call
    /// back into the guest arbitrarily deeply.
    pub(super) fn invoke_guest_reentrant(
        &self,
        method: u64,
        this: u64,
        args: &[InvokeArg<'_>],
    ) -> Res<Outcome> {
        let prepared = {
            let mut m = self.machine.borrow_mut();
            self.guest.prepare_invoke(&mut m, method, this, args)?
        };
        let returned = match self.drive_guest_call(prepared.entry, &prepared.args) {
            Ok(v) => v,
            Err(e) => {
                let mut m = self.machine.borrow_mut();
                self.guest.free_invoke(&mut m, prepared);
                return Err(e);
            }
        };
        let mut m = self.machine.borrow_mut();
        self.guest.finish_invoke(&mut m, prepared, returned)
    }

    /// Invokes a parameterless guest delegate reentrantly.
    pub(super) fn invoke_guest_delegate(&self, delegate: u64) -> Res<Outcome> {
        let method = {
            let mut m = self.machine.borrow_mut();
            let class = self.guest.class_of(&mut m, delegate)?;
            match self.guest.method_in_hierarchy(&mut m, class, "Invoke", 0)? {
                Some(meth) => meth,
                None => {
                    return Err(Stop::Error(
                        "guest delegate without a parameterless Invoke".into(),
                    ));
                }
            }
        };
        self.invoke_guest_reentrant(method, delegate, &[])
    }

    /// Drives a raw guest function call using `begin_call` / `resume_call`.
    fn drive_guest_call(&self, entry: u64, args: &[u64]) -> Res<u64> {
        let mut frame = self.machine.borrow_mut().begin_call(entry, args)?;
        loop {
            let res = self.machine.borrow_mut().resume_call(&mut frame);
            let pause = match res {
                Ok(pause) => pause,
                Err(e) => {
                    if !matches!(e, Stop::Jumped) {
                        self.machine.borrow_mut().end_call(frame);
                    }
                    return Err(e);
                }
            };
            match pause {
                Pause::Returned(val) => {
                    self.machine.borrow_mut().end_call(frame);
                    return Ok(val);
                }
                Pause::Import(name) => {
                    let out = self.dispatch_import(&name);
                    let done = self.machine.borrow_mut().complete_import(&mut frame, out);
                    if let Err(e) = done {
                        if !matches!(e, Stop::Jumped) {
                            self.machine.borrow_mut().end_call(frame);
                        }
                        return Err(e);
                    }
                }
            }
        }
    }

    fn dispatch_import(&self, name: &str) -> Res<Out> {
        if let Some(custom) = self.custom_handlers.borrow().get(name).cloned() {
            return custom(self);
        }
        let bound = self.handlers.borrow().get(name).map(|b| {
            (
                b.signature.clone(),
                b.shapes.clone(),
                b.result.clone(),
                b.handler.clone(),
            )
        });
        if let Some((signature, shapes, result_shape, handler)) = bound {
            return self.dispatch_bound_call(&signature, &shapes, &result_shape, &handler);
        }
        let mut m = self.machine.borrow_mut();
        match m.call_provided(name) {
            Some(res) => res,
            None => Err(Stop::Error(format!(
                "unhandled intercepted import {name}"
            ))),
        }
    }

    fn dispatch_bound_call(
        &self,
        signature: &str,
        shapes: &[Shape],
        result_shape: &Shape,
        handler: &HostCallback,
    ) -> Res<Out> {
        let mut rt = self.runtime_slot.borrow_mut().take().ok_or_else(|| {
            Stop::Error(format!(
                "{signature}: CLR runtime is not parked for guest engine call"
            ))
        })?;
        // Ensure `rt` is always returned to `runtime_slot` even on error.
        let outcome = (|| -> Res<Out> {
            let has_sret = result_shape.uses_sret();
            let sret = if has_sret {
                self.machine.borrow_mut().arg(0)?
            } else {
                0
            };
            let arg_offset = usize::from(has_sret);
            let mut values = Vec::with_capacity(shapes.len());
            let mut after = Vec::new();
            {
                let mut m = self.machine.borrow_mut();
                for (i, shape) in shapes.iter().enumerate() {
                    values.push(self.argument(
                        &mut m,
                        &mut rt,
                        i + arg_offset,
                        shape,
                        &mut after,
                    )?);
                }
            }
            // Machine is NOT borrowed while `handler` runs: `handler` may
            // synchronously invoke guest managed code via `rt.invoke(...)`!
            let value = match handler(&mut rt, &values) {
                Ok(v) => v,
                Err(ClrError::Managed {
                    type_name, message, ..
                }) => {
                    let mut m = self.machine.borrow_mut();
                    if m.has_export("il2cpp_exception_from_name_msg")
                        && m.has_export("il2cpp_raise_exception")
                        && m.has_export("il2cpp_get_corlib")
                    {
                        let (ns, name) = type_name
                            .rsplit_once('.')
                            .unwrap_or(("System", type_name.as_str()));
                        let mut exc = self
                            .guest
                            .exception_from_name_msg(&mut m, ns, name, &message)
                            .unwrap_or(0);
                        if exc == 0 {
                            exc = self
                                .guest
                                .exception_from_name_msg(
                                    &mut m,
                                    "System",
                                    "Exception",
                                    &format!("{type_name}: {message}"),
                                )
                                .unwrap_or(0);
                        }
                        if exc != 0 {
                            return self.guest.tail_raise_exception(&mut m, exc);
                        }
                    }
                    return Err(Stop::Error(format!(
                        "{signature}: managed {type_name}: {message}"
                    )));
                }
                Err(e) => return Err(Stop::Error(format!("{signature}: {e}"))),
            };
            let mut m = self.machine.borrow_mut();
            self.finish(&mut m, &mut rt, after)?;
            let ret = self.result(&mut m, &mut rt, result_shape, value, sret)?;
            Ok(Out::Ret(ret))
        })();
        *self.runtime_slot.borrow_mut() = Some(rt);
        outcome
    }

    /// Invokes a guest IL2CPP method on behalf of `Runtime::invoke`.
    fn invoke_guest_from_clr(
        &self,
        vm: &mut Runtime,
        method: &MethodHandle,
        args: &[Value],
    ) -> crysirror_dotnet::clr::Result<Option<Value>> {
        let map_stop = |e: Stop| ClrError::Host(format!("IL2CPP guest: {e}"));
        let (method_name, is_static, param_sigs, ret_sig, owner_ty) = {
            let asm = vm.assembly(method.assembly)?;
            let def = asm.method(method.token)?;
            let owner = TypeHandle {
                assembly: method.assembly,
                token: def.owner,
                generic_args: method.type_args.clone(),
            };
            (
                def.name.clone(),
                !def.signature.has_this,
                def.signature.params.clone(),
                def.signature.return_type.clone(),
                owner,
            )
        };

        let guest_method = match self.metadata.guest_method(method) {
            Some(ptr) => ptr,
            None => {
                let mut m = self.machine.borrow_mut();
                let Some(class) = self
                    .metadata
                    .class_for_type(vm, &self.guest, &mut m, &owner_ty)
                    .map_err(map_stop)?
                else {
                    return Err(ClrError::MissingMethod(format!(
                        "{}::{method_name}",
                        vm.type_name(&owner_ty).unwrap_or_default()
                    )));
                };
                self.guest
                    .method_in_hierarchy(&mut m, class, &method_name, param_sigs.len() as u64)
                    .map_err(map_stop)?
                    .ok_or_else(|| {
                        ClrError::MissingMethod(format!(
                            "{}::{method_name}",
                            vm.type_name(&owner_ty).unwrap_or_default()
                        ))
                    })?
            }
        };

        // Resolve receiver `this` for instance methods, syncing serialized
        // MonoBehaviour/ScriptableObject fields before non-.ctor messages.
        let (guest_this, param_values) = if is_static {
            (0u64, args)
        } else {
            let Some((first, rest)) = args.split_first() else {
                return Err(ClrError::Host(format!(
                    "missing receiver for guest method {method_name}"
                )));
            };
            let mut m = self.machine.borrow_mut();
            let this_ptr = self
                .clr_object_to_guest(&mut m, vm, first)
                .map_err(map_stop)?;
            if this_ptr != 0
                && method_name != ".ctor"
                && let Value::Object(clr_obj) = first
                && let Some(id) = self.engine.world().ok().and_then(|w| w.try_id(first))
                && self.synced_scripts.borrow_mut().insert(id)
            {
                let _ = self.sync_clr_fields_to_guest(&mut m, vm, *clr_obj, this_ptr, &owner_ty);
            }
            (this_ptr, rest)
        };

        // Resolve virtual dispatch for non-constructor instance calls.
        let resolved_method = if guest_this != 0 && method_name != ".ctor" {
            let mut m = self.machine.borrow_mut();
            self.guest
                .virtual_method(&mut m, guest_this, guest_method)
                .unwrap_or(guest_method)
        } else {
            guest_method
        };

        // Marshal CLR arguments into guest values/objects while `vm` is live.
        let mut owned_buffers: Vec<Vec<u8>> = Vec::with_capacity(param_values.len());
        let mut arg_kinds: Vec<Option<u64>> = Vec::with_capacity(param_values.len());
        {
            let mut m = self.machine.borrow_mut();
            for (val, sig) in param_values.iter().zip(&param_sigs) {
                let ty = vm.signature_type(
                    method.assembly,
                    sig,
                    &method.type_args,
                    &method.method_args,
                )?;
                if vm.value_type_handle(&ty)? {
                    let bytes = vm.native_value_image(&ty, val)?;
                    arg_kinds.push(None);
                    owned_buffers.push(bytes);
                } else {
                    let ptr = self
                        .clr_object_to_guest(&mut m, vm, val)
                        .map_err(map_stop)?;
                    arg_kinds.push(Some(ptr));
                    owned_buffers.push(Vec::new());
                }
            }
        }
        let invoke_args: Vec<InvokeArg<'_>> = arg_kinds
            .iter()
            .zip(&owned_buffers)
            .map(|(obj, buf)| match obj {
                Some(ptr) => InvokeArg::Object(*ptr),
                None => InvokeArg::Value(buf.as_slice()),
            })
            .collect();

        // Park `vm` into `runtime_slot` so guest engine calls can borrow it,
        // then run `il2cpp_runtime_invoke` reentrantly.
        let outcome = {
            let _swap = RuntimeSwapGuard::park(vm, &self.runtime_slot);
            self.invoke_guest_reentrant(resolved_method, guest_this, &invoke_args)
                .map_err(map_stop)?
        };

        match outcome {
            Outcome::Threw { class, message } => Err(ClrError::Managed {
                type_name: class,
                message,
                stack_trace: Vec::new(),
            }),
            Outcome::Returned(raw) => {
                if ret_sig.is_void() {
                    return Ok(None);
                }
                let ret_ty = vm.signature_type(
                    method.assembly,
                    &ret_sig,
                    &method.type_args,
                    &method.method_args,
                )?;
                if raw == 0 {
                    return Ok(Some(vm.default_value(&ret_ty)?));
                }
                let mut m = self.machine.borrow_mut();
                if vm.value_type_handle(&ret_ty)? {
                    // `il2cpp_runtime_invoke` boxes value-type return values.
                    let payload_ptr = self.guest.unbox(&mut m, raw).map_err(map_stop)?;
                    let size = vm.unmanaged_size(&ret_ty)?.unwrap_or(0);
                    let bytes = m.read(payload_ptr, size).map_err(map_stop)?;
                    Ok(Some(vm.native_value_from_image(&ret_ty, &bytes)?))
                } else {
                    let val = self
                        .guest_object_to_clr(&mut m, vm, raw, &ret_ty)
                        .map_err(map_stop)?;
                    Ok(Some(val))
                }
            }
        }
    }

    /// Converts a CLR reference `Value` into a guest `Il2CppObject*`.
    fn clr_object_to_guest(&self, m: &mut Machine, vm: &mut Runtime, value: &Value) -> Res<u64> {
        if value.is_null() {
            return Ok(0);
        }
        let ty = clr(vm.runtime_type(value))?;
        let name = clr(vm.type_name(&ty))?;
        if name == "System.String" {
            let units = clr(vm.string_value(value))?;
            return self
                .guest
                .new_string(m, &String::from_utf16_lossy(&units));
        }
        if name == "System.Type" || name == "System.RuntimeType" {
            if let Some(target_ty) = clr(vm.type_of_object(value))?
                && let Some(class) = self.metadata.class_for_type(vm, &self.guest, m, &target_ty)?
            {
                return self.guest.type_object(m, class);
            }
            return Ok(0);
        }
        if let Some(object_ty) = find(vm, "UnityEngine.Object")
            && clr(vm.type_assignable(&ty, &object_ty))?
        {
            return self.engine_value_to_guest(m, vm, value);
        }
        if let Some(ptr_field) = native_ptr_field(vm, &ty)
            && let Ok(Some(class)) = self.metadata.class_for_type(vm, &self.guest, m, &ty)
            && let Ok(Some(guest_offset)) = self.guest.field_offset_opt(m, class, &ptr_field)
        {
            return self.native_ptr_value_to_guest(m, vm, value, &ty, &ptr_field, guest_offset);
        }
        // Fallback: allocate a fresh guest object of the matching class if known.
        if let Some(class) = self.metadata.class_for_type(vm, &self.guest, m, &ty)? {
            return self.guest.new_object(m, class);
        }
        Ok(0)
    }

    /// Converts a guest `Il2CppObject*` into a CLR `Value` of expected `ty`.
    fn guest_object_to_clr(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        raw: u64,
        ty: &TypeHandle,
    ) -> Res<Value> {
        if raw == 0 {
            return Ok(Value::Null);
        }
        let name = clr(vm.type_name(ty))?;
        if name == "System.String" {
            let text = self.guest.string(m, raw)?;
            return Ok(Value::Object(clr(vm.string(&text))?));
        }
        if name == "System.Type" {
            if let Some(class) = self.guest.class_from_system_type(m, raw)?
                && let Some(target_ty) =
                    self.metadata.type_for_class(vm, &self.guest, m, class)?
            {
                return Ok(Value::Object(clr(vm.type_object(&target_ty))?));
            }
            return Ok(Value::Null);
        }
        if let Some(object_ty) = find(vm, "UnityEngine.Object")
            && clr(vm.type_assignable(ty, &object_ty))?
        {
            let mut after = Vec::new();
            return self.engine_object(m, vm, raw, ty, &mut after);
        }
        let guest_class = self.guest.class_of(m, raw)?;
        let actual_ty = self
            .metadata
            .type_for_class(vm, &self.guest, m, guest_class)?
            .unwrap_or_else(|| ty.clone());
        Ok(Value::Object(clr(vm.new_object(&actual_ty))?))
    }

    /// Copies serialized field values restored by `native::serial::restore` on
    /// the CLR mirror wrapper into the corresponding guest `Il2CppObject*`.
    fn sync_clr_fields_to_guest(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        clr_obj: ObjectRef,
        guest_obj: u64,
        ty: &TypeHandle,
    ) -> Res<()> {
        let fields_snapshot: Vec<(String, TypeHandle, Value)> = {
            let ObjectData::Instance { fields, .. } = clr(vm.heap.get(clr_obj))? else {
                return Ok(());
            };
            let pairs: Vec<_> = fields
                .iter()
                .map(|(fh, val)| (fh.clone(), val.clone()))
                .collect();
            let mut out = Vec::with_capacity(pairs.len());
            for (fh, val) in pairs {
                let field_name = {
                    let Ok(asm) = vm.assembly(fh.assembly) else {
                        continue;
                    };
                    let Ok(def) = asm.field(fh.token) else {
                        continue;
                    };
                    if def.name == "m_CachedPtr" || def.flags & 0x10 != 0 {
                        continue;
                    }
                    def.name.clone()
                };
                let Ok(fty) = vm.field_type(&fh) else {
                    continue;
                };
                out.push((field_name, fty, val));
            }
            out
        };

        let class = self.guest.class_of(m, guest_obj)?;
        // Collect fields across the guest class hierarchy.
        let mut guest_fields: HashMap<String, u64> = HashMap::new();
        let mut cur = Some(class);
        for _ in 0..32 {
            let Some(c) = cur else { break };
            for f in self.guest.fields(m, c)? {
                if f.flags & 0x10 == 0 {
                    guest_fields.entry(f.name).or_insert(u64::from(f.offset));
                }
            }
            cur = self.guest.class_parent(m, c)?;
        }

        let _ = ty;
        for (name, fty, val) in fields_snapshot {
            let Some(&offset) = guest_fields.get(&name) else {
                continue;
            };
            if offset == 0 {
                continue;
            }
            let slot = guest_obj + offset;
            if clr(vm.value_type_handle(&fty))? {
                if let Ok(bytes) = vm.native_value_image(&fty, &val)
                    && bytes.iter().any(|&b| b != 0)
                {
                    let _ = m.write(slot, &bytes);
                }
            } else if !val.is_null() {
                if let Ok(elem_ty) = vm
                    .array_element_type(&fty)
                    .ok_or(())
                {
                    if let Ok(arr_ptr) = self.clr_array_to_guest(m, vm, &val, &elem_ty)
                        && arr_ptr != 0
                    {
                        let _ = self.guest.set_reference(m, guest_obj, slot, arr_ptr);
                    }
                } else if let Ok(ptr) = self.clr_object_to_guest(m, vm, &val)
                    && ptr != 0
                {
                    let _ = self.guest.set_reference(m, guest_obj, slot, ptr);
                }
            }
        }
        Ok(())
    }

    fn clr_array_to_guest(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        value: &Value,
        elem_ty: &TypeHandle,
    ) -> Res<u64> {
        let values = clr(vm.array_values(value))?;
        let Some(elem_class) = self.metadata.class_for_type(vm, &self.guest, m, elem_ty)? else {
            return Ok(0);
        };
        let array = self.guest.new_array(m, elem_class, values.len() as u64)?;
        let held = self.guest.retain(m, array)?;
        let (data, _, stride) = self.guest.array(m, array)?;
        if clr(vm.value_type_handle(elem_ty))? {
            for (i, item) in values.iter().enumerate() {
                let bytes = clr(vm.native_value_image(elem_ty, item))?;
                if bytes.len() as u64 == stride {
                    m.write(data + stride * i as u64, &bytes)?;
                }
            }
        } else {
            for (i, item) in values.iter().enumerate() {
                let ptr = self.clr_object_to_guest(m, vm, item)?;
                self.guest
                    .set_reference(m, array, data + stride * i as u64, ptr)?;
            }
        }
        self.guest.release(m, held)?;
        Ok(array)
    }

    fn argument(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        i: usize,
        shape: &Shape,
        after: &mut Vec<After>,
    ) -> Res<Value> {
        let raw = match shape {
            Shape::F32 | Shape::F64 => m.float_arg(i)?,
            _ => m.arg(i)?,
        };
        Ok(match shape {
            Shape::Void => return Err(Stop::Error("void engine call argument".into())),
            Shape::Integer(size, signed) => integer(raw, *size, *signed),
            Shape::F32 => Value::F32(f32::from_bits(raw as u32)),
            Shape::F64 => Value::F64(f64::from_bits(raw)),
            Shape::Pointer => Value::NativeInt(raw as isize),
            _ if raw == 0 && !matches!(shape, Shape::Plain(..)) => Value::Null,
            Shape::Text => {
                let text = self.guest.string(m, raw)?;
                Value::Object(clr(vm.string(&text))?)
            }
            Shape::SystemType => {
                let Some(class) = self.guest.class_from_system_type(m, raw)? else {
                    return Ok(Value::Null);
                };
                let Some(ty) = self.metadata.type_for_class(vm, &self.guest, m, class)? else {
                    return Err(Stop::Error(format!(
                        "unresolved guest System.Type {}",
                        self.guest.class_full_name(m, class)?
                    )));
                };
                Value::Object(clr(vm.type_object(&ty))?)
            }
            // The Windows x64 ABI passes non-{1,2,4,8}-byte aggregates by address.
            Shape::Plain(ty, size) => {
                let bytes = if matches!(size, 1 | 2 | 4 | 8) {
                    raw.to_le_bytes()[..*size].to_vec()
                } else {
                    m.read(raw, *size)?
                };
                clr(vm.native_value_from_image(ty, &bytes))?
            }
            Shape::PlainRef(ty, size) => {
                let bytes = m.read(raw, *size)?;
                let value = clr(vm.native_value_from_image(ty, &bytes))?;
                let boxed = clr(clr(vm.box_value(value, ty))?.as_object())?;
                let from = ManagedByRef::Boxed(boxed);
                after.push(After::StorePlain {
                    from: from.clone(),
                    ty: ty.clone(),
                    to: raw,
                });
                Value::ByRef(from)
            }
            Shape::ManagedSpanRef(ty, size) => {
                let mut bytes = m.read(raw, (*size).max(12))?;
                let guest_begin = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
                let len = i32::from_le_bytes(bytes[8..12].try_into().unwrap());
                let mut temp_clr_ptr = 0usize;
                if guest_begin > 1 && len > 0 {
                    let n = len as usize;
                    let data = m
                        .read(guest_begin, n.saturating_mul(2))
                        .or_else(|_| m.read(guest_begin, n))?;
                    temp_clr_ptr = clr(vm.allocate_domain_storage(data.len().max(2), 16))?;
                    clr(vm.write_native(temp_clr_ptr, &data))?;
                    bytes[0..8].copy_from_slice(&(temp_clr_ptr as u64).to_le_bytes());
                }
                let value = clr(vm.native_value_from_image(ty, &bytes[..*size]))?;
                let boxed = clr(clr(vm.box_value(value, ty))?.as_object())?;
                let from = ManagedByRef::Boxed(boxed);
                after.push(After::StoreManagedSpan {
                    from: from.clone(),
                    ty: ty.clone(),
                    to: raw,
                    temp_clr_ptr,
                    guest_orig_ptr: guest_begin,
                });
                Value::ByRef(from)
            }
            Shape::BlittableArrayRef(ty, size) | Shape::BlittableListRef(ty, size) => {
                let mut bytes = m.read(raw, (*size).max(16))?;
                let guest_data = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
                let count = i32::from_le_bytes(bytes[8..12].try_into().unwrap());
                let mut temp_clr_ptr = 0usize;
                if guest_data > 1 && count > 0 {
                    // Copy leading elements (assume up to 16 bytes per element if readable,
                    // falling back to 4 then 1 byte per element for tight buffers).
                    let n = count as usize;
                    let data = m
                        .read(guest_data, n.saturating_mul(16))
                        .or_else(|_| m.read(guest_data, n.saturating_mul(4)))
                        .or_else(|_| m.read(guest_data, n))?;
                    temp_clr_ptr = clr(vm.allocate_domain_storage(data.len().max(16), 16))?;
                    clr(vm.write_native(temp_clr_ptr, &data))?;
                    bytes[0..8].copy_from_slice(&(temp_clr_ptr as u64).to_le_bytes());
                }
                let value = clr(vm.native_value_from_image(ty, &bytes[..*size]))?;
                let boxed = clr(clr(vm.box_value(value, ty))?.as_object())?;
                let from = ManagedByRef::Boxed(boxed);
                after.push(After::StoreBlittableWrapper {
                    from: from.clone(),
                    ty: ty.clone(),
                    to: raw,
                    temp_clr_ptr,
                    guest_orig_ptr: guest_data,
                });
                Value::ByRef(from)
            }
            Shape::ScalarRef(size, signed) => {
                let bytes = m.read(raw, usize::from(*size))?;
                let mut padded = [0u8; 8];
                padded[..bytes.len()].copy_from_slice(&bytes);
                let value = integer(u64::from_le_bytes(padded), *size, *signed);
                let ty = vm.builtin(if *size == 8 { "System.Int64" } else { "System.Int32" });
                let boxed = clr(clr(vm.box_value(value, &ty))?.as_object())?;
                let from = ManagedByRef::Boxed(boxed);
                after.push(After::StoreScalar {
                    from: from.clone(),
                    size: *size,
                    to: raw,
                });
                Value::ByRef(from)
            }
            Shape::F32Ref => {
                let val = Value::F32(f32::from_bits(m.r32(raw)?));
                let ty = vm.builtin("System.Single");
                let boxed = clr(clr(vm.box_value(val, &ty))?.as_object())?;
                let from = ManagedByRef::Boxed(boxed);
                after.push(After::StoreF32 {
                    from: from.clone(),
                    to: raw,
                });
                Value::ByRef(from)
            }
            Shape::F64Ref => {
                let val = Value::F64(f64::from_bits(m.r64(raw)?));
                let ty = vm.builtin("System.Double");
                let boxed = clr(clr(vm.box_value(val, &ty))?.as_object())?;
                let from = ManagedByRef::Boxed(boxed);
                after.push(After::StoreF64 {
                    from: from.clone(),
                    to: raw,
                });
                Value::ByRef(from)
            }
            Shape::PointerRef => {
                let val = Value::NativeInt(m.r64(raw)? as isize);
                let ty = vm.builtin("System.IntPtr");
                let boxed = clr(clr(vm.box_value(val, &ty))?.as_object())?;
                let from = ManagedByRef::Boxed(boxed);
                after.push(After::StorePointer {
                    from: from.clone(),
                    to: raw,
                });
                Value::ByRef(from)
            }
            Shape::PlainArray(ty, size) => {
                let (data, length, stride) = self.guest.array(m, raw)?;
                if stride != *size as u64 {
                    return Err(Stop::Error(format!(
                        "guest array elements have {stride} bytes, not {size}"
                    )));
                }
                let bytes = m.read(data, *size * length as usize)?;
                let mut values = Vec::with_capacity(length as usize);
                for element in bytes.chunks_exact((*size).max(1)) {
                    values.push(clr(vm.native_value_from_image(ty, element))?);
                }
                let array = Value::Object(clr(vm.new_array(ty.clone(), values))?);
                after.push(After::Elements {
                    array: array.clone(),
                    ty: ty.clone(),
                    to: data,
                    size: *size,
                });
                array
            }
            Shape::StringArray => {
                let (data, length, stride) = self.guest.array(m, raw)?;
                let mut values = Vec::with_capacity(length as usize);
                for idx in 0..length {
                    let elem = m.r64(data + stride * idx)?;
                    if elem == 0 {
                        values.push(Value::Null);
                    } else {
                        let s = self.guest.string(m, elem)?;
                        values.push(Value::Object(clr(vm.string(&s))?));
                    }
                }
                let str_ty = vm.builtin("System.String");
                Value::Object(clr(vm.new_array(str_ty, values))?)
            }
            Shape::Engine(ty) => self.engine_object(m, vm, raw, ty, after)?,
            Shape::EngineRef(ty) => {
                let current_ptr = m.r64(raw)?;
                let initial = if current_ptr == 0 {
                    Value::Null
                } else {
                    self.engine_object(m, vm, current_ptr, ty, after)?
                };
                let arr_elem = ty.clone();
                let arr = clr(vm.new_array(arr_elem, vec![initial]))?;
                let from = ManagedByRef::ArrayElement {
                    array: arr,
                    index: 0,
                };
                after.push(After::StoreEngine {
                    from: from.clone(),
                    to: raw,
                });
                Value::ByRef(from)
            }
            Shape::EngineArray(ty) => {
                let (data, length, stride) = self.guest.array(m, raw)?;
                let mut values = Vec::with_capacity(length as usize);
                for idx in 0..length {
                    let elem = m.r64(data + stride * idx)?;
                    if elem == 0 {
                        values.push(Value::Null);
                    } else {
                        values.push(self.engine_object(m, vm, elem, ty, after)?);
                    }
                }
                Value::Object(clr(vm.new_array(ty.clone(), values))?)
            }
            Shape::NativePtr {
                ty,
                ptr_field,
                guest_offset,
            } => {
                let ptr = m.r64(raw + *guest_offset)?;
                let obj = clr(vm.new_object(ty))?;
                if ptr == 0 {
                    after.push(After::AdoptNativePtr {
                        object: Value::Object(obj),
                        guest: raw,
                        ptr_field: ptr_field.clone(),
                        guest_offset: *guest_offset,
                    });
                } else {
                    clr(vm.set_field(obj, ptr_field, Value::NativeInt(ptr as isize)))?;
                }
                Value::Object(obj)
            }
        })
    }

    fn engine_object(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        guest: u64,
        ty: &TypeHandle,
        after: &mut Vec<After>,
    ) -> Res<Value> {
        let id = m.r64(guest + self.cached_ptr)? as i64 as i32;
        if id == 0 {
            // A constructor passes the fresh wrapper it is about to bind.
            let object = Value::Object(clr(vm.new_object(ty))?);
            after.push(After::AdoptEngine {
                object: object.clone(),
                guest,
            });
            return Ok(object);
        }
        // Prefer the canonical CLR wrapper registered in `Engine::world()` so
        // `World::id()` resolves it without creating a duplicate unregistered object.
        if let Ok(world) = self.engine.world()
            && let Ok(existing) = world.wrapper(id)
        {
            return Ok(existing);
        }
        let object = clr(vm.new_object(ty))?;
        let _ = vm.set_field(object, "m_CachedPtr", Value::NativeInt(id as isize));
        Ok(Value::Object(object))
    }

    fn engine_id(&self, vm: &mut Runtime, object: &Value) -> Res<i32> {
        if let Ok(world) = self.engine.world()
            && let Some(id) = world.try_id(object)
        {
            return Ok(id);
        }
        match clr(vm.get_field(clr(object.as_object())?, "m_CachedPtr"))? {
            Value::NativeInt(id) => Ok(id as i32),
            other => Ok(integer_bits(&other)? as i32),
        }
    }

    fn engine_value_to_guest(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        value: &Value,
    ) -> Res<u64> {
        let id = self.engine_id(vm, value)?;
        if id == 0 {
            return Ok(0);
        }
        let known = self.wrappers.borrow().get(&id).copied();
        if let Some(handle) = known {
            return self.guest.target(m, handle);
        }
        let ty = clr(vm.runtime_type(value))?;
        let class = self.class_for(m, vm, &ty)?;
        let object = self.guest.new_object(m, class)?;
        m.w64(object + self.cached_ptr, id as i64 as u64)?;
        let handle = self.guest.retain(m, object)?;
        self.wrappers.borrow_mut().insert(id, handle);
        Ok(object)
    }

    fn native_ptr_value_to_guest(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        value: &Value,
        ty: &TypeHandle,
        ptr_field: &str,
        guest_offset: u64,
    ) -> Res<u64> {
        let ptr = match clr(vm.get_field(clr(value.as_object())?, ptr_field))? {
            Value::NativeInt(p) => p as u64,
            other => integer_bits(&other)?,
        };
        let actual_ty = clr(vm.runtime_type(value)).unwrap_or_else(|_| ty.clone());
        let class = self.class_for(m, vm, &actual_ty)?;
        if ptr != 0
            && let Some(handle) = self.native_wrappers.borrow().get(&(class, ptr)).copied()
        {
            return self.guest.target(m, handle);
        }
        let object = self.guest.new_object(m, class)?;
        m.w64(object + guest_offset, ptr)?;
        if ptr != 0 {
            let handle = self.guest.retain(m, object)?;
            self.native_wrappers.borrow_mut().insert((class, ptr), handle);
        }
        Ok(object)
    }

    fn finish(&self, m: &mut Machine, vm: &mut Runtime, after: Vec<After>) -> Res<()> {
        for step in after {
            match step {
                After::StorePlain { from, ty, to } => {
                    let value = clr(vm.read_byref(&from))?;
                    let bytes = clr(vm.native_value_image(&ty, &value))?;
                    m.write(to, &bytes)?;
                }
                After::StoreManagedSpan {
                    from,
                    ty,
                    to,
                    temp_clr_ptr,
                    guest_orig_ptr,
                } => {
                    let value = clr(vm.read_byref(&from))?;
                    let mut bytes = clr(vm.native_value_image(&ty, &value))?;
                    if bytes.len() >= 12 {
                        let new_ptr = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
                        let new_len = i32::from_le_bytes(bytes[8..12].try_into().unwrap());
                        if new_ptr == temp_clr_ptr as u64 {
                            bytes[0..8].copy_from_slice(&guest_orig_ptr.to_le_bytes());
                        } else if new_ptr > 1 && new_len > 0 {
                            let n = new_len as usize;
                            let out_data = vm
                                .read_native(new_ptr as usize, n.saturating_mul(2))
                                .or_else(|_| vm.read_native(new_ptr as usize, n));
                            if let Ok(data) = out_data {
                                let guest_buf = m.alloc(data.len().max(2) as u64)?;
                                m.write(guest_buf, &data)?;
                                bytes[0..8].copy_from_slice(&guest_buf.to_le_bytes());
                            }
                        }
                    }
                    m.write(to, &bytes)?;
                    if temp_clr_ptr != 0 {
                        let _ = vm.release_domain_storage(temp_clr_ptr);
                    }
                }
                After::StoreBlittableWrapper {
                    from,
                    ty,
                    to,
                    temp_clr_ptr,
                    guest_orig_ptr,
                } => {
                    let value = clr(vm.read_byref(&from))?;
                    let mut bytes = clr(vm.native_value_image(&ty, &value))?;
                    if bytes.len() >= 12 {
                        let new_ptr = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
                        let new_size = i32::from_le_bytes(bytes[8..12].try_into().unwrap());
                        if new_ptr == temp_clr_ptr as u64 {
                            bytes[0..8].copy_from_slice(&guest_orig_ptr.to_le_bytes());
                        } else if new_ptr > 1 && new_size > 0 {
                            let n = new_size as usize;
                            let out_data = vm
                                .read_native(new_ptr as usize, n.saturating_mul(4))
                                .or_else(|_| vm.read_native(new_ptr as usize, n));
                            if let Ok(data) = out_data {
                                let guest_buf = m.alloc(data.len().max(4) as u64)?;
                                m.write(guest_buf, &data)?;
                                bytes[0..8].copy_from_slice(&guest_buf.to_le_bytes());
                            }
                        }
                    }
                    m.write(to, &bytes)?;
                    if temp_clr_ptr != 0 {
                        let _ = vm.release_domain_storage(temp_clr_ptr);
                    }
                }
                After::StoreScalar { from, size, to } => {
                    let value = clr(vm.read_byref(&from))?;
                    write_scalar(m, to, size, &value)?;
                }
                After::StoreF32 { from, to } => {
                    let value = clr(vm.read_byref(&from))?;
                    m.w32(to, f32_bits(&value)?)?;
                }
                After::StoreF64 { from, to } => {
                    let value = clr(vm.read_byref(&from))?;
                    m.w64(to, f64_bits(&value)?)?;
                }
                After::StorePointer { from, to } => {
                    let value = clr(vm.read_byref(&from))?;
                    let bits = match value {
                        Value::NativeInt(p) => p as u64,
                        other => integer_bits(&other)?,
                    };
                    m.w64(to, bits)?;
                }
                After::StoreEngine { from, to } => {
                    let value = clr(vm.read_byref(&from))?;
                    let ptr = if value.is_null() {
                        0
                    } else {
                        self.engine_value_to_guest(m, vm, &value)?
                    };
                    m.w64(to, ptr)?;
                }
                After::Elements {
                    array,
                    ty,
                    to,
                    size,
                } => {
                    for (i, value) in clr(vm.array_values(&array))?.iter().enumerate() {
                        let bytes = clr(vm.native_value_image(&ty, value))?;
                        m.write(to + (i * size) as u64, &bytes)?;
                    }
                }
                After::AdoptEngine { object, guest } => {
                    let id = self.engine_id(vm, &object)?;
                    if id != 0 {
                        m.w64(guest + self.cached_ptr, id as i64 as u64)?;
                        let handle = self.guest.retain(m, guest)?;
                        self.wrappers.borrow_mut().insert(id, handle);
                    }
                }
                After::AdoptNativePtr {
                    object,
                    guest,
                    ptr_field,
                    guest_offset,
                } => {
                    let ptr = match clr(vm.get_field(clr(object.as_object())?, &ptr_field))? {
                        Value::NativeInt(p) => p as u64,
                        other => integer_bits(&other)?,
                    };
                    if ptr != 0 {
                        m.w64(guest + guest_offset, ptr)?;
                        let class = self.guest.class_of(m, guest)?;
                        let handle = self.guest.retain(m, guest)?;
                        self.native_wrappers.borrow_mut().insert((class, ptr), handle);
                    }
                }
            }
        }
        Ok(())
    }

    fn result(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        shape: &Shape,
        value: Option<Value>,
        sret: u64,
    ) -> Res<u64> {
        let Some(value) = value else {
            return Ok(if shape.uses_sret() { sret } else { 0 });
        };
        Ok(match shape {
            Shape::Void => 0,
            Shape::Integer(size, signed) => integer_result(&value, *size, *signed)?,
            Shape::F32 => {
                m.return_float(u64::from(f32_bits(&value)?));
                0
            }
            Shape::F64 => {
                m.return_float(f64_bits(&value)?);
                0
            }
            Shape::Pointer => match value {
                Value::NativeInt(p) => p as u64,
                Value::Null => 0,
                other => integer_bits(&other)?,
            },
            _ if value.is_null() => 0,
            Shape::Text => {
                let units = clr(vm.string_value(&value))?;
                self.guest
                    .new_string(m, &String::from_utf16_lossy(&units))?
            }
            Shape::SystemType => {
                let Some(ty) = clr(vm.type_of_object(&value))? else {
                    return Ok(0);
                };
                let class = self.class_for(m, vm, &ty)?;
                self.guest.type_object(m, class)?
            }
            Shape::Plain(ty, size) => {
                let mut bytes = clr(vm.native_value_image(ty, &value))?;
                if matches!(size, 1 | 2 | 4 | 8) {
                    bytes.resize(8, 0);
                    u64::from_le_bytes(bytes.try_into().unwrap_or_default())
                } else {
                    // Windows x64 ABI: copy aggregate into caller's hidden buffer
                    // and return that buffer pointer in RAX.
                    m.write(sret, &bytes)?;
                    sret
                }
            }
            Shape::PlainRef(..)
            | Shape::ManagedSpanRef(..)
            | Shape::BlittableArrayRef(..)
            | Shape::BlittableListRef(..)
            | Shape::ScalarRef(..)
            | Shape::F32Ref
            | Shape::F64Ref
            | Shape::PointerRef
            | Shape::EngineRef(..) => {
                return Err(Stop::Error("engine call returns a reference".into()));
            }
            Shape::PlainArray(ty, size) => {
                let values = clr(vm.array_values(&value))?;
                let class = self.class_for(m, vm, ty)?;
                let array = self.guest.new_array(m, class, values.len() as u64)?;
                let (data, ..) = self.guest.array(m, array)?;
                for (i, value) in values.iter().enumerate() {
                    let bytes = clr(vm.native_value_image(ty, value))?;
                    m.write(data + (i * size) as u64, &bytes)?;
                }
                array
            }
            Shape::StringArray => {
                let values = clr(vm.array_values(&value))?;
                let Some(class) = self.guest.class(m, "System", "String")? else {
                    return Err(Stop::Error("guest has no System.String".into()));
                };
                let array = self.guest.new_array(m, class, values.len() as u64)?;
                let held = self.guest.retain(m, array)?;
                let (data, _, stride) = self.guest.array(m, array)?;
                for (i, item) in values.iter().enumerate() {
                    if !item.is_null() {
                        let units = clr(vm.string_value(item))?;
                        let s = self
                            .guest
                            .new_string(m, &String::from_utf16_lossy(&units))?;
                        self.guest
                            .set_reference(m, array, data + stride * i as u64, s)?;
                    }
                }
                self.guest.release(m, held)?;
                array
            }
            Shape::Engine(_) => self.engine_value_to_guest(m, vm, &value)?,
            Shape::EngineArray(elem_ty) => {
                let values = clr(vm.array_values(&value))?;
                let class = self.class_for(m, vm, elem_ty)?;
                let array = self.guest.new_array(m, class, values.len() as u64)?;
                let held = self.guest.retain(m, array)?;
                let (data, _, stride) = self.guest.array(m, array)?;
                for (i, item) in values.iter().enumerate() {
                    if !item.is_null() {
                        let ptr = self.engine_value_to_guest(m, vm, item)?;
                        self.guest
                            .set_reference(m, array, data + stride * i as u64, ptr)?;
                    }
                }
                self.guest.release(m, held)?;
                array
            }
            Shape::NativePtr {
                ty,
                ptr_field,
                guest_offset,
            } => self.native_ptr_value_to_guest(m, vm, &value, ty, ptr_field, *guest_offset)?,
        })
    }

    fn class_for(&self, m: &mut Machine, vm: &Runtime, ty: &TypeHandle) -> Res<u64> {
        match self.metadata.class_for_type(vm, &self.guest, m, ty)? {
            Some(class) => Ok(class),
            None => Err(Stop::Error(format!(
                "the player stripped {}",
                vm.type_name(ty).unwrap_or_default()
            ))),
        }
    }
}

#[test]
fn signatures_are_read_from_the_image() {
    let found = calls(
        b"\0UnityEngine.Time::get_time()\0junk\0UnityEngine.A/B::Set(System.Int32,X<Y,Z>&)\0UnityEngine.Text\0",
    );
    assert_eq!(found.len(), 2);
    let nested = found.iter().find(|c| c.owner == "UnityEngine.A/B").unwrap();
    assert_eq!(
        (nested.name.as_str(), nested.parameters.as_slice()),
        (
            "Set",
            &["System.Int32".to_owned(), "X<Y,Z>&".to_owned()][..]
        )
    );
    assert!(
        found
            .iter()
            .any(|c| c.name == "get_time" && c.parameters.is_empty())
    );
}
