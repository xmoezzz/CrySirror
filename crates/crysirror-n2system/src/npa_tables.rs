// SPDX-License-Identifier: MPL-2.0
//! Finds the archive material of an installed game in its own program file.
//!
//! The program holds a 256-byte substitution T as plain data. With D as its
//! inverse, the first N2System generation reads archives through D and the
//! later one through the complement of D applied three times. NPSF packets
//! use D. Archive entries are zlib streams, so their first two bytes show
//! whether a table fits, and which data words do. No table or word of a game
//! is part of this source.
use anyhow::{Context, Result, ensure};
use crysirror_core::{service::AssetReader, state::ClientId};
use crysirror_resource::{DecodeContext, TransformRegistry, TransformSpec, io};
use std::sync::Arc;

const HEADER: usize = 41;
const INDEX_LIMIT: u64 = 16 * 1024 * 1024;
/// Entries compared per archive.
const SAMPLES: usize = 8;
/// Largest entry that is worth inflating for the last check.
const PROOF_LIMIT: u32 = 1024 * 1024;
/// Largest program file that is searched.
pub const PROGRAM_LIMIT: u64 = 64 * 1024 * 1024;

/// What the archives and packets of one game are read with.
pub struct Tables {
    /// Effective substitution of encrypted archives.
    pub archive: [u8; 256],
    /// Data word; only its low byte has an effect.
    pub word: u32,
    /// Substitution of NPSF packets, when it is known by itself.
    pub packet: Option<[u8; 256]>,
}
impl std::fmt::Debug for Tables {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tables([redacted])")
    }
}

/// How a program derives the archive substitution from its table.
#[derive(Clone, Copy)]
enum Form {
    Inverse,
    ComplementCube,
}
impl Form {
    fn at(self, inverse: &[u8; 256], value: u8) -> u8 {
        let next = |v: u8| inverse[v as usize];
        match self {
            Self::Inverse => next(value),
            Self::ComplementCube => !next(next(next(value))),
        }
    }
}

struct Sample {
    source: Arc<dyn AssetReader>,
    at: u64,
    stored: u32,
    size: u32,
    name_length: usize,
    name_sum: u8,
    product: u8,
    head: [u8; 2],
}
impl Sample {
    /// The shift is `((word - name_sum) * name_length + product) * size`.
    fn factor(&self) -> u8 {
        (self.name_length as u8).wrapping_mul(self.size as u8)
    }
    fn shift(&self, word: u8) -> u8 {
        word.wrapping_sub(self.name_sum)
            .wrapping_mul(self.factor())
            .wrapping_add(self.product.wrapping_mul(self.size as u8))
    }
    /// The shift that turns the first two bytes into a zlib header.
    fn zlib_shift(&self, form: Form, inverse: &[u8; 256]) -> Option<u8> {
        let shift = form.at(inverse, self.head[0]).wrapping_sub(0x78);
        let flags = form.at(inverse, self.head[1])
            .wrapping_sub(shift)
            .wrapping_sub(1);
        // No preset dictionary, and the header check of RFC 1950.
        (flags & 0x20 == 0 && (0x7800 + u16::from(flags)).is_multiple_of(31)).then_some(shift)
    }
    fn inflates(&self, form: Form, inverse: &[u8; 256], word: u8) -> Result<bool> {
        let mut bytes = vec![0; self.stored as usize];
        io::read_exact_at(self.source.as_ref(), self.at, &mut bytes)?;
        let shift = self.shift(word);
        for (i, b) in bytes.iter_mut().take(0x1000 + self.name_length).enumerate() {
            *b = form.at(inverse, *b).wrapping_sub(shift).wrapping_sub(i as u8);
        }
        let mut spec = TransformSpec::new("zlib");
        spec.expected_size = Some(self.size.into());
        Ok(TransformRegistry::default()
            .apply(
                &spec,
                io::memory(bytes),
                &serde_json::Value::Null,
                &DecodeContext::new(ClientId(1)),
            )
            .and_then(|out| crysirror_resource::read_all(out.as_ref(), self.size.into()))
            .is_ok_and(|out| out.len() == self.size as usize))
    }
}

