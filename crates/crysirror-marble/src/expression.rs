// SPDX-License-Identifier: MPL-2.0
//! Marble x86 integer operations. 00434824 applies one pending ALU operation,
//! 004348c4 scans left-to-right, 00435238 assigns and 00435720 compares.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize)]
pub(crate) struct Variables {
    values: Vec<i32>,
    pub(crate) system: Vec<i32>,
    global: [i32; 10],
    bits: BTreeSet<(u8, usize)>,
    seed: u32,
}
impl Default for Variables {
    fn default() -> Self {
        Self {
            values: vec![0; 2000],
            system: vec![0; 1000],
            global: [0; 10],
            bits: BTreeSet::new(),
            seed: 1,
        }
    }
}

fn address(expr: &str) -> Result<(u8, usize, &str)> {
    let bank = *expr.as_bytes().first().context("missing variable")?;
    let width = match bank {
        b'G' => 1,
        b'T' => 4,
        b'F' | b'E' | b'V' | b'P' | b'S' => 3,
        _ => bail!("invalid Marble register class"),
    };
    let number = expr.get(1..1 + width).context("short Marble register")?;
    ensure!(
        number.bytes().all(|b| b.is_ascii_digit()),
        "invalid Marble register digits"
    );
    Ok((bank, number.parse()?, &expr[1 + width..]))
}

impl Variables {
    pub(crate) fn events(&self) -> BTreeSet<usize> {
        self.bits
            .iter()
            .filter_map(|&(b, i)| (b == b'E').then_some(i))
            .collect()
    }
    pub(crate) fn merge_events(&mut self, events: &BTreeSet<usize>) {
        self.bits.extend(events.iter().map(|i| (b'E', *i)));
    }

    pub(crate) fn event(&self, index: u16) -> bool {
        self.bits.contains(&(b'E', usize::from(index)))
    }
    // Both builds count these seven inclusive E-bank ranges at special 6.
    pub(crate) fn percent(&self) -> usize {
        let n = [
            1..=38,
            101..=131,
            201..=250,
            301..=337,
            401..=444,
            501..=521,
            601..=607,
        ]
        .into_iter()
        .flatten()
        .filter(|i| self.bits.contains(&(b'E', *i)))
        .count();
        n * 100 / 228
    }
    // Borland RTL routine at 00508ee8, shared with the shake dispatcher.
    pub(crate) fn random(&mut self) -> i32 {
        self.seed = self.seed.wrapping_mul(0x015a4e35).wrapping_add(1);
        ((self.seed >> 16) & 0x7fff) as i32
    }
    pub(crate) fn sprite_init(&mut self) {
        // 0044999a and 0044ccda. Centers for one, two, three and four
        // consecutive portrait slots, followed by their vertical offsets.
        self.system[80..90].copy_from_slice(&[400, 250, 550, 200, 400, 600, 100, 300, 500, 700]);
        self.system[90..100].fill(0);
    }
    pub(crate) fn game_init(&mut self) {
        self.values[..1000].fill(0);
        self.bits.retain(|(bank, _)| !matches!(*bank, b'F' | b'T'));
        self.sprite_init();
    }
    pub(crate) fn record(&mut self) {
        self.values[..1000].fill(0);
        self.bits.retain(|(bank, _)| *bank != b'F');
        if self.system[151] != 2 {
            self.system[151] = 1;
            self.system[152] = 0;
        }
        self.system[153] = 0;
    }
    pub(crate) fn valid(&self) -> bool {
        self.system.len() == 1000 && self.values.len() == 2000
    }

