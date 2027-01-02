// SPDX-License-Identifier: MPL-2.0
//! ISF control, arithmetic and timers. Jumps are indexed by a little-endian
//! word. File calls and local calls have independent return stacks.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Machine {
    pub script: String,
    pub pc: u32,
    pub parked: bool,
    calls: Vec<u32>,
    files: Vec<(String, u32, String)>,
    // Already loaded pages, scripts and sound handles keep their original bank.
    volumes: BTreeMap<String, String>,
    current_isf: String,
    vars: Vec<i32>,
    flags: Vec<bool>,
    masks: BTreeMap<u8, Vec<u8>>,
    seed: u32,
    pub deadline: u64,
    pub counter: Option<(u64, i32)>,
}

impl Machine {
    pub fn new(script: String) -> Self {
        Self {
            script,
            pc: 0,
            parked: false,
            calls: Vec::new(),
            files: Vec::new(),
            volumes: BTreeMap::new(),
            current_isf: "isf".into(),
            vars: vec![0; 1024],
            flags: vec![false; 1024],
            masks: BTreeMap::new(),
            seed: 1,
            deadline: 0,
            counter: None,
        }
    }
    pub fn return_title(&mut self, path: &str) -> Result<()> {
        let (volume, name) = path
            .strip_prefix("ikura-")
            .and_then(|s| s.split_once('/'))
            .context("invalid title member")?;
        ensure!(
            Self::valid_bank(volume) && name.eq_ignore_ascii_case("TITLE.ISF"),
            "invalid title script"
        );
        self.script = name.to_owned();
        self.current_isf = volume.to_owned();
        self.pc = 0;
        self.deadline = 0;
        self.counter = None;
        self.calls.clear();
        self.files.clear();
        Ok(())
    }
    pub fn is_current_member(&self, path: &str) -> bool {
        path.strip_prefix("ikura-").and_then(|s| s.split_once('/'))
            == Some((self.current_isf.as_str(), self.script.as_str()))
    }
    pub fn member(&self) -> String {
        format!("ikura-{}/{}", self.current_isf, self.script)
    }
    pub fn volume<'a>(&'a self, key: &'a str) -> &'a str {
        self.volumes.get(key).map_or(key, String::as_str)
    }
    pub fn asset(&self, key: &str, name: &str) -> String {
        format!("ikura-{}/{}", self.volume(key), name)
    }
    fn valid_bank(name: &str) -> bool {
        !name.is_empty()
            && name.len() <= 12
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    }
    pub fn switch(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        a: &mut Args<'_>,
    ) -> Result<()> {
        let key = ["isf", "ggd", "se", "mid", "voice", "wmsc"]
            .get(usize::from(a.byte()?))
            .copied()
            .unwrap_or("data");
        let name = a.name()?.to_ascii_lowercase();
        ensure!(Self::valid_bank(&name), "invalid Ikura volume");
        ensure!(
            !h.storage(id)?
                .list(Mount::Asset, &format!("ikura-{name}"))?
                .is_empty(),
            "missing Ikura volume {name}"
        );
        self.volumes.insert(key.to_owned(), name);
        Ok(())
    }
    pub fn checked(&self) -> bool {
        Self::valid_bank(&self.current_isf)
            && self.volumes.values().all(|v| Self::valid_bank(v))
            && self
                .files
                .iter()
                .all(|(name, _, v)| Self::valid_bank(v) && check_member(name).is_ok())
            && self.calls.len() <= 1024
            && self.files.len() <= 16
            && self.vars.len() <= 65536
            && self.flags.len() <= 65536
    }
    pub fn set(&mut self, id: u16, value: i32) {
        if let Some(v) = self.vars.get_mut(id as usize) {
            *v = value;
        }
    }
    pub fn get(&self, id: u16) -> i32 {
        self.vars.get(id as usize).copied().unwrap_or(0)
    }
    pub fn flag(&self, id: u16) -> bool {
        self.flags.get(id as usize).copied().unwrap_or(false)
    }
    pub fn set_flag(&mut self, id: u16, v: bool) {
        if let Some(f) = self.flags.get_mut(id as usize) {
            *f = v;
        }
    }
    // 00411D10 treats the bank as packed bytes, with bit zero first.
    fn matches_mask(&self, index: u8, mode: u8) -> Result<bool> {
        ensure!(mode < 4, "invalid flag comparison mode");
        let Some(data) = self.masks.get(&index) else {
            return Ok(false);
        };
        let mut mask = Args(data);
        while mask.0.first() != Some(&255) {
            let base = usize::from(mask.word()?);
            let span = usize::from(mask.word()?);
            let bytes = mask.take(span)?;
            ensure!(
                base + span <= self.flags.len().div_ceil(8),
                "flag mask outside bank"
            );
            for (offset, &bits) in bytes.iter().enumerate() {
                let mut actual = 0;
                for bit in 0..8 {
                    let id = ((base + offset) * 8 + bit) as u16;
                    actual |= u8::from(self.flag(id)) << bit;
                }
                let expected = if matches!(mode, 0 | 3) { bits } else { 0 };
                if actual & bits != expected {
                    return Ok(mode >= 2);
                }
            }
        }
        Ok(mode < 2)
    }
    fn rand(&mut self) -> i32 {
        self.seed = self.seed.wrapping_mul(214013).wrapping_add(2531011);
        ((self.seed >> 16) & 0x7fff) as i32
    }
    // 004369C0: signed low 30 bits, dereference, then optional random range.
    pub fn resolve(&mut self, raw: u32) -> i32 {
        let mut n = ((raw << 2) as i32) >> 2;
        if raw & 0x80000000 != 0 {
            n = self.vars.get(n as usize).copied().unwrap_or(0);
        }
        if raw & 0x40000000 != 0 && n != 0 {
            let sample = self.rand() * 32767 + self.rand();
            n = (sample % n) * n.signum();
        }
        n
    }
    pub fn value(&mut self, a: &mut Args<'_>) -> Result<i32> {
        Ok(self.resolve(a.dword()?))
    }
    fn expr(&mut self, a: &mut Args<'_>) -> Result<i32> {
        let mut sum = 0i32;
        let mut product = 0i32;
        loop {
            let op = a.byte()?;
            if op > 4 {
                break;
            }
            let v = self.value(a)?;
            let next = *a.0.first().context("missing expression terminator")?;
            product = match op {
                0 => v,
                1 => v.wrapping_neg(),
                2 => product.wrapping_mul(v),
                3 if v != 0 => product.wrapping_div(v),
                4 if v != 0 => product.wrapping_rem(v),
                _ => 0,
            };
            if next & 15 < 2 || next > 4 {
                sum = sum.wrapping_add(product);
                product = 0;
            }
        }
        Ok(sum.wrapping_add(product))
    }
    fn save_pc(&mut self) -> Result<()> {
        ensure!(self.calls.len() < 1024, "ISF subroutine stack overflow");
        self.calls.push(self.pc);
        Ok(())
    }
    pub fn dispatch(&mut self, s: &Script, op: Op<'_>, now: u64) -> Result<bool> {
        let mut a = Args(op.args);
        self.pc = op.next;
        match op.code {
            1 | 2 => {
                let mut name = a.name()?.to_ascii_uppercase();
                if !name.ends_with(".ISF") {
                    name.push_str(".ISF");
                }
                if op.code == 2 {
                    ensure!(self.files.len() < 16, "ISF file stack overflow");
                    self.files
                        .push((self.script.clone(), self.pc, self.current_isf.clone()));
                } else {
                    self.calls.clear();
                    self.files.clear();
                }
                self.script = name;
                self.current_isf = self.volume("isf").to_owned();
                self.pc = 0;
            }
            3 => {
                (self.script, self.pc, self.current_isf) =
                    self.files.pop().context("empty ISF file stack")?;
            }
            4 | 5 => {
                if op.code == 5 {
                    self.save_pc()?;
                }
                self.pc = s.label(a.word()?)?;
            }
            6 => self.pc = self.calls.pop().context("empty ISF call stack")?,
            7 | 8 => {
                let i = self.value(&mut a)? as usize;
                let n = usize::from(a.byte()?);
                let labels = a.take(2 * n)?;
                if i < n {
                    if op.code == 8 {
                        self.save_pc()?;
                    }
                    self.pc = s.label(u16::from_le_bytes(labels[i * 2..i * 2 + 2].try_into()?))?;
                }
            }
            0x30 => {
                self.flags = vec![false; usize::from(a.word()?) + 1];
                self.masks.clear();
            }
            0x31 | 0x32 => {
                let lo = a.word()?;
                let hi = if op.code == 0x32 { a.word()? } else { lo };
                let mode = a.byte()?;
                ensure!(mode <= 2, "invalid flag update mode");
                for i in lo..=hi {
                    self.set_flag(
                        i,
                        match mode {
                            0 => false,
                            1 => true,
                            _ => !self.flag(i),
                        },
                    );
                }
            }
            0x33 | 0x3b => {
                let take = self.flag(a.word()?) == (op.code == 0x33);
                let label = a.word()?;
                if take {
                    self.pc = s.label(label)?;
                }
            }
            0x34 | 0x46 => {
                let from = a.word()? as usize;
                let to = a.word()? as usize;
                let n = a.word()? as usize;
                if op.code == 0x34 {
                    if from.max(to) + n <= self.flags.len() {
                        self.flags.copy_within(from..from + n, to);
                    }
                } else if from.max(to) + n <= self.vars.len() {
                    self.vars.copy_within(from..from + n, to);
                }
            }
            0x35 => {
                let index = a.byte()?;
                ensure!(index < 100, "invalid packed flag mask");
                self.masks.insert(index, a.0.to_vec());
            }
            0x36 | 0x3c => {
                let index = a.byte()?;
                let mode = if op.code == 0x3c { a.byte()? } else { 0 };
                let label = a.word()?;
                if self.matches_mask(index, mode)? {
                    self.pc = s.label(label)?
                }
            }
            0x40 => self.vars = vec![0; usize::from(a.word()?) + 1],
            0x41..=0x44 => {
                let id = a.word()?;
                let n = match op.code {
                    0x41 => self.value(&mut a)?,
                    0x42 => self.get(id).wrapping_add(1),
                    0x43 => self.get(id).wrapping_sub(1),
                    _ => self.expr(&mut a)?,
                };
                self.set(id, n);
            }
            0x45 => {
                let lo = a.word()?;
                let hi = a.word()?;
                let raw = a.dword()?;
                let v = self.resolve(raw);
                for i in lo..=hi {
                    let n = if raw & 0x40000000 == 0 {
                        v
                    } else {
                        self.resolve(raw)
                    };
                    self.set(i, n);
                }
            }
            0x47 => loop {
                let l = self.value(&mut a)?;
                let cmp = a.byte()?;
                let r = self.value(&mut a)?;
                if !match cmp {
                    0 => l == r,
                    1 => l < r,
                    2 => l <= r,
                    3 => l > r,
                    4 => l >= r,
                    5 => l != r,
                    _ => bail!("invalid ISF comparison {cmp}"),
                } {
                    break;
                }
                match a.byte()? {
                    0 => {
                        self.pc = s.label(a.word()?)?;
                        break;
                    }
                    1 => {
                        let i = a.word()?;
                        let n = self.value(&mut a)?;
                        self.set(i, n);
                        break;
                    }
                    255 => break,
                    _ => continue,
                }
            },
            // The classic dispatch reads these arguments (including RNG
            // side effects), clears the instruction, and returns.
            0x64 | 0x66 | 0x67 if !s.modern => {
                self.value(&mut a)?;
                match op.code {
                    0x64 => {
                        a.byte()?;
                    }
                    0x66 => {
                        for _ in 0..3 {
                            self.value(&mut a)?;
                        }
                    }
                    _ => {
                        a.word()?;
                        a.word()?;
                    }
                }
            }
            // Direct routes to 00434C30 in the 2001 dispatch.
            0x68 | 0xbe | 0xbf if !s.modern => {}
            // KAZOKU 0042e153 -> 0042ddcd clears the active opcode and
            // advances by the record length. Only YUKI reads voice fields.
            0xef if !s.modern => return Ok(true),
            0xf1 => self.deadline = now.saturating_add(self.value(&mut a)?.max(0) as u64),
            0xfa => self.counter = Some((now, self.value(&mut a)?)),
            0xfb => self.counter = None,
            0xfc => {
                let elapsed = self.counter.map_or(0, |(at, base)| {
                    base.wrapping_add(now.saturating_sub(at) as i32)
                });
                self.set(a.word()?, elapsed);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_script() -> Script {
        Script::parse(vec![12, 0, 0, 0, 0x95, 0x97, 0, 0, 2, 0, 0, 0, 0, 2, 0, 2]).unwrap()
    }
    fn run(m: &mut Machine, code: u8, args: &[u8]) -> Result<()> {
        ensure!(
            m.dispatch(
                &test_script(),
                Op {
                    pc: m.pc,
                    code,
                    args,
                    next: 4
                },
                100
            )?,
            "unknown op"
        );
        Ok(())
    }
    #[test]
    fn arithmetic_branches_and_overlap() {
        let mut m = Machine::new("A.ISF".into());
        run(&mut m, 0x40, &[8, 0]).unwrap();
        run(
            &mut m,
            0x44,
            &[1, 0, 0, 11, 0, 0, 0, 1, 2, 0, 0, 0, 2, 3, 0, 0, 0, 5],
        )
        .unwrap();
        assert_eq!(m.get(1), 5);
        run(&mut m, 0x47, &[1, 0, 0, 128, 0, 5, 0, 0, 0, 0, 0, 0, 255]).unwrap();
        assert_eq!(m.pc, 2);
        run(&mut m, 0x41, &[2, 0, 255, 255, 255, 63]).unwrap();
        run(&mut m, 0x46, &[1, 0, 2, 0, 2, 0]).unwrap();
        assert_eq!((m.get(2), m.get(3)), (5, -1));
        run(&mut m, 0x42, &[3, 0]).unwrap();
        run(&mut m, 0x43, &[2, 0]).unwrap();
        assert_eq!((m.get(2), m.get(3)), (4, 0));
    }
    #[test]
    fn packed_masks_and_toggle() {
        let mut m = Machine::new("A.ISF".into());
        run(&mut m, 0x35, &[3, 0, 0, 2, 0, 128, 1, 255]).unwrap();
        assert!(m.matches_mask(3, 1).unwrap());
        run(&mut m, 0x31, &[8, 0, 1]).unwrap();
        assert!(m.matches_mask(3, 2).unwrap());
        assert!(m.matches_mask(3, 3).unwrap());
        run(&mut m, 0x31, &[7, 0, 2]).unwrap();
        run(&mut m, 0x36, &[3, 0, 0]).unwrap();
        assert_eq!(m.pc, 2);
        run(&mut m, 0x32, &[7, 0, 8, 0, 2]).unwrap();
        run(&mut m, 0x3c, &[3, 1, 0, 0]).unwrap();
        assert_eq!(m.pc, 2);
        assert!(!m.matches_mask(3, 2).unwrap());
    }
    #[test]
    fn calls_are_distinct_and_bounded() {
        let mut m = Machine::new("A.ISF".into());
        run(&mut m, 8, &[0, 0, 0, 0, 1, 0, 0]).unwrap();
        assert_eq!(m.pc, 2);
        run(&mut m, 2, b"sub\0").unwrap();
        assert_eq!(m.script, "SUB.ISF");
        run(&mut m, 3, &[]).unwrap();
        assert_eq!(m.script, "A.ISF");
        run(&mut m, 6, &[]).unwrap();
        assert_eq!(m.pc, 4);
        assert!(run(&mut m, 6, &[]).is_err());
    }
    #[test]
    fn flags_timers_and_implicit_values() {
        let mut m = Machine::new("A.ISF".into());
        run(&mut m, 0x32, &[0, 0, 2, 0, 1]).unwrap();
        run(&mut m, 0x34, &[1, 0, 4, 0, 2, 0]).unwrap();
        run(&mut m, 0x33, &[5, 0, 0, 0]).unwrap();
        assert_eq!(m.pc, 2);
        run(&mut m, 0xf1, &[50, 0, 0, 0]).unwrap();
        assert_eq!(m.deadline, 150);
        run(&mut m, 0xfa, &[7, 0, 0, 0]).unwrap();
        m.dispatch(
            &test_script(),
            Op {
                pc: m.pc,
                code: 0xfc,
                args: &[3, 0],
                next: 4,
            },
            194,
        )
        .unwrap();
        assert_eq!(m.get(3), 101);
        assert!((0..101).contains(&m.resolve(0xc0000003)));
    }
}