/// Small encrypted entries of a game that a table must be able to read.
pub struct Samples(Vec<Sample>);
impl Samples {
    /// Reads the indexes of `archives` in order, and stops as soon as one
    /// entry can tell all data words apart. None: no archive is encrypted.
    pub fn read(archives: &[Arc<dyn AssetReader>]) -> Result<Option<Self>> {
        let mut samples = Vec::new();
        for source in archives {
            let mut found = entries(source)?;
            found.sort_by_key(|e| (e.factor().trailing_zeros(), e.stored));
            found.truncate(SAMPLES);
            for e in &mut found {
                io::read_exact_at(source.as_ref(), e.at, &mut e.head)?;
            }
            samples.append(&mut found);
            if samples.iter().any(|e| e.factor() % 2 == 1) {
                break;
            }
        }
        Ok((!samples.is_empty()).then_some(Self(samples)))
    }
    /// Searches one program. None: it has no table that reads the samples.
    pub fn find(&self, program: &[u8]) -> Result<Option<Tables>> {
        for table in permutations(program) {
            let mut inverse = [0; 256];
            for (i, &v) in table.iter().enumerate() {
                inverse[v as usize] = i as u8;
            }
            for form in [Form::Inverse, Form::ComplementCube] {
                if let Some(word) = self.word(form, &inverse)? {
                    return Ok(Some(Tables {
                        archive: std::array::from_fn(|i| form.at(&inverse, i as u8)),
                        word: word.into(),
                        packet: Some(inverse),
                    }));
                }
            }
        }
        Ok(None)
    }
    /// The data word that fits every sample. Words that are left together
    /// give the same shifts, so the first of them is as good as the others.
    fn word(&self, form: Form, inverse: &[u8; 256]) -> Result<Option<u8>> {
        let mut words = [true; 256];
        for sample in &self.0 {
            let Some(shift) = sample.zlib_shift(form, inverse) else {
                return Ok(None);
            };
            for (word, fits) in words.iter_mut().enumerate() {
                *fits &= sample.shift(word as u8) == shift;
            }
        }
        let Some(word) = words.iter().position(|fits| *fits) else {
            return Ok(None);
        };
        let proof = self.0.iter().filter(|e| e.size <= PROOF_LIMIT && e.stored <= PROOF_LIMIT);
        let proof = proof
            .min_by_key(|e| e.stored)
            .context("N2System archives have no small entry to check a table with")?;
        Ok(proof.inflates(form, inverse, word as u8)?.then_some(word as u8))
    }
}

/// File entries of an encrypted archive; none when it is not encrypted.
fn entries(source: &Arc<dyn AssetReader>) -> Result<Vec<Sample>> {
    let mut header = [0; HEADER];
    io::read_exact_at(source.as_ref(), 0, &mut header).context("NPA header")?;
    ensure!(header.starts_with(b"NPA"), "NPA signature");
    let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| header[at + i]));
    if header[16] == 0 {
        return Ok(Vec::new());
    }
    ensure!(
        header[15] != 0,
        "NPA archive is encrypted but not compressed; its table cannot be checked"
    );
    let product = word(7).wrapping_mul(word(11));
    let (count, length) = (word(17), u64::from(word(37)));
    ensure!(length <= INDEX_LIMIT, "NPA index byte limit");
    let mut index = vec![0; length as usize];
    io::read_exact_at(source.as_ref(), HEADER as u64, &mut index).context("NPA index")?;
    let name_key = product.to_le_bytes().iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    let mut rest = index.as_slice();
    let mut take = |n: usize| -> Result<&[u8]> {
        let (head, tail) = rest.split_at_checked(n).context("NPA index is cut off")?;
        rest = tail;
        Ok(head)
    };
    let mut result = Vec::new();
    for row in 0..count {
        let name_length = u32::from_le_bytes(take(4)?.try_into()?) as usize;
        let row_key = row.to_le_bytes()[..].iter().fold(name_key, |sum, b| sum.wrapping_add(*b));
        let name_sum = take(name_length)?.iter().enumerate().fold(0u8, |sum, (i, b)| {
            sum.wrapping_add(*b)
                .wrapping_add((i as u8).wrapping_mul(0xfc))
                .wrapping_sub(row_key)
        });
        let row = take(17)?;
        let field = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| row[at + i]));
        let (stored, size) = (field(9), field(13));
        if row[0] == 2 && stored > 8 {
            result.push(Sample {
                source: source.clone(),
                at: HEADER as u64 + length + u64::from(field(5)),
                stored,
                size,
                name_length,
                name_sum,
                product: product as u8,
                head: [0; 2],
            });
        }
    }
    Ok(result)
}

/// Every 256-byte window of `bytes` that holds each value once.
fn permutations(bytes: &[u8]) -> impl Iterator<Item = &[u8; 256]> {
    let mut seen = [0usize; 256];
    let mut start = 0;
    bytes.iter().enumerate().filter_map(move |(i, &b)| {
        // `seen` holds the place after the last use of each value.
        start = start.max(std::mem::replace(&mut seen[b as usize], i + 1));
        (i + 1 - start == 256).then(|| bytes[start..=i].try_into().ok())?
    })
}

#[cfg(test)]
#[path = "npa_tables_tests.rs"]
mod tests;
