// SPDX-License-Identifier: MPL-2.0
//! SCR 2004. Byte offsets are relative to the code region, including return PCs.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub struct Program {
    code: Vec<u8>,
    pub labels: BTreeMap<String, usize>,
}

pub fn valid_header(header: &[u8], len: u64) -> bool {
    if header.len() < 16 || &header[..4] != b"SCR\0" || len > 2 << 20 {
        return false;
    }
    let count = u32::from_le_bytes(header[4..8].try_into().unwrap());
    let start = u32::from_le_bytes(header[8..12].try_into().unwrap());
    u64::from(start) == 16 + u64::from(count) * 16 && u64::from(start) + 2 <= len
}

fn string(bytes: &[u8]) -> Result<String> {
    let bytes = bytes.split(|&b| b == 0).next().unwrap_or_default();
    let (text, bad) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(bytes);
    ensure!(!bad, "invalid SCR CP932 string");
    Ok(text.into_owned())
}
impl Program {
    pub fn parse(mut file: Vec<u8>) -> Result<Self> {
        ensure!(valid_header(&file, file.len() as u64), "invalid SCR header");
        let start = u32::from_le_bytes(file[8..12].try_into()?) as usize;
        // The Windows SCR loader (0x40f2e0) uses the same fixed byte
        // representation for all fields after the 16-byte header.
        for byte in &mut file[16..] {
            *byte ^= 0xa5;
        }
        let mut labels = BTreeMap::new();
        for entry in file[16..start].chunks_exact(16) {
            let name = string(&entry[..12])?;
            let pc = u32::from_le_bytes(entry[12..].try_into()?) as usize;
            ensure!(pc <= file.len() - start, "invalid SCR entry");
            labels.entry(name).or_insert(pc);
        }
        Ok(Self {
            code: file.split_off(start),
            labels,
        })
    }
    pub fn instruction(&self, pc: usize) -> Result<Instruction> {
        let mut cursor = Cursor {
            code: &self.code,
            pc,
        };
        let op = cursor.word()? as usize;
        let fmt = *LAYOUTS
            .get(op)
            .with_context(|| format!("unknown SCR opcode {op:#x} at {pc:#x}"))?;
        let mut ins = Instruction {
            op,
            n: [0; 4],
            text: String::new(),
            target: 0,
            next: 0,
        };
        let mut arg = 0;
        for kind in fmt.bytes() {
            match kind {
                b'w' => {
                    ins.n[arg] = i32::from(cursor.word()? as i16);
                    arg += 1;
                }
                b's' => {
                    let n = cursor.word()? as usize;
                    ins.text = string(cursor.take(n)?)?;
                }
                b'p' => {
                    ins.target = u32::from_le_bytes(cursor.take(4)?.try_into()?) as usize;
                    ensure!(
                        ins.target < self.code.len(),
                        "SCR branch outside program at {pc:#x}"
                    );
                }
                _ => unreachable!(),
            }
        }
        ins.next = cursor.pc;
        Ok(ins)
    }
    pub fn table_target(&self, table: usize, ordinal: usize) -> Result<usize> {
        let pc = ordinal
            .checked_mul(6)
            .and_then(|x| x.checked_add(table))
            .context("invalid SCR hit table")?;
        let mut cursor = Cursor {
            code: &self.code,
            pc,
        };
        ensure!(
            cursor.word()? == 0x32,
            "expected SCR area branch at {pc:#x}"
        );
        let target = u32::from_le_bytes(cursor.take(4)?.try_into()?) as usize;
        ensure!(self.contains(target), "invalid SCR area branch");
        Ok(target)
    }
    pub fn contains(&self, pc: usize) -> bool {
        pc < self.code.len()
    }
}
struct Cursor<'a> {
    code: &'a [u8],
    pc: usize,
}
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pc.checked_add(n).context("SCR PC overflow")?;
        let bytes = self
            .code
            .get(self.pc..end)
            .context("truncated SCR instruction")?;
        self.pc = end;
        Ok(bytes)
    }
    fn word(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into()?))
    }
}

