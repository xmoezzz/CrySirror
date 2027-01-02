// Copyright (c) 2026 CrySirror contributors.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. A copy is available at https://mozilla.org/MPL/2.0/.
//! Extraction filters outside the CXDEC family. A plugin gives the engine a
//! small function that changes every block that is read from an XP3 archive.
//! The function of the user's own module runs on the shared x86 interpreter
//! over its own memory, so no list of games, keys or byte patterns is needed.
//!
//! Most of these functions XOR a short repeating key. The key of an entry is
//! then taken from a few runs and applied directly. It is only a shortcut: the
//! caller checks the entry checksum and repeats the work without it.
use super::pe::{PeImage, u16_at, u32_at};
use anyhow::{Context, Result, bail, ensure};
use crysirror_x86::{Bus, Cpu, EAX, ESP, Stop};
use std::sync::Mutex;

const REGISTER: &str = "::TVPSetXP3ArchiveExtractionFilter(";
const MAX_IMAGE: usize = 32 * 1024 * 1024;
const MAX_HEAP: usize = 16 * 1024 * 1024;
const STACK_SIZE: usize = 0x4_0000;
const BLOCK: usize = 0x1_0000;

const THREAD: u32 = 0x9000_0000;
const STACK: u32 = 0xa000_0000;
const HEAP: u32 = 0xb000_0000;
const DATA: u32 = 0xc000_0000;
/// Addresses from here on belong to the host.
const HOST: u32 = 0xf000_0000;
const RETURN: u32 = HOST;
const QUERY_WIDE: u32 = HOST + 0x10;
const QUERY_NARROW: u32 = HOST + 0x20;
const SET_FILTER: u32 = HOST + 0x30;
/// Windows and engine functions by name, 16 bytes each.
const NAMED: u32 = HOST + 0x1000;

struct Memory {
    base: u32,
    image: Vec<u8>,
    thread: Vec<u8>,
    stack: Vec<u8>,
    heap: Vec<u8>,
    data: Vec<u8>,
}
impl Memory {
    fn part(&mut self, address: u32, len: usize) -> Option<&mut [u8]> {
        let (base, bytes) = match address >> 28 {
            9 => (THREAD, &mut self.thread),
            10 => (STACK, &mut self.stack),
            11 => (HEAP, &mut self.heap),
            12 => (DATA, &mut self.data),
            _ => (self.base, &mut self.image),
        };
        let at = address.checked_sub(base)? as usize;
        bytes.get_mut(at..at.checked_add(len)?)
    }
    fn word(&mut self, address: u32) -> Result<u32> {
        let bytes = self.part(address, 4).context("extraction filter address")?;
        Ok(u32::from_le_bytes(bytes.try_into()?))
    }
    fn set_word(&mut self, address: u32, value: u32) -> Result<()> {
        self.part(address, 4)
            .context("extraction filter address")?
            .copy_from_slice(&value.to_le_bytes());
        Ok(())
    }
    fn text(&mut self, address: u32, unit: u32) -> Result<String> {
        let mut out = String::new();
        for i in 0..512 {
            let at = address.wrapping_add(i * unit);
            let bytes = self.part(at, unit as usize).context("extraction filter text")?;
            if bytes.iter().all(|b| *b == 0) {
                return Ok(out);
            }
            out.push(char::from(bytes[0]));
        }
        bail!("extraction filter text length")
    }
    fn allocate(&mut self, size: u32) -> u32 {
        let at = self.heap.len().next_multiple_of(4096);
        let Some(end) = at.checked_add(size.max(1) as usize).filter(|n| *n <= MAX_HEAP) else {
            return 0;
        };
        self.heap.resize(end, 0);
        HEAP + at as u32
    }
}
impl Bus for Memory {
    fn read(&mut self, address: u32, out: &mut [u8]) -> Result<(), ()> {
        out.copy_from_slice(self.part(address, out.len()).ok_or(())?);
        Ok(())
    }
    fn write(&mut self, address: u32, data: &[u8]) -> Result<(), ()> {
        self.part(address, data.len()).ok_or(())?.copy_from_slice(data);
        Ok(())
    }
    fn code(&mut self, address: u32, out: &mut [u8; 16]) -> bool {
        self.part(address, 16).map(|bytes| out.copy_from_slice(bytes)).is_some()
    }
}

struct Guest {
    memory: Memory,
    names: Vec<String>,
    /// The function that the module registered.
    filter: Option<u32>,
}

