// SPDX-License-Identifier: MPL-2.0
//! Guest byte addresses are local to a Machine. Each issued range names a
//! numeric allocation or one string cell. Clones have their own shape and
//! type but all writes go back through the owning variable's write checks.
use super::*;
use memory::Slot;

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Region {
    root: Slot,
    size: usize,
    ty: i32,
    utf8: bool,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
struct View {
    base: usize,
    offset: usize,
    size: usize,
    ty: i32,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Addresses {
    next: usize,
    #[serde(default)]
    metadata: BTreeMap<usize, Vec<u8>>,
    ranges: BTreeMap<usize, Region>,
    views: BTreeMap<usize, View>,
}
impl Addresses {
    pub fn detach(&mut self, id: usize) {
        self.views.remove(&id);
        self.invalidate(id);
    }
    pub fn invalidate(&mut self, id: usize) {
        self.ranges.retain(|_, r| r.root.0 != id);
    }
    pub fn is_view(&self, id: usize) -> bool {
        self.views.contains_key(&id)
    }
    pub fn valid(&self, vars: &[Array]) -> bool {
        self.next < 0x60000000
            && self.ranges.len() <= 69632
            && self.ranges.iter().all(|(&base, r)| {
                if let Some(data) = self.metadata.get(&base) {
                    return r.root.0 == usize::MAX
                        && base >= 0x70000000
                        && base < 0x71000000
                        && matches!(data.len(), 28 | 40)
                        && r.size == data.len();
                }
                base >= 0x100000
                    && base < self.next
                    && (1..=memory::MAX).contains(&r.size)
                    && r.size <= self.next - base
                    && !self.is_view(r.root.0)
                    && vars
                        .get(r.root.0)
                        .and_then(|a| a.cells.get(r.root.1))
                        .is_some_and(|c| c.ty() == r.ty)
            })
            && self.views.iter().all(|(&id, v)| {
                vars.get(id).is_some_and(|a| {
                    a.cells.first().is_some_and(|c| c.ty() == v.ty)
                        && if v.ty == 2 {
                            a.cells.len() == 1
                        } else {
                            stride(v.ty).is_ok_and(|s| a.cells.len() * s == v.size)
                        }
                }) && v.size > 0
                    && self
                        .ranges
                        .get(&v.base)
                        .is_none_or(|r| v.offset <= r.size && v.size <= r.size - v.offset)
            })
    }
    pub fn validate_change(&self, id: usize, values: &[V]) -> Result<Option<(usize, i32)>> {
        let Some(view) = self.views.get(&id) else {
            return Ok(None);
        };
        self.check_write(id)?;
        let region = self
            .ranges
            .get(&view.base)
            .context("expired dupptr allocation")?;
        if let Some(V::S(s)) = values.first() {
            ensure!(
                value::encoded(s, region.utf8).len() < view.size,
                "dupptr string overflow"
            );
        }
        Ok(Some((region.root.0, region.ty)))
    }
    pub fn check_write(&self, id: usize) -> Result<()> {
        if let Some(v) = self.views.get(&id) {
            ensure!(
                !self.metadata.contains_key(&v.base),
                "read-only function record"
            );
        }
        Ok(())
    }
    pub fn check(&self, id: usize) -> Result<()> {
        if let Some(v) = self.views.get(&id) {
            ensure!(
                self.ranges.contains_key(&v.base),
                "expired dupptr allocation"
            );
        }
        Ok(())
    }
}

fn stride(ty: i32) -> Result<usize> {
    match ty {
        2 => Ok(1),
        4 => Ok(4),
        3 | 8 => Ok(8),
        _ => bail!("unsupported pointer element type {ty}"),
    }
}
impl Machine {
    pub fn pointer(&mut self, (id, at): Slot, utf8: bool, wide: bool) -> Result<V> {
        let ty = self.vars[id].cells[at].ty();
        let step = stride(ty)?;
        let offset = if ty == 2 { 0 } else { at * step };
        let root = (id, if ty == 2 { at } else { 0 });
        let (addr, size) = if let Some(v) = self.internal.addresses.views.get(&id) {
            self.internal.addresses.check(id)?;
            (v.base + v.offset + offset, v.size - offset)
        } else {
            let size = self.block(root, utf8)?.len();
            let map = &mut self.internal.addresses;
            let base = if let Some((&base, _)) = map
                .ranges
                .iter()
                .find(|(_, r)| r.root == root && r.size == size && r.ty == ty)
            {
                base
            } else {
                ensure!(map.ranges.len() < 4096, "guest address table full");
                let base = map.next.max(0x100000);
                map.next = (base + size + 16).next_multiple_of(16);
                ensure!(map.next < 0x60000000, "guest address space full");
                map.ranges.insert(
                    base,
                    Region {
                        root,
                        size,
                        ty,
                        utf8,
                    },
                );
                base
            };
            (base + offset, size - offset)
        };
        self.internal.strsize = size as i32;
        Ok(if wide {
            V::Wide(addr as i64)
        } else {
            V::I(addr as i32)
        })
    }

    pub fn library_pointer(&mut self, p: &Program, index: i32) -> Result<i32> {
        let wide = p.status & 0x40000 != 0;
        let data = p.functions.record(index, wide)?;
        let base = 0x70000000 + index as usize * data.len();
        self.internal.addresses.metadata.insert(base, data.clone());
        self.internal.addresses.ranges.insert(
            base,
            Region {
                root: (usize::MAX, index as usize),
                size: data.len(),
                ty: 4,
                utf8: p.utf8,
            },
        );
        Ok(base as i32)
    }
    pub fn write_address(&mut self, addr: i64, data: &[u8]) -> Result<()> {
        let addr = usize::try_from(addr)?;
        let (&base, &r) = self
            .internal
            .addresses
            .ranges
            .range(..=addr)
            .next_back()
            .context("unmapped guest address")?;
        let off = addr - base;
        let range = off..off.checked_add(data.len()).context("bad pointer extent")?;
        let mut block = self.block(r.root, r.utf8)?;
        ensure!(block.len() == r.size, "expired address");
        block
            .get_mut(range)
            .context("guest pointer write overflow")?
            .copy_from_slice(data);
        self.commit_block(r.root, block, r.utf8)
    }
    pub fn clone_pointer(&mut self, id: usize, addr: i64, size: i32, ty: i32) -> Result<()> {
        let addr = usize::try_from(addr)?;
        let size = usize::try_from(size)?;
        let step = stride(ty)?;
        ensure!(size > 0 && size.is_multiple_of(step), "invalid dupptr size");
        let (&base, &r) = self
            .internal
            .addresses
            .ranges
            .range(..=addr)
            .next_back()
            .context("unknown guest address")?;
        let offset = addr - base;
        ensure!(
            id != r.root.0 && offset <= r.size && size <= r.size - offset,
            "invalid guest address range"
        );
        let len = if ty == 2 { 1 } else { size / step };
        let old = self.vars.get(id).context("bad dupptr destination")?;
        let cells = self.cells - old.cells.len() + len;
        ensure!(len <= 65536 && cells <= 262144, "dupptr cell limit");
        self.check_write(id, ty)?;
        let bytes = match self.internal.addresses.metadata.get(&base) {
            Some(data) => data.clone(),
            None => self.block(r.root, r.utf8)?,
        };
        ensure!(bytes.len() == r.size, "expired guest allocation");
        let empty = match ty {
            2 => V::S(String::new()),
            3 => V::F(0.),
            4 => V::I(0),
            8 => V::Wide(0),
            _ => unreachable!(),
        };
        self.string_bytes -= value::bytes(&old.cells);
        self.cells = cells;
        self.internal.aliases.remove(&id);
        self.internal.addresses.detach(id);
        self.vars[id] = Array {
            dim: [len, 0, 0, 0],
            cells: vec![empty; len],
            capacity: if ty == 2 { size } else { 0 },
            raw: Default::default(),
        };
        self.store_block((id, 0), bytes[offset..offset + size].to_vec(), r.utf8)?;
        self.internal.addresses.views.insert(
            id,
            View {
                base,
                offset,
                size,
                ty,
            },
        );
        Ok(())
    }
    pub fn publish(&mut self, id: usize, at: usize) -> Result<()> {
        let map = &self.internal.addresses;
        if map.ranges.is_empty() && map.views.is_empty() {
            return Ok(());
        }
        let (base, r, bytes) = if let Some(&v) = map.views.get(&id) {
            let r = *map
                .ranges
                .get(&v.base)
                .context("expired dupptr allocation")?;
            let mut bytes = self.block(r.root, r.utf8)?;
            ensure!(bytes.len() == r.size, "expired guest allocation");
            let src = self.block((id, 0), r.utf8)?;
            let n = if v.ty == 2 && !self.vars[id].raw.contains_key(&0) {
                src.iter()
                    .position(|x| *x == 0)
                    .context("unterminated string")?
                    + 1
            } else {
                src.len()
            };
            ensure!(n <= v.size, "dupptr write overflow");
            bytes[v.offset..v.offset + n].copy_from_slice(&src[..n]);
            self.store_block(r.root, bytes.clone(), r.utf8)?;
            (v.base, r, bytes)
        } else {
            let Some((&base, &r)) = map
                .ranges
                .iter()
                .find(|(_, r)| r.root.0 == id && (r.ty != 2 || r.root.1 == at))
            else {
                return Ok(());
            };
            let bytes = self.block(r.root, r.utf8)?;
            if bytes.len() != r.size {
                self.internal.addresses.ranges.remove(&base);
                return Ok(());
            }
            (base, r, bytes)
        };
        let views: Vec<_> = self
            .internal
            .addresses
            .views
            .iter()
            .filter(|(_, v)| v.base == base)
            .map(|(&id, &v)| (id, v))
            .collect();
        for (dst, v) in views {
            self.store_block(
                (dst, 0),
                bytes[v.offset..v.offset + v.size].to_vec(),
                r.utf8,
            )?;
        }
        Ok(())
    }
}
impl Machine {
    pub fn require_appdata(&self, addr: i64) -> Result<()> {
        let addr = usize::try_from(addr)?;
        let (&base, &r) = self
            .internal
            .addresses
            .ranges
            .range(..=addr)
            .next_back()
            .context("unmapped guest address")?;
        let data = self.block(r.root, r.utf8)?;
        let off = addr - base;
        ensure!(
            data.get(off..off + 8)
                .is_some_and(|v| v.eq_ignore_ascii_case(b"APPDATA\0")),
            "only client APPDATA is available"
        );
        Ok(())
    }
}
