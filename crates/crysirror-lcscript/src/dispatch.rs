// SPDX-License-Identifier: MPL-2.0
//! Validate each native call before publication. Only commit a PC and its
//! operands when the client has accepted the corresponding host request.
use super::*;
use crate::cpu::{Address, Op};
use Operand::{Bool, Int, Object, Ref, Str};
use crysirror_core::service::EngineQuery;
pub(super) const VOICE: u32 = 1;
pub(super) const CONFIRM: u64 = buttons::ENTER | buttons::SPACE | buttons::MOUSE_LEFT;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Wait {
    #[default]
    None,
    Text,
    // SYS 44 can suspend between the wait and clear controls. Keep the
    // target with the continuation across snapshots and menu callbacks.
    TextClear {
        slot: Option<u32>,
    },
    Backlog,
    Dialog {
        widget: u16,
        mode: bool,
        dest: Option<Address>,
    },
    Choice {
        widget: u16,
        dest: Address,
        count: u8,
    },
    Grid {
        dest: Address,
        #[serde(default)]
        cancel: bool,
    },
    Timer {
        deadline: u64,
        skippable: bool,
    },
}

impl Wait {
    pub(super) fn is_text(self) -> bool {
        matches!(self, Self::Text | Self::TextClear { .. })
    }
}

fn event(h: &mut dyn HostServices, id: ClientId, widget: u16, count: u8) -> Result<Option<u32>> {
    let bytes = h.query_engine(id, EngineQuery::DialogEvents)?;
    ensure!(bytes.len() <= 65536, "SNX dialog event size");
    for e in serde_json::from_slice::<Vec<serde_json::Value>>(&bytes)? {
        if e["kind"] == "dialog_result"
            && e["widget"]["owner"] == id.0
            && e["widget"]["id"] == widget
        {
            let value = e["value"].as_f64().context("invalid SNX dialog result")?;
            ensure!(
                value.fract() == 0. && value >= 1. && value <= f64::from(count),
                "SNX dialog button outside range"
            );
            return Ok(Some(value as u32 - 1));
        }
    }
    Ok(None)
}

