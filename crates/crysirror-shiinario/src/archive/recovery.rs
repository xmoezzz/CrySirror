// SPDX-License-Identifier: MPL-2.0 AND MIT
//! Finds the decryption data of a game in its program, by the code that sets
//! it up. The program is read, never run. From shiinario_rs (recovery.rs).

use crate::vm::Page;
use anyhow::{Context, Result, ensure};
use crysirror_resource::pe::{PeData, PeResourceName};

use super::extra_crypt::ExtraCrypt;
use super::program::{DESCRIPTOR, Program};
use super::{compression, profile::Profile};

const MAX_EXE: usize = 128 * 1024 * 1024;
const KEY_PREFIX: &[u8] = b"Crypt Type Yoshikun - Copyright(C) 2000 Y.Yamada/STUDIO ";
const BANNERS: [&[u8]; 2] = [b"\x92\xc5\x96\xbc\x97\xa2\x8f\x8f v2.", b"Rio Shiina v2."];
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The checksum that opcode 03C2 gives: the CRC-32 of the code, of the
/// wrapper's section and of the first icon, exclusive-ored. Version 2.46 takes
/// the code and a table of its data.
pub fn integrity(bytes: &[u8]) -> Result<u32> {
    let original = PeImage::parse(bytes)?;
    let unpacked = original.unpack()?;
    let image = PeImage::parse(unpacked.as_deref().unwrap_or(bytes))?;
    let section = |name: &[u8]| -> Result<Option<u32>> {
        let Some(s) = image.sections.iter().find(|s| s.name.split(|b| *b == 0).next() == Some(name))
        else {
            return Ok(None);
        };
        ensure!(s.virtual_size as usize <= MAX_EXE, "section size");
        let mut mapped = vec![0; s.virtual_size as usize];
        let n = s.raw_size.min(s.virtual_size) as usize;
        mapped[..n].copy_from_slice(slice(image.bytes, s.raw as usize, n)?);
        Ok(Some(crc32(&mapped)))
    };
    if let Some(table) = checked_table(&image)? {
        // Here the length is the SizeOfCode of the header, with the padding.
        let s = image.sections.first().context("the program has no sections")?;
        let code = slice(image.bytes, s.raw as usize, s.raw_size as usize)?;
        return Ok(crc32(code) ^ crc32(table));
    }
    let code = section(b".text")?.context("the program has no code section")?;
    let wrapper = section(b".riox")?.unwrap_or(0);
    let icon = PeData::parse_with_file_limit(image.bytes, MAX_EXE)
        .and_then(|pe| pe.raw_resources(&PeResourceName::Id(3), &|| Ok(())))
        .ok()
        .and_then(|icons| icons.into_iter().find(|i| i.name == PeResourceName::Id(1)))
        .map_or(0, |i| crc32(&i.bytes));
    Ok(code ^ wrapper ^ icon)
}

/// The table whose checksum replaces the one of the icon. The program stores
/// the result in the same variable: `push 8000h; push table; …; call crc32;
/// add esp, 8; mov [sum], eax`, and later `xor edx, [sum]`.
fn checked_table<'a>(image: &PeImage<'a>) -> Result<Option<&'a [u8]>> {
    const SIZE: usize = 0x8000;
    let code = image.sections.first().context("the program has no sections")?;
    let code = slice(image.bytes, code.raw as usize, code.raw_size as usize)?;
    for at in matches(code, b"\x68\x00\x80\x00\x00\x68") {
        let Some(after) = code.get(at + 10..at + 32) else { continue };
        let Some(store) = matches(after, b"\x83\xc4\x08\xa3").next() else { continue };
        let Some(sum) = after.get(store + 4..store + 8) else { continue };
        let used = code.windows(6).any(|w| w[0] == 0x33 && w[1] & 0xc7 == 5 && w[2..] == *sum);
        if used && let Ok(start) = image.offset(word_at(code, at + 6)?) {
            return slice(image.bytes, start, SIZE).map(Some);
        }
    }
    Ok(None)
}

/// Code page of a program.
pub fn page(bytes: &[u8]) -> Result<Page> {
    let original = PeImage::parse(bytes)?;
    let unpacked = original.unpack()?;
    let image = PeImage::parse(unpacked.as_deref().unwrap_or(bytes))?;
    let code = image.sections.first().context("the program has no sections")?;
    Ok(Page::of_program(slice(image.bytes, code.raw as usize, code.raw_size as usize)?))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    crc.sum()
}

/// Engine version from the banner of a program, 2470 for "2.47".
pub fn engine_version(bytes: &[u8]) -> Option<i32> {
    BANNERS.iter().find_map(|banner| {
        matches(bytes, banner).find_map(|at| {
            let minor = bytes.get(at + banner.len()..at + banner.len() + 2)?;
            let minor: i32 = std::str::from_utf8(minor).ok()?.parse().ok()?;
            Some(2000 + minor * 10)
        })
    })
}

