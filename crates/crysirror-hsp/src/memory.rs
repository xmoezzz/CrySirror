// SPDX-License-Identifier: MPL-2.0
//! Guest buffers are little endian. Keep bytes after a string's first NUL
//! independently of the decoded text. Numeric arrays use their live cells.
use super::*;
use command::Host;
pub type Slot = (usize, usize);
pub const MAX: usize = 8 << 20;

pub fn span(offset: i32, n: usize, size: usize) -> Result<std::ops::Range<usize>> {
    let start = usize::try_from(offset)?;
    ensure!(
        start <= size && n <= size - start,
        GuestFault(20, "HSP buffer overflow")
    );
    Ok(start..start + n)
}
impl Machine {
    pub fn operand(&mut self, p: &Program, h: &mut Host, s: &mut &[Token]) -> Result<Slot> {
        let t = take(s)?;
        self.address(p, Some(h), t, s, 0)
    }
    pub fn tail_args(&mut self, p: &Program, h: &mut Host, s: &mut &[Token]) -> Result<Vec<V>> {
        let mut v = self.args(p, Some(h), s, false, 0)?;
        if matches!(v.first(), Some(V::Omitted)) {
            v.remove(0);
        }
        Ok(v)
    }
    pub fn block(&self, (id, at): Slot, utf8: bool) -> Result<Vec<u8>> {
        let a = self.vars.get(id).context("bad variable")?;
        let cells = a.cells.get(at..).context("bad offset")?;
        match cells.first() {
            Some(V::S(t)) => {
                if let Some(data) = a.raw.get(&at) {
                    return Ok(data.clone());
                }
                let mut bytes = value::encoded(t, utf8);
                let n = (bytes.len() + 1).max(a.capacity).max(64);
                ensure!(n <= MAX, "HSP buffer limit");
                bytes.resize(n, 0);
                Ok(bytes)
            }
            Some(V::I(_)) => Ok(cells.iter().flat_map(|v| v.int().to_le_bytes()).collect()),
            Some(V::Wide(_)) => Ok(cells.iter().flat_map(|v| v.wide().to_le_bytes()).collect()),
            Some(V::F(_)) => Ok(cells.iter().flat_map(|v| v.float().to_le_bytes()).collect()),
            _ => bail!("unsupported HSP buffer type"),
        }
    }
    pub fn commit_block(&mut self, (id, at): Slot, bytes: Vec<u8>, utf8: bool) -> Result<()> {
        self.store_block((id, at), bytes, utf8)?;
        self.publish(id, at)
    }
    pub fn store_block(&mut self, (id, at): Slot, bytes: Vec<u8>, utf8: bool) -> Result<()> {
        let a = self.vars.get(id).context("bad buffer")?;
        let v = match a.cells.get(at) {
            Some(V::S(_)) => {
                let used: usize = self
                    .vars
                    .iter()
                    .flat_map(|a| a.raw.values())
                    .map(Vec::len)
                    .sum();
                ensure!(
                    used - a.raw.get(&at).map_or(0, Vec::len) + bytes.len() <= MAX,
                    "HSP binary memory limit"
                );
                let prefix = bytes.split(|&b| b == 0).next().unwrap_or_default();
                let text = if utf8 {
                    String::from_utf8_lossy(prefix)
                } else {
                    encoding_rs::SHIFT_JIS.decode(prefix).0
                };
                self.store_cells(id, at, vec![V::S(text.into_owned())])?;
                self.vars[id].raw.insert(at, bytes);
                return Ok(());
            }
            Some(V::I(_)) => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| V::I(i32::from_le_bytes(*b)))
                .collect(),
            Some(V::Wide(_)) => bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|b| V::Wide(i64::from_le_bytes(*b)))
                .collect(),
            Some(V::F(_)) => bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|b| V::F(f64::from_le_bytes(*b)))
                .collect(),
            _ => bail!("unsupported HSP buffer type"),
        };
        self.store_cells(id, at, v)
    }
    // String conversions operate only on guest storage. The ANSI profile
    // here is Japanese Windows (CP932), independent of host locale.
    pub fn convert(&mut self, p: &Program, h: &mut Host, k: i32, s: &mut &[Token]) -> Result<()> {
        let slot = self.operand(p, h, s)?;
        let text = string(&self.tail_args(p, h, s)?, 0)?;
        let mut dst = self.block(slot, p.utf8)?;
        let (src, unit) = if k == 3 {
            (
                text.encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<_>>(),
                2,
            )
        } else {
            ensure!(p.utf8, "cnvstoa requires UTF-8 runtime");
            let (encoded, _, invalid) = encoding_rs::SHIFT_JIS.encode(&text);
            ensure!(!invalid, "text is outside CP932");
            (encoded.into_owned(), 1)
        };
        let total = src.len() + unit;
        ensure!(
            dst.len() >= unit && (p.utf8 || total <= dst.len()),
            "conversion buffer too small"
        );
        let n = src.len().min((dst.len() / unit - 1) * unit);
        dst[..n].copy_from_slice(&src[..n]);
        dst[n..n + unit].fill(0);
        if p.utf8 {
            let short = dst.len() < total || (k == 12 && dst.len() == total);
            self.stat = if short { -(total as i32) } else { total as i32 };
        }
        self.commit_block(slot, dst, p.utf8)
    }
    pub fn peek(
        &mut self,
        p: &Program,
        h: Option<&mut Host>,
        s: &mut &[Token],
        k: i32,
        depth: u8,
    ) -> Result<V> {
        let mut h = h;
        let t = take(s)?;
        let slot = self.address(p, h.as_deref_mut(), t, s, depth + 1)?;
        let args = self.args(p, h, s, true, depth + 1)?;
        let bytes = self.block(slot, p.utf8)?;
        if k == 0x101 {
            let units: Vec<_> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .take_while(|&w| w != 0)
                .collect();
            return Ok(V::S(String::from_utf16_lossy(&units)));
        }
        if k == 0x104 {
            ensure!(p.utf8, "cnvatos requires UTF-8 runtime");
            let text = bytes.split(|&b| b == 0).next().unwrap_or_default();
            return Ok(V::S(
                encoding_rs::SHIFT_JIS
                    .decode_without_bom_handling(text)
                    .0
                    .into_owned(),
            ));
        }
        if k == 0x14 {
            return Ok(V::I(bytes.len() as i32));
        }
        let n = 1 << (k - 9);
        let mut b = [0; 4];
        b[..n].copy_from_slice(&bytes[span(arg(&args, 1, 0), n, bytes.len())?]);
        Ok(V::I(i32::from_le_bytes(b)))
    }
    pub fn memory(&mut self, p: &Program, h: &mut Host, k: i32, s: &mut &[Token]) -> Result<()> {
        let dst = self.operand(p, h, s)?;
        let src = if matches!(k, 0x20 | 0x1d) {
            Some(self.operand(p, h, s)?)
        } else {
            None
        };
        let a = self.tail_args(p, h, s)?;
        let mut data = self.block(src.unwrap_or(dst), p.utf8)?;
        let len = data.len();
        let x = arg(&a, 0, 0);
        let y = arg(&a, 1, 0);
        match k {
            0x19 => {
                let r = span(
                    x,
                    if y == 0 {
                        len.saturating_sub(x as usize)
                    } else {
                        y as usize
                    },
                    len,
                )?;
                self.internal.memory = Some(data[r].to_vec());
                return Ok(());
            }
            0x1a if matches!(a.get(1), Some(V::S(_))) => {
                let mut b = value::encoded(&string(&a, 1)?, p.utf8);
                self.internal.strsize = b.len() as i32;
                b.push(0);
                data[span(x, b.len(), len)?].copy_from_slice(&b);
            }
            0x1a..=0x1c => {
                ensure!(
                    matches!(a.get(1), None | Some(V::I(_)) | Some(V::Omitted)),
                    "integer expected"
                );
                let n = 1 << (k - 0x1a);
                data[span(x, n, len)?].copy_from_slice(&y.to_le_bytes()[..n]);
            }
            0x1d => {
                let tail = data
                    .get(x as usize..)
                    .filter(|v| !v.is_empty())
                    .context("getstr offset")?;
                let limit = usize::try_from(arg(&a, 2, 1024))?;
                let mut end = 0;
                while end < limit
                    && end < tail.len()
                    && !matches!(tail[end], 0 | 10 | 13)
                    && i32::from(tail[end]) != y
                {
                    end += 1
                }
                let c = tail.get(end).copied().unwrap_or(0);
                let (status, extra) = if end == limit {
                    (tail.get(end.wrapping_sub(1)).copied().unwrap_or(0), 0)
                } else if c == 13 && tail.get(end + 1) == Some(&10) {
                    (13, 2)
                } else {
                    (c, usize::from(c != 0))
                };
                self.stat = status.into();
                self.internal.strsize = (end + extra) as i32;
                return self.set(dst.0, dst.1, vec![V::S(ax::decode(&tail[..end], p.utf8)?)]);
            }
            0x1f => {
                let n = x.max(64) as usize;
                ensure!(
                    matches!(self.vars[dst.0].cells[dst.1], V::S(_)) && n <= MAX,
                    "invalid memexpand"
                );
                data.resize(n.max(len), 0);
            }
            0x20 => {
                let mut out = self.block(dst, p.utf8)?;
                let n = x.max(0) as usize;
                let to = span(y, n, out.len())?;
                out[to].copy_from_slice(&data[span(arg(&a, 2, 0), n, len)?]);
                data = out;
            }
            0x21 => data[span(arg(&a, 2, 0), y.max(0) as usize, len)?].fill(x as u8),
            _ => bail!("unknown HSP memory command"),
        }
        self.commit_block(dst, data, p.utf8)
    }
}