impl State {
    fn resume(
        &mut self,
        pressed: u64,
        h: &mut dyn HostServices,
        id: ClientId,
    ) -> Result<Option<VmYield>> {
        match self.wait {
            Wait::None => {}
            // Only poll_dialogue can consume an advance (including auto/skip).
            Wait::Text | Wait::TextClear { .. } | Wait::Grid { .. } | Wait::Backlog => {
                return Ok(Some(VmYield::WaitForInput));
            }
            Wait::Timer {
                deadline,
                skippable,
            } => {
                if h.now_ms() < deadline && !(skippable && pressed & buttons::MOUSE_LEFT != 0) {
                    // WaitUntil gates execution in the scheduler even on input.
                    return Ok(Some(if skippable {
                        VmYield::BudgetExhausted
                    } else {
                        VmYield::WaitUntil(deadline)
                    }));
                }
            }
            Wait::Dialog { widget, mode, dest } => {
                let Some(choice) = event(h, id, widget, if mode { 2 } else { 1 })? else {
                    return Ok(Some(VmYield::WaitForInput));
                };
                if let Some(address) = dest {
                    self.regs.store(address, Int(u32::from(choice == 0)))?;
                }
            }
            Wait::Choice {
                widget,
                dest,
                count,
            } => {
                let Some(index) = event(h, id, widget, count)? else {
                    return Ok(Some(VmYield::WaitForInput));
                };
                self.regs.store(dest, Int(index))?;
            }
        }
        self.wait = Wait::None;
        Ok(None)
    }
    pub(super) fn validate(&self, s: &Script) -> Result<()> {
        self.check_limits()?;
        self.strings.validate(s.memory.as_ref())?;
        ensure!(
            self.pc <= s.len() && self.stack.len() <= MAX_STACK,
            "invalid SNX cursor or stack size"
        );
        for &op in &self.stack {
            match op {
                Str(offset) => {
                    self.strings.view(s).raw_string(offset)?;
                }
                Ref(addr) => {
                    addr.check()?;
                    if let Some(mem) = &s.memory {
                        mem.check(addr)?;
                    }
                }

                Operand::Discard => ensure!(
                    self.pc < s.len() && s.instruction(self.pc) == Instruction::Core(Op::Pop),
                    "invalid discarded result"
                ),
                _ => {}
            }
        }
        let prev = self.pc.checked_sub(1).map(|pc| s.instruction(pc));
        match self.wait {
            Wait::None => {}
            Wait::Backlog => ensure!(
                prev == Some(Instruction::Dialogue(82)) && self.dialogue.in_history(),
                "invalid SNX history wait"
            ),
            Wait::Grid { dest, .. } => {
                ensure!(
                    matches!(prev, Some(Instruction::Grid(70 | 109))),
                    "invalid SNX menu wait"
                );
                dest.numeric()?;
                self.regs.can_write(dest)?;
                self.graphics.check_menu()?;
            }
            Wait::Text | Wait::TextClear { .. } => {
                ensure!(prev == Some(Instruction::Text), "invalid SNX text wait");
                if let Wait::TextClear { slot: Some(slot) } = self.wait {
                    self.text_slots.check_slot(slot)?;
                }
            }
            Wait::Dialog { widget, mode, dest } => {
                ensure!(
                    widget != 0
                        && self.dialog_seq == widget
                        && prev == Some(Instruction::Dialog)
                        && (!mode || dest.is_some()),
                    "invalid SNX dialog wait"
                );
                if let Some(addr) = dest {
                    addr.numeric()?;
                    self.regs.can_write(addr)?;
                }
            }
            Wait::Choice {
                widget,
                dest,
                count,
            } => {
                ensure!(
                    widget != 0
                        && self.dialog_seq == widget
                        && prev == Some(Instruction::Choice)
                        && (1..=8).contains(&count),
                    "invalid SNX selection"
                );
                dest.numeric()?;
                self.regs.can_write(dest)?;
            }
            Wait::Timer { skippable, .. } => ensure!(
                prev == Some(Instruction::Timer { skippable })
                    || prev == Some(Instruction::SequenceWait)
                    || (!skippable && prev == Some(Instruction::EffectWait)),
                "invalid SNX timer"
            ),
        }
        Ok(())
    }
    // Official compiled statements discard SYS results with 0Ch. Keep an
    // explicit non-value instead of inventing an integer for the return ABI.
    pub(super) fn discard_result(&mut self, s: &Script) {
        if self.pc < s.len() && s.instruction(self.pc) == Instruction::Core(Op::Pop) {
            self.stack.push(Operand::Discard);
        }
    }
    // RCLICK uses numeric and boolean lvalues for both source coordinates
    // and the enabled state. Capture the current values at each menu update.
    fn grid_values(&self, args: &[Operand]) -> Result<Vec<Operand>> {
        args.iter()
            .map(|&v| {
                if let Ref(a) = v {
                    self.regs.get(a)
                } else {
                    Ok(v)
                }
            })
            .collect()
    }
    fn next_widget(&self) -> u16 {
        self.dialog_seq.checked_add(1).unwrap_or(1)
    }
}

pub(super) fn font(h: &mut dyn HostServices, id: ClientId, name: Option<&str>) -> Result<String> {
    let Some(family) = name else {
        return Ok("default".into());
    };
    ensure!(
        !family.is_empty() && family.len() <= 512 && !family.contains('\n'),
        "invalid SNX font name"
    );
    h.font_library(id)?
        .resolve_alias(family)?
        .with_context(|| format!("unavailable SNX font {family}"))
}

pub(super) fn asset(script: strings::View<'_>, offset: u32) -> Result<VfsPath> {
    let name = script.text(offset)?.replace('\\', "/");
    let path = VfsPath::new(Mount::Asset, &name)?;
    ensure!(path.relative() == name, "noncanonical SNX asset path");
    Ok(path)
}

pub(super) fn submit(
    h: &mut dyn HostServices,
    id: ClientId,
    commands: serde_json::Value,
) -> Result<()> {
    h.submit_engine(id, 1, &serde_json::to_vec(&commands)?)?;
    Ok(())
}

