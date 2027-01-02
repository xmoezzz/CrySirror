// SPDX-License-Identifier: MPL-2.0
use super::*;
pub struct Host<'a> {
    pub id: ClientId,
    pub h: &'a mut dyn HostServices,
    pub audio: &'a mut PreparedAudioChannels,
    pub root: &'a str,
    pub now: u64,
}
impl Machine {
    pub fn jump(&mut self, target: u32, call: bool) -> Result<()> {
        if call {
            ensure!(self.calls.len() < 256, "gosub stack overflow");
            self.calls.push(self.pc);
        }
        self.pc = target;
        Ok(())
    }
    fn repeat_next(&mut self, count: Option<i32>, exit: u32) -> Result<()> {
        let l = self.loops.last_mut().context("loop outside repeat")?;
        l.cnt = count.unwrap_or_else(|| l.cnt.wrapping_add(1));
        if l.end.is_some_and(|end| l.cnt >= end) {
            self.loops.pop();
            self.pc = exit;
        } else {
            self.pc = l.start;
        }
        Ok(())
    }
    pub fn run(&mut self, p: &Program, l: &ax::Line, host: &mut Host) -> Result<()> {
        let mut s = &l.args[..];
        let k = l.op.value;
        #[cfg(test)]
        if l.op.kind != 16 {
            conformance::observe(l.op);
        }
        match (l.op.kind, k) {
            (12, _) => self.custom_command(p, host, k, &mut s, None)?,
            (15, 18..=20) => self.object_command(p, host, k, &mut s)?,
            (1 | 5, _) => return self.assign(p, Some(host), l.op, s),
            (11, 0 | 1) => {
                if k == 1 || arg(&self.args(p, Some(host), &mut s, false, 0)?, 0, 0) == 0 {
                    self.pc = l.skip.context("missing branch")?;
                }
            }
            (15, 0 | 1) => {
                let values = self.args(p, Some(host), &mut s, false, 0)?;
                let [V::Label(dest)] = values.as_slice() else {
                    bail!("expected label")
                };
                self.jump(*dest, k == 1)?
            }
            (15, 2) => {
                let values = self.args(p, Some(host), &mut s, false, 0)?;
                self.return_from_call(values.first().cloned())?;
            }
            (15, 3) => {
                self.loops.pop().context("break outside repeat")?;
                self.pc = p.label(take(&mut s)?)?;
            }
            (15, 4 | 11) => {
                let exit = p.label(take(&mut s)?)?;
                let args = self.args(p, Some(host), &mut s, false, 0)?;
                let n = arg(&args, 0, -1);
                let cnt = arg(&args, 1, 0);
                ensure!(self.loops.len() < 32, "repeat stack overflow");
                if n == 0 {
                    self.pc = exit
                } else {
                    self.loops.push(Repeat {
                        start: self.pc,
                        cnt,
                        end: (n >= 0).then(|| cnt.wrapping_add(n)),
                    })
                }
            }
            (15, 12) => {
                let exit = p.label(take(&mut s)?)?;
                let t = take(&mut s)?;
                let (id, _, _) = self.binding(t)?;
                if self.loops.last().context("foreach state")?.cnt as usize
                    >= self.vars[id].cells.len()
                {
                    self.loops.pop();
                    self.pc = exit;
                } else if matches!(
                    self.vars[id].cells[self.loops.last().unwrap().cnt as usize],
                    V::Object(0) | V::Com(0)
                ) {
                    self.repeat_next(None, exit)?;
                }
            }
            (15, 5) => self.repeat_next(None, self.pc)?,
            (15, 6) => {
                let exit = p.label(take(&mut s)?)?;
                let args = self.args(p, Some(host), &mut s, false, 0)?;
                self.repeat_next(args.first().map(V::int), exit)?;
            }
            (15, 7 | 8) => {
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                if k == 7 {
                    let ticks = arg(&v, 0, 100);
                    self.last_await = None;
                    if ticks > 0 {
                        self.deadline = Some(host.now.saturating_add(10 * ticks as u64));
                    }
                } else {
                    let n = arg(&v, 0, 0).max(0) as u64;
                    let base = *self.last_await.get_or_insert(host.now);
                    self.deadline = Some(base.saturating_add(n).max(host.now));
                }
            }
            (15, 9 | 10 | 13) | (9, 0x23 | 0x34) => {
                let t = take(&mut s)?;
                if l.op.kind == 15 && t.kind == 1 {
                    self.internal.addresses.detach(t.value as usize);
                    self.internal.aliases.remove(&(t.value as usize));
                }
                let (id, at) = self.address(p, Some(host), t, &mut s, 0)?;
                let mut args = self.args(p, Some(host), &mut s, false, 0)?;
                // Variable arguments consume the following comma.
                if matches!(args.first(), Some(V::Omitted)) {
                    args.remove(0);
                }
                if l.op.kind == 9 {
                    let f = self.input;
                    let mask = if k == 0x23 {
                        i32::from(key(
                            arg(&args, 0, 1),
                            f.buttons_down | f.buttons_pressed,
                            self.internal.extended,
                        )?)
                    } else {
                        let held = arg(&args, 0, 0);
                        let mut down = 0;
                        // Both Win32 and Dish sample edges at STICK, not at frame boundaries.
                        for (bit, vk) in [
                            37, 38, 39, 40, 32, 13, 17, 27, 1, 2, 9, 90, 88, 67, 65, 87, 68, 83,
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            if key(
                                vk,
                                f.buttons_down | f.buttons_pressed,
                                self.internal.extended,
                            )? {
                                down |= 1 << bit;
                            }
                        }
                        let last = std::mem::replace(&mut self.internal.stick_last, down);
                        down & (!last | held)
                    };
                    self.set(id, at, vec![V::I(mask)])?;
                } else {
                    let ty = if k == 13 {
                        arg(&args, 0, 4)
                    } else if k == 10 {
                        2
                    } else {
                        4
                    };
                    let zero = match ty {
                        4 => V::I(0),
                        8 => V::Wide(0),
                        6 if !p.dish => V::Com(0),
                        7 if !p.dish => V::Variant(Box::default()),
                        2 => V::S(String::new()),
                        3 => V::F(0.),
                        _ => bail!("unsupported dimtype {ty}"),
                    };
                    let mut dim = [0usize; 4];
                    let mut n = 1usize;
                    for (i, d) in dim.iter_mut().enumerate() {
                        *d = arg(&args, i + usize::from(k != 9), 0) as usize;
                        if i == 0 {
                            *d = (*d).max(1)
                        }
                        ensure!(*d <= 65536, "HSP dimension limit");
                        n = n.checked_mul((*d).max(1)).context("array overflow")?;
                    }
                    self.check_write(id, ty)?;
                    let total = self.cells - self.vars[id].cells.len() + n;
                    ensure!(n <= 65536 && total <= 262144, "HSP cell limit");
                    self.cells = total;
                    self.string_bytes -= value::bytes(&self.vars[id].cells);
                    self.internal.addresses.detach(id);
                    self.vars[id] = Array {
                        dim,
                        cells: vec![zero; n],
                        capacity: if k == 10 {
                            let n = arg(&args, 0, 64).max(64) as usize;
                            ensure!(n <= memory::MAX, "HSP buffer limit");
                            n
                        } else {
                            0
                        },
                        raw: Default::default(),
                    };
                }
            }
            (15, 14) => {
                let dst = take(&mut s)?;
                ensure!(dst.kind == 1, "dup requires named destination");
                let src = take(&mut s)?;
                let (var, at) = self.address(p, Some(host), src, &mut s, 0)?;
                ensure!(var != dst.value as usize, "recursive alias");
                self.internal.addresses.detach(dst.value as usize);
                self.internal.aliases.insert(dst.value as usize, (var, at));
            }
            (15, 15) => {
                let dst = take(&mut s)?;
                ensure!(dst.kind == 1, "dupptr requires named destination");
                let args = self.tail_args(p, host, &mut s)?;
                ensure!(
                    (2..=3).contains(&args.len()),
                    "dupptr needs an address and size"
                );
                self.clone_pointer(
                    dst.value as usize,
                    args[0].wide(),
                    args[1].int(),
                    arg(&args, 2, 4),
                )?;
            }
            (15, 27 | 28) => {
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                if k == 27 {
                    ensure!(arg(&v, 0, 0) != 0, "HSP assert failed");
                } else {
                    host.h
                        .append_log(host.id, &v.first().map_or(String::new(), V::text))?;
                }
            }
            (15, 29) => {
                let t = take(&mut s)?;
                let (id, at) = self.address(p, Some(host), t, &mut s, 0)?;
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                let dst = match v.last() {
                    Some(V::Label(t)) => *t,
                    Some(V::I(0)) => self.pc,
                    Some(V::I(1)) => self.pc + 1,
                    _ => bail!("bad newlab target"),
                };
                ensure!((dst as usize) < p.lines.len(), "bad label address");
                self.set(id, at, vec![V::Label(dst)])?;
            }
            (8, 0..=4) => self.callback(p, host, k, &mut s)?,
            (8, 0x2c) => {
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                ensure!(v.len() >= 2, "missing setease endpoints");
                self.internal.range = [v[0].float(), v[1].float()];
                self.internal.curve = arg(&v, 2, self.internal.curve);
            }
            (8, 0x2d..=0x30) => self.sort(p, host, k, &mut s)?,
            (15, 16) => return self.finish(p, host, s),
            (15, 23) => {
                ensure!(self.modules.depth == 0, "run in a synchronous callback");
                if self.internal.next.is_none() {
                    let v = self.args(p, Some(host), &mut s, false, 0)?;
                    let name = files::resolve(&self.internal.directory, &string(&v, 0)?)?;
                    ensure!(
                        name.to_ascii_lowercase().ends_with(".ax"),
                        "run expects a game AX asset"
                    );
                    let path = asset(host.root, &name)?;
                    let command = v.get(1).map(V::text).unwrap_or_default();
                    ensure!(
                        value::encoded(&command, p.utf8).len() < 1024,
                        "run arguments too long"
                    );
                    self.internal.next = Some((path, command));
                }
                return self.finish(p, host, &[]);
            }
            (15, 32) => self.translate(p, host, &mut s)?,
            (15, 30) => {
                let (id, _) = self.operand(p, host, &mut s)?;
                let flags = arg(&self.tail_args(p, host, &mut s)?, 0, 0);
                ensure!(
                    flags & !3 == 0,
                    "debugger variable notifications unavailable"
                );
                if flags == 0 {
                    self.internal.properties.remove(&id);
                } else {
                    *self.internal.properties.entry(id).or_default() |= flags;
                }
            }
            (15, 22) => {
                let t = take(&mut s)?;
                let a = self.tail_args(p, host, &mut s)?;
                self.mref(t, arg(&a, 0, 0))?;
            }
            (15, 17) => self.stopped = true,
            (15, 24) => {
                let a = self.args(p, Some(host), &mut s, false, 0)?;
                let (x, step, end) = (arg(&a, 0, 0), arg(&a, 1, 0), arg(&a, 2, 0));
                let Some(V::Label(target)) = a.get(3) else {
                    bail!("bad exgoto target")
                };
                if if step >= 0 { x >= end } else { x <= end } {
                    self.pc = *target;
                }
            }
            (15, 25) => {
                let i = s
                    .iter()
                    .position(|t| t.kind == 15)
                    .context("missing on selector")?;
                let n = arg(&self.args(p, Some(host), &mut &s[..i], false, 0)?, 0, 0);
                ensure!(matches!(s[i].value, 0 | 1), "invalid on selector");
                if let Some(t) = s[i + 1..].get(n as usize) {
                    self.jump(p.label(*t)?, s[i].value == 1)?
                }
                s = &[];
            }
            (8, 0x11..=0x18 | 0x1e | 0x25 | 0x26) => self.file(p, host, k, &mut s)?,
            (15, 26) | (17, 0..=2 | 4 | 5 | 8..=10) if !p.dish => {
                self.automation(p, host, k, &mut s)?
            }
            (17, 6) if !p.dish => {
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                ensure!(self.gfx.handle(3) != 0, "winobj needs a visible window");
                self.stat = self.gfx.current().winobj(&v)?;
            }
            (17, 7) => {
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                ensure!(v.len() == 4, "sendmsg expects four arguments");
                let msg = v[1].int();
                let wp = v[2].int();
                ensure!(
                    msg != 12 || matches!(v[3], V::S(_)),
                    "WM_SETTEXT expects a string"
                );
                let (mut result, text, event) = self.gfx.message(v[0].wide(), msg, wp, &v[3])?;
                if let Some(text) = text {
                    match msg {
                        12 => host.h.submit_engine(
                            host.id,
                            1,
                            &serde_json::to_vec(&json!({"ui":[{"op":"set_title","text":text}]}))?,
                        )?,
                        13 | 14 => {
                            let wide = p.utf8;
                            let mut bytes = if wide {
                                text.encode_utf16().flat_map(u16::to_le_bytes).collect()
                            } else {
                                value::encoded(&text, false)
                            };
                            let step = if wide { 2 } else { 1 };
                            if msg == 13 {
                                result = 0;
                                if wp > 0 {
                                    bytes.truncate((wp as usize - 1) * step);
                                    result = (bytes.len() / step) as i32;
                                    bytes.resize(bytes.len() + step, 0);
                                    self.write_address(v[3].wide(), &bytes)?;
                                }
                            } else {
                                result = (bytes.len() / step) as i32;
                            }
                        }
                        _ => unreachable!(),
                    }
                }
                match event {
                    Some(screen::Event::Automation(..)) => bail!("unexpected automation reply"),
                    Some(screen::Event::Jump(_, target, call)) => self.jump(target, call)?,
                    Some(screen::Event::Change((id, at), v)) => self.set(id, at, vec![V::I(v)])?,
                    Some(screen::Event::Text((id, at), v)) => self.set(id, at, vec![v])?,
                    None => {}
                }
                self.stat = result;
            }
            (17, 3 | 12) => self.convert(p, host, k, &mut s)?,
            (8, 0x19..=0x1d | 0x1f..=0x21) => self.memory(p, host, k, &mut s)?,
            (8, 0x22..=0x24 | 0x28..=0x2b) => self.note(p, Some(host), k, &mut s)?,
            (8, 0x27) => {
                self.seed = arg(
                    &self.args(p, Some(host), &mut s, false, 0)?,
                    0,
                    host.now as i32,
                ) as u32
            }
            (16, _) => {
                let selector = match *p.imports.get(&k).context("unsupported HSP native import")? {
                    imports::Binding::Obaq(n) => n,
                    imports::Binding::AppData => return self.app_data(p, host, &mut s),
                };
                #[cfg(test)]
                conformance::observe(Token {
                    kind: 16,
                    value: selector,
                    ..l.op
                });
                self.obaq(p, host, selector, &mut s, true)?;
            }
            (19, 0x60..=0x6c) => self.socket_command(p, host, k, &mut s)?,
            (18, 0..=0x31) if p.dish => self.obaq(p, host, k, &mut s, false)?,
            (9, 0xe0..=0xee) if p.gp => self.vector(p, host, k, &mut s)?,
            (9, 0x60..=0xdf | 0xf0..=0x15f) if p.gp => self.gp(p, host, k, &mut s)?,
            (9, 0x200..=0x23c) if p.dish => self.sprite(p, host, k, &mut s)?,
            (9, 0x49) if p.console => {
                let args = self.args(p, Some(host), &mut s, false, 0)?;
                let [V::S(name), V::S(value)] = args.as_slice() else {
                    bail!(GuestFault(6, "device parameter strings required"))
                };
                self.device_file(p, host, name, value)?;
            }
            (9, 0x49 | 0x4a) if p.dish => {
                let args = self.args(p, Some(host), &mut s, false, 0)?;
                let Some(V::S(key)) = args.first() else {
                    bail!(GuestFault(6, "missing device key"))
                };
                if k == 0x49 {
                    ensure!(
                        matches!(args.get(1), Some(V::S(_))),
                        GuestFault(6, "missing device value")
                    );
                    // Desktop Dish installs no device parameter provider.
                    self.stat = -1;
                } else if key == "mmsystem" {
                    let disable = arg(&args, 1, 0) == 0;
                    if disable && !self.media_disabled {
                        host.audio.shutdown(host.h)?;
                        self.tracks.clear();
                        self.internal.media.clear();
                    }
                    self.media_disabled = disable;
                    self.stat = 0;
                } else {
                    self.stat = -1
                }
            }
            (9, 0x4b | 0x4c) if p.dish => self.web_command(p, host, k, &mut s)?,
            (9, 0x47 | 0x48) if p.dish => {
                let (id, at) = self.operand(p, host, &mut s)?;
                // The desktop integer query prepares its output before
                // evaluating the key, even when no device provides the key.
                if k == 0x48 && self.vars[id].cells[0].ty() != 4 {
                    self.set(id, 0, vec![V::I(0)])?;
                }
                let args = self.tail_args(p, host, &mut s)?;
                let [V::S(key)] = args.as_slice() else {
                    bail!(GuestFault(6, "device query requires a string"))
                };
                let result = match (k, key.as_str()) {
                    (0x47, "name") => Some(host.h.host_information()?.os_name),
                    (0x47, "error") => Some(String::new()),
                    _ => None,
                };
                if let Some(value) = result {
                    self.set(id, at, vec![V::S(value)])?;
                    self.stat = 0;
                } else {
                    self.stat = -1;
                }
            }
            (9, 0x40 | 0x5e) if p.dish => {
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                let n = arg(&v, 0, 0);
                let color = arg(&v, 1, 0);
                if k == 0x5e {
                    ensure!(arg(&v, 2, -1) == -1, "clear texture unsupported");
                    self.internal.clear = [n, color];
                } else if p.gp && n == 50 {
                    self.gp.log_write = color;
                } else if p.gp && n == 51 {
                    self.gp.fixed_ms = color;
                } else {
                    ensure!(matches!(n, 31 | 32), "unsupported setreq {n}");
                    self.internal.clear[(n - 31) as usize] = color;
                }
            }
            (9, 0x41 | 0x45 | 0x46) if p.dish => {
                let (id, at) = self.operand(p, host, &mut s)?;
                let v = self.tail_args(p, host, &mut s)?;
                let n = arg(&v, 0, 0);
                let active = i32::from(
                    (self.input.buttons_down | self.input.buttons_pressed) & buttons::MOUSE_LEFT
                        != 0,
                );
                let values = match k {
                    0x41 => vec![V::I(match n {
                        31 | 32 => self.internal.clear[(n - 31) as usize],
                        34 => host.now as i32,
                        50 if p.gp => self.gp.log_write,
                        51 if p.gp => self.gp.fixed_ms,
                        _ => bail!("unsupported getreq {n}"),
                    })],
                    0x45 => {
                        self.stat = active;
                        vec![V::I(0)]
                    }
                    _ => {
                        let data = if !(0..16).contains(&n) {
                            [-1, 0, 0, 0]
                        } else if n == 0
                            && let Some([x, y]) = self.internal.touch
                        {
                            [active, x, y, -1]
                        } else {
                            [0, 0, 0, -2]
                        };
                        self.stat = data[0];
                        data.into_iter().map(V::I).collect()
                    }
                };
                self.set(id, at, values)?;
            }
            (9, 0x5f) if p.dish => {
                let slots = [
                    self.operand(p, host, &mut s)?,
                    self.operand(p, host, &mut s)?,
                    self.operand(p, host, &mut s)?,
                ];
                let v = self.tail_args(p, host, &mut s)?;
                let n = arg(&v, 1, 1) as usize;
                ensure!(n <= 2048, "celputm count limit");
                let mut items = vec![[0; 3]; n];
                for (j, (id, at)) in slots.into_iter().enumerate() {
                    let cells = self.vars[id]
                        .cells
                        .get(at..at + n)
                        .context("short celputm array")?;
                    for (item, cell) in items.iter_mut().zip(cells) {
                        let V::I(x) = cell else {
                            bail!("celputm requires integer arrays")
                        };
                        item[j] = *x;
                    }
                }
                self.stat = self.gfx.cells(arg(&v, 0, 0), items)?;
            }
            (9, 0x44) => {
                let (id, at) = self.operand(p, host, &mut s)?;
                let v = self.tail_args(p, host, &mut s)?;
                let val = if let Some(track) = self.tracks.get(&(arg(&v, 0, 0) as u32)) {
                    match arg(&v, 1, 0) {
                        0 => track.mode,
                        1 => track.volume,
                        2 => track.pan,
                        _ => bail!("unsupported mmstat field"),
                    }
                } else {
                    0
                };
                self.set(id, at, vec![V::I(val)])?;
            }
            (9, 0) => {
                let call = if s.first().is_some_and(|t| t.kind == 15) {
                    let mode = take(&mut s)?.value;
                    ensure!(mode == 0 || mode == 1, "bad button mode");
                    mode == 1
                } else {
                    false
                };
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                let Some(V::Label(target)) = v.get(1) else {
                    bail!("button needs a label")
                };
                self.stat = self.gfx.current().add_control(
                    screen::Kind::Button(*target, call),
                    string(&v, 0)?,
                    0,
                    0,
                )?;
            }
            (9, 0x27 | 0x28) => {
                let slot = self.operand(p, host, &mut s)?;
                let args = self.tail_args(p, host, &mut s)?;
                let val = &self.vars[slot.0].cells[slot.1];
                let ty = val.ty();
                let multi = k == 0x28;
                ensure!(
                    ty == 2 || (!multi && matches!(ty, 3 | 4)),
                    "bad HSP input type"
                );
                let screen = self.gfx.current();
                let [w, height, gap] = screen.object;
                let limit = if multi {
                    65536
                } else if ty != 2 {
                    16
                } else {
                    arg(&args, 2, self.vars[slot.0].capacity as i32).clamp(1, 65536) as usize
                };
                let kind = screen::Kind::Edit {
                    slot,
                    ty,
                    limit,
                    multi,
                    readonly: multi && arg(&args, 2, 1) & 1 == 0,
                };
                screen.object = [arg(&args, 0, w), arg(&args, 1, height), gap];
                let result = screen.add_control(kind, val.text(), 0, 0);
                screen.object = [w, height, gap];
                self.stat = result?;
            }
            (9, 0x24..=0x26) => {
                let (slot, kind, caption, extra) = if k == 0x25 {
                    let mut fields = modules::args(&mut s, false)?.into_iter();
                    let mut label = fields.next().context("missing checkbox caption")?;
                    let caption = string(&self.args(p, Some(host), &mut label, false, 0)?, 0)?;
                    let mut field = fields.next().context("missing checkbox variable")?;
                    let slot = self.operand(p, host, &mut field)?;
                    ensure!(
                        field.is_empty() && fields.next().is_none(),
                        "bad checkbox variable"
                    );
                    (slot, screen::Kind::Check(slot), caption, 0)
                } else {
                    let slot = self.operand(p, host, &mut s)?;
                    let args = self.tail_args(p, host, &mut s)?;
                    (
                        slot,
                        screen::Kind::List(slot, k == 0x26),
                        string(&args, 1)?,
                        arg(&args, 0, 100),
                    )
                };
                let V::I(v) = self.vars[slot.0].cells[slot.1] else {
                    bail!("integer widget binding required")
                };
                self.stat = self.gfx.current().add_control(kind, caption, v, extra)?;
            }
            (9, 0x50) => {
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                let flags = arg(&v, 2, 0);
                let Some(V::Label(target)) = v.get(3) else {
                    bail!("layerobj needs a label")
                };
                let window = self.gfx.info(3, self.input)?;
                let screen = self.gfx.current();
                if flags & 256 == 0
                    && screen
                        .controls
                        .layer_targets(None)
                        .iter()
                        .any(|&(_, t, _)| t == *target)
                {
                    self.stat = -1;
                } else {
                    let initial = arg(&v, 4, 0);
                    let old = screen.object;
                    screen.object = [
                        arg(&v, 0, screen.size[0]),
                        arg(&v, 1, screen.size[1]),
                        old[2],
                    ];
                    let layer = screen::Kind::Layer {
                        target: *target,
                        window,
                        plane: (flags & 255).min(4),
                        count: 0,
                    };
                    let result = screen.add_control(layer, String::new(), initial, 0);
                    screen.object = old;
                    let id = result?;
                    self.internal.irq = [initial, id, 1];
                    self.synchronous_callback(p, host, *target)?;
                    self.stat = id;
                }
            }
            (9, 0x2d | 0x30 | 0x32 | 0x33 | 0x39 | 0x3a | 0x3b | 0x4d) => {
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                if k == 0x30 {
                    self.remove_layers(p, host, arg(&v, 0, 0), arg(&v, 1, -1))?;
                }
                if k == 0x32
                    && let Some((id, target, _)) = self
                        .gfx
                        .current()
                        .controls
                        .layer_targets(None)
                        .into_iter()
                        .find(|&(i, _, _)| i == arg(&v, 0, 0))
                {
                    self.internal.irq = match v.get(1) {
                        Some(V::I(n)) => [*n, id, 3],
                        Some(V::S(s)) => {
                            self.refstr = s.clone();
                            [0, id, 4]
                        }
                        Some(V::F(n)) => {
                            self.refdval = *n;
                            [*n as i32, id, 5]
                        }
                        _ => bail!("bad layer parameter"),
                    };
                    return self.synchronous_callback(p, host, target);
                }
                match self.gfx.current().controls.edit(k, &v, &mut self.stat)? {
                    Some(screen::Event::Change((id, at), value)) => {
                        self.set(id, at, vec![V::I(value)])?
                    }
                    Some(screen::Event::Text((id, at), value)) => self.set(id, at, vec![value])?,
                    _ => {}
                }
            }
            (9, 0x5c) if p.dish => {
                let mut parts = modules::args(&mut s, false)?.into_iter();
                let mut source = parts.next().context("missing bitmap ID")?;
                let id = arg(&self.args(p, Some(host), &mut source, false, 0)?, 0, 0);
                let mut dest = parts.next().context("missing bitmap array")?;
                let (var, at) = self.operand(p, host, &mut dest)?;
                let mut arg_mode = parts.next().unwrap_or_default();
                let mode = arg(&self.tail_args(p, host, &mut arg_mode)?, 0, 0);
                ensure!(
                    dest.is_empty() && parts.next().is_none(),
                    "bad bitmap parameters"
                );
                ensure!(at == 0, GuestFault(6, "expected bitmap array base"));
                if matches!(mode, 16 | 17) {
                    ensure!(self.modules.depth == 0, "celbitmap read inside expression");
                    self.check_write(var, 4)?;
                }
                let array = &self.vars[var];
                let cells = array
                    .cells
                    .get(..array.dim[0])
                    .context("invalid bitmap dimensions")?;
                self.stat = self.gfx.bitmap(host, id, mode, var, cells)?;
            }
            (9, 0x37) => {
                ensure!(self.modules.depth == 0, "gsquare inside expression");
                let parts = modules::args(&mut s, false)?;
                ensure!((3..=5).contains(&parts.len()), "invalid gsquare arity");
                let v = self.args(p, Some(host), &mut &parts[0][..], false, 0)?;
                let source = arg(&v, 0, 0);
                let count = match source {
                    -257 => 4,
                    -256..=-1 => 3,
                    0.. => 5,
                    _ => bail!("invalid gsquare mode"),
                };
                ensure!(parts.len() == count, "invalid gsquare arguments");
                let mut coords = [[0; 4]; 4];
                for (dst, mut part) in coords.iter_mut().zip(parts[1..].iter().copied()) {
                    let (id, at) = self.operand(p, host, &mut part)?;
                    ensure!(part.is_empty(), "invalid gsquare variable");
                    for (d, n) in dst.iter_mut().zip(
                        self.vars[id]
                            .cells
                            .get(at..at + 4)
                            .context("short gsquare array")?,
                    ) {
                        *d = n.int();
                    }
                }
                if count == 3 {
                    self.gfx
                        .pixel_op(host, k, &v, Some([coords[0], coords[1]]))?
                } else {
                    self.gfx.square(source, coords)?;
                }
            }
            (9, _) => {
                let v = self.args(p, Some(host), &mut s, false, 0)?;
                match k {
                    0xd | 0x12 | 0x17 | 0x21 | 0x38 | 0x3c => {
                        ensure!(self.modules.depth == 0, "image command inside expression");
                        self.gfx.pixel_op(host, k, &v, None)?
                    }
                    1 if !p.dish => {
                        self.display(host, arg(&v, 0, 0), [arg(&v, 1, 640), arg(&v, 2, 480)])?
                    }
                    2 => {
                        use crysirror_core::service::DesktopRequest;
                        ensure!(self.modules.depth == 0, "exec inside synchronous callback");
                        let mode = arg(&v, 1, 0);
                        let verb = v.get(2).map(V::text).unwrap_or_default();
                        let error = || GuestFault(14, "external execution denied or unavailable");
                        ensure!(
                            (mode == 16 && verb.is_empty())
                                || (verb.eq_ignore_ascii_case("open") && matches!(mode, 0 | 16)),
                            error()
                        );
                        let request = DesktopRequest::OpenUrl {
                            url: string(&v, 0)?,
                        };
                        request.validate().map_err(|_| error())?;
                        self.internal.external = Some(
                            host.h
                                .begin_desktop_request(host.id, request)
                                .map_err(|_| error())?,
                        );
                    }
                    0xb => self.mci(host, &string(&v, 0)?)?,
                    8..=10 | 0x42 | 0x43 => self.media(host, k, &v)?,
                    3 => {
                        ensure!(self.modules.depth == 0, "dialog in synchronous callback");
                        let mode = arg(&v, 1, 0);
                        ensure!((0..4).contains(&mode), "unsupported HSP dialog mode {mode}");
                        let message = v.first().map(V::text).unwrap_or_default();
                        let title = v.get(2).map(V::text).unwrap_or_default();
                        let yesno = mode & 2 != 0;
                        let buttons = if yesno {
                            json!([{"id":6,"label":"Yes"},{"id":7,"label":"No"}])
                        } else {
                            json!([{"id":1,"label":"OK"}])
                        };
                        let dialog = json!({"id":1,"font":"default","text_size":16,"buttons":buttons,"default":if yesno{6}else{1},"cancel":if yesno{None}else{Some(1)},"title":title,"message":message});
                        host.h.submit_engine(
                            host.id,
                            1,
                            &serde_json::to_vec(
                                &json!({"ui":[{"op":"open_dialog","dialog":dialog}]}),
                            )?,
                        )?;
                        self.internal.dialog = true;
                    }
                    0x2c => {
                        let (x, y, mode) = (
                            arg(&v, 0, self.input.pointer_x),
                            arg(&v, 1, self.input.pointer_y),
                            arg(&v, 2, 0),
                        );
                        let hide_only = mode == 0 && (x < 0 || y < 0);
                        if !hide_only {
                            host.h.warp_pointer(host.id, x, y)?;
                        }
                        if mode != 1 {
                            host.h.submit_engine(host.id,1,&serde_json::to_vec(&json!({"ui":[{"op":"set_cursor_visible","visible":!hide_only&&mode>=0}]}))?)?;
                        }
                    }
                    0x10 => {
                        self.gfx.caption(string(&v, 0)?);
                        host.h.submit_engine(
                            host.id,
                            1,
                            &serde_json::to_vec(
                                &json!({"ui":[{"op":"set_title","text":string(&v,0)?}]}),
                            )?,
                        )?;
                    }
                    _ => {
                        if p.dish && k == 0x1b && arg(&v, 0, 1) == 0 {
                            let [mode, color] = self.internal.clear;
                            self.gfx.dish_clear(mode, color)?;
                        }
                        if k == 0x13 {
                            self.remove_layers(p, host, 0, -1)?;
                        }
                        if k == 0x1b && arg(&v, 0, 1) == 1 {
                            self.draw_layers(p, host, [3, 4])?;
                        }
                        if p.dish && k == 0x1e && self.gfx.feedback(host, &v)? {
                            return Ok(());
                        }
                        if p.gp && matches!(k, 0x29..=0x2b) {
                            let old = self.gfx.screen_material(arg(&v, 0, 0));
                            self.gp.unbind_buffer(old);
                        }
                        self.gfx.draw(k, &v, host.root)?;
                        if k == 0x29 && arg(&v, 3, 0) & 64 != 0 {
                            let (id, shader) = self.gp.bind_buffer(arg(&v, 0, 0))?;
                            self.gfx.bind_shader(id, shader)?;
                        }
                        if k == 0x1b && arg(&v, 0, 1) == 0 {
                            self.draw_layers(p, host, [1, 2])?;
                        }
                        #[cfg(test)]
                        if k == 15 {
                            conformance::message(string(&v, 0)?);
                        }
                        if k == 0x14 {
                            self.stat = 0;
                        }
                        if p.dish
                            && k == 0x1b
                            && arg(&v, 0, 1) & 1 != 0
                            && self.gfx.info(3, self.input)? == 0
                        {
                            self.sprites.frame = self.sprites.frame.wrapping_add(1);
                        }
                        if k == 0x1b {
                            self.gfx.flush(host.h, host.id)?;
                            if p.gp && arg(&v, 0, 1) & 1 != 0 {
                                let src = self.gfx.info(3, self.input)?;
                                if self.gp.samples(src) {
                                    self.gfx.freeze_target(host, src)?;
                                }
                            }
                        }
                    }
                }
            }
            _ => bail!("unsupported HSP command {}:0x{k:x}", l.op.kind),
        }
        ensure!(s.is_empty(), "unconsumed AX operands");
        Ok(())
    }
    fn media(&mut self, h: &mut Host, k: i32, v: &[V]) -> Result<()> {
        if self.media_disabled {
            return Ok(());
        }
        let n = arg(v, usize::from(k == 8), if k == 10 { -1 } else { 0 });
        if k == 10 && n == -1 {
            for &i in self.tracks.keys() {
                h.audio.stop(h.h, i, 0.)?
            }
            return Ok(());
        }
        ensure!((0..256).contains(&n), "bad HSP media slot");
        let channel = n as u32;
        if k == 8 {
            let mode = arg(v, 2, 0);
            ensure!(matches!(mode, 0 | 1), "unsupported mmload mode {mode}");
            let name = asset(h.root, &string(v, 0)?)?;
            if self.tracks.contains_key(&channel) {
                h.audio.stop(h.h, channel, 0.)?
            }
            self.tracks.insert(
                channel,
                Track {
                    name,
                    mode,
                    volume: 0,
                    pan: 0,
                },
            );
            return Ok(());
        }
        let t = self
            .tracks
            .get_mut(&channel)
            .context("missing mmload slot")?;
        let gain = |v: i32| 10f32.powf(v as f32 / 200.);
        match k {
            9 => h.audio.begin(
                h.h,
                AudioRequest::PlayAsset {
                    channel,
                    source: AudioAsset {
                        path: VfsPath::new(Mount::Asset, &t.name)?,
                        frame_limit: None,
                    },
                    intro: None,
                    parameters: AudioParameters {
                        bus: if t.mode == 1 {
                            PcmBus::Music
                        } else {
                            PcmBus::Sfx
                        },
                        looping: t.mode == 1,
                        gain: gain(t.volume),
                        pan: 0.5 + t.pan as f32 / 2000.,
                        ..Default::default()
                    },
                },
            )?,
            10 => h.audio.stop(h.h, channel, 0.)?,
            0x42 => {
                t.volume = arg(v, 1, 0).clamp(-1000, 0);
                h.audio.gain(h.h, channel, gain(t.volume), 0.)?;
            }
            0x43 => {
                t.pan = arg(v, 1, 0).clamp(-1000, 1000);
            }
            _ => bail!("unknown HSP media command"),
        }
        Ok(())
    }
}
pub(super) fn key(v: i32, buttons: u64, extra: u64) -> Result<bool> {
    use crysirror_core::service::extended_keys as ext;
    if let Some(bit) = buttons::windows_virtual_key(v as u32) {
        return Ok(buttons & bit != 0);
    }
    let bit = match v {
        0x47 => ext::KEY_G,
        0x4b => ext::KEY_K,
        0x4f => ext::KEY_O,
        0x50 => ext::KEY_P,
        0x55 => ext::KEY_U,
        0x58 => ext::KEY_X,
        0x59 => ext::KEY_Y,
        0x6b | 0xbb => ext::PLUS,
        0x6d | 0xbd => ext::MINUS,
        _ => bail!("unmapped HSP virtual key {v}"),
    };
    Ok(extra & bit != 0)
}