pub(super) struct ProgramFilter {
    guest: Mutex<Guest>,
    filter: u32,
    /// Linking the module did nothing else.
    only: bool,
}

/// The bytes of one entry's XOR key: a start without a pattern, then a
/// repeating part that is counted from offset 0.
pub(super) struct Key {
    start: Vec<u8>,
    period: Vec<u8>,
}
impl Key {
    pub(super) fn apply(&self, at: u64, data: &mut [u8]) {
        let begin = (self.start.len() as u64).saturating_sub(at).min(data.len() as u64) as usize;
        let (head, tail) = data.split_at_mut(begin);
        for (byte, key) in head.iter_mut().zip(self.start.iter().skip(at as usize)) {
            *byte ^= key;
        }
        let mut phase = ((at + begin as u64) % self.period.len() as u64) as usize;
        if let [key] = self.period[..] {
            tail.iter_mut().for_each(|byte| *byte ^= key);
            return;
        }
        let mut rest = tail;
        while !rest.is_empty() {
            let run = rest.len().min(self.period.len() - phase);
            let (now, later) = rest.split_at_mut(run);
            for (byte, key) in now.iter_mut().zip(&self.period[phase..]) {
                *byte ^= key;
            }
            phase = 0;
            rest = later;
        }
    }
}

impl ProgramFilter {
    /// Link the plugin and take the filter that it registers. None: the
    /// module is not such a plugin.
    pub(super) fn load(bytes: &[u8]) -> Result<Option<Self>> {
        if !super::pe::contains(bytes, REGISTER.as_bytes()) {
            return Ok(None);
        }
        let Some(entry) = export(bytes, b"V2Link")? else {
            return Ok(None);
        };
        let mut guest = Guest::new(bytes)?;
        let vtable = guest.memory.allocate(12);
        guest.memory.set_word(vtable, vtable + 4)?;
        guest.memory.set_word(vtable + 4, QUERY_WIDE)?;
        guest.memory.set_word(vtable + 8, QUERY_NARROW)?;
        let linked = guest.call(entry, vtable, 20_000_000);
        let Some(filter) = guest.filter else {
            linked.context("XP3 extraction filter: the module does not link")?;
            return Ok(None);
        };
        Ok(Some(Self { guest: Mutex::new(guest), filter, only: linked.is_ok() }))
    }

    pub(super) fn is_all_that_the_module_adds(&self) -> bool {
        self.only
    }

    /// Run the function of the module on one block of an entry.
    pub(super) fn run(&self, at: u64, hash: u32, data: &mut [u8]) -> Result<()> {
        let mut guest = self.guest.lock().unwrap_or_else(|e| e.into_inner());
        for (n, block) in data.chunks_mut(BLOCK).enumerate() {
            let at = at + (n * BLOCK) as u64;
            let info = STACK + STACK_SIZE as u32 - 64;
            let fields = [0x18, at as u32, (at >> 32) as u32, DATA, block.len() as u32, hash];
            for (field, value) in (0u32..).zip(fields) {
                guest.memory.set_word(info + field * 4, value)?;
            }
            guest.memory.data.clear();
            guest.memory.data.extend_from_slice(block);
            guest.call(self.filter, info, 1_000_000 + block.len() as u64 * 4096)?;
            block.copy_from_slice(&guest.memory.data);
        }
        Ok(())
    }

    /// Look for a repeating XOR key at the start and at some other places.
    pub(super) fn key(&self, hash: u32, size: u64) -> Option<Key> {
        const PROBE: usize = 4096;
        let mut stream = vec![0; PROBE];
        self.run(0, hash, &mut stream).ok()?;
        let mut other: Vec<u8> = (0..PROBE).map(|i| (i * 167 + 91) as u8).collect();
        self.run(0, hash, &mut other).ok()?;
        if other.iter().zip(&stream).enumerate().any(|(i, (a, b))| a ^ b != (i * 167 + 91) as u8) {
            return None;
        }
        let (start, period) = (1..=1024).find_map(|period| {
            let start = (0..PROBE - period)
                .rfind(|i| stream[*i] != stream[i + period])
                .map_or(0, |i| i + 1);
            (start <= 1024).then_some((start, period))
        })?;
        let aligned = start.next_multiple_of(period);
        let key = Key {
            start: stream[..aligned].to_vec(),
            period: stream[aligned..aligned + period].to_vec(),
        };
        for part in 1..=4 {
            let at = (size / 4 * part).saturating_sub(256);
            let (mut exact, mut short) = (vec![0; 256], vec![0; 256]);
            self.run(at, hash, &mut exact).ok()?;
            key.apply(at, &mut short);
            if exact != short {
                return None;
            }
        }
        Some(key)
    }
}

