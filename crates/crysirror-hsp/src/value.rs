// SPDX-License-Identifier: MPL-2.0
use super::*;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum V {
    I(i32),
    Wide(i64),
    F(f64),
    S(String),
    Label(u32),
    Object(u32),
    Com(u32),
    Variant(Box<automation::Variant>),
    Omitted,
}
impl V {
    pub fn wide(&self) -> i64 {
        match self {
            Self::Wide(n) => *n,
            Self::F(v) => *v as i64,
            Self::S(s) => s.trim().parse().unwrap_or_default(),
            _ => self.int() as i64,
        }
    }
    pub fn int(&self) -> i32 {
        match self {
            Self::I(i) => *i,
            Self::Wide(n) => *n as i32,
            Self::F(f) => *f as i32,
            Self::S(s) => s.trim().parse().unwrap_or_default(),
            _ => 0,
        }
    }
    pub fn float(&self) -> f64 {
        match self {
            Self::F(f) => *f,
            Self::Wide(n) => *n as f64,
            Self::S(s) => s.trim().parse().unwrap_or_default(),
            _ => self.int() as f64,
        }
    }
    pub fn text(&self) -> String {
        match self {
            Self::S(s) => s.clone(),
            Self::I(i) => i.to_string(),
            Self::Wide(n) => n.to_string(),
            Self::F(f) => format!("{f:.6}"),
            _ => String::new(),
        }
    }
    pub fn ty(&self) -> i32 {
        match self {
            Self::I(_) => 4,
            Self::F(_) => 3,
            Self::S(_) => 2,
            Self::Label(_) => 1,
            Self::Wide(_) => 8,
            Self::Object(_) => 5,
            Self::Com(_) => 6,
            Self::Variant(_) => 7,
            _ => 0,
        }
    }
    pub fn calc(self, op: i32, b: V) -> Result<V> {
        use V::*;
        let boolean = |yes: bool| I(i32::from(yes));
        let out = match self {
            I(a) => {
                let b = b.int();
                match op {
                    0 => I(a.wrapping_add(b)),
                    1 => I(a.wrapping_sub(b)),
                    2 => I(a.wrapping_mul(b)),
                    3 | 4 => {
                        if b == 0 {
                            bail!(GuestFault(19, "division by zero"))
                        }
                        I(if op == 3 {
                            a.wrapping_div(b)
                        } else {
                            a.wrapping_rem(b)
                        })
                    }
                    5 => I(a & b),
                    6 => I(a | b),
                    7 => I(a ^ b),
                    8 => boolean(a == b),
                    9 => boolean(a != b),
                    10 => boolean(a > b),
                    11 => boolean(a < b),
                    12 => boolean(a >= b),
                    13 => boolean(a <= b),
                    14 => I(a.wrapping_shr(b as u32)),
                    15 => I(a.wrapping_shl(b as u32)),
                    _ => bail!("unknown integer operator {op}"),
                }
            }
            Wide(a) => {
                let b = b.wide();
                match op {
                    0 => Wide(a.wrapping_add(b)),
                    1 => Wide(a.wrapping_sub(b)),
                    2 => Wide(a.wrapping_mul(b)),
                    3 | 4 => {
                        if b == 0 {
                            bail!(GuestFault(19, "division by zero"))
                        }
                        Wide(if op == 3 {
                            a.wrapping_div(b)
                        } else {
                            a.wrapping_rem(b)
                        })
                    }
                    5 => Wide(a & b),
                    6 => Wide(a | b),
                    7 => Wide(a ^ b),
                    8 => boolean(a == b),
                    9 => boolean(a != b),
                    10 => boolean(a > b),
                    11 => boolean(a < b),
                    12 => boolean(a >= b),
                    13 => boolean(a <= b),
                    14 => Wide(a.wrapping_shr(b as u32)),
                    15 => Wide(a.wrapping_shl(b as u32)),
                    _ => bail!("unknown integer operator {op}"),
                }
            }
            F(a) => {
                let b = b.float();
                match op {
                    0 => F(a + b),
                    1 => F(a - b),
                    2 => F(a * b),
                    3 | 4 => {
                        if b == 0. {
                            bail!(GuestFault(19, "division by zero"))
                        }
                        F(if op == 3 { a / b } else { a % b })
                    }
                    8 => boolean(a == b),
                    9 => boolean(a != b),
                    10 => boolean(a > b),
                    11 => boolean(a < b),
                    12 => boolean(a >= b),
                    13 => boolean(a <= b),
                    _ => bail!("bad double operator {op}"),
                }
            }
            S(mut a) => match op {
                0 => {
                    a.push_str(&b.text());
                    ensure!(a.len() <= 1 << 20, "string too large");
                    S(a)
                }
                8 => boolean(a == b.text()),
                9 => boolean(a != b.text()),
                _ => bail!("bad string operator {op}"),
            },
            _ => bail!("invalid expression type"),
        };
        ensure!(
            !matches!(out,F(f) if !f.is_finite()),
            "non-finite expression"
        );
        Ok(out)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Array {
    pub dim: [usize; 4],
    pub cells: Vec<V>,
    pub capacity: usize,
    pub raw: BTreeMap<usize, Vec<u8>>,
}
impl Default for Array {
    fn default() -> Self {
        Self {
            dim: [1, 0, 0, 0],
            cells: vec![V::I(0)],
            capacity: 0,
            raw: Default::default(),
        }
    }
}
impl Array {
    pub fn index(&self, ix: &[V]) -> Result<usize> {
        ensure!(ix.len() <= 4, "too many array subscripts");
        let mut pos = 0usize;
        for (i, v) in ix.iter().enumerate().rev() {
            let n = v.int() as usize;
            ensure!(n < self.dim[i], "array subscript out of range");
            pos = pos
                .checked_mul(self.dim[i])
                .and_then(|p| p.checked_add(n))
                .context("array overflow")?;
        }
        ensure!(pos < self.cells.len(), "array position out of range");
        Ok(pos)
    }
}
pub fn arg(v: &[V], n: usize, d: i32) -> i32 {
    match v.get(n) {
        None | Some(V::Omitted) => d,
        Some(a) => a.int(),
    }
}
pub fn string(v: &[V], n: usize) -> Result<String> {
    Ok(v.get(n).context("missing argument")?.text())
}
pub fn encoded(s: &str, utf8: bool) -> Vec<u8> {
    if utf8 {
        s.as_bytes().to_vec()
    } else {
        encoding_rs::SHIFT_JIS.encode(s).0.into_owned()
    }
}
pub fn function(k: i32, v: &[V], utf8: bool, seed: &mut u32) -> Result<V> {
    use V::*;
    let a = v.first().context("missing function parameter")?;
    let x = a.float();
    let i = a.int();
    let j = arg(v, 1, 0);
    let n = arg(v, 2, 0);
    let y = v.get(1).map_or(0., V::float);
    let b = || encoded(&a.text(), utf8);
    Ok(match k {
        0 => I(i),
        0x200 => Wide(a.wide()),
        1 => {
            ensure!(i > 0, "bad rnd limit");
            *seed = seed.wrapping_mul(214013).wrapping_add(2531011);
            I(((*seed >> 16) & 32767) as i32 % i)
        }
        2 => I(b().len() as i32),
        7 => I(match a {
            S(t) => match t.as_str() {
                "int" => 4,
                "str" => 2,
                "double" => 3,
                "label" => 1,
                "int64" => 8,
                "struct" => 5,
                "comobj" => 6,
                "variant" => 7,
                _ => bail!(GuestFault(3, "unknown variable type")),
            },
            _ => a.ty(),
        }),
        15 => {
            let s = b();
            let sub = encoded(&string(v, 2)?, utf8);
            ensure!(!sub.is_empty(), "empty needle");
            I(s.get(j as usize..)
                .and_then(|t| t.windows(sub.len()).position(|w| w == sub))
                .map_or(-1, |i| i as i32))
        }
        16 => I(i.wrapping_abs()),
        17 => {
            let (lo, hi) = (arg(v, 1, i32::MIN), arg(v, 2, i32::MAX));
            ensure!(lo <= hi, "invalid limit");
            I(i.clamp(lo, hi))
        }
        0x100 => S(a.text()),
        0x103 => {
            use crysirror_text::printf_values::{Value as Field, format};
            let args = v[1..]
                .iter()
                .map(|x| match x {
                    S(s) => Field::Text(s),
                    _ => Field::Number(x.float()),
                })
                .collect::<Vec<_>>();
            let out = format(&a.text(), &args, 1 << 20)?;
            ensure!(!out.invalid, "invalid strf format");
            S(out.text)
        }
        0x101 => {
            let bytes = b();
            let len = n.max(0) as usize;
            let start = if j < 0 {
                bytes.len().saturating_sub(len)
            } else {
                (j as usize).min(bytes.len())
            };
            S(ax::decode(
                &bytes[start..(start + len).min(bytes.len())],
                utf8,
            )?)
        }
        0x104 => S(internal::path_part(a.text(), j)),
        0x105 => {
            let s = a.text();
            let c = char::from_u32(arg(v, 2, 32) as u32).context("bad trim character")?;
            S(match j {
                0 => s.trim_matches(c).to_owned(),
                1 => s.trim_start_matches(c).to_owned(),
                2 => s.trim_end_matches(c).to_owned(),
                3 => s.replace(c, ""),
                _ => bail!("bad trim mode"),
            })
        }
        0x180 => F(x.sin()),
        0x181 => F(x.cos()),
        0x182 => F(x.tan()),
        0x183 => F(x.atan2(v.get(1).map_or(1., V::float))),
        0x184 => F(x.sqrt()),
        0x185 => F(x),
        0x186 => F(x.abs()),
        0x187 => F(x.exp()),
        0x188 => F(x.ln()),
        0x189 => {
            let lo = v.get(1).map_or(-f64::MAX, V::float);
            let hi = v.get(2).map_or(f64::MAX, V::float);
            ensure!(lo <= hi, "bad limitf bounds");
            F(x.clamp(lo, hi))
        }
        0x18a => F(x.powf(y)),
        _ => bail!("unsupported HSP internal function 0x{k:x}"),
    })
}

pub fn bytes(values: &[V]) -> usize {
    values
        .iter()
        .map(|v| match v {
            V::S(s) => s.len(),
            V::Variant(v) => v.cost(),
            _ => 0,
        })
        .sum()
}
