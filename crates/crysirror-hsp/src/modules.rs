// SPDX-License-Identifier: MPL-2.0
//! AX FINFO records use the 28-byte on-disk layout even for HSP64.
//! Bind MINFO indices to VM slots, never to native stack addresses.
use super::*;
use command::Host;
struct Function {
    record: [u8; 28],
    kind: i16,
    first: usize,
    count: usize,
    target: i32,
    cleanup: bool,
}
struct Param {
    kind: i16,
    owner: i16,
    field: i32,
}
pub struct Table {
    functions: Vec<Function>,
    params: Vec<Param>,
}
impl Table {
    pub fn parse(f: &[u8], m: &[u8]) -> Result<Self> {
        ensure!(
            f.len().is_multiple_of(28)
                && m.len().is_multiple_of(8)
                && m.len() <= 8 * 262144
                && f.len() <= 28 * 65536,
            "bad HSP module table"
        );
        let params: Vec<_> = m
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| Param {
                kind: i16::from_le_bytes([b[0], b[1]]),
                owner: i16::from_le_bytes([b[2], b[3]]),
                field: i32::from_le_bytes(b[4..8].try_into().unwrap()),
            })
            .collect();
        let mut functions = vec![];
        for b in f.as_chunks::<28>().0 {
            let int = |i: usize| i32::from_le_bytes(b[i..i + 4].try_into().unwrap());
            let kind = i16::from_le_bytes([b[0], b[1]]);
            let (first, count) = (int(4) as usize, int(8) as usize);
            if kind < 0 {
                ensure!(
                    first <= params.len() && count <= params.len() - first && count <= 1024,
                    "bad HSP function parameters"
                );
            }
            functions.push(Function {
                record: *b,
                kind,
                first,
                count,
                target: int(20),
                cleanup: kind == -1 && int(24) & 0x10000 != 0,
            });
        }
        Ok(Self { functions, params })
    }
    pub fn record(&self, index: i32, wide: bool) -> Result<Vec<u8>> {
        let f = self
            .functions
            .get(index as usize)
            .context("invalid libptr declaration")?;
        let mut bytes = f.record.to_vec();
        if wide {
            bytes.resize(40, 0);
            bytes.copy_within(24..28, 32);
            bytes[24..28].fill(0);
            if (-3..=-1).contains(&f.kind) {
                let size = i32::from_le_bytes(f.record[16..20].try_into().unwrap());
                bytes[16..20].copy_from_slice(&size.wrapping_mul(2).to_le_bytes());
            }
        }
        Ok(bytes)
    }
    fn get(&self, k: i32, expected: i16) -> Result<&Function> {
        self.functions
            .get(k as usize)
            .filter(|f| f.kind == expected)
            .context("incorrect HSP module receiver")
    }
}
type Slot = (usize, usize);
#[derive(Serialize, Deserialize)]
struct Binding {
    index: i32,
    slot: Slot,
    kind: i16,
    owned: bool,
}
#[derive(Serialize, Deserialize)]
struct Frame {
    level: usize,
    bindings: Vec<Binding>,
    receiver: Option<u32>,
    deleting: Option<Slot>,
    function: bool,
}
#[derive(Serialize, Deserialize)]
struct Object {
    slot: Slot,
    class: i16,
    fields: Vec<Binding>,
}
#[derive(Default, Serialize, Deserialize)]
pub struct State {
    shutdown: Option<Shutdown>,
    frames: Vec<Frame>,
    objects: BTreeMap<u32, Object>,
    next: u32,
    free: Vec<usize>,
    #[serde(skip)]
    pub fuel: usize,
    #[serde(skip)]
    result: Option<V>,
    #[serde(skip)]
    pub depth: u8,
}
#[derive(Serialize, Deserialize)]
struct Shutdown {
    line: u32,
    status: i32,
    objects: Vec<(Slot, u32)>,
    handlers: Vec<i32>,
}
impl State {
    pub fn valid(&self, globals: usize, vars: &[Array], calls: usize) -> bool {
        let mut slots = std::collections::BTreeSet::new();
        if vars.len() < globals || self.frames.len() > calls || self.objects.len() > 4096 {
            return false;
        }
        for &id in &self.free {
            if id < globals || id >= vars.len() || !slots.insert(id) {
                return false;
            }
        }
        for b in self
            .frames
            .iter()
            .flat_map(|f| &f.bindings)
            .chain(self.objects.values().flat_map(|o| &o.fields))
        {
            if !vars.get(b.slot.0).is_some_and(|v| v.cells.len() > b.slot.1) {
                return false;
            }
            if b.owned && (b.slot.0 < globals || !slots.insert(b.slot.0)) {
                return false;
            }
        }
        globals + slots.len() == vars.len()
            && self.frames.iter().all(|f| f.level <= calls && f.level > 0)
    }
}
// Partition only at top-level commas. A reference retains its source
// subscript while a value expression is evaluated exactly once.
pub fn args<'a>(s: &mut &'a [Token], nested: bool) -> Result<Vec<&'a [Token]>> {
    let mut fields = vec![];
    let mut start = 0;
    let mut depth = 0;
    for (i, t) in s.iter().enumerate() {
        if depth == 0 && t.is(0, 41) {
            ensure!(nested, "unexpected ')'");
            if start < i {
                fields.push(&s[start..i]);
            }
            *s = &s[i + 1..];
            return Ok(fields);
        }
        if depth == 0 && i > 0 && t.comma {
            fields.push(&s[start..i]);
            start = i;
        }
        if t.is(0, 40) {
            depth += 1
        } else if t.is(0, 41) {
            depth -= 1
        }
    }
    ensure!(!nested && depth == 0, "unclosed module arguments");
    if start < s.len() {
        fields.push(&s[start..]);
    }
    *s = &[];
    Ok(fields)
}
impl Machine {
    pub fn finish(&mut self, p: &Program, h: &mut Host, mut args: &[Token]) -> Result<()> {
        let line = self.pc - 1;
        if self.modules.shutdown.is_none() {
            let status = arg(&self.args(p, Some(h), &mut args, false, 0)?, 0, 0);
            let mut objects = self
                .modules
                .objects
                .iter()
                .map(|(&n, o)| (o.slot, n))
                .collect::<Vec<_>>();
            objects.sort_unstable_by(|a, b| b.cmp(a));
            let handlers = p
                .functions
                .functions
                .iter()
                .enumerate()
                .filter_map(|(i, f)| f.cleanup.then_some(i as i32))
                .collect();
            self.modules.shutdown = Some(Shutdown {
                line,
                status,
                objects,
                handlers,
            });
        }
        loop {
            let exit = self.modules.shutdown.as_mut().unwrap();
            ensure!(exit.line == line, "recursive HSP shutdown");
            if let Some((slot, n)) = exit.objects.pop() {
                let Some(obj) = self.modules.objects.get(&n) else {
                    continue;
                };
                ensure!(obj.slot == slot, "invalid cleanup slot");
                let callback = p.functions.get(obj.class.into(), -3)?.target;
                if callback > 0 {
                    self.pc = line;
                    return self.custom_command(
                        p,
                        h,
                        callback,
                        &mut &[][..],
                        Some((n, Some(slot))),
                    );
                }
                self.delete_object(slot, n)?;
            } else if let Some(k) = exit.handlers.pop() {
                self.pc = line;
                return self.custom_command(p, h, k, &mut &[][..], None);
            } else {
                self.stat = exit.status;
                self.halted = true;
                return Ok(());
            }
        }
    }
    pub fn mref(&mut self, dst: Token, n: i32) -> Result<()> {
        ensure!(
            dst.kind == 1 && (0..8).contains(&n),
            "mref requires an integer module parameter"
        );
        let frame = self
            .modules
            .frames
            .last()
            .context("mref outside a module")?;
        let list = frame
            .bindings
            .get(..=n as usize)
            .context("invalid mref offset")?;
        ensure!(
            list.iter().all(|b| b.kind == 4),
            "unsupported mixed mref layout"
        );
        self.internal
            .aliases
            .insert(dst.value as usize, list[n as usize].slot);
        Ok(())
    }
    pub fn binding(&self, t: Token) -> Result<(usize, usize, i16)> {
        if t.kind == 1 {
            let key = t.value as usize;
            let (id, at) = self.internal.aliases.get(&key).copied().unwrap_or((key, 0));
            ensure!(
                self.vars.get(id).is_some_and(|a| at < a.cells.len()),
                "invalid alias"
            );
            self.internal.addresses.check(id)?;
            return Ok((id, at, 1));
        }
        ensure!(t.kind == 5, "variable expected");
        let f = self
            .modules
            .frames
            .last()
            .context("parameter outside HSP call")?;
        let fields = f.receiver.and_then(|i| self.modules.objects.get(&i));
        if t.value == -1 || t.value == 65535 {
            #[cfg(test)]
            conformance::observe(t);
            let (var, i) = fields.context("thismod outside method")?.slot;
            ensure!(
                self.vars.get(var).is_some_and(
                    |v| matches!(v.cells.get(i),Some(V::Object(id)) if Some(*id)==f.receiver)
                ),
                "stale thismod"
            );
            return Ok((var, i, -3));
        }
        let b = f
            .bindings
            .iter()
            .chain(fields.into_iter().flat_map(|o| &o.fields))
            .find(|b| b.index == t.value)
            .context("unbound HSP parameter")?;
        Ok((b.slot.0, b.slot.1, b.kind))
    }
    fn local(&mut self, index: usize, kind: i16, v: V) -> Result<Binding> {
        let id = if let Some(i) = self.modules.free.pop() {
            i
        } else {
            ensure!(
                self.vars.len() < 65536 && self.cells < 262144,
                "HSP local variable limit"
            );
            self.cells += 1;
            self.vars.push(Array::default());
            self.vars.len() - 1
        };
        self.set(id, 0, vec![v])?;
        Ok(Binding {
            index: index as i32,
            kind,
            slot: (id, 0),
            owned: true,
        })
    }
    fn release(&mut self, bindings: Vec<Binding>) {
        for b in bindings.into_iter().filter(|b| b.owned) {
            self.internal.aliases.retain(|_, slot| slot.0 != b.slot.0);
            self.internal.addresses.detach(b.slot.0);
            let old = std::mem::take(&mut self.vars[b.slot.0]);
            self.string_bytes -= value::bytes(&old.cells);
            self.cells -= old.cells.len() - 1;
            self.modules.free.push(b.slot.0);
        }
    }
    fn delete_object(&mut self, slot: Slot, id: u32) -> Result<()> {
        let obj = self.modules.objects.remove(&id).context("stale object")?;
        self.release(obj.fields);
        self.set(slot.0, slot.1, vec![V::Object(0)])
    }
    pub fn return_from_call(&mut self, ret: Option<V>) -> Result<()> {
        if let Some(v) = &ret {
            match v {
                V::F(x) => self.refdval = *x,
                V::S(x) => self.refstr = x.clone(),
                V::I(n) => self.stat = *n,
                V::Wide(n) => self.stat = *n as i32,
                _ => bail!("invalid return value"),
            }
        }
        if let Some(frame) = self.modules.frames.pop_if(|f| f.level == self.calls.len()) {
            if frame.function {
                self.modules.result = ret;
            }
            self.release(frame.bindings);
            if let Some(slot) = frame.deleting {
                self.delete_object(slot, frame.receiver.context("missing destructor receiver")?)?;
            }
        }
        if let Some((stopped, deadline)) = self.internal.resumes.remove(&self.calls.len()) {
            self.stopped = stopped;
            self.deadline = deadline;
        }
        self.pc = self.calls.pop().context("return outside a call")?;
        Ok(())
    }
    pub fn custom_command(
        &mut self,
        p: &Program,
        h: &mut Host,
        k: i32,
        s: &mut &[Token],
        receiver: Option<(u32, Option<Slot>)>,
    ) -> Result<()> {
        let fields = args(s, false)?;
        self.enter(p, h, k, fields, false, receiver)
    }
    fn enter(
        &mut self,
        p: &Program,
        h: &mut Host,
        k: i32,
        fields: Vec<&[Token]>,
        function: bool,
        receiver: Option<(u32, Option<Slot>)>,
    ) -> Result<()> {
        let f = p.functions.get(k, if function { -2 } else { -1 })?;
        let target = p.label(Token {
            kind: 7,
            value: f.target,
            comma: false,
        })?;
        let mut frame = Frame {
            level: self.calls.len() + 1,
            bindings: vec![],
            receiver: receiver.map(|v| v.0),
            deleting: receiver.and_then(|v| v.1),
            function,
        };
        let mut params = fields.into_iter();
        for i in f.first..f.first + f.count {
            let d = &p.functions.params[i];
            if d.kind == -1 {
                frame.bindings.push(self.local(i, -1, V::I(0))?);
                continue;
            }
            if matches!(d.kind, -11 | -20) {
                ensure!(frame.receiver.is_some(), "missing module instance");
                continue;
            }
            let mut expr = params.next().unwrap_or_default();
            if matches!(d.kind, -2 | -3 | -7) {
                let t = take(&mut expr)?;
                let slot = self.address(p, Some(h), t, &mut expr, 0)?;
                ensure!(expr.is_empty(), "module reference requires variable");
                if d.kind == -7 {
                    let V::Object(id) = self.vars[slot.0].cells[slot.1] else {
                        bail!("expected module instance")
                    };
                    ensure!(
                        self.modules
                            .objects
                            .get(&id)
                            .is_some_and(|o| o.class == d.owner),
                        "wrong module class"
                    );
                    frame.receiver = Some(id);
                }
                frame.bindings.push(Binding {
                    index: i as i32,
                    slot,
                    kind: d.kind,
                    owned: false,
                });
            } else {
                let mut values = self.args(p, Some(h), &mut expr, false, 0)?;
                let v = values.pop().unwrap_or(V::Omitted);
                let v = match d.kind {
                    4 => V::I(v.int()),
                    8 => V::Wide(v.wide()),
                    3 => V::F(v.float()),
                    -4 => V::F(v.float() as f32 as f64),
                    -6 => V::S(v.text()),
                    7 if matches!(v, V::Label(_)) => v,
                    _ => bail!("unsupported HSP parameter type {}", d.kind),
                };
                frame.bindings.push(self.local(i, d.kind, v)?);
            }
        }
        ensure!(params.next().is_none(), "too many HSP arguments");
        self.jump(target, true)?;
        self.modules.frames.push(frame);
        Ok(())
    }
    pub fn custom_value(
        &mut self,
        p: &Program,
        h: &mut Host,
        k: i32,
        s: &mut &[Token],
        depth: u8,
    ) -> Result<V> {
        ensure!(
            depth < 32 && self.modules.depth < 24 && expr::group(s)?,
            "bad or deeply nested HSP function"
        );
        self.modules.depth += 1;
        let fields = args(s, true)?;
        let level = self.calls.len();
        self.enter(p, h, k, fields, true, None)?;
        // A value call is synchronous. Statement calls instead stay in the
        // normal step loop and can yield with their frame and aliases intact.
        while self.calls.len() > level {
            self.modules.fuel = self
                .modules
                .fuel
                .checked_sub(1)
                .context("HSP function instruction limit")?;
            let line = p
                .lines
                .get(self.pc as usize)
                .context("function outside CS")?;
            self.pc += 1;
            self.run(p, line, h)
                .with_context(|| format!("function {k}, CS word {}", line.pc))?;
            ensure!(
                !self.halted && !self.stopped && self.deadline.is_none(),
                "suspending HSP expression function"
            );
        }
        self.modules.depth -= 1;
        self.modules
            .result
            .take()
            .context("HSP function returned no value")
    }
    pub fn object_command(
        &mut self,
        p: &Program,
        h: &mut Host,
        k: i32,
        s: &mut &[Token],
    ) -> Result<()> {
        let t = take(s)?;
        let (var, mut i) = self.address(p, Some(h), t, s, 0)?;
        if k == 20 {
            let V::Object(id) = self.vars[var].cells[i] else {
                bail!("delmod needs instance")
            };
            let class = self
                .modules
                .objects
                .get(&id)
                .context("deleted module object")?
                .class;
            let term = p.functions.get(i32::from(class), -3)?.target;
            if term > 0 {
                return self.custom_command(p, h, term, s, Some((id, Some((var, i)))));
            }
            return self.delete_object((var, i), id);
        }
        let t = take(s)?;
        ensure!(t.kind == 5, "module tag required");
        let tag = p
            .functions
            .params
            .get(t.value as usize)
            .filter(|p| p.kind == -5)
            .context("invalid module tag")?;
        let f = p.functions.get(i32::from(tag.owner), -3)?;
        ensure!(
            f.first == t.value as usize && f.count > 0 && self.modules.objects.len() < 4096,
            "invalid or excessive instances"
        );
        if k == 18 {
            i = self.vars[var]
                .cells
                .iter()
                .position(|v| !matches!(v,V::Object(n) if *n!=0))
                .unwrap_or(self.vars[var].cells.len());
        }
        ensure!(
            !matches!(self.vars[var].cells.get(i),Some(V::Object(n)) if *n!=0),
            "replacing live module object"
        );
        let mut fields = vec![];
        for (j, param) in p
            .functions
            .params
            .iter()
            .enumerate()
            .take(f.first + f.count)
            .skip(f.first + 1)
        {
            ensure!(param.kind == -1, "unsupported module field");
            fields.push(self.local(j, -1, V::I(0))?);
        }
        let id = self
            .modules
            .next
            .checked_add(1)
            .context("module id overflow")?;
        self.modules.next = id;
        self.modules.objects.insert(
            id,
            Object {
                slot: (var, i),
                class: tag.owner,
                fields,
            },
        );
        self.set(var, i, vec![V::Object(id)])?;
        if tag.field >= 0 {
            self.custom_command(p, h, tag.field, s, Some((id, None)))?;
        }
        Ok(())
    }
}