pub fn from_executable(bytes: &[u8]) -> Result<Profile> {
    ensure!(bytes.len() <= MAX_EXE, "the program is too large");
    let image = PeImage::parse(bytes)?;
    match recover(&image) {
        Ok(profile) => Ok(profile),
        Err(plain) => {
            let Some(unpacked) = image.unpack()? else {
                return Err(plain);
            };
            recover(&PeImage::parse(&unpacked)?).context("after unpacking the program")
        }
    }
}

struct Section {
    name: [u8; 8],
    address: u32,
    virtual_size: u32,
    raw: u32,
    raw_size: u32,
}

struct PeImage<'a> {
    bytes: &'a [u8],
    base: u32,
    entry: u32,
    /// File offset of the end of the section table.
    headers: usize,
    resources: u32,
    sections: Vec<Section>,
}

impl<'a> PeImage<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self> {
        ensure!(bytes.starts_with(b"MZ"), "not a program");
        let pe = word_at(bytes, 0x3c)? as usize;
        ensure!(slice(bytes, pe, 6)? == b"PE\0\0\x4c\x01", "not a 32-bit x86 program");
        let count = word_at(bytes, pe + 6)? as usize & 0xffff;
        let optional = word_at(bytes, pe + 20)? as usize & 0xffff;
        ensure!(word_at(bytes, pe + 24)? & 0xffff == 0x10b && optional >= 0x78, "PE header");
        let table = pe + 24 + optional;
        let sections = (0..count)
            .map(|i| {
                let at = table + 40 * i;
                Ok(Section {
                    name: slice(bytes, at, 8)?.try_into()?,
                    virtual_size: word_at(bytes, at + 8)?,
                    address: word_at(bytes, at + 12)?,
                    raw_size: word_at(bytes, at + 16)?,
                    raw: word_at(bytes, at + 20)?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            bytes,
            base: word_at(bytes, pe + 0x34)?,
            entry: word_at(bytes, pe + 0x28)?,
            headers: table + 40 * count,
            resources: word_at(bytes, pe + 0x88)?,
            sections,
        })
    }

    fn offset(&self, address: u32) -> Result<usize> {
        let rva = address.checked_sub(self.base).context("address below the image")?;
        self.sections
            .iter()
            .find(|s| rva >= s.address && rva - s.address < s.raw_size)
            .map(|s| s.raw as usize + (rva - s.address) as usize)
            .context("address outside of the sections")
    }

    fn address(&self, offset: usize) -> Result<u32> {
        self.sections
            .iter()
            .find(|s| offset >= s.raw as usize && offset - (s.raw as usize) < s.raw_size as usize)
            .map(|s| self.base.wrapping_add(s.address).wrapping_add((offset - s.raw as usize) as u32))
            .context("offset outside of the sections")
    }

    fn pointed(&self, operand: usize) -> Result<usize> {
        self.offset(word_at(self.bytes, operand)?)
    }

    /// Undo the two wrappers that hide the code of some programs.
    fn unpack(&self) -> Result<Option<Vec<u8>>> {
        if let Some(bytes) = self.unpack_rolling_xor()? {
            return Ok(Some(bytes));
        }
        let [section] = self.sections.as_slice() else {
            return Ok(None);
        };
        let (start, end) = (self.headers, self.resources as usize);
        if section.address != section.raw
            || end == 0
            || self.entry as usize <= end
            || start >= end
            || end > self.bytes.len()
        {
            return Ok(None);
        }
        let mut bytes = self.bytes.to_vec();
        for (i, b) in bytes[start..end].iter_mut().enumerate() {
            *b = b
                .rotate_left(6)
                .wrapping_add(0xdd)
                .rotate_left(1)
                .wrapping_add(0xf4)
                .wrapping_add((end - start - i) as u8)
                .wrapping_add(7)
                .wrapping_add(0x9f)
                ^ 0x28;
        }
        Ok(Some(bytes))
    }

    /// Read the two section ranges from the entry stub. Do not execute x86 code.
    fn unpack_rolling_xor(&self) -> Result<Option<Vec<u8>>> {
        let entry_address = self.base.wrapping_add(self.entry);
        let Ok(entry) = self.offset(entry_address) else {
            return Ok(None);
        };
        let Ok(stub) = slice(self.bytes, entry, 0x4a) else {
            return Ok(None);
        };
        if stub[..7] != *b"\x90\x53\x51\x52\x56\x57\xbe"
            || stub[11] != 0xb9
            || stub[16] != 0xbb
            || stub[21..28] != *b"\xb8\xff\xff\xff\xff\x33\xd2"
            || stub[28] != 0xe8
            || stub[33] != 0xbe
            || stub[38] != 0xb9
            || stub[43] != 0xe8
            || stub[48..53] != *b"\x83\xf0\xff\x5f\x3d"
            || stub[57..62] != *b"\x5e\x5a\x59\x5b\xb8"
            || stub[66..70] != *b"\x74\x01\xc3\xe9"
        {
            return Ok(None);
        }
        let target = |next: usize, operand: usize| -> Result<u32> {
            let displacement = word_at(stub, operand)? as i32;
            entry_address
                .checked_add(next as u32)
                .and_then(|address| address.checked_add_signed(displacement))
                .context("section decoder address overflow")
        };
        let decoder = target(33, 29)?;
        ensure!(
            decoder == target(48, 44)?,
            "inconsistent section decoder calls"
        );
        let routine = slice(self.bytes, self.offset(decoder)?, 39)?;
        ensure!(
            routine[..5] == *b"\x8b\xf8\x8d\x9c\x9b"
                && routine[9..31] == *b"\x8a\x16\x90\xc1\xe8\x08\x32\xd3\x81\xe7\xff\0\0\0\x88\x16\x33\xfa\x46\x33\x04\xbd"
                && routine[35..] == *b"\x49\x75\xda\xc3",
            "unsupported section decoder instructions"
        );
        let table = slice(self.bytes, self.offset(word_at(routine, 31)?)?, 1024)?;
        for i in 0..256 {
            let mut value = i as u32;
            for _ in 0..8 {
                value = (value >> 1) ^ if value & 1 != 0 { 0xedb88320 } else { 0 };
            }
            ensure!(
                word_at(table, i * 4)? == value,
                "invalid section decoder CRC table"
            );
        }
        let mut ranges = Vec::new();
        for (address_at, length_at) in [(7, 12), (34, 39)] {
            let address = word_at(stub, address_at)?;
            let length = word_at(stub, length_at)?;
            let section = self
                .sections
                .iter()
                .find(|s| {
                    self.base.checked_add(s.address) == Some(address)
                        && length > 0
                        && length <= s.raw_size.min(s.virtual_size)
                })
                .context("invalid encrypted section range")?;
            let start = section.raw as usize;
            slice(self.bytes, start, length as usize)?;
            let range = start..start + length as usize;
            ensure!(
                !range.contains(&entry),
                "section decoder overlaps encrypted data"
            );
            ensure!(
                ranges.iter().all(
                    |previous: &std::ops::Range<usize>| previous.end <= range.start
                        || range.end <= previous.start
                ),
                "encrypted section ranges overlap"
            );
            ranges.push(range);
        }
        let mut bytes = self.bytes.to_vec();
        let mut key = word_at(stub, 17)?;
        let increment = word_at(routine, 5)?;
        let mut crc = flate2::Crc::new();
        for range in ranges {
            for byte in &mut bytes[range.clone()] {
                key = key.wrapping_mul(5).wrapping_add(increment);
                *byte ^= key as u8;
            }
            crc.update(&bytes[range]);
        }
        ensure!(
            crc.sum() == word_at(stub, 53)?,
            "decoded section checksum mismatch"
        );
        Ok(Some(bytes))
    }
}