impl Guest {
    fn new(bytes: &[u8]) -> Result<Self> {
        let pe = PeImage::parse(bytes)?;
        ensure!(pe.i386(), "XP3 extraction filter: not a 32-bit x86 module");
        let size = pe
            .sections
            .iter()
            .map(|s| s.virtual_address as usize + s.virtual_size.max(s.raw_size) as usize)
            .max()
            .unwrap_or(0);
        ensure!(size <= MAX_IMAGE, "XP3 extraction filter: module size");
        ensure!(
            u64::from(pe.image_base) + size as u64 <= u64::from(THREAD),
            "XP3 extraction filter: module address"
        );
        let mut image = vec![0; size];
        for s in &pe.sections {
            let (from, to) = s.file_range(bytes.len());
            let at = s.virtual_address as usize;
            image[at..at + to - from].copy_from_slice(&bytes[from..to]);
        }
        let mut guest = Self {
            memory: Memory {
                base: pe.image_base,
                image,
                thread: vec![0; 4096],
                stack: vec![0; STACK_SIZE],
                heap: Vec::new(),
                data: Vec::new(),
            },
            names: Vec::new(),
            filter: None,
        };
        // End of the chain of exception handlers.
        guest.memory.set_word(THREAD, u32::MAX)?;
        guest.link_imports(bytes)?;
        Ok(guest)
    }

    fn named(&mut self, name: String) -> u32 {
        self.names.push(name);
        NAMED + (self.names.len() as u32 - 1) * 16
    }

    fn link_imports(&mut self, bytes: &[u8]) -> Result<()> {
        let base = self.memory.base;
        let Some(mut table) = directory(bytes, 1)? else { return Ok(()) };
        for _ in 0..64 {
            let [names, name, slots] =
                [0, 12, 16].map(|field| self.memory.word(base + table + field));
            let (names, name, slots) = (names?, name?, slots?);
            if name == 0 || slots == 0 {
                return Ok(());
            }
            let names = if names == 0 { slots } else { names };
            for i in 0..4096 {
                let name = self.memory.word(base + names + i * 4)?;
                if name == 0 {
                    break;
                }
                let text = if name >> 31 != 0 {
                    format!("#{}", name & 0xffff)
                } else {
                    self.memory.text(base + name + 2, 1)?
                };
                let address = self.named(text);
                self.memory.set_word(base + slots + i * 4, address)?;
            }
            table += 20;
        }
        bail!("XP3 extraction filter: import table length")
    }

    /// Call a function with one argument that it removes itself.
    fn call(&mut self, address: u32, argument: u32, budget: u64) -> Result<()> {
        let mut cpu = Cpu::default();
        let top = STACK + STACK_SIZE as u32 - 256;
        self.memory.set_word(top, RETURN)?;
        self.memory.set_word(top + 4, argument)?;
        cpu.regs[ESP] = top;
        cpu.eip = address;
        cpu.fs_base = THREAD;
        loop {
            let left = budget.saturating_sub(cpu.instructions);
            match cpu.run(&mut self.memory, left, &|eip| eip >= HOST) {
                Stop::Trap(RETURN) => return Ok(()),
                Stop::Trap(address) => self.host(&mut cpu, address)?,
                Stop::Budget => bail!("the XP3 extraction filter does not end"),
                Stop::Fault(f) => {
                    bail!("the XP3 extraction filter: fault {:08X} at {:08X}", f.code, f.eip)
                }
            }
        }
    }

