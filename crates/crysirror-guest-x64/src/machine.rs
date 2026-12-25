// SPDX-License-Identifier: MPL-2.0
//! An x86-64 guest: registers, memory, cooperative threads and the run loop.
use icicle_vm::cpu::mem::{Mapping, perm};
use icicle_vm::cpu::{Config, Regs, ValueSource};
use icicle_vm::{Vm, VmExit};
use pcode::VarNode;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub const STUBS: u64 = 0x7ff0_0000_0000;
const MAX_STUBS: usize = 0x1_0000;
pub const STUBS_LEN: u64 = (MAX_STUBS as u64) * 16;
pub const RETURN: u64 = STUBS;
pub const CONSOLIDATED: u64 = STUBS + 16;
const RW: u8 = perm::READ | perm::WRITE | perm::INIT | perm::MAP;

pub enum Stop {
    Error(String),
    /** Control moved to an outer guest frame. */
    Jumped,
}
impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Stop::Error(e) => f.write_str(e),
            Stop::Jumped => f.write_str("guest control left the call"),
        }
    }
}
impl std::fmt::Debug for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}
impl std::error::Error for Stop {}
pub type Res<T> = Result<T, Stop>;
pub fn bad<T>(s: impl Into<String>) -> Res<T> {
    Err(Stop::Error(s.into()))
}

/// What an imported function did.
pub enum Out {
    Ret(u64),
    Wait(Wait),
    Jumped,
}
#[derive(Clone, Debug)]
pub enum Wait {
    Handles { handles: Vec<u64>, all: bool },
    Critical(u64),
    Srw(u64, bool),
    Condition { var: u64, cs: u64 },
    Yield,
    Semaphore(u64),
    Address { addr: u64, size: usize, undesired: Vec<u8> },
}

/// An active guest call driven step by step by the host so that intercepted
/// imports can run without keeping the `Machine` borrowed across reentrant
/// host -> guest -> host calls.
pub struct CallFrame {
    regs: Regs,
    me: usize,
    floor: u64,
    ret: u64,
    pending: Option<(u64, u64)>,
}

/// Where [`Machine::resume_call`] stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pause {
    Returned(u64),
    Import(String),
}