fn matches<'a>(bytes: &'a [u8], needle: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    bytes
        .windows(needle.len())
        .enumerate()
        .filter_map(move |(i, w)| (w == needle).then_some(i))
}

fn unique<T>(mut values: impl Iterator<Item = T>, what: &str) -> Result<T> {
    let value = values.next().with_context(|| format!("missing {what}"))?;
    ensure!(values.next().is_none(), "ambiguous {what}");
    Ok(value)
}

fn recover(image: &PeImage<'_>) -> Result<Profile> {
    let bytes = image.bytes;
    let version = engine_version(bytes).context("no ShiinaRio version in the program")?;
    let key_at = unique(matches(bytes, KEY_PREFIX), "key template")?;
    let mut key = slice(bytes, key_at, 64)?.to_vec();
    ensure!(slice(bytes, key_at + 64, 1)? == [0], "invalid key terminator");
    let destination = image.address(key_at + 11)?.to_le_bytes();
    let date = unique(
        bytes.windows(12).enumerate().filter_map(|(at, code)| {
            // push date; push key + 11; call edi (lstrcpyA).
            if code[0] != 0x68
                || code[5] != 0x68
                || code[6..10] != destination
                || code[10..12] != [0xff, 0xd7]
            {
                return None;
            }
            let at = image.pointed(at + 1).ok()?;
            let date = slice(bytes, at, 9).ok()?;
            (date[8] == 0 && date[..8].iter().all(u8::is_ascii_digit)).then_some(&date[..8])
        }),
        "key date",
    )?;
    key[11..19].copy_from_slice(date);
    key[19] = b' ';

    let helper = unique(
        matches(bytes, b"\x81\xe6\xff\xff\xff\x0f\x81\xfb\x80\0\0\0")
            .filter_map(|at| recover_helper(image, at).ok()),
        "helper setup",
    );
    // The helper came with WARC 1.6. Without it the image is still needed.
    let (helper_key, crypt_image, region) = match helper {
        Ok(found) => found,
        Err(e) if version >= 2360 => return Err(e),
        Err(_) => {
            let image = unique(crypt_images(image, 0, bytes.len()), "encryption image");
            ([0; 5], image.unwrap_or_default(), vec![])
        }
    };
    let decode = match recover_decoder(image) {
        Ok(decode) => decode,
        Err(e) if version >= 2400 => return Err(e),
        Err(_) => vec![],
    };
    let extra = recover_program(image).context("extra encryption")?.map(ExtraCrypt::from_program);
    Ok(Profile {
        version,
        // Tried both ways on the archives.
        entry_name_size: if version < 2400 { 16 } else { 32 },
        key,
        helper_key,
        region,
        decode,
        image: crypt_image,
        extra,
    })
}