    fn host(&mut self, cpu: &mut Cpu, address: u32) -> Result<()> {
        let argument = |memory: &mut Memory, n: u32| {
            memory.word(cpu.regs[ESP].wrapping_add(4 + n * 4))
        };
        // Result, and the number of arguments that the function removes.
        let (result, removed) = match address {
            QUERY_WIDE | QUERY_NARROW => {
                let unit = if address == QUERY_WIDE { 2 } else { 1 };
                let names = argument(&mut self.memory, 1)?;
                let functions = argument(&mut self.memory, 2)?;
                let count = argument(&mut self.memory, 3)?;
                ensure!(
                    count <= 4096 && self.names.len() < 65536,
                    "XP3 extraction filter: function count"
                );
                for i in 0..count {
                    let name = self.memory.word(names + i * 4)?;
                    let name = self.memory.text(name, unit)?;
                    let found =
                        if name.contains(REGISTER) { SET_FILTER } else { self.named(name) };
                    self.memory.set_word(functions + i * 4, found)?;
                }
                (1, 0)
            }
            SET_FILTER => {
                let filter = argument(&mut self.memory, 0)?;
                if filter != 0 {
                    self.filter = Some(filter);
                }
                (0, 1)
            }
            _ => {
                let name = address
                    .checked_sub(NAMED)
                    .and_then(|n| self.names.get(n as usize / 16))
                    .map_or("unknown", String::as_str);
                match name {
                    "GetProcessHeap" => (1, 0),
                    "GetCurrentThreadId" | "GetCurrentProcessId" | "GetTickCount" => (1, 0),
                    "HeapAlloc" => {
                        let size = argument(&mut self.memory, 2)?;
                        (self.memory.allocate(size), 3)
                    }
                    "VirtualAlloc" => {
                        let size = argument(&mut self.memory, 1)?;
                        (self.memory.allocate(size), 4)
                    }
                    "GlobalAlloc" | "LocalAlloc" => {
                        let size = argument(&mut self.memory, 1)?;
                        (self.memory.allocate(size), 2)
                    }
                    "HeapFree" | "VirtualFree" => (1, 3),
                    "VirtualProtect" => (1, 4),
                    "GlobalFree" | "LocalFree" => (0, 1),
                    "EncodePointer" | "DecodePointer" => (argument(&mut self.memory, 0)?, 1),
                    "InitializeCriticalSection"
                    | "EnterCriticalSection"
                    | "LeaveCriticalSection"
                    | "DeleteCriticalSection" => (0, 1),
                    "InitializeCriticalSectionAndSpinCount" => (1, 2),
                    name if name.contains("::TVPAddLog(")
                        || name.contains("::TVPAddImportantLog(") =>
                    {
                        (0, 1)
                    }
                    name => bail!("the XP3 extraction filter calls the {name} function"),
                }
            }
        };
        cpu.eip = self.memory.word(cpu.regs[ESP])?;
        cpu.regs[ESP] = cpu.regs[ESP].wrapping_add(4 + removed * 4);
        cpu.regs[EAX] = result;
        Ok(())
    }
}

/// Address of one data directory (relative to the image).
fn directory(b: &[u8], index: usize) -> Result<Option<u32>> {
    let optional = u32_at(b, 0x3c)? as usize + 24;
    if u32_at(b, optional + 92)? as usize <= index {
        return Ok(None);
    }
    let address = u32_at(b, optional + 96 + index * 8)?;
    Ok((address != 0).then_some(address))
}