/// The guest's read-only `C:\\game` directory. Paths are relative, separated by `/`.
pub trait Files {
    fn read(&self, path: &str) -> Option<Arc<Vec<u8>>>;
    fn stat(&self, path: &str) -> Option<Stat>;
    fn list(&self, _path: &str) -> Vec<String> {
        vec![]
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stat {
    Directory,
    File(u64),
}
/// A function the embedder provides under an import name.
pub type Import = Arc<dyn Fn(&mut Machine) -> Res<Out>>;

pub enum Object {
    Event { manual: bool, set: bool },
    Mutex { owner: Option<usize>, count: u32 },
    Semaphore { count: i64, max: i64 },
    Thread(usize),
    File { data: Arc<Vec<u8>>, pos: u64 },
    Mapping(Arc<Vec<u8>>),
    Std(u32),
}
pub struct Thread {
    pub regs: Regs,
    pub teb: u64,
    pub waiting: Option<(Wait, Option<std::time::Instant>)>,
    pub done: Option<u64>,
    pub handle: u64,
    pub suspended: bool,
    pub base: u64,
    pub limit: u64,
    pub error: u32,
    pub result: u64,
}

pub struct Machine {
    pub vm: Vm,
    pub gpr: [VarNode; 16],
    pub xmm: [VarNode; 16],
    gs: VarNode,
    pub mxcsr: VarNode,
    pub names: Vec<String>,
    pub stub_of: HashMap<String, u64>,
    pub calls: Vec<u64>,
    pub threads: Vec<Thread>,
    pub current: usize,
    pub objects: HashMap<u64, Object>,
    next_handle: u64,
    pub locks: HashMap<u64, (usize, u32)>,
    pub srw: HashMap<u64, i32>,
    pub signals: HashMap<u64, u32>,
    pub heap: HashMap<u64, u64>,
    free: HashMap<u64, Vec<u64>>,
    bump: u64,
    bump_end: u64,
    next_region: u64,
    pub regions: BTreeMap<u64, u64>,
    pub tls: Vec<Option<()>>,
    pub fls: Vec<Option<()>>,
    pub image: (u64, u64),
    pub exports: HashMap<String, u64>,
    pub pdata: (u64, u64),
    tls_dir: Option<(u64, u64, u64, u64)>,
    pub files: Box<dyn Files>,
    provided: HashMap<String, Import>,
    intercepted: HashSet<String>,
    pub address_wakes: HashMap<u64, u32>,
    pub consolidated: Vec<(u64, u64)>,
    pub trace: bool,
}
impl Machine {
    pub fn new(files: Box<dyn Files>, jit: bool) -> Res<Self> {
        let mut config = Config::from_target_triple("x86_64-none");
        config.enable_jit = jit;
        // Exception unwinding and nested host calls leave frames without returning.
        config.enable_shadow_stack = false;
        let mut vm = crate::spec::build(&config)?;
        vm.cpu.mem.set_capacity(2 << 20);
        let r = |n: &str| {
            vm.cpu.arch.sleigh.get_varnode(n).ok_or_else(|| {
                Stop::Error(format!("the processor specification has no register {n}"))
            })
        };
        let gpr = [
            "RAX", "RCX", "RDX", "RBX", "RSP", "RBP", "RSI", "RDI", "R8", "R9", "R10", "R11",
            "R12", "R13", "R14", "R15",
        ];
        let mut regs = [r("RAX")?; 16];
        for (to, n) in regs.iter_mut().zip(gpr) {
            *to = r(n)?;
        }
        let gpr = regs;
        let mut xmm = [r("XMM0")?; 16];
        for (i, to) in xmm.iter_mut().enumerate() {
            *to = r(&format!("XMM{i}"))?;
        }
        let (gs, mxcsr) = (r("GS_OFFSET")?, r("MXCSR")?);
        let mut m = Machine {
            vm,
            gpr,
            xmm,
            gs,
            mxcsr,
            names: vec!["<return>".into(), "<consolidated>".into()],
            stub_of: HashMap::new(),
            calls: vec![0; 2],
            threads: vec![],
            current: 0,
            objects: HashMap::new(),
            next_handle: 0x100,
            locks: HashMap::new(),
            srw: HashMap::new(),
            signals: HashMap::new(),
            heap: HashMap::new(),
            free: HashMap::new(),
            bump: 0,
            bump_end: 0,
            next_region: 0x2_0000_0000,
            regions: BTreeMap::new(),
            tls: vec![],
            fls: vec![],
            image: (0, 0),
            exports: HashMap::new(),
            pdata: (0, 0),
            tls_dir: None,
            files,
            provided: HashMap::new(),
            intercepted: HashSet::new(),
            address_wakes: HashMap::new(),
            consolidated: vec![],
            trace: false,
        };
        let code: Vec<u8> = (0..MAX_STUBS)
            .flat_map(|_| {
                [
                    0x49, 0x89, 0xca, 0x0f, 0x05, 0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc,
                    0xcc, 0xcc, 0xcc,
                ]
            })
            .collect();
        m.map(STUBS, code.len() as u64)?;
        m.write(STUBS, &code)?;
        m.vm.cpu
            .mem
            .update_perm(
                STUBS,
                code.len() as u64,
                perm::READ | perm::EXEC | perm::INIT | perm::MAP,
            )
            .or_else(|e| bad(format!("import stubs: {e}")))?;
        m.vm.cpu.write_reg(mxcsr, 0x1f80);
        Ok(m)
    }
    /// Answers calls of an import, taking precedence over the built-in one.
    pub fn provide(&mut self, name: &str, f: Import) -> u64 {
        self.provided.insert(name.into(), f);
        self.stub(name)
    }
    /// Marks an import to yield [`Pause::Import`] during [`Self::resume_call`]
    /// without storing a closure inside the machine (avoiding reference cycles
    /// when a host bridge owns the machine).
    pub fn intercept(&mut self, name: &str) -> u64 {
        self.intercepted.insert(name.into());
        self.stub(name)
    }
    /// Whether the loaded image exports `name`.
    pub fn has_export(&self, name: &str) -> bool {
        self.exports.contains_key(name)
    }
    /// Invokes a previously registered [`Self::provide`] callback directly.
    pub fn call_provided(&mut self, name: &str) -> Option<Res<Out>> {
        let f = self.provided.get(name).cloned()?;
        Some(f(self))
    }
    pub fn map(&mut self, at: u64, len: u64) -> Res<()> {
        if self
            .vm
            .cpu
            .mem
            .map_memory_len(at, len, Mapping { perm: RW, value: 0 })
        {
            Ok(())
        } else {
            bad(format!("cannot map {len:#x} guest bytes at {at:#x}"))
        }
    }
    pub fn region(&mut self, len: u64) -> Res<u64> {
        let len = (len + 0xffff) & !0xffff;
        let at = self.next_region;
        self.next_region += len + 0x10000;
        self.map(at, len)?;
        self.regions.insert(at, len);
        Ok(at)
    }
    pub fn release(&mut self, at: u64) -> bool {
        match self.regions.remove(&at) {
            Some(len) => {
                self.vm.cpu.mem.unmap_memory_len(at, len);
                true
            }
            None => false,
        }
    }
    pub fn alloc(&mut self, len: u64) -> Res<u64> {
        let size = if len <= 1024 {
            (len.max(1) + 15) & !15
        } else {
            len.next_power_of_two()
        };
        let at = if let Some(at) = self.free.get_mut(&size).and_then(Vec::pop) {
            at
        } else if size > 1 << 20 {
            self.region(size)?
        } else {
            if self.bump + size > self.bump_end {
                self.bump = self.region(16 << 20)?;
                self.bump_end = self.bump + (16 << 20);
            }
            let at = self.bump;
            self.bump += size;
            at
        };
        self.heap.insert(at, len);
        self.vm
            .cpu
            .mem
            .fill_mem(at, len, 0)
            .or_else(|e| bad(format!("clear {at:#x}: {e}")))?;
        Ok(at)
    }
    pub fn dealloc(&mut self, at: u64) -> bool {
        let Some(len) = self.heap.remove(&at) else {
            return false;
        };
        let size = if len <= 1024 {
            (len.max(1) + 15) & !15
        } else {
            len.next_power_of_two()
        };
        if size > 1 << 20 {
            self.release(at);
        } else {
            self.free.entry(size).or_default().push(at);
        }
        true
    }
    pub fn read(&mut self, at: u64, len: usize) -> Res<Vec<u8>> {
        let mut b = vec![0; len];
        self.vm
            .cpu
            .mem
            .read_bytes_large(at, &mut b, perm::NONE)
            .or_else(|e| bad(format!("host read {at:#x}+{len:#x}: {e}")))?;
        Ok(b)
    }
    pub fn write(&mut self, at: u64, b: &[u8]) -> Res<()> {
        self.vm
            .cpu
            .mem
            .write_bytes_large(at, b, perm::NONE)
            .or_else(|e| bad(format!("host write {at:#x}: {e}")))
    }
    pub fn r64(&mut self, at: u64) -> Res<u64> {
        Ok(u64::from_le_bytes(self.read(at, 8)?.try_into().unwrap()))
    }
    pub fn r32(&mut self, at: u64) -> Res<u32> {
        Ok(u32::from_le_bytes(self.read(at, 4)?.try_into().unwrap()))
    }
    pub fn r16(&mut self, at: u64) -> Res<u16> {
        Ok(u16::from_le_bytes(self.read(at, 2)?.try_into().unwrap()))
    }
    pub fn w64(&mut self, at: u64, v: u64) -> Res<()> {
        self.write(at, &v.to_le_bytes())
    }
    pub fn w32(&mut self, at: u64, v: u32) -> Res<()> {
        self.write(at, &v.to_le_bytes())
    }
    pub fn cstr(&mut self, mut at: u64) -> Res<String> {
        let mut v = vec![];
        loop {
            let b = self.read(at, 1)?[0];
            if b == 0 {
                break;
            }
            v.push(b);
            at += 1;
        }
        Ok(String::from_utf8_lossy(&v).into_owned())
    }
    pub fn wstr(&mut self, mut at: u64) -> Res<String> {
        let mut v = vec![];
        loop {
            let b = self.r16(at)?;
            if b == 0 {
                break;
            }
            v.push(b);
            at += 2;
        }
        Ok(String::from_utf16_lossy(&v))
    }
    pub fn new_cstr(&mut self, s: &str) -> Res<u64> {
        let at = self.alloc(s.len() as u64 + 1)?;
        self.write(at, s.as_bytes())?;
        Ok(at)
    }
    pub fn new_wstr(&mut self, s: &str) -> Res<u64> {
        let b: Vec<u8> = s
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        let at = self.alloc(b.len() as u64)?;
        self.write(at, &b)?;
        Ok(at)
    }
    pub fn reg(&mut self, i: usize) -> u64 {
        self.vm.cpu.read_reg(self.gpr[i])
    }
    pub fn set(&mut self, i: usize, v: u64) {
        self.vm.cpu.write_reg(self.gpr[i], v)
    }
    /// The raw bits of a floating-point argument.
    pub fn float_arg(&mut self, i: usize) -> Res<u64> {
        if i < 4 {
            Ok(self.vm.cpu.read_var::<u128>(self.xmm[i]) as u64)
        } else {
            self.arg(i)
        }
    }
    /// Sets the floating-point result of the current import.
    pub fn return_float(&mut self, bits: u64) {
        self.vm.cpu.write_var::<u128>(self.xmm[0], u128::from(bits));
    }
    pub fn arg(&mut self, i: usize) -> Res<u64> {
        match i {
            0 => Ok(self.reg(10)),
            1 => Ok(self.reg(2)),
            2 => Ok(self.reg(8)),
            3 => Ok(self.reg(9)),
            _ => {
                let sp = self.reg(4);
                self.r64(sp + 8 + 8 * i as u64)
            }
        }
    }
    pub fn stub(&mut self, name: &str) -> u64 {
        if let Some(&s) = self.stub_of.get(name) {
            return s;
        }
        assert!(
            self.names.len() < MAX_STUBS,
            "guest import stub table exhausted ({MAX_STUBS} entries)"
        );
        let at = STUBS + 16 * self.names.len() as u64;
        self.names.push(name.into());
        self.calls.push(0);
        self.stub_of.insert(name.into(), at);
        at
    }
    pub fn handle(&mut self, o: Object) -> u64 {
        let h = self.next_handle;
        self.next_handle += 4;
        self.objects.insert(h, o);
        h
    }

    /// Allows a mapped range to be executed and no longer written by the guest.
    pub fn executable(&mut self, at: u64, len: u64) -> Res<()> {
        self.vm
            .cpu
            .mem
            .update_perm(at, len, perm::READ | perm::EXEC | perm::INIT | perm::MAP)
            .or_else(|e| bad(format!("executable range {at:#x}: {e}")))
    }
    /// Maps a DLL at its preferred base and runs its entry point.
    pub fn load(&mut self, file: &[u8], module: &str) -> Res<u64> {
        let slice = |o: usize, n: usize| {
            o.checked_add(n)
                .and_then(|end| file.get(o..end))
                .ok_or_else(|| Stop::Error(format!("{module} is truncated at {o:#x}")))
        };
        let u16at =
            |o: usize| Ok::<_, Stop>(u16::from_le_bytes(slice(o, 2)?.try_into().unwrap()) as usize);
        let u32at =
            |o: usize| Ok::<_, Stop>(u32::from_le_bytes(slice(o, 4)?.try_into().unwrap()) as usize);
        let u64at = |o: usize| Ok::<_, Stop>(u64::from_le_bytes(slice(o, 8)?.try_into().unwrap()));
        let pe = u32at(0x3c)?;
        let opt = pe + 24;
        if slice(pe, 4)? != b"PE\0\0" || u16at(opt)? != 0x20b {
            return bad(format!("{module} is not a 64-bit PE image"));
        }
        let base = u64at(opt + 24)?;
        let size = (u32at(opt + 56)? as u64 + 0xfff) & !0xfff;
        self.map(base, size)?;
        self.image = (base, size);
        self.write(base, slice(0, u32at(opt + 60)?)?)?;
        let sections = opt + u16at(pe + 20)?;
        let mut exec = vec![];
        for i in 0..u16at(pe + 6)? {
            let s = sections + 40 * i;
            let (vs, va, rs, ro) = (
                u32at(s + 8)?,
                u32at(s + 12)?,
                u32at(s + 16)?,
                u32at(s + 20)?,
            );
            self.write(base + va as u64, slice(ro, rs.min(vs))?)?;
            if u32at(s + 36)? & 0x2000_0000 != 0 {
                exec.push((base + va as u64, (vs as u64 + 0xfff) & !0xfff));
            }
        }
        let dir = |i: usize| {
            Ok::<_, Stop>((
                base + u32at(opt + 112 + 8 * i)? as u64,
                u32at(opt + 116 + 8 * i)? as u64,
            ))
        };
        let (mut d, n) = dir(1)?;
        if n > 0 {
            loop {
                let name = self.r32(d + 12)? as u64;
                if name == 0 {
                    break;
                }
                let dll = self.cstr(base + name)?.to_lowercase();
                let (mut look, mut iat) =
                    (base + self.r32(d)? as u64, base + self.r32(d + 16)? as u64);
                loop {
                    let v = self.r64(look)?;
                    if v == 0 {
                        break;
                    }
                    let f = if v >> 63 != 0 {
                        format!("{dll}#{}", v & 0xffff)
                    } else {
                        self.cstr(base + (v & 0x7fff_ffff) + 2)?
                    };
                    let s = self.stub(&f);
                    self.w64(iat, s)?;
                    look += 8;
                    iat += 8;
                }
                d += 20;
            }
        }
        let (e, n) = dir(0)?;
        if n > 0 {
            let (count, funcs, names, ords) = (
                self.r32(e + 24)? as u64,
                base + self.r32(e + 28)? as u64,
                base + self.r32(e + 32)? as u64,
                base + self.r32(e + 36)? as u64,
            );
            for i in 0..count {
                let nm = base + self.r32(names + 4 * i)? as u64;
                let nm = self.cstr(nm)?;
                let o = self.r16(ords + 2 * i)? as u64;
                let f = base + self.r32(funcs + 4 * o)? as u64;
                self.exports.insert(nm, f);
            }
        }
        self.pdata = dir(3)?;
        let (t, n) = dir(9)?;
        if n > 0 {
            self.tls_dir = Some((
                self.r64(t)?,
                self.r64(t + 8)?,
                self.r32(t + 32)? as u64,
                self.r64(t + 24)?,
            ));
            let ix = self.r64(t + 16)?;
            self.w32(ix, 0)?;
        }
        for (at, len) in exec {
            self.executable(at, len)?;
        }
        if self.threads.is_empty() {
            self.start()?;
        }
        self.call(base + u32at(opt + 16)? as u64, &[base, 1, 0])?;
        Ok(base)
    }
    /// Creates the thread host calls run on.
    pub fn start(&mut self) -> Res<()> {
        self.spawn(0, 0, 8 << 20, false)?;
        self.resume_thread(0);
        Ok(())
    }
    pub fn spawn(&mut self, entry: u64, param: u64, stack: u64, suspended: bool) -> Res<usize> {
        let stack = stack.max(1 << 20);
        let low = self.region(stack)?;
        let top = low + stack;
        let teb = self.alloc(0x2000)?;
        let slots = self.alloc(64 * 8)?;
        self.w64(teb + 8, top)?;
        self.w64(teb + 16, low)?;
        self.w64(teb + 0x30, teb)?;
        self.w64(teb + 0x58, slots)?;
        if let Some((from, to, fill, _)) = self.tls_dir {
            let block = self.alloc(to - from + fill + 16)?;
            let b = self.read(from, (to - from) as usize)?;
            self.write(block, &b)?;
            self.w64(slots, block)?;
        }
        let id = self.threads.len();
        self.w64(teb + 0x48, 0x1000 + 4 * id as u64)?;
        let handle = self.handle(Object::Thread(id));
        let saved = self.vm.cpu.regs.clone();
        let pc = self.vm.cpu.read_pc();
        let sp = top - 0x1000 - 8;
        self.set(4, sp);
        self.set(1, param);
        self.w64(sp, RETURN)?;
        self.vm.cpu.write_reg(self.gs, teb);
        self.vm.cpu.write_pc(entry);
        let regs = self.vm.cpu.regs.clone();
        self.vm.cpu.regs = saved;
        self.vm.cpu.write_pc(pc);
        self.threads.push(Thread {
            regs,
            teb,
            waiting: None,
            done: None,
            handle,
            suspended,
            base: top,
            limit: low,
            error: 0,
            result: 0,
        });
        Ok(id)
    }
    fn resume_thread(&mut self, id: usize) {
        self.current = id;
        self.vm.cpu.regs = self.threads[id].regs.clone();
        let pc = self.vm.cpu.read_pc();
        self.vm.cpu.write_pc(pc);
    }
    fn switch(&mut self, id: usize) {
        if id != self.current {
            let c = self.current;
            self.threads[c].regs = self.vm.cpu.regs.clone();
            self.resume_thread(id);
        }
    }

    /// Calls guest code on the current thread and runs until it returns.
    pub fn call(&mut self, f: u64, args: &[u64]) -> Res<u64> {
        self.call_to(f, args, RETURN)
    }
    /// Prepares a guest call on the current thread to be driven by
    /// [`Self::resume_call`], [`Self::complete_import`] and [`Self::end_call`].
    pub fn begin_call(&mut self, f: u64, args: &[u64]) -> Res<CallFrame> {
        self.begin_call_to(f, args, RETURN)
    }
    pub fn begin_call_to(&mut self, f: u64, args: &[u64], ret: u64) -> Res<CallFrame> {
        let regs = self.vm.cpu.regs.clone();
        let me = self.current;
        let mut sp = (self.reg(4) - 0x100 - 8 * args.len().max(4) as u64) & !15;
        for (i, a) in args.iter().enumerate() {
            match i {
                0 => self.set(1, *a),
                1 => self.set(2, *a),
                2 => self.set(8, *a),
                3 => self.set(9, *a),
                _ => self.w64(sp + 8 * i as u64, *a)?,
            }
        }
        sp -= 8;
        self.w64(sp, ret)?;
        self.set(4, sp);
        self.vm.cpu.write_pc(f);
        Ok(CallFrame {
            regs,
            me,
            floor: sp,
            ret,
            pending: None,
        })
    }
    /// Restores the caller's registers after [`Pause::Returned`].
    pub fn end_call(&mut self, frame: CallFrame) {
        self.vm.cpu.regs = frame.regs;
        let pc = self.vm.cpu.read_pc();
        self.vm.cpu.write_pc(pc);
    }
    /// Runs guest code until `frame` returns or hits an intercepted/provided import.
    /// Built-in Win32 imports are answered internally.
    pub fn resume_call(&mut self, frame: &mut CallFrame) -> Res<Pause> {
        if frame.pending.is_some() {
            return bad("resume_call called while an import is still pending");
        }
        loop {
            let exit = self.vm.run();
            let pc = self.vm.cpu.read_pc();
            if !matches!(
                exit,
                VmExit::UnhandledException((icicle_vm::cpu::ExceptionCode::Syscall, _))
            ) || !(STUBS..STUBS + STUBS_LEN).contains(&pc)
            {
                return bad(format!(
                    "{exit:?} at {}\n{}",
                    self.place(pc),
                    self.backtrace()
                ));
            }
            let stub = pc & !15;
            if stub == frame.ret && self.current == frame.me && self.reg(4) == frame.floor + 8 {
                return Ok(Pause::Returned(self.reg(0)));
            }
            if stub == RETURN || stub == CONSOLIDATED {
                if self.current == frame.me {
                    return bad("return to an unexpected frame");
                }
                let c = self.current;
                let v = self.reg(0);
                self.threads[c].done = Some(v);
                self.pick()?;
                continue;
            }
            let i = ((stub - STUBS) / 16) as usize;
            self.calls[i] += 1;
            let name = self.names[i].clone();
            let sp = self.reg(4);
            let back = self.r64(sp)?;
            if self.trace {
                let a: Vec<String> = (0..4)
                    .map(|i| format!("{:x}", self.arg(i).unwrap_or(0)))
                    .collect();
                eprintln!(
                    "[{}] {name}({}) from {}",
                    self.current,
                    a.join(", "),
                    self.place(back)
                );
            }
            if self.intercepted.contains(&name) || self.provided.contains_key(&name) {
                frame.pending = Some((sp, back));
                return Ok(Pause::Import(name));
            }
            let out = match crate::win32::call(self, &name) {
                Err(Stop::Jumped) => Out::Jumped,
                r => r?,
            };
            self.apply_import_outcome(frame.me, frame.floor, sp, back, out)?;
        }
    }
    /// Delivers the host result of a [`Pause::Import`] back to the guest.
    pub fn complete_import(&mut self, frame: &mut CallFrame, out: Res<Out>) -> Res<()> {
        let Some((sp, back)) = frame.pending.take() else {
            return bad("complete_import called with no pending import");
        };
        let out = match out {
            Err(Stop::Jumped) => Out::Jumped,
            r => r?,
        };
        self.apply_import_outcome(frame.me, frame.floor, sp, back, out)
    }
    fn apply_import_outcome(
        &mut self,
        me: usize,
        floor: u64,
        sp: u64,
        back: u64,
        out: Out,
    ) -> Res<()> {
        match out {
            Out::Ret(v) => {
                self.set(0, v);
                self.set(4, sp + 8);
                self.vm.cpu.write_pc(back);
            }
            Out::Wait(w) => {
                let ms = std::mem::replace(&mut self.threads[self.current].result, u64::MAX);
                let until = (ms != u64::MAX)
                    .then(|| std::time::Instant::now() + std::time::Duration::from_millis(ms));
                self.set(4, sp + 8);
                self.vm.cpu.write_pc(back);
                let c = self.current;
                self.threads[c].waiting = Some((w, until));
                self.pick()?;
            }
            Out::Jumped => {
                if self.current == me && self.reg(4) > floor {
                    return Err(Stop::Jumped);
                }
            }
        }
        Ok(())
    }
    pub fn call_to(&mut self, f: u64, args: &[u64], ret: u64) -> Res<u64> {
        let mut frame = self.begin_call_to(f, args, ret)?;
        loop {
            match self.resume_call(&mut frame) {
                Ok(Pause::Returned(v)) => {
                    self.end_call(frame);
                    return Ok(v);
                }
                Ok(Pause::Import(name)) => {
                    let out = match self.provided.get(&name).cloned() {
                        Some(f) => f(self),
                        None => crate::win32::call(self, &name),
                    };
                    if let Err(e) = self.complete_import(&mut frame, out) {
                        if !matches!(e, Stop::Jumped) {
                            self.end_call(frame);
                        }
                        return Err(e);
                    }
                }
                Err(e) => {
                    if !matches!(e, Stop::Jumped) {
                        self.end_call(frame);
                    }
                    return Err(e);
                }
            }
        }
    }
    /// Continues with the next thread able to run.
    fn pick(&mut self) -> Res<()> {
        loop {
            let n = self.threads.len();
            let mut wake: Option<std::time::Instant> = None;
            for k in 1..=n {
                let id = (self.current + k) % n;
                if self.threads[id].done.is_some() || self.threads[id].suspended {
                    continue;
                }
                if let Some((w, until)) = self.threads[id].waiting.clone() {
                    let r = match crate::win32::ready(self, id, &w)? {
                        Some(v) => v,
                        None => match until {
                            Some(t) if t <= std::time::Instant::now() => {
                                if let Wait::Condition { cs, .. } = w {
                                    if self.locks.contains_key(&cs) {
                                        continue;
                                    }
                                    self.locks.insert(cs, (id, 1));
                                    0
                                } else if matches!(w, Wait::Address { .. }) {
                                    self.threads[id].error = 1460;
                                    0
                                } else {
                                    0x102
                                }
                            }
                            Some(t) => {
                                wake = Some(wake.map_or(t, |x| x.min(t)));
                                continue;
                            }
                            None => continue,
                        },
                    };
                    self.threads[id].waiting = None;
                    self.switch(id);
                    self.set(0, r);
                } else {
                    self.switch(id);
                }
                return Ok(());
            }
            match wake {
                Some(t) => {
                    std::thread::sleep(t.saturating_duration_since(std::time::Instant::now()))
                }
                None => {
                    return bad(format!(
                        "every guest thread waits: {:?}",
                        self.threads
                            .iter()
                            .map(|t| t.waiting.as_ref().map(|w| w.0.clone()))
                            .collect::<Vec<_>>()
                    ));
                }
            }
        }
    }
    pub fn place(&self, pc: u64) -> String {
        if (STUBS..STUBS + STUBS_LEN).contains(&pc) {
            return self
                .names
                .get(((pc - STUBS) / 16) as usize)
                .cloned()
                .unwrap_or_default();
        }
        match self
            .exports
            .iter()
            .filter(|(_, a)| **a <= pc)
            .max_by_key(|(_, a)| **a)
        {
            Some((n, a)) if pc - a < 0x400 => format!("{pc:#x} ({n}+{:#x})", pc - a),
            _ => format!("{pc:#x}"),
        }
    }
    pub fn backtrace(&mut self) -> String {
        let mut c = crate::unwind::Context::capture(self);
        if c.rip >= STUBS
            && let Ok(x) = crate::unwind::Context::caller(self)
        {
            c = x
        }
        let mut s = String::new();
        for (i, r) in c.gpr.iter().enumerate() {
            s += &format!("r{i}={r:x} ");
        }
        for _ in 0..24 {
            s += &format!("\n  {}", self.place(c.rip));
            if c.rip >= STUBS || !matches!(crate::unwind::step(self, &mut c, false), Ok(_)) {
                break;
            }
        }
        s
    }
}