/// The code of the encryption that only this game has, if there is any.
fn recover_program(image: &PeImage<'_>) -> Result<Option<Program>> {
    for at in matches(image.bytes, b"\xf6\x05") {
        // test byte ptr [descriptor], 1; jz to the end; mov eax, [descriptor + 4]
        let Ok(address) = word_at(image.bytes, at + 2) else { continue };
        if slice(image.bytes, at + 6, 3).ok() != Some(&[1, 0x0f, 0x84])
            || slice(image.bytes, at + 13, 1).ok() != Some(&[0xa1])
            || word_at(image.bytes, at + 14).ok() != Some(address.wrapping_add(4))
        {
            continue;
        }
        let descriptor = image.offset(address)?;
        let words: [u8; DESCRIPTOR] = slice(image.bytes, descriptor, DESCRIPTOR)?.try_into()?;
        let word = |k: usize| u32::from_le_bytes(words[k * 4..][..4].try_into().unwrap());
        let (flags, size, packed) = (word(0), word(1) as usize, word(5) as usize);
        if flags & 1 == 0 {
            return Ok(None);
        }
        ensure!(size <= 1 << 16 && packed <= 1 << 16, "size of the extra encryption");
        let code = if flags & 0x1000 != 0 {
            let rest = image.bytes.get(descriptor + 24..).unwrap_or_default();
            compression::yh1(&rest[..rest.len().min(1 << 16)], size)?
        } else if flags & 0x2000 != 0 {
            compression::zlib(slice(image.bytes, descriptor + 32, packed)?, size)?
        } else {
            slice(image.bytes, descriptor + 24, size)?.to_vec()
        };
        ensure!(code.len() == size, "code of the extra encryption is short");
        return Program::new(code, words).map(Some);
    }
    Ok(None)
}

fn recover_helper(image: &PeImage<'_>, at: usize) -> Result<([u32; 5], Vec<u8>, Vec<u8>)> {
    let bytes = image.bytes;
    let call = slice(bytes, at, 31)?;
    // jbe; lea eax/ecx/edx,[edi+4]; push helper; push register; call helper; add esp,8.
    ensure!(
        call[12] == 0x76
            && call[14] == 0x8d
            && matches!(call[15], 0x47 | 0x4f | 0x57)
            && call[16..18] == [4, 0x68]
            && call[22] == 0x50 + ((call[15] >> 3) & 7)
            && call[23] == 0xe8
            && call[28..31] == [0x83, 0xc4, 8],
        "unsupported helper call"
    );
    let helper_at = image.pointed(at + 18)?;
    let mut helper_key = [0; 5];
    for (i, word) in helper_key.iter_mut().enumerate() {
        *word = word_at(bytes, helper_at + i * 4)?;
    }
    let function = image.offset(
        image
            .address(at + 28)?
            .wrapping_add(word_at(bytes, at + 24)?),
    )?;
    let code = slice(bytes, function, 256)?;
    let png_at = unique(
        matches(code, b"\xc7\x44\x24").filter_map(|p| {
            let offset = image.pointed(function + p + 4).ok()?;
            let header = slice(bytes, offset, 29).ok()?;
            (header.starts_with(PNG)
                && header[16..24] == [0, 0, 0, 48, 0, 0, 0, 48]
                && header[24..26] == [8, 6])
            .then_some(offset)
        }),
        "helper region PNG",
    )?;
    let png = png_bytes(bytes, png_at)?;
    let mut region = crysirror_image::decode_standard(png)?.rgba;
    ensure!(region.len() == 48 * 48 * 4, "invalid region size");
    crysirror_image::swap_red_blue(&mut region)?;
    let start = at.saturating_sub(96);
    let crypt_image = unique(crypt_images(image, start, at), "encryption image")?;
    Ok((helper_key, crypt_image, region))
}