impl Vm {
    fn system(&mut self, ins: Instruction, h: &mut dyn HostServices) -> Result<()> {
        let script = self.script.as_ref().context("SNX not ready")?;
        let s = self.state.strings.view(script);
        let id = self.id;
        let [w, height] = self.config.canvas;
        let font_name = self.state.font.as_deref();
        let args = &self.state.stack;
        let mut used = args.len();
        match (ins, args.as_slice()) {
            (Instruction::Timer { skippable }, [Int(n)]) => {
                ensure!(*n <= i32::MAX as u32, "negative SNX wait");
                self.state.wait = Wait::Timer {
                    deadline: if skippable && *n == 0 {
                        u64::MAX
                    } else {
                        h.now_ms().saturating_add(u64::from(*n))
                    },
                    skippable,
                };
            }
            (Instruction::StringOp(op), values) => {
                self.state
                    .strings
                    .call(op, script, &mut self.state.regs, values)?
            }
            (Instruction::Title, [Str(offset)]) => {
                let title = s.text(*offset)?;
                ensure!(
                    !title.is_empty() && title.len() <= 1024 && !title.contains('\n'),
                    "invalid SNX window title"
                );
                submit(h, id, json!({"ui":[{"op":"set_title","text":title}]}))?;
                self.state.title = Some(title);
            }
            // The second argument is the route completion register. The
            // script sets it only after its last timed frame.
            (Instruction::SequenceWait, [Int(n), Int(cleared @ 0..=1)]) => {
                ensure!(*n <= i32::MAX as u32, "negative SNX sequence delay");
                self.state.wait = Wait::Timer {
                    deadline: h.now_ms().saturating_add(*n as u64),
                    skippable: *cleared == 1,
                };
            }
            (Instruction::MainMask, [Object(slot) | Int(slot), Str(offset)]) => {
                let path = asset(s, *offset)?;
                if let Some(main) = self.rclick.as_mut() {
                    main.graphics.detached_mask(id, h, *slot, &path)?;
                } else {
                    self.state.graphics.mask(id, h, *slot, &path)?;
                }
            }
            (Instruction::Mask, [Object(slot) | Int(slot), Str(offset)]) => {
                self.state
                    .graphics
                    .mask(id, h, *slot, &asset(s, *offset)?)?;
            }
            (Instruction::EffectWait, []) => {
                if let Some(deadline) = self.state.fade_end.take()
                    && deadline > h.now_ms()
                {
                    self.state.wait = Wait::Timer {
                        deadline,
                        skippable: false,
                    };
                }
            }
            (Instruction::Font, [Str(offset)]) => {
                let name = s.text(*offset)?;
                font(h, id, Some(&name))?;
                self.state.font = Some(name);
            }
            (Instruction::Font, _) => self.configure_text(30, h)?,
            (Instruction::TextStyle(op), _) => self.configure_text(op, h)?,
            (Instruction::Capacity(op), [Object(n) | Int(n)]) => {
                self.state.graphics.reserve(h, id, op, *n)?;
            }
            (Instruction::Layer(op), args) => self.state.graphics.update(h, id, op, args)?,
            (Instruction::Grid(68 | 107), args) => {
                let values = self.state.grid_values(args)?;
                self.state.graphics.create_menu(
                    h,
                    id,
                    self.config.canvas,
                    s,
                    &values,
                    matches!(ins, Instruction::Grid(107)),
                )?
            }
            (Instruction::Grid(69 | 108), []) => self.state.graphics.remove_menu(h, id)?,
            (Instruction::Grid(71 | 110), [Int(i) | Object(i), args @ ..]) => {
                let values = self.state.grid_values(args)?;
                self.state.graphics.update_cell(h, id, *i, &values)?;
            }
            (Instruction::Grid(70 | 109), [Ref(dest), Bool(cancel)]) => {
                self.state.graphics.check_menu()?;
                dest.numeric()?;
                self.state.regs.can_write(*dest)?;
                self.state.wait = Wait::Grid {
                    dest: *dest,
                    cancel: *cancel,
                };
            }
            (Instruction::GraphicsEffect, args) => {
                let (ms, cmd) = self.state.graphics.transition(
                    args,
                    self.state.sound.setting(63, &self.state.regs)?.unwrap_or(1) != 0,
                )?;
                submit(h, id, json!({"layers":[cmd]}))?;
                self.state.fade_end = Some(h.now_ms().saturating_add(ms as u64));
            }
            (Instruction::Steps, [Int(n)]) => self.state.graphics.steps(*n)?,
            (Instruction::Hud(op), _) => self.hud_call(h, op)?,
            (Instruction::Dialogue(op), _) => self.dialogue_call(h, op)?,
            (Instruction::Movie(op), _) => self.movie_call(h, op)?,
            (Instruction::Background, [Object(slot) | Int(slot), Str(offset)]) => {
                self.state
                    .graphics
                    .load(id, h, *slot, &asset(s, *offset)?)?;
            }
            (Instruction::Background, [Str(offset)]) => {
                let layer = 2;
                let path = asset(s, *offset)?;
                submit(
                    h,
                    id,
                    json!({"layers":[{"op":"put","layer":{
                        "id":layer,"order":[0,layer],"rect":[0,0,w,height],
                        "paint":{"kind":"image","asset":path.relative(),"tint":[255,255,255,255]}
                    }}]}),
                )?;
            }
            (Instruction::Text, _) => used = self.write_message(h)?,
            (Instruction::Dialog, [Str(message), Str(title), tail @ ..]) => {
                let (mode, dest) = match tail {
                    [] | [Int(0) | Bool(false)] => (false, None),
                    [Int(code @ 0..=1), Ref(address)] => {
                        address.numeric()?;
                        self.state.regs.can_write(*address)?;
                        (*code == 1, Some(*address))
                    }
                    _ => bail!("invalid SNX dialog operands"),
                };
                let widget = self.state.next_widget();
                let family = font(h, id, font_name)?;
                let buttons = if mode {
                    json!([{"id":1,"label":"Yes"},{"id":2,"label":"No"}])
                } else {
                    json!([{"id":1,"label":"OK"}])
                };
                submit(
                    h,
                    id,
                    json!({"ui":[{"op":"open_dialog","dialog":{
                        "id":widget,"title":text::dialog(script,&self.state,*title)?,"message":text::dialog(script,&self.state,*message)?,
                        "buttons":buttons,"default":1,"cancel":if mode {2} else {1},"font":family,"text_size":20
                    }}]}),
                )?;
                self.state.dialog_seq = widget;
                self.state.wait = Wait::Dialog { widget, mode, dest };
            }
            // end_hantei.SNX: [text object, writable register, N strings,
            // N + 2]. Subsequent comparisons test the zero-based index.
            (Instruction::Choice, [Object(_) | Int(_), Ref(dest), labels @ .., Int(argc)]) => {
                dest.numeric()?;
                self.state.regs.can_write(*dest)?;
                ensure!(
                    (1..=8).contains(&labels.len()) && *argc as usize == labels.len() + 2,
                    "invalid SNX SELECT count"
                );
                let widget = self.state.next_widget();
                let mut lines = Vec::new();
                let mut buttons = Vec::new();
                for (i, &label) in labels.iter().enumerate() {
                    let label = match label {
                        Ref(address) if address.bank == 5 => {
                            self.state.strings.get(address.index)?
                        }
                        value => value,
                    };
                    let Str(offset) = label else {
                        bail!("expected SNX choice label")
                    };
                    let text = s.text(offset)?;
                    ensure!(!text.is_empty(), "empty SNX choice");
                    lines.push(format!("{}. {text}", i + 1));
                    buttons.push(json!({"id":i+1,"label":(i+1).to_string()}));
                }
                let family = font(h, id, font_name)?;
                let message = lines.join("\n");
                ensure!(message.len() <= 16384, "SNX SELECT labels too long");
                submit(
                    h,
                    id,
                    json!({"ui":[{"op":"open_dialog","dialog":{
                        "id":widget,"message":message,"buttons":buttons,"default":1,"font":family,"text_size":20
                    }}]}),
                )?;
                self.state.dialog_seq = widget;
                self.state.wait = Wait::Choice {
                    widget,
                    dest: *dest,
                    count: labels.len() as u8,
                };
            }
            (Instruction::MenuEntry, [Str(offset)]) => {
                let label = s.text(*offset)?;
                if let Some((group, item)) = label.split_once('\n') {
                    ensure!(
                        !item.is_empty() && self.state.menu.len() < 256 && label.len() <= 2048,
                        "invalid SNX menu item"
                    );
                    self.state.menu.push((group.into(), item.into()));
                } else {
                    self.state.progress.save_label(label)?;
                }
            }
            (Instruction::Unknown([op, a, b]), _) => {
                bail!("unsupported SNX dispatch ({op:#x}, {a:#x}, {b:#x})")
            }
            _ => bail!(
                "unsupported SNX {ins:?} arguments ({} operands)",
                args.len()
            ),
        }
        self.state.stack.truncate(self.state.stack.len() - used);
        self.state.pc += 1;
        self.state
            .discard_result(self.script.as_ref().context("SNX not ready")?);
        Ok(())
    }