fn export(b: &[u8], wanted: &[u8]) -> Result<Option<u32>> {
    let pe = PeImage::parse(b)?;
    let Some(table) = directory(b, 0)?.and_then(|rva| pe.rva_to_file_offset(rva)) else {
        return Ok(None);
    };
    let at = |rva: u32| pe.rva_to_file_offset(rva).context("PE export table");
    let count = u32_at(b, table + 24)?.min(4096) as usize;
    let functions = at(u32_at(b, table + 28)?)?;
    let names = at(u32_at(b, table + 32)?)?;
    let ordinals = at(u32_at(b, table + 36)?)?;
    for i in 0..count {
        let name = at(u32_at(b, names + i * 4)?)?;
        let text = b.get(name..).unwrap_or_default();
        // Borland adds an underscore to the names of the C functions.
        let text = text.strip_prefix(b"_").unwrap_or(text);
        if text.starts_with(wanted) && matches!(text.get(wanted.len()), Some(0 | b'@')) {
            let ordinal = usize::from(u16_at(b, ordinals + i * 2)?);
            return Ok(Some(pe.image_base + u32_at(b, functions + ordinal * 4)?));
        }
    }
    Ok(None)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const LINK: [u8; 42] = [
        0x8b, 0x44, 0x24, 0x04, // mov eax, [esp+4]: exporter
        0x6a, 0x01, // push 1
        0x68, 0x80, 0x11, 0, 0x10, // push functions
        0x68, 0x84, 0x11, 0, 0x10, // push names
        0x50, // push eax
        0x8b, 0x08, // mov ecx, [eax]
        0xff, 0x51, 0x04, // call [ecx+4]
        0x83, 0xc4, 0x10, // add esp, 16
        0x68, 0x40, 0x10, 0, 0x10, // push filter
        0xff, 0x15, 0x80, 0x11, 0, 0x10, // call [functions]
        0x33, 0xc0, // xor eax, eax
        0xc2, 0x04, 0, // ret 4
        0xcc,
    ];
    /// Every byte ^= (offset & 3) ^ low byte of the entry hash.
    const FILTER: [u8; 36] = [
        0x56, // push esi
        0x8b, 0x74, 0x24, 0x08, // mov esi, [esp+8]
        0x8b, 0x4e, 0x0c, // mov ecx, [esi+12]: buffer
        0x33, 0xc0, // xor eax, eax
        0x3b, 0x46, 0x10, // cmp eax, [esi+16]: size
        0x73, 0x11, // jae end
        0x8a, 0x56, 0x04, // mov dl, [esi+4]: offset
        0x02, 0xd0, // add dl, al
        0x80, 0xe2, 0x03, // and dl, 3
        0x32, 0x56, 0x14, // xor dl, [esi+20]: hash
        0x30, 0x14, 0x01, // xor [ecx+eax], dl
        0x40, // inc eax
        0xeb, 0xea, // jmp
        0x5e, // end: pop esi
        0xc2, 0x04, 0, // ret 4
    ];

    /// A plugin with one section that registers `FILTER`.
    pub(in crate::xp3::cxdec) fn plugin() -> Vec<u8> {
        let mut b = vec![0; 0x600];
        let mut put = |at: usize, data: &[u8]| b[at..at + data.len()].copy_from_slice(data);
        let word = |v: u32| v.to_le_bytes();
        put(0, b"MZ");
        put(0x3c, &word(0x80));
        put(0x80, b"PE\0\0\x4c\x01\x01\0");
        put(0x94, &0xe0u16.to_le_bytes());
        let optional = 0x98;
        put(optional, &0x10bu16.to_le_bytes());
        put(optional + 28, &word(0x1000_0000));
        put(optional + 60, &word(0x200));
        put(optional + 92, &word(16));
        put(optional + 96, &word(0x1100));
        let section = optional + 0xe0;
        put(section, b".text");
        for (field, value) in [(8, 0x400), (12, 0x1000), (16, 0x400), (20, 0x200)] {
            put(section + field, &word(value));
        }
        // The section starts at file offset 0x200 and address 0x1000.
        let mut put = |rva: usize, data: &[u8]| {
            b[rva - 0xe00..][..data.len()].copy_from_slice(data);
        };
        put(0x1000, &LINK);
        put(0x1040, &FILTER);
        for (field, value) in [(24, 1), (28, 0x1140), (32, 0x1144), (36, 0x1148)] {
            put(0x1100 + field, &word(value));
        }
        put(0x1140, &word(0x1000));
        put(0x1144, &word(0x1150));
        put(0x1150, b"V2Link\0");
        put(0x1184, &word(0x1000_1190));
        put(0x1190, format!("void {REGISTER}tTVPXP3ArchiveExtractionFilter)\0").as_bytes());
        b
    }

    #[test]
    fn the_function_of_the_module_runs_and_its_key_is_found() {
        let filter = ProgramFilter::load(&plugin()).unwrap().unwrap();
        assert!(filter.is_all_that_the_module_adds());
        let mut whole = vec![0; 70_000];
        filter.run(0, 0x1234_5678, &mut whole).unwrap();
        assert!(whole.iter().enumerate().all(|(i, b)| *b == (i & 3) as u8 ^ 0x78));
        let key = filter.key(0x1234_5678, 70_000).unwrap();
        assert_eq!((key.start.len(), key.period.len()), (0, 4));
        for at in [0, 1, 5, 4099] {
            let (mut exact, mut short) = (vec![7; 50], vec![7; 50]);
            filter.run(at, 0x1234_5678, &mut exact).unwrap();
            key.apply(at, &mut short);
            assert_eq!(exact, short, "{at}");
        }
        assert!(ProgramFilter::load(b"MZ").unwrap().is_none());
    }

    #[test]
    fn a_key_can_start_without_a_pattern() {
        let key = Key { start: vec![1, 2, 3, 4], period: vec![9, 8] };
        let mut data = [0; 7];
        key.apply(0, &mut data);
        assert_eq!(data, [1, 2, 3, 4, 9, 8, 9]);
        let mut data = [0; 3];
        key.apply(3, &mut data);
        assert_eq!(data, [4, 9, 8]);
        key.apply(5, &mut data[..1]);
        assert_eq!(data[0], 4 ^ 8);
    }
}