impl Machine {
    fn remove_layers(&mut self, p: &Program, h: &mut Host, first: i32, last: i32) -> Result<()> {
        let window = self.gfx.info(3, self.input)?;
        for (id, target, _) in self.gfx.current().controls.layer_targets(None) {
            if id >= first && (last < 0 || id <= last) {
                self.internal.irq = [window, id, 2];
                self.synchronous_callback(p, h, target)?;
            }
        }
        Ok(())
    }
    fn draw_layers(&mut self, p: &Program, h: &mut Host, planes: [i32; 2]) -> Result<()> {
        for plane in planes {
            for (id, target, count) in self.gfx.current().controls.layer_targets(Some(plane)) {
                self.internal.irq = [count, id, 6];
                self.synchronous_callback(p, h, target)?;
                self.gfx.current().controls.drawn(id, target);
            }
        }
        Ok(())
    }
    pub fn synchronous_callback(&mut self, p: &Program, h: &mut Host, target: u32) -> Result<()> {
        ensure!(self.modules.depth < 24, "HSP callback recursion");
        let level = self.calls.len();
        self.jump(target, true)?;
        self.modules.depth += 1;
        while self.calls.len() > level {
            self.modules.fuel = self
                .modules
                .fuel
                .checked_sub(1)
                .context("HSP callback budget")?;
            let line = p
                .lines
                .get(self.pc as usize)
                .context("callback outside CS")?;
            self.pc += 1;
            self.run(p, line, h)?;
            ensure!(
                !self.halted && !self.stopped && self.deadline.is_none(),
                "suspending HSP callback"
            );
        }
        self.modules.depth -= 1;
        Ok(())
    }
}
