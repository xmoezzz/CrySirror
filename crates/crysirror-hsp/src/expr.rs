// SPDX-License-Identifier: MPL-2.0
//! AX arguments are postfix expressions. Comma flags belong to the first
//! token of the *next* operand. Function and array parentheses nest.
use super::*;
pub fn group(tokens: &mut &[Token]) -> Result<bool> {
    if tokens.first().is_none_or(|t| !t.is(0, 40)) {
        return Ok(false);
    }
    *tokens = &tokens[1..];
    Ok(true)
}
pub fn take(tokens: &mut &[Token]) -> Result<Token> {
    let t = tokens.first().copied().context("missing AX operand")?;
    *tokens = &tokens[1..];
    Ok(t)
}
impl Machine {
    pub fn address(
        &mut self,
        p: &Program,
        host: Option<&mut command::Host<'_>>,
        t: Token,
        s: &mut &[Token],
        depth: u8,
    ) -> Result<(usize, usize)> {
        self.indexed_address(p, host, t, s, depth, false)
    }
    fn indexed_address(
        &mut self,
        p: &Program,
        host: Option<&mut command::Host<'_>>,
        t: Token,
        s: &mut &[Token],
        depth: u8,
        write: bool,
    ) -> Result<(usize, usize)> {
        let (var, base, kind) = self.binding(t)?;
        ensure!(
            kind != -3 || s.first().is_none_or(|t| !t.is(0, 40)),
            "subscript on scalar alias"
        );
        let ix = if group(s)? {
            self.args(p, host, s, true, depth + 1)?
        } else {
            vec![]
        };
        let array = self.vars.get_mut(var).context("bad AX variable")?;
        if write && base == 0 && !self.internal.addresses.is_view(var) {
            ensure!(ix.len() <= 4, "too many array subscripts");
            let mut dims = array.dim;
            for (axis, value) in ix.iter().enumerate() {
                let index = usize::try_from(value.int()).context("negative array subscript")?;
                if index >= dims[axis] {
                    ensure!(
                        index < 65536 && (axis == 3 || dims[axis + 1] == 0),
                        "array subscript out of range"
                    );
                    dims[axis] = index + 1;
                }
            }
            if dims != array.dim {
                let count = dims
                    .iter()
                    .try_fold(1usize, |p, n| p.checked_mul((*n).max(1)))
                    .context("array extent overflow")?;
                let total = self.cells - array.cells.len();
                ensure!(
                    count <= 65536 && total + count <= 262144,
                    "HSP array expansion limit"
                );
                let empty = match array.cells[0] {
                    V::I(_) => V::I(0),
                    V::Wide(_) => V::Wide(0),
                    V::F(_) => V::F(0.),
                    V::S(_) => V::S(String::new()),
                    V::Object(_) => V::Object(0),
                    V::Com(_) => V::Com(0),
                    V::Variant(_) => V::Variant(Box::default()),
                    V::Label(_) => V::Label(u32::MAX),
                    V::Omitted => bail!("invalid flexible array"),
                };
                self.internal.addresses.invalidate(var);
                array.cells.resize(count, empty);
                array.dim = dims;
                self.cells = total + count;
            }
        }
        let at = array.index(&ix)?;
        let pos = base.checked_add(at).context("bad variable offset")?;
        ensure!(
            pos < self.vars[var].cells.len(),
            "variable offset out of range"
        );
        Ok((var, pos))
    }
    pub fn args(
        &mut self,
        p: &Program,
        mut host: Option<&mut command::Host<'_>>,
        s: &mut &[Token],
        nested: bool,
        depth: u8,
    ) -> Result<Vec<V>> {
        ensure!(depth < 32, "expression nesting limit");
        let mut stack = Vec::<V>::new();
        let mut out = Vec::new();
        let mut bytes = 0usize;
        loop {
            let next = s.first().copied();
            if next.is_none_or(|t| t.comma || t.is(0, 41)) {
                ensure!(stack.len() <= 1, "bad postfix argument");
                if let Some(top) = stack.pop() {
                    out.push(top)
                } else if next.is_some_and(|t| t.comma) {
                    out.push(V::Omitted);
                }
                if next.is_none() {
                    ensure!(!nested, "unclosed argument list");
                    break;
                }
                if next.is_some_and(|t| t.is(0, 41)) {
                    ensure!(nested, "unexpected closing parenthesis");
                    take(s)?;
                    break;
                }
            }
            let t = take(s)?;
            let k = t.value;
            #[cfg(test)]
            conformance::observe(t);
            let val = match t.kind {
                0 if k == 63 => V::Omitted,
                0 => {
                    let rhs = stack.pop().context("binary operand")?;
                    stack.pop().context("binary operand")?.calc(k, rhs)?
                }
                12 => self.custom_value(
                    p,
                    host.as_deref_mut().context("function needs host")?,
                    k,
                    s,
                    depth,
                )?,
                1 | 5 => {
                    let (id, at, _) = self.binding(t)?;
                    if matches!(self.vars[id].cells[at], V::Com(_) | V::Variant(_))
                        && s.get(1).is_some_and(|x| x.kind == 2)
                        && group(s)?
                    {
                        let args = self.args(p, host.as_deref_mut(), s, true, depth + 1)?;
                        self.property((id, at), &args, None)?
                            .context("Automation member has no result")?
                    } else {
                        let (var, i) = self.address(p, host.as_deref_mut(), t, s, depth)?;
                        self.vars[var].cells[i].clone()
                    }
                }
                2 => V::S(match self.internal.translations.get(&k) {
                    Some(s) => s.clone(),
                    None => p.string(k)?,
                }),
                3 => V::F(p.double(k)),
                4 => V::I(k),
                7 => V::Label(p.label(t)?),
                14 => match k {
                    0 => V::I(0),
                    1 => V::I(p.status | if p.dish { 0x100 } else { 0 }),
                    5 => V::I(self.internal.error),
                    6 => V::I(self.internal.strsize),
                    9..=11 => V::I(self.internal.irq[k as usize - 9]),
                    2 => V::I(0x3802), // HSP 3.8 beta 2 runtime profile.
                    3 => V::I(self.stat),
                    4 => V::I(self.loops.last().context("cnt outside repeat")?.cnt),
                    7 => V::I(self.loops.len() as i32),
                    8 => V::I(self.calls.len() as i32),
                    12 => V::S(self.refstr.clone()),
                    13 => V::F(self.refdval),
                    _ => bail!("unsupported HSP system variable {k}"),
                },
                10 if matches!(k, 0 | 1) => V::I(self.gfx.mouse(self.input)[k as usize]),
                10 if k == 2 => V::I(self.gfx.wheel()),
                10 if (3..=5).contains(&k) => p.handle(self.gfx.handle(k)),
                17 if k == 0x102 => {
                    ensure!(group(s)?, "expected comevdisp argument");
                    let args = self.args(p, host.as_deref_mut(), s, true, depth + 1)?;
                    let (sink, disp) = self.event_id()?;
                    ensure!(args == [V::Com(sink)], "wrong event sink");
                    V::I(disp)
                }
                17 if k == 0x100 => {
                    ensure!(group(s)?, "expected callfunc arguments");
                    let var = take(s)?;
                    let (id, _, _) = self.binding(var)?;
                    let mut args = self.args(p, host.as_deref_mut(), s, true, depth + 1)?;
                    if matches!(args.first(), Some(V::Omitted)) {
                        args.remove(0);
                    }
                    self.indirect(p, id, &args)?
                }
                17 if k == 0x103 => {
                    ensure!(group(s)?, "expected libptr operand");
                    let fun = take(s)?;
                    ensure!(take(s)?.is(0, 41), "expected closing parenthesis");
                    let index = match fun.kind {
                        12 | 16 => fun.value,
                        17 if fun.value >= 0x1000 => fun.value - 0x1000,
                        _ => bail!("expected function declaration"),
                    };
                    let addr = self.library_pointer(p, index)?;
                    p.handle(addr)
                }
                17 if matches!(k, 0x101 | 0x104) => {
                    ensure!(group(s)?, "expected conversion buffer");
                    self.peek(p, host.as_deref_mut(), s, k, depth)?
                }
                13 if k == 12 => {
                    ensure!(group(s)?, "expected varptr operand");
                    let var = take(s)?;
                    let value = if var.kind == 16 {
                        p.handle(p.import_address(var.value)?)
                    } else {
                        let slot = self.address(p, host.as_deref_mut(), var, s, depth)?;
                        self.pointer(slot, p.utf8, p.status & 0x40000 != 0)?
                    };
                    ensure!(take(s)?.is(0, 41), "expected closing parenthesis");
                    value
                }
                13 if matches!(k, 9..=11 | 0x14) => {
                    ensure!(group(s)?, "expected buffer variable");
                    self.peek(p, host.as_deref_mut(), s, k, depth)?
                }
                10 | 13 => {
                    ensure!(group(s)?, "expected function arguments");
                    let first = s.first().copied();
                    let v = self.args(p, host.as_deref_mut(), s, true, depth + 1)?;
                    if t.kind == 10 {
                        match k {
                            256 if arg(&v, 0, -1) == 24 => V::I(self.internal.interrupt_window),
                            256 => V::I(self.gfx.info(arg(&v, 0, 0), self.input)?),
                            257 if arg(&v, 1, -1) == 2 => {
                                p.handle(self.gfx.child_handle(arg(&v, 0, -1))?)
                            }
                            257 => V::I(
                                self.gfx
                                    .current()
                                    .controls
                                    .info(arg(&v, 0, -1), arg(&v, 1, -1))?,
                            ),
                            258 | 259 => {
                                let field = arg(&v, 0, -1);
                                let facts = || {
                                    host.as_deref()
                                        .context("host information unavailable")?
                                        .h
                                        .host_information()
                                        .map_err(anyhow::Error::from)
                                };
                                match (k, field) {
                                    (258, 0) => V::S(format!("game:/{}", self.internal.directory)),
                                    (258, 1) => V::S("game:/".into()),
                                    (258, 4) => V::S(self.internal.command_line.clone()),
                                    (258, 6) | (259, 3) => {
                                        let locale = facts()?
                                            .locale
                                            .unwrap_or_else(|| "en".into())
                                            .to_ascii_lowercase();
                                        let lang = locale.get(..2).unwrap_or("en");
                                        if k == 258 {
                                            V::S(lang.to_owned())
                                        } else {
                                            V::I(i32::from(lang == "ja"))
                                        }
                                    }
                                    (259, 0) => V::S(
                                        match facts()?.os_name.as_str() {
                                            "macos" => "MacOS",
                                            "linux" => "Linux",
                                            "windows" => "Windows",
                                            name => name,
                                        }
                                        .to_owned(),
                                    ),
                                    (259, 17) => V::I(
                                        facts()?
                                            .logical_cpu_count
                                            .context("CPU count unavailable")?
                                            as i32,
                                    ),
                                    _ => bail!("unsupported information request {k}/{field}"),
                                }
                            }
                            _ => bail!("unsupported HSP external function 0x{k:x}"),
                        }
                    } else if k == 7 && first.is_some_and(|t| t.kind != 2) {
                        ensure!(
                            matches!(first.unwrap().kind, 1 | 5),
                            GuestFault(23, "variable required")
                        );
                        V::I(v.first().context("missing vartype variable")?.ty())
                    } else if k == 8 {
                        let t = self.civil.as_ref().context("clock unavailable")?;
                        V::I(match arg(&v, 0, -1) {
                            0 => t.year,
                            1 => t.month.into(),
                            2 => crysirror_core::service::civil_weekday(t.year, t.month, t.day)
                                .context("bad date")?
                                .into(),
                            3 => t.day.into(),
                            4 => t.hour.into(),
                            5 => t.minute.into(),
                            6 => t.second.into(),
                            7 => i32::from(t.millisecond) / 10,
                            8 => i32::from(t.millisecond) % 10 * 1000,
                            _ => bail!("unsupported gettime field"),
                        })
                    } else if matches!(k, 0x12 | 0x18b) {
                        self.internal.ease(&v, k == 0x18b)?
                    } else if matches!(k, 14 | 19) {
                        self.query_note(k, &v, p.utf8)?
                    } else if k == 13 {
                        V::I(i32::from(match v.first() {
                            None | Some(V::Object(0) | V::Com(0)) => false,
                            Some(V::Variant(v)) => v.used(),
                            _ => true,
                        }))
                    } else if (3..=6).contains(&k) {
                        let (id, _, _) = self.binding(first.context("length needs variable")?)?;
                        V::I(self.vars[id].dim[(k - 3) as usize] as i32)
                    } else {
                        value::function(k, &v, p.utf8, &mut self.seed)?
                    }
                }
                _ => bail!("unsupported AX expression {}:{k}", t.kind),
            };
            ensure!(
                !matches!(val,V::F(f) if !f.is_finite()),
                "non-finite number"
            );
            if let V::S(v) = &val {
                bytes += v.len();
                ensure!(bytes <= 8 << 20, "AX expression string budget");
            }
            stack.push(val);
        }
        Ok(out)
    }
    pub fn assign(
        &mut self,
        p: &Program,
        mut host: Option<&mut command::Host<'_>>,
        t: Token,
        mut s: &[Token],
    ) -> Result<()> {
        ensure!(
            matches!(self.binding(t)?.2, 1 | -1 | -2 | -3),
            "assignment to value parameter"
        );
        let (id, at, _) = self.binding(t)?;
        if matches!(self.vars[id].cells[at], V::Com(_))
            && s.get(1).is_some_and(|x| x.kind == 2)
            && group(&mut s)?
        {
            let keys = self.args(p, host.as_deref_mut(), &mut s, true, 1)?;
            ensure!(take(&mut s)?.is(0, 8), "expected property assignment");
            let values = self.args(p, host, &mut s, false, 0)?;
            ensure!(values.len() == 1, "expected property value");
            self.property((id, at), &keys, values.first())?;
            return Ok(());
        }
        let (id, at) = self.indexed_address(p, host.as_deref_mut(), t, &mut s, 0, true)?;
        let op = take(&mut s)?;
        ensure!(op.kind == 0, "missing assignment operator");
        let mut args = self.args(p, host, &mut s, false, 0)?;
        if args.is_empty() {
            ensure!(matches!(op.value, 0 | 1), "invalid unary assignment");
            args.push(V::I(1));
        }
        if op.value != 8 {
            ensure!(args.len() == 1, "compound assignment with multiple values");
            args[0] = self.vars[id].cells[at]
                .clone()
                .calc(op.value, args[0].clone())?;
        }
        self.set(id, at, args)
    }
    pub fn check_write(&self, id: usize, ty: i32) -> Result<()> {
        if let Some(&flags) = self.internal.properties.get(&id) {
            ensure!(flags & 2 == 0, GuestFault(44, "fixed variable value"));
            ensure!(
                flags & 1 == 0
                    || self
                        .vars
                        .get(id)
                        .and_then(|a| a.cells.first())
                        .is_some_and(|v| v.ty() == ty),
                GuestFault(43, "fixed variable type")
            );
        }
        Ok(())
    }
    pub fn set(&mut self, id: usize, at: usize, args: Vec<V>) -> Result<()> {
        let n = args.len();
        if let Some((owner, ty)) = self.internal.addresses.validate_change(id, &args)? {
            self.check_write(owner, ty)?;
        }
        self.store_cells(id, at, args)?;
        if self.internal.addresses.is_view(id) || self.vars[id].cells[0].ty() != 2 {
            self.publish(id, at)?;
        } else {
            for i in at..at + n {
                self.publish(id, i)?;
            }
        }
        Ok(())
    }
    pub fn store_cells(&mut self, id: usize, at: usize, args: Vec<V>) -> Result<()> {
        self.internal.addresses.check(id)?;
        self.internal.addresses.check_write(id)?;
        if let Some(v) = args.first() {
            self.check_write(id, v.ty())?;
        }
        let a = self.vars.get_mut(id).context("invalid variable")?;
        ensure!(
            !args.is_empty() && at <= a.cells.len(),
            "invalid assignment"
        );
        let end = at + args.len();
        let ty = args[0].ty();
        ensure!(
            ty != 0 && args.iter().all(|v| v.ty() == ty),
            "mixed array assignment"
        );
        if ty != a.cells[0].ty() || end > a.cells.len() {
            ensure!(
                !self.internal.addresses.is_view(id),
                "dupptr type or extent mismatch"
            );
            self.internal.addresses.invalidate(id);
        }
        if ty != a.cells[0].ty() {
            ensure!(at == 0, "array type mismatch");
            self.cells -= a.cells.len() - 1;
            self.string_bytes -= value::bytes(&a.cells);
            *a = Array::default();
        }
        if end > a.cells.len() {
            ensure!(a.dim[1] == 0 && end <= 65536, "array assignment overflow");
            let total = self.cells + end - a.cells.len();
            ensure!(total <= 262144, "HSP cell limit");
            self.cells = total;
            a.dim[0] = end;
            a.cells.resize(end, V::I(0));
        }
        let bytes = self.string_bytes - value::bytes(&a.cells[at..end]) + value::bytes(&args);
        ensure!(bytes <= 8 << 20, "HSP variable string limit");
        self.string_bytes = bytes;
        for i in at..end {
            a.raw.remove(&i);
        }
        for (dst, v) in a.cells[at..end].iter_mut().zip(args) {
            *dst = v;
        }
        Ok(())
    }
}