/// The images that the code in a range of the file takes key bytes from.
fn crypt_images<'a>(
    image: &'a PeImage<'_>,
    start: usize,
    end: usize,
) -> impl Iterator<Item = Vec<u8>> + 'a {
    let bytes = image.bytes;
    // fmul [negative image length / 2^32]; call conversion; mov ecx/edx,image.
    matches(&bytes[start..end], b"\xdc\x0d").filter_map(move |p| {
            let p = start + p;
            let ins = slice(bytes, p, 16).ok()?;
            if ins[6] != 0xe8 || !matches!(ins[11], 0xb9 | 0xba) {
                return None;
            }
            let factor = image.pointed(p + 2).ok()?;
            let mut len =
                -f64::from_le_bytes(slice(bytes, factor, 8).ok()?.try_into().ok()?) * 4294967296.0;
            if len == 1.0 {
                // v2.49 multiplies by a length returned from a small function
                // before scaling by -1 / 2^32. Follow that call, not a fixed address.
                let before = p.saturating_sub(48);
                let lengths = matches(&bytes[before..p], b"\xe8").filter_map(|q| {
                    let q = before + q;
                    let target = image
                        .address(q + 5)
                        .ok()?
                        .wrapping_add(word_at(bytes, q + 1).ok()?);
                    let code = slice(bytes, image.offset(target).ok()?, 11).ok()?;
                    (code[0] == 0xb8 && code[5..] == [0x25, 0xff, 0xff, 0, 0, 0xc3])
                        .then(|| word_at(code, 1).ok().map(|v| (v & 0xffff) as f64))?
                });
                len = unique(lengths, "crypt image length function").ok()?;
            }
            if !(1.0..=1048576.0).contains(&len) || len.fract() != 0.0 {
                return None;
            }
            let data = slice(bytes, image.pointed(p + 12).ok()?, len as usize).ok()?;
            (data.starts_with(PNG) || data.starts_with(b"\xff\xd8\xff")).then_some(data.to_vec())
    })
}

fn png_bytes(bytes: &[u8], start: usize) -> Result<&[u8]> {
    let mut end = start + 8;
    loop {
        let chunk = slice(bytes, end, 8)?;
        let len = u32::from_be_bytes(chunk[..4].try_into()?) as usize;
        ensure!(len <= 65536, "crypt PNG chunk exceeds size limit");
        end = end
            .checked_add(12 + len)
            .context("crypt PNG range overflow")?;
        ensure!(end - start <= 65536, "crypt PNG exceeds size limit");
        let data = slice(bytes, start, end - start)?;
        if &chunk[4..] == b"IEND" {
            return Ok(data);
        }
    }
}

fn recover_decoder(image: &PeImage<'_>) -> Result<Vec<u8>> {
    unique(matches(image.bytes, b"\x6a\0\x68").filter_map(|at| {
        let code = slice(image.bytes, at, 13).ok()?;
        if code[7..9] != [0x50, 0xe8] { return None; }
        let data = image.pointed(at + 3).ok()?;
        let header = data.checked_sub(8)?;
        if slice(image.bytes, header, 8).ok()? != [0,32,0,0,0,32,0,0] { return None; }
        let decoded = compression::yh1(slice(image.bytes, data, 8192).ok()?, 8192).ok()?;
        // The supported runtime decoder stores its tree/state in this allocation.
        if !decoded.starts_with(b"\xe9\x7b\x10\0\0")
            || decoded.get(0x1099..0x10af)? != b"\x8d\xbd\xc0\x13\0\0\xb9\x40\x0c\0\0\x88\x07\x47\x49\x75\xfa\x8d\xb5\xf0\x12\0" {
            return None;
        }
        expand_decode(decoded).ok()
    }), "supported embedded WARC decoder")
}

fn slice(bytes: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    bytes
        .get(at..at.checked_add(len).context("executable range overflow")?)
        .context("truncated executable data")
}

fn word_at(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(slice(bytes, at, 4)?.try_into()?))
}

// The decoder expands another Huffman stream before applying the archive XOR.
// Its tree, remaining-bit count and expanded code are themselves part of the
// 8192-byte XOR table. A plain decompression of the inner code is insufficient.
struct RuntimeHuffman {
    code: Vec<u8>,
    pos: usize,
    word: u32,
    left: u32,
    nodes: Vec<[u32; 2]>,
}

impl RuntimeHuffman {
    fn bit(&mut self) -> Result<u32> {
        self.left -= 1;
        let bit = (self.word >> self.left) & 1;
        if self.left == 0 {
            self.word = word_at(&self.code, self.pos)?;
            self.pos += 4;
            self.left = 32;
        }
        Ok(bit)
    }

    fn node(&mut self, depth: usize) -> Result<u32> {
        ensure!(depth <= 255, "decoder Huffman tree too deep");
        if self.bit()? == 0 {
            let mut value = 0;
            for _ in 0..8 {
                value = value * 2 + self.bit()?;
            }
            return Ok(value);
        }
        ensure!(self.nodes.len() < 255, "decoder Huffman tree too large");
        let index = self.nodes.len();
        self.nodes.push([0; 2]);
        let left = self.node(depth + 1)?;
        let right = self.node(depth + 1)?;
        self.nodes[index] = [left, right];
        Ok(index as u32 + 256)
    }
}