    pub(super) fn execute(
        &mut self,
        h: &mut dyn HostServices,
        input: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        let pressed = input.buttons_pressed | (input.buttons_down & !self.state.held);
        self.state.held = input.buttons_down;
        if let Some(wait) = self.poll_dialogue(h, pressed)? {
            return Ok(wait);
        }
        if let Some(wait) = self.state.resume(pressed, h, self.id)? {
            return Ok(wait);
        }
        for _ in 0..budget {
            let script = self.script.as_ref().context("SNX not ready")?;
            let pc = self.state.pc;
            let ins = if pc == script.len() {
                Instruction::Return
            } else {
                script.instruction(pc)
            };
            match ins {
                Instruction::Push(v) => {
                    ensure!(self.state.stack.len() < MAX_STACK, "SNX stack overflow");
                    self.state.stack.push(v);
                    self.state.pc += 1;
                }
                Instruction::Core(op) => self.state.operate(op, script)?,
                Instruction::Dialogue(85) => {
                    ensure!(self.state.stack.is_empty(), "invalid SNX system return");
                    self.leave_rclick(h)?;
                    return Ok(VmYield::BudgetExhausted);
                }
                Instruction::Progress(op) => return self.progress_call(h, op),
                Instruction::Sound(op) => {
                    self.sound_call(h, op)?;
                    self.state.stack.clear();
                    self.state.pc += 1;
                    self.state.discard_result(self.script.as_ref().unwrap());
                    if self.audio_pending() {
                        return Ok(VmYield::BudgetExhausted);
                    }
                }
                Instruction::End => return Ok(VmYield::Halted),
                Instruction::Return => {
                    ensure!(
                        self.state.stack.is_empty(),
                        "unconsumed SNX operands on return"
                    );
                    if self.state.callers.is_empty() {
                        return Ok(VmYield::Halted);
                    }
                    self.transfer = Some(Transfer::Leave);
                    return Ok(VmYield::BudgetExhausted);
                }
                Instruction::Load { call } => {
                    self.enter(call)?;
                    return Ok(VmYield::BudgetExhausted);
                }
                other => {
                    self.system(other, h)?;
                    if self.state.movie.active() {
                        return Ok(VmYield::BudgetExhausted);
                    }
                    if self.state.wait.is_text() && self.text_ticks() {
                        return Ok(VmYield::BudgetExhausted);
                    }
                    if self.audio_pending() {
                        return Ok(VmYield::BudgetExhausted);
                    }
                    match self.state.wait {
                        Wait::None => {}
                        Wait::Timer {
                            deadline,
                            skippable: false,
                        } => return Ok(VmYield::WaitUntil(deadline)),
                        Wait::Timer { .. } => return Ok(VmYield::BudgetExhausted),
                        _ => return Ok(VmYield::WaitForInput),
                    }
                }
            }
        }
        Ok(VmYield::BudgetExhausted)
    }
}
