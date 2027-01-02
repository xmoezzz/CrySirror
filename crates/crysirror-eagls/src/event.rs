// SPDX-License-Identifier: MPL-2.0
//! Native event files, measured in bytes after the 100 x 36 label table.
//! Windows 2011/2014 primary dispatch at 421829/421679 and numeric dispatch
//! at 422eba/422f2a respectively. Both tables have 174 slots and the same
//! 35 holes. The DLL exports the audio backend, not the event VM.
use anyhow::{Context, Result, bail, ensure};
use encoding_rs::SHIFT_JIS;
use std::collections::BTreeMap;

const DIRECTORY: usize = 100 * 36;
pub const MAX_EVENT: usize = DIRECTORY + 500_000;
pub(crate) fn valid(id: u16) -> bool {
    matches!(id,0..=4|6..=72|74..=75|80..=94|100..=101|110..=115|120..=125|130..=161|170..=173)
}
pub(crate) struct Event {
    pub labels: BTreeMap<String, usize>,
    body: Vec<u8>,
}
pub(crate) fn text(bytes: &[u8]) -> Result<String> {
    Ok(SHIFT_JIS
        .decode_without_bom_handling_and_without_replacement(bytes)
        .context("invalid CP932 in EAGLS event")?
        .into_owned())
}

