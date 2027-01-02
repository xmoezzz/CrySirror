// SPDX-License-Identifier: MPL-2.0
//! HSP3 AX. Header ranges are bytes, CS addresses (including OT and
//! branch displacements) count little-endian 16-bit words.
use super::*;
pub const MAX: u64 = 32 << 20;
#[derive(Debug, Copy, Clone)]
pub struct Token {
    pub kind: u16,
    pub value: i32,
    pub comma: bool,
}
impl Token {
    pub fn is(self, k: u16, v: i32) -> bool {
        self.kind == k && self.value == v
    }
}
#[derive(Debug)]
pub struct Line {
    pub pc: u32,
    pub op: Token,
    pub skip: Option<u32>,
    pub args: Vec<Token>,
}
pub struct Program {
    pub lines: Vec<Line>,
    pub needs_clock: bool,
    pub vars: usize,
    pub options: options::Options,
    pub utf8: bool,
    pub status: i32,
    pub dish: bool,
    pub console: bool,
    pub gp: bool,
    pub functions: modules::Table,
    pub imports: BTreeMap<i32, imports::Binding>,
    data: Vec<u8>,
    labels: Vec<u32>,
}
impl Program {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        ensure!(
            (96..=MAX as usize).contains(&raw.len()) && raw.starts_with(b"HSP3"),
            "not an HSP3 AX object"
        );
        let field = |i: usize| u32::from_le_bytes(raw[i..i + 4].try_into().unwrap()) as usize;
        let version = field(4) as i32;
        let vars = field(8);
        ensure!(
            (0x300..0x400).contains(&version) && field(12) == raw.len() && vars <= 65536,
            "unsupported AX header"
        );
        let segment = |i| -> Result<&[u8]> {
            let a = field(i);
            let n = field(i + 4);
            ensure!(
                a >= 96 && a <= raw.len() && n <= raw.len() - a,
                "AX segment bounds at {i}"
            );
            Ok(&raw[a..a + n])
        };
        let cs = segment(16)?;
        let data = segment(24)?;
        let ot = segment(32)?;
        ensure!(
            field(16) + cs.len() <= field(24)
                && field(24) + data.len() <= field(32)
                && !cs.is_empty()
                && cs.len() % 2 == 0
                && ot.len() % 4 == 0,
            "invalid AX segment layout"
        );
        let mut words = cs
            .as_chunks::<2>()
            .0
            .iter()
            .map(|x| u16::from_le_bytes([x[0], x[1]]));
        let mut lines: Vec<Line> = Vec::new();
        while words.len() > 0 {
            let pc = (cs.len() / 2 - words.len()) as u32;
            let w = words.next().unwrap();
            let mut value = i32::from(words.next().context("short AX token")?);
            if w & 0x8000 != 0 {
                value |= i32::from(words.next().context("short wide AX token")?) << 16;
            }
            let t = Token {
                kind: w & 0xfff,
                value,
                comma: w & 0x4000 != 0,
            };
            match t.kind {
                1 => ensure!((value as usize) < vars, "bad variable at CS {pc}"),
                2 => ensure!((value as usize) < data.len(), "bad string at CS {pc}"),
                3 => ensure!(
                    data.get(value as usize..).is_some_and(|s| s.len() >= 8),
                    "bad double at CS {pc}"
                ),
                7 => ensure!((value as usize) < ot.len() / 4, "bad label at CS {pc}"),
                _ => {}
            }
            if w & 0x2000 != 0 {
                ensure!(lines.len() < 524288, "AX statement limit");
                let skip = if t.kind == 11 {
                    let n = words.next().context("short AX branch")?;
                    Some((cs.len() / 2 - words.len()) as u32 + u32::from(n))
                } else {
                    None
                };
                lines.push(Line {
                    pc,
                    op: t,
                    skip,
                    args: vec![],
                });
            } else {
                let line = lines.last_mut().context("AX missing first command")?;
                ensure!(line.args.len() < 4096, "AX statement too long");
                line.args.push(t);
            }
        }
        let target = |pc| {
            lines
                .binary_search_by_key(&pc, |l| l.pc)
                .map(|n| n as u32)
                .map_err(|_| anyhow::anyhow!("invalid AX branch to CS {pc}"))
        };
        let labels = ot
            .as_chunks::<4>()
            .0
            .iter()
            .map(|x| target(u32::from_le_bytes(*x)))
            .collect::<Result<Vec<_>>>()?;
        for i in 0..lines.len() {
            if let Some(pc) = lines[i].skip {
                let n = lines
                    .binary_search_by_key(&pc, |l| l.pc)
                    .map_err(|_| anyhow::anyhow!("invalid AX branch to CS {pc}"))?;
                lines[i].skip = Some(n as u32);
            }
        }
        let table = |i| {
            if field(i + 4) == 0 {
                Ok(&raw[..0])
            } else {
                segment(i)
            }
        };
        let runtime = raw
            .get(field(92)..field(16))
            .filter(|_| field(88) & 0x1000 != 0)
            .unwrap_or_default();
        let gp = runtime.starts_with(b"hsp3gp\0");
        let functions = modules::Table::parse(table(56)?, table(64)?)?;
        Ok(Self {
            options: if field(16) >= 112 && (field(88) & 0x1000 == 0 || field(92) >= 112) {
                options::Options::parse(table(104)?, data, vars)?
            } else {
                Default::default()
            },
            needs_clock: lines.iter().any(|l| l.args.iter().any(|t| t.is(13, 8))),
            imports: imports::imports(table(48)?, table(56)?, table(64)?, data),
            functions,
            // The 64-bit runtime is also a UTF-8 runtime, even when the
            // compiler only sets the HSP64 bit in BOOTOPT.
            status: if field(88) & 0x40000 != 0 {
                0x60000
            } else {
                (field(88) & 0x20000) as i32
            },
            lines,
            vars,
            console: runtime.starts_with(b"hsp3cl\0"),
            dish: gp || runtime.starts_with(b"hsp3dish\0"),
            gp,
            // The 64-bit compiler emits UTF-8 even without the explicit UTF-8 flag.
            utf8: field(88) & (0x20000 | 0x40000) != 0,
            data: data.to_vec(),
            labels,
        })
    }
    pub fn string(&self, offset: i32) -> Result<String> {
        let d = self.data.get(offset as usize..).context("bad DS offset")?;
        let n = d
            .iter()
            .take(1 << 20)
            .position(|&c| c == 0)
            .context("unterminated DS string")?;
        decode(&d[..n], self.utf8)
    }
    pub fn double(&self, offset: i32) -> f64 {
        let i = offset as usize;
        f64::from_le_bytes(self.data[i..i + 8].try_into().unwrap())
    }
    pub fn label(&self, t: Token) -> Result<u32> {
        ensure!(t.kind == 7, "expected AX label");
        self.labels
            .get(t.value as usize)
            .copied()
            .context("unknown AX label")
    }
    pub fn handle(&self, h: i32) -> super::V {
        if self.status & 0x40000 != 0 {
            super::V::Wide(h.into())
        } else {
            super::V::I(h)
        }
    }
    pub fn canvas(&self, ini: &[u8]) -> [u32; 2] {
        for l in self.lines.iter().take(12) {
            match (l.op.kind, l.op.value) {
                (9, 42 | 43)
                    if l.args.len() >= 3
                        && l.args[0].is(4, 0)
                        && l.args[1..3]
                            .iter()
                            .all(|t| t.kind == 4 && t.comma && (1..=8192).contains(&t.value)) =>
                {
                    return [l.args[1].value as u32, l.args[2].value as u32];
                }
                (9, 16) | (1, _) => continue,
                _ => break,
            }
        }
        let mut size = [640, 480];
        if self.dish {
            for line in ini.split(|b| *b == b'\n') {
                let Ok(line) = std::str::from_utf8(line) else {
                    continue;
                };
                let Some((name, value)) = line.split_once('=') else {
                    continue;
                };
                let axis = match name.trim() {
                    "wx" => 0,
                    "wy" => 1,
                    _ => continue,
                };
                if let Ok(n @ 1..=8192) = value.trim().parse::<u32>() {
                    size[axis] = n;
                }
            }
        }
        size
    }
}
pub fn decode(bytes: &[u8], utf8: bool) -> Result<String> {
    if utf8 {
        return Ok(std::str::from_utf8(bytes)?.to_string());
    }
    let (s, _, bad) = encoding_rs::SHIFT_JIS.decode(bytes);
    ensure!(!bad, "invalid CP932 string");
    Ok(s.into_owned())
}