// 0x40f860: signed words, length-prefixed strings and code-relative pointers.
const LAYOUTS: [&str; 53] = [
    "", "s", "s", "", "p", "", "p", "", "p", "w", "w", "ww", "", "", "w", "w", "", "w", "w", "s",
    "w", "w", "s", "www", "ws", "ws", "w", "ws", "w", "", "sp", "", "w", "ww", "ww", "w", "", "w",
    "", "s", "ww", "www", "wwww", "wwwp", "ww", "ww", "ww", "s", "wwwp", "", "", "", "w",
];
pub struct Instruction {
    pub op: usize,
    pub n: [i32; 4],
    pub text: String,
    pub target: usize,
    pub next: usize,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Cpu {
    pub pc: usize,
    pub stack: Vec<usize>,
    branches: Vec<usize>,
    pub vars: BTreeMap<i32, i32>,
    pub global: BTreeMap<i32, i32>,
}
fn index(i: i32) -> Result<i32> {
    ensure!((0..64).contains(&i), "invalid SCR variable {i}");
    Ok(i)
}
fn quotient(x: i32, y: i32) -> Result<i32> {
    x.checked_div(y).context("invalid SCR division")
}
impl Cpu {
    pub fn valid(&self) -> bool {
        self.stack.len() <= 63
            && self.branches.len() <= 33
            && self.vars.keys().all(|k| index(*k).is_ok())
            && self.global.keys().all(|k| (0..95).contains(k))
    }
    pub fn call(&mut self, to: usize) -> Result<()> {
        ensure!(self.stack.len() < 63, "SCR call stack full");
        self.stack.push(self.pc);
        self.pc = to;
        Ok(())
    }
    pub fn control(&mut self, i: &Instruction) -> Result<()> {
        let [a, b, c, d] = i.n;
        let local = |n| -> Result<i32> { Ok(*self.vars.get(&index(n)?).unwrap_or(&0)) };
        let global = |n| -> Result<i32> {
            ensure!((0..95).contains(&n), "invalid SCR shared variable {n}");
            Ok(n)
        };
        match i.op {
            4 => self.call(i.target)?,
            6 => self.pc = i.target,
            7 => self.branches.clear(),
            8 => {
                ensure!(self.branches.len() < 33, "SCR jump table full");
                self.branches.push(i.target);
            }
            9 | 10 => {
                let pc = *self
                    .branches
                    .get(local(a)? as usize)
                    .context("invalid SCR jump index")?;
                if i.op == 10 {
                    self.call(pc)?;
                } else {
                    self.pc = pc;
                }
            }
            0x28 => {
                self.vars.insert(index(a)?, b);
            }
            0x29 | 0x2a => {
                let x = local(a)?;
                let v = match (i.op, b) {
                    (_, 0) => c,
                    (0x29, 1) => x.wrapping_add(c),
                    (0x29, 2) => x.wrapping_sub(c),
                    (0x29, 3) => x.wrapping_mul(c),
                    (0x29, 4) => quotient(x, c)?,
                    (0x2a, 1) => x.wrapping_add(c).min(d),
                    (0x2a, 2) => c.wrapping_sub(x).max(d),
                    (0x2a, 3) => x.wrapping_mul(c).min(d),
                    (0x2a, 4) => quotient(c, x)?.max(d),
                    _ => bail!("invalid SCR arithmetic selector {b}"),
                };
                self.vars.insert(a, v);
            }
            0x2b => {
                let x = local(a)?;
                if match b {
                    0 => x == c,
                    1 => x != c,
                    2 => x <= c,
                    3 => x < c,
                    4 => x >= c,
                    5 => x > c,
                    _ => bail!("invalid SCR comparison {b}"),
                } {
                    self.pc = i.target;
                }
            }
            0x2c => {
                self.vars
                    .insert(index(a)?, *self.global.get(&global(b)?).unwrap_or(&0));
            }
            0x2d => {
                self.global.insert(global(a)?, b);
            }
            0x2e => {
                self.global.insert(global(a)?, local(b)?);
            }
            _ => bail!("not a control opcode"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an installed Windows SCR scenario"]
    fn installed_script() -> Result<()> {
        let p = Program::parse(std::fs::read(std::env::var("YANE_SCR")?)?)?;
        let mut pc = 0;
        let mut count = [0; 53];
        let mut variants = BTreeMap::<usize, std::collections::BTreeSet<i32>>::new();
        let mut boundaries = std::collections::HashSet::new();
        let mut branches = vec![];
        while pc < p.code.len() {
            let i = p.instruction(pc).with_context(|| format!("at {pc:#x}"))?;
            if i.op == 0x32 {
                boundaries.insert(pc);
                branches.push(p.table_target(pc, 0)?);
                pc = i.next + 4;
                count[50] += 1;
                continue;
            }
            boundaries.insert(pc);
            if i.target > 0 {
                branches.push(i.target);
            }
            if !matches!(i.op, 0x28..=0x2e) {
                variants.entry(i.op).or_default().insert(i.n[0]);
            }
            count[i.op] += 1;
            pc = i.next;
        }
        eprintln!(
            "{} labels, {} instructions, counts={count:?}, variants={variants:?}",
            p.labels.len(),
            boundaries.len()
        );
        ensure!(
            branches
                .iter()
                .chain(p.labels.values())
                .all(|p| boundaries.contains(p)),
            "non-instruction target"
        );
        Ok(())
    }
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;
    fn ins(op: usize, n: [i32; 4]) -> Instruction {
        Instruction {
            op,
            n,
            text: String::new(),
            target: 91,
            next: 7,
        }
    }

    #[test]
    fn operands_and_addresses_are_checked() {
        let p = Program {
            code: vec![2, 0, 3, 0, b'A', b'B', 0, 0x32, 0, 0, 0, 0, 0],
            labels: Default::default(),
        };
        let line = p.instruction(0).unwrap();
        assert_eq!((line.text, line.next), ("AB".into(), 7));
        assert_eq!(p.table_target(7, 0).unwrap(), 0);
        assert!(p.table_target(0, 0).is_err());
        assert!(p.table_target(7, usize::MAX).is_err());
        for code in [
            vec![0x35, 0],
            vec![2, 0, 1, 0],
            vec![4, 0, 6, 0, 0, 0],
            vec![0x28, 0, 1, 0],
        ] {
            assert!(
                Program {
                    code,
                    labels: Default::default()
                }
                .instruction(0)
                .is_err()
            );
        }
    }
    #[test]
    fn all_operand_layouts_consume_their_exact_width() -> Result<()> {
        for (op, fmt) in LAYOUTS.iter().enumerate() {
            let mut code = (op as u16).to_le_bytes().to_vec();
            for field in fmt.bytes() {
                code.extend(vec![0; if field == b'p' { 4 } else { 2 }]);
            }
            let p = Program {
                code,
                labels: Default::default(),
            };
            assert_eq!(p.instruction(0)?.next, p.code.len());
        }
        Ok(())
    }
    #[test]
    fn arithmetic_comparisons_and_indirect_calls() -> Result<()> {
        let mut c = Cpu::default();
        for (op, results) in [(41, [8, 10, -6, 16, 0]), (42, [8, 5, 6, 5, 5])] {
            for (sel, want) in results.into_iter().enumerate() {
                c.control(&ins(40, [0, 2, 0, 0]))?;
                c.control(&ins(op, [0, sel as i32, 8, 5]))?;
                assert_eq!(c.vars[&0], want);
            }
        }
        c.control(&ins(45, [3, 2, 0, 0]))?;
        c.control(&ins(44, [0, 3, 0, 0]))?;
        c.control(&ins(46, [4, 0, 0, 0]))?;
        assert_eq!(c.global[&4], 2);
        for (sel, taken) in [true, false, true, false, true, false]
            .into_iter()
            .enumerate()
        {
            c.pc = 7;
            c.control(&ins(43, [0, sel as i32, 2, 0]))?;
            assert_eq!(c.pc == 91, taken);
        }
        assert!(c.control(&ins(41, [0, 4, 0, 0])).is_err());
        assert!(c.control(&ins(44, [0, 95, 0, 0])).is_err());
        for op in [7, 8, 9, 10] {
            c.pc = 7;
            c.control(&ins(op, [1, 0, 0, 0]))?;
            if op >= 9 {
                assert_eq!(c.pc, 91);
            }
        }
        assert_eq!(c.stack, [7]);
        Ok(())
    }
}