pub(crate) enum Statement {
    End,
    Skip,
    Open,
    Close,
    Marker(String),
    History,
    Assign(String, String),
    Speaker(String),
    Dialogue(Option<u32>, String),
    Bookmark,
    Command(u16, Vec<String>),
}
pub(crate) fn lead(b: u8) -> bool {
    matches!(b,0x81..=0x9f|0xe0..=0xfc)
}
struct Tokens<'a> {
    code: &'a [u8],
    i: usize,
}
impl Tokens<'_> {
    fn peek(&self) -> u8 {
        self.code.get(self.i).copied().unwrap_or(0)
    }
    fn ws(&mut self) {
        while matches!(self.peek(), b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }
    fn until(&mut self, delims: &[u8]) -> Result<(String, u8)> {
        let (range, delim) = self.scan(delims, 4096)?;
        Ok((text(&self.code[range])?, delim))
    }
    // Branch bodies can span a whole event. Track byte positions without
    // decoding or allocating a string for an unexecuted arm.
    fn scan(&mut self, delims: &[u8], limit: usize) -> Result<(std::ops::Range<usize>, u8)> {
        let from = self.i;
        let mut quote = false;
        loop {
            ensure!(self.i - from < limit, "EAGLS token too long");
            let c = self.peek();
            if c == 0 || (!quote && delims.contains(&c)) {
                ensure!(!quote, "unterminated string");
                let field = from..self.i;
                self.i += usize::from(c != 0);
                return Ok((field, c));
            }
            if c == b'"' {
                quote = !quote;
            }
            self.i += if lead(c) { 2 } else { 1 };
            ensure!(self.i <= self.code.len(), "truncated CP932 token");
        }
    }
    fn line(&mut self) -> Result<String> {
        Ok(self.until(b"\r\n")?.0)
    }
    fn statement(&mut self) -> Result<Statement> {
        use Statement::*;
        self.ws();
        let c = self.peek();
        if c == 0 || c == b'%' {
            return Ok(End);
        }
        let start = self.i;
        self.i += 1;
        Ok(match c {
            b'/' | b';' => {
                self.line()?;
                Skip
            }
            b'{' => Open,
            b'}' => {
                self.until(b";\r\n")?;
                Close
            }
            b'$' => Marker(self.line()?),
            b'~' => {
                self.line()?;
                History
            }
            b'\\' => Bookmark,
            b'!' | b'#' => Speaker(self.line()?),
            b'&' => {
                let (number, q) = self.until(b"\"'")?;
                ensure!(q != 0, "missing dialogue opener");
                let (line, q) = self.until(b"\"'")?;
                ensure!(q != 0, "missing dialogue closer");
                let number = number
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|&n| n < crate::read_flags::COUNT);
                Dialogue(number, line)
            }
            b'@' | b'_' | b':' => {
                self.i = start;
                let (dest, eq) = self.until(b"=\r\n")?;
                if eq != b'=' {
                    self.ws();
                    ensure!(self.peek() == b'=', "expected assignment");
                    self.i += 1;
                }
                Assign(dest, self.line()?)
            }
            b'0'..=b'9' => {
                self.i = start;
                let (token, d) = self.until(b"(,{\r\n")?;
                let id = token
                    .trim()
                    .parse::<u16>()
                    .context("expected decimal EAGLS opcode")?;
                ensure!(valid(id), "invalid EAGLS numeric opcode {id}");
                // Compiled conditions carry a decimal block ID before
                // the opening delimiter. It is not a postfix operand.
                if d == b',' && matches!(id, 120..=123) {
                    while self.peek().is_ascii_digit() {
                        self.i += 1;
                    }
                }
                if id == 121 {
                    if d == b'{' {
                        self.i -= 1;
                    } else {
                        self.ws();
                        if self.peek() == b')' {
                            self.i += 1;
                        }
                    }
                    return Ok(Command(id, vec![]));
                }
                ensure!(matches!(d, b'(' | b','), "missing operands for EAGLS {id}");
                if matches!(id, 120 | 122 | 123) {
                    self.ws();
                    if self.peek() == b'(' {
                        self.i += 1;
                    }
                    let (expr, close) = self.until(b")")?;
                    ensure!(close == b')', "unterminated condition");
                    return Ok(Command(id, vec![expr]));
                }
                let mut args = Vec::new();
                loop {
                    let (field, d) = self.until(b",)")?;
                    ensure!(d != 0, "truncated EAGLS {id} operands");
                    ensure!(args.len() < 64, "too many EAGLS operands");
                    if d != b')' || !field.is_empty() || !args.is_empty() {
                        args.push(field);
                    }
                    if d == b')' {
                        break;
                    }
                }
                Command(id, args)
            }
            _ => bail!("invalid EAGLS prefix 0x{c:02x}"),
        })
    }
}
impl Event {
    pub fn parse(mut bytes: Vec<u8>) -> Result<Self> {
        ensure!(
            (DIRECTORY + 1..=MAX_EVENT).contains(&bytes.len()),
            "invalid event size"
        );
        let mut labels = BTreeMap::new();
        for row in bytes[..DIRECTORY].chunks_exact(36) {
            if row[0] == 0 {
                break;
            }
            let end = row[..32]
                .iter()
                .position(|v| *v == 0)
                .context("unterminated label")?;
            let name = text(&row[..end])?;
            let pc = u32::from_le_bytes(row[32..].try_into()?) as usize;
            ensure!(pc <= bytes.len() - DIRECTORY, "EAGLS label outside script");
            labels.entry(name).or_insert(pc);
        }
        bytes.drain(..DIRECTORY);
        Ok(Self {
            labels,
            body: bytes,
        })
    }
    pub fn next(&self, pc: &mut usize) -> Result<Statement> {
        ensure!(*pc <= self.body.len(), "EAGLS PC outside script");
        let mut t = Tokens {
            code: &self.body,
            i: *pc,
        };
        let op = t.statement()?;
        *pc = t.i;
        Ok(op)
    }
    pub fn block(&self, pc: &mut usize, skip: bool) -> Result<()> {
        let mut t = Tokens {
            code: &self.body,
            i: *pc,
        };
        t.ws();
        ensure!(t.peek() == b'{', "expected EAGLS block");
        t.i += 1;
        if skip {
            let mut depth = 1;
            while depth > 0 {
                let (_, ch) = t.scan(b"{}", MAX_EVENT)?;
                match ch {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        t.until(b";\r\n")?;
                    }
                    _ => bail!("missing EAGLS closing brace"),
                }
                ensure!(depth <= 16, "EAGLS block overflow");
            }
        }
        *pc = t.i;
        Ok(())
    }
}

/// Check the label table and first statement before accepting loose data.
pub fn check_boot(bytes: Vec<u8>) -> Result<()> {
    let event = Event::parse(bytes)?;
    let mut pc = 0;
    for _ in 0..256 {
        match event.next(&mut pc)? {
            Statement::Skip => continue,
            Statement::End => bail!("empty EAGLS event"),
            _ => return Ok(()),
        }
    }
    bail!("no EAGLS instructions in boot prefix")
}