fn expand_decode(code: Vec<u8>) -> Result<Vec<u8>> {
    ensure!(code.len() == 8192, "invalid decoder allocation size");
    let size = word_at(&code, 0x12f0)? as usize;
    ensure!(size > 0 && size <= 0xc40, "invalid inner decoder size");
    let mut h = RuntimeHuffman {
        word: word_at(&code, 0x12f4)?,
        code,
        pos: 0x12f8,
        left: 32,
        nodes: Vec::new(),
    };
    // Original code clears this range before reading the compressed stream.
    h.code[0x13c0..].fill(0);
    let root = h.node(0)?;
    let mut output = Vec::with_capacity(size);
    for _ in 0..size {
        let mut symbol = root;
        while symbol >= 256 {
            let bit = h.bit()? as usize;
            symbol = h.nodes[(symbol - 256) as usize][bit];
        }
        output.push(symbol as u8);
    }
    for (i, [left, right]) in h.nodes.iter().enumerate() {
        let at = (i + 256) * 4;
        h.code[0x20 + at..0x24 + at].copy_from_slice(&left.to_le_bytes());
        h.code[0x81c + at..0x820 + at].copy_from_slice(&right.to_le_bytes());
    }
    h.code[0x1018..0x101c].copy_from_slice(&root.to_le_bytes());
    h.code[0x101c..0x1020].copy_from_slice(&h.left.to_le_bytes());
    h.code[0x13c0..0x13c0 + size].copy_from_slice(&output);
    Ok(h.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(bytes: &mut [u8], at: usize, data: &[u8]) {
        bytes[at..at + data.len()].copy_from_slice(data);
    }

    // Synthetic PE with independent raw offsets, RVA, image base and payload.
    // No original game data or catalog entry is needed to exercise discovery.
    fn fixture(raw: usize, base: u32, date: &[u8; 8]) -> Vec<u8> {
        let mut bytes = vec![0; raw + 0x2000];
        put(&mut bytes, 0, b"MZ");
        put(&mut bytes, 0x3c, &0x80u32.to_le_bytes());
        put(&mut bytes, 0x80, b"PE\0\0\x4c\x01\x01\0");
        put(&mut bytes, 0x94, &0xe0u16.to_le_bytes());
        put(&mut bytes, 0x98, &0x10bu16.to_le_bytes());
        put(&mut bytes, 0xb4, &base.to_le_bytes());
        put(&mut bytes, 0xd4, &(raw as u32).to_le_bytes());
        put(&mut bytes, 0xf4, &16u32.to_le_bytes());
        for (off, value) in [(8, 0x2000), (12, 0x5000), (16, 0x2000), (20, raw as u32)] {
            put(&mut bytes, 0x178 + off, &value.to_le_bytes());
        }
        let address = |offset: u32| (base + 0x5000 + offset).to_le_bytes();
        let data = &mut bytes[raw..];
        put(data, 0, BANNERS[0]);
        put(data, BANNERS[0].len(), b"36\0");
        put(data, 0x40, KEY_PREFIX);
        put(data, 0x40 + KEY_PREFIX.len(), b"01234567");
        put(data, 0x100, date);
        put(data, 0x200, b"\x68");
        put(data, 0x201, &address(0x100));
        put(data, 0x205, b"\x68");
        put(data, 0x206, &address(0x4b));
        put(data, 0x20a, b"\xff\xd7");
        // Image-length scaling and data reference before the helper call.
        put(data, 0x2d0, b"\xdc\x0d");
        put(data, 0x2d2, &address(0x800));
        put(data, 0x2d6, b"\xe8\0\0\0\0\xba");
        put(data, 0x2dc, &address(0xa00));
        put(
            data,
            0x300,
            b"\x81\xe6\xff\xff\xff\x0f\x81\xfb\x80\0\0\0\x76\x20\x8d\x4f\x04\x68",
        );
        put(data, 0x312, &address(0x900));
        put(data, 0x316, b"\x51\xe8");
        put(data, 0x318, &(0x500u32 - 0x31c).to_le_bytes());
        put(data, 0x31c, b"\x83\xc4\x08");
        put(data, 0x500, b"\xc7\x44\x24\x68");
        put(data, 0x504, &address(0xa00));
        let pixels = [12, 34, 56, 255].repeat(48 * 48);
        let png = crysirror_image::encode_png_pixels(48, 48, &pixels).unwrap();
        put(
            data,
            0x800,
            &(-(png.len() as f64) / 4294967296.0).to_le_bytes(),
        );
        put(data, 0x900, &[1; 20]);
        put(data, 0xa00, &png);
        bytes
    }

    #[test]
    fn discovers_relocated_data_without_size_or_hash_dispatch() -> Result<()> {
        let expected = from_executable(&fixture(0x200, 0x400000, b"20260920"))?;
        assert_eq!(&expected.key[11..19], b"20260920");
        assert_eq!(expected.helper_key, [0x01010101; 5]);
        assert_eq!(&expected.region[..4], &[56, 34, 12, 255]);
        let mut relocated = fixture(0x700, 0x1200000, b"20260920");
        relocated.extend_from_slice(b"unrelated overlay changes file size and hash");
        assert!(expected == from_executable(&relocated)?);
        // A bad operand must not be rescued with guessed offsets or a key table.
        put(&mut relocated, 0x700 + 0x201, &u32::MAX.to_le_bytes());
        assert!(from_executable(&relocated).is_err());
        Ok(())
    }

    fn rolling_xor_fixture(raw: usize, base: u32, seed: u32, increment: u32) -> Vec<u8> {
        let mut bytes = fixture(raw, base, b"20261027");
        bytes[raw..raw + 0x40].fill(0);
        put(&mut bytes, raw, b"Rio Shiina v2.36\0");
        put(&mut bytes, 0x86, &3u16.to_le_bytes());
        put(&mut bytes, 0xa8, &0x9000u32.to_le_bytes());
        for (index, rva, offset, length) in [
            (0, 0x5000u32, raw, 0x1000u32),
            (1, 0x7000, raw + 0x1000, 0x400),
            (2, 0x9000, raw + 0x1800, 0x800),
        ] {
            for (field, value) in [(8, length), (12, rva), (16, length), (20, offset as u32)] {
                put(&mut bytes, 0x178 + index * 40 + field, &value.to_le_bytes());
            }
        }
        let entry = raw + 0x1800;
        let stub = &mut bytes[entry..];
        put(stub, 0, b"\x90\x53\x51\x52\x56\x57\xbe");
        put(stub, 7, &(base + 0x5000).to_le_bytes());
        stub[11] = 0xb9;
        put(stub, 12, &0x1000u32.to_le_bytes());
        stub[16] = 0xbb;
        put(stub, 17, &seed.to_le_bytes());
        put(stub, 21, b"\xb8\xff\xff\xff\xff\x33\xd2\xe8");
        put(stub, 29, &(0x50u32 - 33).to_le_bytes());
        stub[33] = 0xbe;
        put(stub, 34, &(base + 0x7000).to_le_bytes());
        stub[38] = 0xb9;
        put(stub, 39, &0x400u32.to_le_bytes());
        stub[43] = 0xe8;
        put(stub, 44, &(0x50u32 - 48).to_le_bytes());
        put(stub, 48, b"\x83\xf0\xff\x5f\x3d");
        put(stub, 57, b"\x5e\x5a\x59\x5b\xb8\0\0\0\0\x74\x01\xc3\xe9");
        put(stub, 70, &(-0x4000i32 - 74).to_le_bytes());
        put(stub, 0x50, b"\x8b\xf8\x8d\x9c\x9b");
        put(stub, 0x55, &increment.to_le_bytes());
        put(
            stub,
            0x59,
            b"\x8a\x16\x90\xc1\xe8\x08\x32\xd3\x81\xe7\xff\0\0\0\x88\x16\x33\xfa\x46\x33\x04\xbd",
        );
        put(stub, 0x6f, &(base + 0x9080).to_le_bytes());
        put(stub, 0x73, b"\x49\x75\xda\xc3");
        for i in 0..256 {
            let mut value = i as u32;
            for _ in 0..8 {
                value = (value >> 1) ^ if value & 1 != 0 { 0xedb88320 } else { 0 };
            }
            put(stub, 0x80 + i * 4, &value.to_le_bytes());
        }
        let mut key = seed;
        let mut crc = flate2::Crc::new();
        for range in [raw..raw + 0x1000, raw + 0x1000..raw + 0x1400] {
            crc.update(&bytes[range.clone()]);
            for byte in &mut bytes[range] {
                key = key.wrapping_mul(5).wrapping_add(increment);
                *byte ^= key as u8;
            }
        }
        put(&mut bytes, entry + 53, &crc.sum().to_le_bytes());
        bytes
    }

    #[test]
    fn integrity_uses_virtual_section_sizes_and_checks_decoded_bytes() -> Result<()> {
        let mut bytes = fixture(0x400, 0x400000, b"20261202");
        put(&mut bytes, 0x178, b".text\0\0\0");
        put(&mut bytes, 0x180, &9u32.to_le_bytes());
        put(&mut bytes, 0x188, &16u32.to_le_bytes());
        put(&mut bytes, 0x400, b"123456789ignored");
        assert_eq!(integrity(&bytes)?, 0xcbf43926);

        put(&mut bytes, 0x86, &2u16.to_le_bytes());
        put(&mut bytes, 0x1a0, b".riox\0\0\0");
        for (offset, value) in [(8, 4u32), (12, 0x7000), (16, 2), (20, 0x500)] {
            put(&mut bytes, 0x1a0 + offset, &value.to_le_bytes());
        }
        put(&mut bytes, 0x500, &[0; 2]);
        assert_eq!(integrity(&bytes)?, 0xcbf43926 ^ 0x2144df1c);
        assert!(integrity(&bytes[..0x501]).is_err());

        let mut packed = rolling_xor_fixture(0x400, 0x400000, 0x12345678, 0x3711);
        put(&mut packed, 0x178, b".text\0\0\0");
        put(&mut packed, 0x1a0, b".rdata\0\0");
        put(&mut packed, 0x1c8, b".riox\0\0\0");
        let decoded = PeImage::parse(&packed)?.unpack()?.unwrap();
        let expected = crc32(&decoded[0x400..0x1400]) ^ crc32(&decoded[0x1c00..0x2400]);
        assert_eq!(integrity(&packed)?, expected);
        Ok(())
    }

    #[test]
    fn integrity_uses_the_table_that_the_program_checks_instead_of_its_icon() -> Result<()> {
        let mut bytes = fixture(0x400, 0x400000, b"20261202");
        put(&mut bytes, 0x86, &2u16.to_le_bytes());
        let data = bytes.len();
        bytes.extend((0..0x8000u32).map(|i| (i * 7) as u8));
        for (index, rva, offset, length) in
            [(0, 0x5000u32, 0x400, 0x40u32), (1, 0x7000, data as u32, 0x8000)]
        {
            for (field, value) in [(8, length), (12, rva), (16, length), (20, offset)] {
                put(&mut bytes, 0x178 + index * 40 + field, &value.to_le_bytes());
            }
        }
        put(&mut bytes, 0x178, b".text\0\0\0");
        put(&mut bytes, 0x1a0, b".data\0\0\0");
        bytes[0x400..0x440].fill(0x90);
        put(&mut bytes, 0x400, b"\x68\x00\x80\x00\x00\x68\x00\x70\x40\x00\xe8\x10\0\0\0");
        put(&mut bytes, 0x40f, b"\x83\xc4\x08\xa3\x20\xf0\x47\x00");
        let code = crc32(&bytes[0x400..0x440]);
        // Nothing uses the stored value: this is not the checksum of the program.
        assert_eq!(integrity(&bytes)?, code);

        put(&mut bytes, 0x420, b"\x33\x15\x20\xf0\x47\x00");
        let code = crc32(&bytes[0x400..0x440]);
        assert_eq!(integrity(&bytes)?, code ^ crc32(&bytes[data..]));
        Ok(())
    }

    #[test]
    fn recovers_rolling_xor_sections_with_english_version_banner() -> Result<()> {
        for (raw, base, seed, increment) in [
            (0x200, 0x400000, 0xe5b9abd3, 0x3711),
            (0x700, 0x1200000, 0x12345678, 0x1357),
        ] {
            let bytes = rolling_xor_fixture(raw, base, seed, increment);
            let expected = from_executable(&fixture(raw, base, b"20261027"))?;
            assert!(expected == from_executable(&bytes)?);
            for offset in [
                raw + 0x80,
                raw + 0x1100,
                raw + 0x1800 + 53,
                raw + 0x1800 + 0x50,
                raw + 0x1800 + 0x80,
            ] {
                let mut bad = bytes.clone();
                bad[offset] ^= 1;
                assert!(
                    from_executable(&bad).is_err(),
                    "accepted corruption at {offset:x}"
                );
            }
            for (offset, value) in [
                (7, u32::MAX),
                (12, u32::MAX),
                (34, base + 0x5000),
                (44, u32::MAX),
                (0x6f, u32::MAX),
            ] {
                let mut bad = bytes.clone();
                put(&mut bad, raw + 0x1800 + offset, &value.to_le_bytes());
                assert!(
                    from_executable(&bad).is_err(),
                    "accepted invalid operand at {offset:x}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn reconstructs_runtime_tree_and_bit_counter() {
        // A branch with leaves A and B, followed by the path bits A B A.
        let bits = "1001000001001000010010";
        let word = u32::from_str_radix(bits, 2).unwrap() << (32 - bits.len());
        let mut code = vec![0; 8192];
        code[0x12f0..0x12f4].copy_from_slice(&3u32.to_le_bytes());
        code[0x12f4..0x12f8].copy_from_slice(&word.to_le_bytes());
        let table = expand_decode(code).unwrap();
        assert_eq!(&table[0x13c0..0x13c3], b"ABA");
        assert_eq!(word_at(&table, 0x420).unwrap(), u32::from(b'A'));
        assert_eq!(word_at(&table, 0xc1c).unwrap(), u32::from(b'B'));
        assert_eq!(word_at(&table, 0x1018).unwrap(), 256);
        assert_eq!(word_at(&table, 0x101c).unwrap(), 10);
    }
}