    fn index(&self, bank: u8, index: usize) -> Result<usize> {
        if bank != b'P' {
            return Ok(index);
        }
        let value = *self.values.get(index).context("invalid indirect address")?;
        ensure!(
            (0..2000).contains(&value),
            "Marble pointer outside value bank"
        );
        Ok(value as usize)
    }
    fn read(&self, bank: u8, index: usize) -> Result<i32> {
        let at = self.index(bank, index)?;
        Ok(match bank {
            b'P' | b'V' => *self.values.get(at).context("short value bank")?,
            b'S' => *self.system.get(at).context("short system bank")?,
            b'G' => self.global[at],
            b'E' | b'T' | b'F' => i32::from(self.bits.contains(&(bank, at))),
            _ => bail!("unknown register"),
        })
    }
    pub(crate) fn assign(&mut self, statement: &str) -> Result<()> {
        let compact = normalized(statement);
        for part in compact.split(';').filter(|s| !s.is_empty()) {
            let (bank, index, tail) = address(part)?;
            let expr = tail
                .strip_prefix('=')
                .context("missing Marble assignment sign")?;
            let value = self.eval(expr)?;
            let at = self.index(bank, index)?;
            match bank {
                b'V' | b'P' => *self.values.get_mut(at).context("short value bank")? = value,
                b'S' => *self.system.get_mut(at).context("short system bank")? = value,
                b'G' => self.global[at] = value,
                b'F' | b'E' | b'T' => match value {
                    0 => {
                        self.bits.remove(&(bank, at));
                    }
                    1 => {
                        self.bits.insert((bank, at));
                    }
                    _ if bank == b'F' => {}
                    _ => bail!("invalid bit assignment"),
                },
                _ => bail!("unknown register"),
            }
        }
        Ok(())
    }
    /// No operator precedence. _&, _| and _X are the two-byte bit operators.
    pub(crate) fn eval(&mut self, expr: &str) -> Result<i32> {
        let mut text = expr;
        let mut lhs = 0i32;
        let mut op = b'+';
        if let Some(rest) = text.strip_prefix('-') {
            op = b'-';
            text = rest
        }
        loop {
            let first = *text
                .as_bytes()
                .first()
                .context("expected a Marble operand")?;
            let rhs = if first.is_ascii_digit() || first == b'R' {
                let rand = first == b'R';
                if rand {
                    text = &text[1..];
                }
                let count = text.bytes().take_while(u8::is_ascii_digit).count();
                ensure!(count > 0, "missing decimal digits");
                let mut value = 0i32;
                for digit in text[..count].bytes() {
                    value = value.wrapping_mul(10).wrapping_add(i32::from(digit - b'0'));
                }
                text = &text[count..];
                if rand {
                    ensure!(count <= 6 && value > 0, "invalid Marble random bound");
                    self.random() % value
                } else {
                    value
                }
            } else {
                let (bank, index, rest) = address(text)?;
                text = rest;
                self.read(bank, index)?
            };
            lhs = match op {
                b'+' => lhs.wrapping_add(rhs),
                b'-' => lhs.wrapping_sub(rhs),
                b'*' => lhs.wrapping_mul(rhs),
                b'/' | b'%' if rhs == 0 => 0,
                b'/' => lhs.checked_div(rhs).context("Marble division overflow")?,
                b'%' => lhs.checked_rem(rhs).context("Marble division overflow")?,
                b'&' => lhs & rhs,
                b'|' => lhs | rhs,
                b'X' => lhs ^ rhs,
                _ => bail!("unknown arithmetic operation"),
            };
            if text.is_empty() {
                return Ok(lhs);
            }
            match text.as_bytes() {
                [b'_', v @ (b'&' | b'|' | b'X'), ..] => {
                    op = *v;
                    text = &text[2..]
                }
                [v @ (b'+' | b'-' | b'*' | b'/' | b'%'), ..] => {
                    op = *v;
                    text = &text[1..]
                }
                _ => bail!("bad Marble arithmetic operator"),
            }
        }
    }
    pub(crate) fn condition(&mut self, condition: &str) -> Result<bool> {
        let expr = normalized(condition);
        ensure!(expr.len() <= 100, "Marble condition length");
        let mut rest = expr.as_str();
        loop {
            let left = rest
                .find(['=', '!', '<', '>'])
                .context("missing comparison")?;
            let a = self.eval(&rest[..left])?;
            let op = rest.as_bytes()[left];
            rest = &rest[left + 1..];
            let inclusive = rest.starts_with('=');
            if inclusive {
                rest = &rest[1..];
            }
            let split = rest.find(['&', '|']).unwrap_or(rest.len());
            let b = self.eval(&rest[..split])?;
            let pass = match op {
                b'=' => a == b,
                b'!' => a != b,
                b'<' => a < b || inclusive && a == b,
                b'>' => a > b || inclusive && a == b,
                _ => bail!("invalid Marble comparison"),
            };
            match rest.as_bytes().get(split) {
                Some(b'&') if pass => (),
                Some(b'|') if !pass => (),
                _ => return Ok(pass),
            }
            rest = &rest[split + 1..];
        }
    }
}
fn normalized(s: &str) -> String {
    s.replace([' ', '\t', '　'], "").to_ascii_uppercase()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assignment_indirection_and_conditions() {
        let mut v = Variables::default();
        v.assign("V001=002;P001 = 1+2*3;G3=V002;E999=1;T9999=1;F001=1;S006=42")
            .unwrap();
        assert!(
            v.condition("g3==9 & v002>=9 & s006>0 & E999=1 & T9999=1 & F001!=0")
                .unwrap()
        );
        assert!(v.condition("V001<2|V002<=9").unwrap());
        assert!(!v.condition("V001=0&V001=2").unwrap());
        v.assign("V001=-1").unwrap();
        assert!(v.assign("P001=3").is_err());
    }
    #[test]
    fn alu_and_random() {
        let mut v = Variables::default();
        for (text, n) in [
            ("7/0", 0),
            ("6%0", 0),
            ("7/2", 3),
            ("7%2", 1),
            ("1_|4_X1_&6", 4),
            ("2147483647+1", i32::MIN),
            ("R100", 46),
        ] {
            assert_eq!(v.eval(text).unwrap(), n, "{text}");
        }
        for text in ["R0", "V1", "V@23", "5+", "@", "1&2"] {
            assert!(v.eval(text).is_err())
        }
    }
}
