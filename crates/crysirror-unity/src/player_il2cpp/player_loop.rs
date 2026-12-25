// SPDX-License-Identifier: MPL-2.0
//! `UnityEngine.LowLevel.PlayerLoop` over arrays in guest memory. The array
//! is the preorder walk of the tree; `numSubSystems` counts descendants.
use super::engine_calls::GuestBridge;
use crate::native::bind::playerloop::PHASES;
use crysirror_guest_x64::{
    Machine, Out, Res,
    il2cpp::{Handle, Il2Cpp, Outcome},
};
use std::{cell::Cell, rc::Rc, sync::Arc};

const NAMESPACES: [(&str, &str); 2] = [
    ("UnityEngine.LowLevel", "UnityEngine.PlayerLoop"),
    (
        "UnityEngine.Experimental.LowLevel",
        "UnityEngine.Experimental.PlayerLoop",
    ),
];

struct Layout {
    class: u64,
    ty: u64,
    delegate: u64,
    function: u64,
    children: u64,
}

pub(super) struct PlayerLoop {
    vm: Arc<Il2Cpp>,
    layout: Layout,
    phases: &'static str,
    /// The array the game set; the default loop applies until then.
    custom: Cell<Option<Handle>>,
}

impl PlayerLoop {
    /// Binds the engine calls on `bridge`; `None` when the player stripped the API.
    pub(super) fn install(bridge: &Rc<GuestBridge>) -> Res<Option<Rc<Self>>> {
        let vm = bridge.guest.clone();
        for (api, phases) in NAMESPACES {
            let layout = {
                let mut m = bridge.machine.borrow_mut();
                let Some(class) = vm.class(&mut m, api, "PlayerLoopSystemInternal")? else {
                    continue;
                };
                Layout {
                    class,
                    ty: vm.value_offset(&mut m, class, "type")?,
                    delegate: vm.value_offset(&mut m, class, "updateDelegate")?,
                    function: vm.value_offset(&mut m, class, "updateFunction")?,
                    children: vm.value_offset(&mut m, class, "numSubSystems")?,
                }
            };
            let this = Rc::new(Self {
                vm: vm.clone(),
                layout,
                phases,
                custom: Cell::new(None),
            });

            for suffix in ["", "()"] {
                let own = this.clone();
                bridge.register_custom(
                    &format!("{api}.PlayerLoop::GetDefaultPlayerLoopInternal{suffix}"),
                    Rc::new(move |b| {
                        let mut m = b.machine.borrow_mut();
                        Ok(Out::Ret(own.default(&mut m)?))
                    }),
                )?;
                let own = this.clone();
                bridge.register_custom(
                    &format!("{api}.PlayerLoop::GetCurrentPlayerLoopInternal{suffix}"),
                    Rc::new(move |b| {
                        let mut m = b.machine.borrow_mut();
                        Ok(Out::Ret(match own.custom.get() {
                            Some(set) => own.vm.target(&mut m, set)?,
                            None => own.default(&mut m)?,
                        }))
                    }),
                )?;
            }
            for suffix in [
                "",
                &format!("({api}.PlayerLoopSystemInternal[])"),
            ] {
                let own = this.clone();
                bridge.register_custom(
                    &format!("{api}.PlayerLoop::SetPlayerLoopInternal{suffix}"),
                    Rc::new(move |b| {
                        let mut m = b.machine.borrow_mut();
                        let array = m.arg(0)?;
                        let set = if array == 0 {
                            None
                        } else {
                            Some(own.vm.retain(&mut m, array)?)
                        };
                        if let Some(old) = own.custom.replace(set) {
                            own.vm.release(&mut m, old)?;
                        }
                        Ok(Out::Ret(0))
                    }),
                )?;
            }
            return Ok(Some(this));
        }
        Ok(None)
    }

    fn default(&self, m: &mut Machine) -> Res<u64> {
        // (type, has a native step, descendants)
        let mut entries = vec![(0, false, 0)];
        for phase in PHASES {
            let Some(class) = self.vm.class(m, self.phases, phase)? else {
                continue;
            };
            let systems = self.vm.nested(m, class)?;
            entries.push((self.vm.type_object(m, class)?, false, systems.len() as u32));
            for (_, system) in systems {
                entries.push((self.vm.type_object(m, system)?, true, 0));
            }
        }
        entries[0].2 = entries.len() as u32 - 1;
        let array = self
            .vm
            .new_array(m, self.layout.class, entries.len() as u64)?;
        let held = self.vm.retain(m, array)?;
        let (data, _, size) = self.vm.array(m, array)?;
        for (i, (ty, native, children)) in entries.into_iter().enumerate() {
            let at = data + size * i as u64;
            if ty != 0 {
                self.vm.set_reference(m, array, at + self.layout.ty, ty)?;
            }
            m.w64(at + self.layout.function, native.into())?;
            m.w32(at + self.layout.children, children)?;
        }
        self.vm.release(m, held)?;
        Ok(array)
    }

    /// Runs the managed systems of one frame in order, reporting exceptions.
    pub(super) fn frame(&self, bridge: &Rc<GuestBridge>, failed: &mut Vec<String>) -> Res<usize> {
        let Some(set) = self.custom.get() else {
            return Ok(0);
        };
        let (held, delegates) = {
            let mut m = bridge.machine.borrow_mut();
            let array = self.vm.target(&mut m, set)?;
            // A system may set another loop; this frame finishes the old one.
            let held = self.vm.retain(&mut m, array)?;
            let (data, length, size) = self.vm.array(&mut m, array)?;
            let mut delegates = Vec::new();
            for i in 0..length {
                let delegate = m.r64(data + size * i + self.layout.delegate)?;
                if delegate != 0 {
                    delegates.push((i, delegate));
                }
            }
            (held, delegates)
        };
        let mut ran = 0;
        for (i, delegate) in delegates {
            ran += 1;
            if let Outcome::Threw { message, .. } = bridge.invoke_guest_delegate(delegate)? {
                failed.push(format!(
                    "player loop system {i}: {}",
                    message.lines().next().unwrap_or("")
                ));
            }
        }
        {
            let mut m = bridge.machine.borrow_mut();
            self.vm.release(&mut m, held)?;
        }
        Ok(ran)
    }
}
