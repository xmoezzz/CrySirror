// SPDX-License-Identifier: MPL-2.0
//! Portable Automation values. References are per-machine IDs. No registry,
//! COM server, native vtable or caller-provided address is accessed.
use super::*;
use command::Host;
use memory::Slot;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Variant {
    vt: i32,
    dimensions: Vec<usize>,
    values: Vec<V>,
    binary: Vec<u8>,
}
impl Variant {
    pub fn used(&self) -> bool {
        self.vt != 0
    }
    pub fn cost(&self) -> usize {
        self.binary.len()
            + self.values.len() * std::mem::size_of::<V>()
            + value::bytes(&self.values)
    }
    fn property(&self, name: &str, params: &[V]) -> Result<V> {
        let bounds = || -> Result<usize> {
            let d = usize::try_from(arg(params, 0, 1))?;
            Ok(*self
                .dimensions
                .get(d.wrapping_sub(1))
                .context("bad SAFEARRAY dimension")?)
        };
        Ok(match name {
            "vt" | "vartype" => V::I(self.vt),
            "vtmask" => V::I(self.vt & 0xfff),
            "isarray" => V::I(i32::from(self.vt & 0x2000 != 0)),
            "isbyref" => V::I(0),
            "arraylbound" => {
                bounds()?;
                V::I(0)
            }
            "arrayubound" => V::I(bounds()? as i32 - 1),
            "arraycount" => V::I(bounds()? as i32),
            "val" | "value" | "" if self.dimensions.is_empty() && params.is_empty() => {
                self.values.first().context("empty variant")?.clone()
            }
            "val" | "value" | "" => {
                ensure!(
                    !params.is_empty() && params.len() == self.dimensions.len(),
                    "SAFEARRAY rank mismatch"
                );
                let mut index = 0usize;
                for (v, &n) in params.iter().zip(&self.dimensions).rev() {
                    let j = usize::try_from(v.int())?;
                    ensure!(j < n, "SAFEARRAY subscript");
                    index = index
                        .checked_mul(n)
                        .and_then(|i| i.checked_add(j))
                        .context("SAFEARRAY index overflow")?;
                }
                if self.vt == 0x2011 {
                    V::I(*self.binary.get(index).context("bad byte index")? as i32)
                } else {
                    self.values
                        .get(index)
                        .context("bad SAFEARRAY index")?
                        .clone()
                }
            }
            _ => bail!("unsupported variant property {name}"),
        })
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Automation {
    next: u32,
    result: Option<Slot>,
    #[serde(default)]
    sinks: BTreeMap<u32, (u32, u32)>,
    #[serde(skip)]
    active: Option<(u32, i32, Vec<V>)>,
    dictionaries: BTreeMap<u32, Dictionary>,
}
#[derive(Default, Serialize, Deserialize)]
struct Dictionary {
    text_compare: bool,
    entries: Vec<(V, V)>,
}
fn scalar(v: &V) -> bool {
    matches!(v, V::I(_) | V::S(_) | V::F(_) | V::Wide(_))
}
impl Dictionary {
    fn index(&self, key: &V) -> Option<usize> {
        self.entries.iter().position(|(k, _)| match (k, key) {
            (V::S(a), V::S(b)) if self.text_compare => a.eq_ignore_ascii_case(b),
            _ => k == key,
        })
    }
    fn put(&mut self, key: &V, value: &V) -> Result<()> {
        ensure!(scalar(key) && scalar(value), "unsupported Dictionary entry");
        let old = self.index(key);
        let bytes = |k: &V, v: &V| {
            value::bytes(std::slice::from_ref(k)) + value::bytes(std::slice::from_ref(v))
        };
        let total: usize = self.entries.iter().map(|(k, v)| bytes(k, v)).sum();
        ensure!(
            total + bytes(key, value) <= 65536,
            "Dictionary storage limit"
        );
        if let Some(i) = old {
            self.entries[i].1 = value.clone();
        } else {
            ensure!(self.entries.len() < 2048, "Dictionary entry limit");
            self.entries.push((key.clone(), value.clone()));
        }
        Ok(())
    }
    fn invoke(&mut self, name: &str, args: &[V], set: Option<&V>) -> Result<Option<V>> {
        Ok(match (name, args, set) {
            ("count", [], None) => Some(V::I(self.entries.len() as i32)),
            ("comparemode", [], None) => Some(V::I(self.text_compare as i32)),
            ("comparemode", [], Some(V::I(mode @ (0 | 1)))) if self.entries.is_empty() => {
                self.text_compare = *mode == 1;
                None
            }
            ("add", [key, val], None) => {
                ensure!(self.index(key).is_none(), "duplicate Dictionary key");
                self.put(key, val)?;
                None
            }
            ("exists", [key], None) => Some(V::I(-i32::from(self.index(key).is_some()))),
            ("removeall", [], None) => {
                self.entries.clear();
                None
            }
            ("remove", [key], None) => {
                self.entries
                    .remove(self.index(key).context("missing Dictionary key")?);
                None
            }
            ("item" | "", [key], Some(value)) => {
                self.put(key, value)?;
                None
            }
            ("item" | "", [key], None) => Some(
                self.entries[self.index(key).context("missing Dictionary key")?]
                    .1
                    .clone(),
            ),
            ("key", [key], Some(new)) if scalar(new) => {
                let i = self.index(key).context("missing Dictionary key")?;
                ensure!(self.index(new).is_none(), "duplicate Dictionary key");
                let val = self.entries.remove(i).1;
                self.put(new, &val)?;
                self.entries[i..].rotate_right(1);
                None
            }
            ("keys" | "items", [], None) => {
                let values = self
                    .entries
                    .iter()
                    .map(|(key, value)| if name == "keys" { key } else { value })
                    .cloned()
                    .collect();
                Some(V::Variant(Box::new(Variant {
                    vt: 0x200c,
                    dimensions: vec![self.entries.len()],
                    values,
                    binary: vec![],
                })))
            }
            _ => bail!("unsupported Dictionary operation {name}"),
        })
    }
}
impl Automation {
    pub fn valid(&self, vars: &[Array]) -> bool {
        self.next < 0x60000000
            && self.sinks.len() <= 256
            && self.dictionaries.len() <= 32
            && self
                .sinks
                .iter()
                .all(|(&id, &(control, _))| id > 0 && id <= self.next && control >= 0x60000000)
            && self.dictionaries.iter().all(|(&id, d)| {
                id > 0
                    && id <= self.next
                    && !self.sinks.contains_key(&id)
                    && d.entries.len() <= 2048
                    && d.entries.iter().all(|(k, v)| scalar(k) && scalar(v))
            })
            && vars.iter().flat_map(|a| &a.cells).all(|v| match v {
                V::Variant(v) => {
                    v.dimensions.len() <= 4
                        && v.values.len() <= 65536
                        && v.values.iter().all(scalar)
                        && v.binary.len() <= memory::MAX
                        && v.dimensions.iter().all(|&n| n <= memory::MAX)
                }
                _ => true,
            })
    }
}
impl Machine {
    fn collect_objects(&mut self) {
        let live = self
            .vars
            .iter()
            .flat_map(|a| a.cells.iter())
            .filter_map(|v| if let V::Com(id) = v { Some(*id) } else { None })
            .collect::<std::collections::BTreeSet<_>>();
        self.internal
            .automation
            .sinks
            .retain(|id, _| live.contains(id));
        self.internal
            .automation
            .dictionaries
            .retain(|id, _| live.contains(id));
    }
    pub fn property(&mut self, (id, at): Slot, args: &[V], set: Option<&V>) -> Result<Option<V>> {
        let Some((V::S(name), params)) = args.split_first() else {
            bail!("expected Automation member name")
        };
        let name = name.to_ascii_lowercase();
        match &self.vars[id].cells[at] {
            V::Com(k) if *k >= 0x60000000 && params.is_empty() => {
                self.gfx.control_property(*k, &name, set)
            }
            V::Com(k) => self
                .internal
                .automation
                .dictionaries
                .get_mut(k)
                .context("invalid Automation object")?
                .invoke(&name, params, set),
            V::Variant(v) if set.is_none() => Ok(Some(v.property(&name, params)?)),
            _ => bail!("invalid Automation property"),
        }
    }
    pub fn automation(
        &mut self,
        p: &Program,
        h: &mut Host,
        k: i32,
        s: &mut &[Token],
    ) -> Result<()> {
        if k == 4 && s.is_empty() {
            self.internal.automation.result = None;
            return Ok(());
        }
        let dst = self.operand(p, h, s)?;
        match k {
            0 => {
                let params = self.tail_args(p, h, s)?;
                ensure!(
                    arg(&params, 1, 0) == 0,
                    "native COM pointer initialization unavailable"
                );
                let class = params.first().map(V::text).unwrap_or_default();
                let mut id = 0;
                self.stat = 0;
                self.collect_objects();
                if class.eq_ignore_ascii_case("Scripting.Dictionary") {
                    let state = &mut self.internal.automation;
                    ensure!(state.dictionaries.len() < 32, "Automation object limit");
                    state.next = state
                        .next
                        .checked_add(1)
                        .context("Automation reference limit")?;
                    id = state.next;
                    state.dictionaries.insert(id, Dictionary::default());
                } else if !class.is_empty() {
                    self.stat = 1;
                }
                self.set(dst.0, dst.1, vec![V::Com(id)])?;
            }
            1 => {
                let (src, at) = self.operand(p, h, s)?;
                let V::Com(id) = self.vars[src].cells[at] else {
                    bail!("expected COM object")
                };
                ensure!(id != 0, "null COM object");
                let iid = string(&self.tail_args(p, h, s)?, 0)?.to_ascii_lowercase();
                let supported = matches!(
                    iid.as_str(),
                    "{00000000-0000-0000-c000-000000000046}"
                        | "{00020400-0000-0000-c000-000000000046}"
                );
                self.set(dst.0, dst.1, vec![V::Com(if supported { id } else { 0 })])?;
                // The HSP handler tests the source pointer after QueryComPtr.
                self.stat = 0;
            }
            2 => {
                let empty = match self.vars[dst.0].cells[dst.1] {
                    V::Com(_) => V::Com(0),
                    V::Variant(_) => V::Variant(Box::default()),
                    _ => bail!("delcom needs an Automation value"),
                };
                self.set(dst.0, dst.1, vec![empty])?;
                self.collect_objects();
            }
            4 => self.internal.automation.result = Some(dst),
            5 => {
                let args = self.tail_args(p, h, s)?;
                if !string(&args, 0)?.eq_ignore_ascii_case("Forms.CommandButton.1") {
                    self.set(dst.0, dst.1, vec![V::Com(0)])?;
                    self.stat = -1;
                    return Ok(());
                }
                ensure!(self.gfx.handle(3) != 0, "axobj needs a parent window");
                let w = self.gfx.current();
                let old = w.object;
                w.object[0] = arg(&args, 1, w.size[0]);
                w.object[1] = arg(&args, 2, w.size[1]);
                let added = w.add_control(screen::Kind::CommandButton, String::new(), 0, 0);
                w.object = old;
                self.stat = added?;
                let handle = self.gfx.child_handle(self.stat)?;
                self.set(dst.0, dst.1, vec![V::Com(handle as u32)])?;
            }
            8 | 9 => {
                let (id, at) = self.operand(p, h, s)?;
                let V::Com(source) = self.vars[id].cells[at] else {
                    bail!("expected Automation object")
                };
                let args = self.tail_args(p, h, s)?;
                if k == 8 {
                    ensure!(
                        source >= 0x60000000
                            && matches!(args.first(), Some(V::Omitted) | Some(V::S(_)))
                            && args[0].text().is_empty(),
                        "expected default CommandButton event interface"
                    );
                    let Some(V::Label(target)) = args.get(1) else {
                        bail!("expected Automation callback")
                    };
                    self.collect_objects();
                    let state = &mut self.internal.automation;
                    ensure!(state.sinks.len() < 256, "event sink limit");
                    state.next = state.next.checked_add(1).context("event handle overflow")?;
                    let sink = state.next;
                    state.sinks.insert(sink, (source, *target));
                    self.set(dst.0, dst.1, vec![V::Com(sink)])?;
                } else {
                    let (sink, _, params) = self
                        .internal
                        .automation
                        .active
                        .as_ref()
                        .context("comevarg outside event")?;
                    ensure!(*sink == source, "wrong event sink");
                    let index = arg(&args, 0, 0) as usize;
                    let value = params.get(index).context("bad event argument")?.clone();
                    let v = match arg(&args, 1, 0) {
                        0 => value,
                        1 => V::S(match value {
                            V::F(n) => n.to_string(),
                            v => v.text(),
                        }),
                        2 => V::Variant(Box::new(Variant {
                            vt: if index < 2 { 2 } else { 4 },
                            values: vec![value],
                            ..Default::default()
                        })),
                        _ => bail!("bad event conversion"),
                    };
                    self.stat = v.ty();
                    self.set(dst.0, dst.1, vec![v])?;
                }
            }
            26 => {
                let args = self.tail_args(p, h, s)?;
                let value = self.property(dst, &args, None)?;
                self.stat = 0;
                if let (Some((id, at)), Some(v)) = (self.internal.automation.result, value) {
                    self.set(id, at, vec![v])?;
                }
            }
            10 => {
                let src = self.operand(p, h, s)?;
                let args = self.tail_args(p, h, s)?;
                self.safe_array(dst, src, arg(&args, 0, 0), arg(&args, 1, 0), p.utf8)?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }
    fn safe_array(&mut self, dst: Slot, src: Slot, mode: i32, n: i32, utf8: bool) -> Result<()> {
        let a = &self.vars[src.0];
        match mode {
            0 | 4 => {
                let vt = match a.cells[0] {
                    V::I(_) => 3,
                    V::F(_) => 5,
                    V::S(_) => 8,
                    _ => bail!("unsupported SAFEARRAY element"),
                };
                let array = Variant {
                    vt: 0x2000 | if mode == 4 { 12 } else { vt },
                    dimensions: a.dim.into_iter().take_while(|n| *n > 0).collect(),
                    values: a.cells.clone(),
                    binary: vec![],
                };
                self.set(dst.0, dst.1, vec![V::Variant(Box::new(array))])?;
            }
            2 => {
                let mut data = self.block(src, utf8)?;
                ensure!(n > 0 && n as usize <= data.len(), "binary SAFEARRAY extent");
                data.truncate(n as usize);
                let array = Variant {
                    vt: 0x2011,
                    dimensions: vec![data.len()],
                    binary: data,
                    values: vec![],
                };
                self.set(dst.0, dst.1, vec![V::Variant(Box::new(array))])?;
            }
            1 | 3 => {
                let V::Variant(v) = &a.cells[src.1] else {
                    bail!("expected SAFEARRAY")
                };
                if mode == 3 {
                    ensure!(v.vt == 0x2011, "expected binary SAFEARRAY");
                    let mut data = self.block(dst, utf8)?;
                    data.get_mut(..v.binary.len())
                        .context("binary SAFEARRAY overflow")?
                        .copy_from_slice(&v.binary);
                    return self.commit_block(dst, data, utf8);
                }
                ensure!((1..=4).contains(&v.dimensions.len()), "bad SAFEARRAY rank");
                let mut dim = [0; 4];
                for (axis, &size) in v.dimensions.iter().rev().enumerate() {
                    dim[axis] = size;
                }
                let cells = match v.vt {
                    0x2003 | 0x2005 => v.values.clone(),
                    0x2011 => {
                        ensure!(v.binary.len() <= 65536, "SAFEARRAY cell limit");
                        v.binary.iter().map(|&n| V::I(n.into())).collect()
                    }
                    _ => bail!("cannot dimension HSP array from this SAFEARRAY"),
                };
                let count = dim
                    .iter()
                    .try_fold(1usize, |n, d| n.checked_mul((*d).max(1)))
                    .context("bad SAFEARRAY")?;
                let total = self.cells - self.vars[dst.0].cells.len() + cells.len();
                ensure!(
                    !cells.is_empty() && count == cells.len() && count <= 65536 && total <= 262144,
                    "SAFEARRAY extent"
                );
                self.check_write(dst.0, cells[0].ty())?;
                self.internal.addresses.detach(dst.0);
                self.string_bytes -= value::bytes(&self.vars[dst.0].cells);
                self.vars[dst.0] = Array {
                    cells,
                    dim,
                    ..Default::default()
                };
                self.cells = total;
            }
            _ => bail!("bad sarrayconv mode"),
        }
        Ok(())
    }
}

impl Machine {
    pub fn event_id(&self) -> Result<(u32, i32)> {
        let (id, disp, _) = self
            .internal
            .automation
            .active
            .as_ref()
            .context("comevdisp outside event")?;
        Ok((*id, *disp))
    }
    pub fn button_event(
        &mut self,
        p: &Program,
        h: &mut Host,
        handle: u32,
        x: i32,
        y: i32,
        down: bool,
        click: bool,
    ) -> Result<()> {
        self.collect_objects();
        let keys = self.input.buttons_down;
        let shift = i32::from(keys & buttons::SHIFT != 0)
            | (i32::from(keys & buttons::CTRL != 0) << 1)
            | (i32::from(keys & buttons::ALT != 0) << 2);
        // Forms uses points relative to the control. Virtual Windows uses 96 DPI.
        let arguments = vec![
            V::I(1),
            V::I(shift),
            V::F(x as f64 * 0.75),
            V::F(y as f64 * 0.75),
        ];
        let old = (self.stopped, self.deadline);
        self.stopped = false;
        self.deadline = None;
        self.modules.fuel = 32768;
        for disp in [if down { -605 } else { -607 }, -600] {
            if disp == -600 && !click {
                break;
            }
            let sinks: Vec<_> = self
                .internal
                .automation
                .sinks
                .iter()
                .filter(|(_, v)| v.0 == handle)
                .map(|(&id, &(_, target))| (id, target))
                .collect();
            for (id, target) in sinks {
                self.internal.automation.active = Some((
                    id,
                    disp,
                    if disp == -600 {
                        vec![]
                    } else {
                        arguments.clone()
                    },
                ));
                let result = self.synchronous_callback(p, h, target);
                self.internal.automation.active = None;
                result?;
                self.collect_objects();
            }
        }
        (self.stopped, self.deadline) = old;
        Ok(())
    }
}
