// SPDX-License-Identifier: MPL-2.0
//! The Win32 functions a GameAssembly.dll imports.
use crate::machine::*;
use crate::unwind;

/// A guest path relative to `C:\\game`, or `None` outside of it.
fn local(p: &str) -> Option<String> {
    let p = p.trim_start_matches("\\\\?\\").replace('\\', "/");
    let rel = match p.get(..7) {
        Some(head) if head.eq_ignore_ascii_case("c:/game") => &p[7..],
        _ if p.contains(':') || p.starts_with('/') => return None,
        _ => &p,
    };
    let mut out: Vec<&str> = vec![];
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            _ => out.push(part),
        }
    }
    Some(out.join("/"))
}
fn err(m: &mut Machine, code: u32, v: u64) -> Res<Out> {
    let c = m.current;
    m.threads[c].error = code;
    Ok(Out::Ret(v))
}
fn filetime() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
        / 100
        + 116_444_736_000_000_000
}
fn copy_wide(m: &mut Machine, s: &str, at: u64, cap: u64) -> Res<Out> {
    let w: Vec<u16> = s.encode_utf16().chain([0]).collect();
    if cap < w.len() as u64 {
        return err(m, 122, w.len() as u64);
    }
    let b: Vec<u8> = w.iter().flat_map(|c| c.to_le_bytes()).collect();
    m.write(at, &b)?;
    Ok(Out::Ret(w.len() as u64 - 1))
}
fn wait(m: &mut Machine, w: Wait, ms: u64) -> Res<Out> {
    let c = m.current;
    m.threads[c].result = if ms & 0xffff_ffff == 0xffff_ffff {
        u64::MAX
    } else {
        ms & 0xffff_ffff
    };
    Ok(Out::Wait(w))
}
fn signalled(m: &Machine, id: usize, h: u64) -> bool {
    match m.objects.get(&h) {
        Some(Object::Event { set, .. }) => *set,
        Some(Object::Mutex { owner, .. }) => owner.is_none_or(|o| o == id),
        Some(Object::Semaphore { count, .. }) => *count > 0,
        Some(Object::Thread(t)) => m.threads[*t].done.is_some(),
        _ => false,
    }
}
fn acquire(m: &mut Machine, id: usize, h: u64) {
    match m.objects.get_mut(&h) {
        Some(Object::Event { manual: false, set }) => *set = false,
        Some(Object::Mutex { owner, count }) => {
            *owner = Some(id);
            *count += 1
        }
        Some(Object::Semaphore { count, .. }) => *count -= 1,
        _ => {}
    }
}
pub fn ready(m: &mut Machine, id: usize, w: &Wait) -> Res<Option<u64>> {
    Ok(match w {
        Wait::Yield => Some(0),
        Wait::Handles { handles, all: true } => {
            if handles.iter().all(|h| signalled(m, id, *h)) {
                for h in handles {
                    acquire(m, id, *h)
                }
                Some(0)
            } else {
                None
            }
        }
        Wait::Handles { handles, .. } => {
            handles.iter().position(|h| signalled(m, id, *h)).map(|i| {
                acquire(m, id, handles[i]);
                i as u64
            })
        }
        Wait::Semaphore(h) => signalled(m, id, *h).then(|| {
            acquire(m, id, *h);
            0
        }),
        Wait::Critical(cs) => {
            if m.locks.contains_key(cs) {
                None
            } else {
                m.locks.insert(*cs, (id, 1));
                Some(0)
            }
        }
        Wait::Srw(at, shared) => {
            let v = m.srw.entry(*at).or_default();
            if *shared && *v >= 0 {
                *v += 1;
                Some(0)
            } else if !shared && *v == 0 {
                *v = -1;
                Some(0)
            } else {
                None
            }
        }
        Wait::Condition { var, cs } => {
            if m.signals.get(var).copied().unwrap_or(0) > 0 && !m.locks.contains_key(cs) {
                *m.signals.get_mut(var).unwrap() -= 1;
                m.locks.insert(*cs, (id, 1));
                Some(1)
            } else {
                None
            }
        }
        Wait::Address {
            addr,
            size,
            undesired,
        } => {
            let current = m.read(*addr, *size)?;
            if current != *undesired {
                Some(1)
            } else if m.address_wakes.get(addr).copied().unwrap_or(0) > 0 {
                *m.address_wakes.get_mut(addr).unwrap() -= 1;
                Some(1)
            } else {
                None
            }
        }
    })
}
fn locale(k: u32) -> Option<&'static str> {
    const DAYS: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    Some(match k {
        0x1004 => "1252",
        0xb => "437",
        0x59 => "en",
        0x5a => "US",
        0x5c => "en-US",
        0x1001 | 2 => "English",
        0x1002 | 6 => "United States",
        0xe | 0x16 => ".",
        0xf | 0x17 => ",",
        0x10 | 0x18 => "3;0",
        0x14 => "$",
        0x15 => "USD",
        0x19 | 0x1a => "2",
        0x50 => "",
        0x51 => "-",
        0x52 => "3",
        0x53 => "0",
        0x54 | 0x56 => "1",
        0x55 | 0x57 => "0",
        0x1f => "M/d/yyyy",
        0x20 => "dddd, MMMM d, yyyy",
        0x1003 => "h:mm:ss tt",
        0x28 => "AM",
        0x29 => "PM",
        0x1009 => "1",
        0x2a..=0x30 => DAYS[k as usize - 0x2a],
        0x31..=0x37 => &DAYS[k as usize - 0x31][..3],
        0x38..=0x43 => MONTHS[k as usize - 0x38],
        0x44..=0x4f => &MONTHS[k as usize - 0x44][..3],
        _ => return None,
    })
}
pub fn call(m: &mut Machine, name: &str) -> Res<Out> {
    let (a, b, c, d) = (m.arg(0)?, m.arg(1)?, m.arg(2)?, m.arg(3)?);
    let me = m.current;
    macro_rules! ret {
        ($v:expr) => {
            Ok(Out::Ret($v as u64))
        };
    }
    match name {
        // CRT and process state.
        "GetSystemTimeAsFileTime" | "GetSystemTimePreciseAsFileTime" => {
            m.w64(a, filetime())?;
            ret!(0)
        }
        "GetCurrentThreadId" => ret!(0x1000 + 4 * me),
        "GetCurrentProcessId" => ret!(0x800),
        "GetCurrentProcess" => ret!(u64::MAX),
        "GetCurrentThread" => ret!(u64::MAX - 1),
        "?Baselib_Thread_GetCurrentThreadId@il2cpp_baselib@@YA_JXZ" => ret!(0x1000 + 4 * me),
        "QueryPerformanceCounter" => {
            m.w64(a, filetime())?;
            ret!(1)
        }
        "QueryPerformanceFrequency" => {
            m.w64(a, 10_000_000)?;
            ret!(1)
        }
        "GetTickCount64" => ret!(filetime() / 10_000),
        "GetTickCount" => ret!((filetime() / 10_000) as u32),
        "GetSystemTime" | "GetLocalTime" => {
            // 2026-01-01 00:00:00.000 UTC as a deterministic fallback if needed.
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let days = (secs / 86_400) as i64;
            let rem = (secs % 86_400) as u16;
            let (year, month, day, dow) = civil_from_days(days);
            let hour = rem / 3600;
            let minute = (rem % 3600) / 60;
            let second = rem % 60;
            let ms = (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_millis()) as u16;
            let fields = [year, month, dow, day, hour, minute, second, ms];
            let bytes: Vec<u8> = fields.into_iter().flat_map(u16::to_le_bytes).collect();
            m.write(a, &bytes)?;
            ret!(0)
        }
        "SystemTimeToFileTime" => {
            m.w64(b, filetime())?;
            ret!(1)
        }
        "FileTimeToLocalFileTime" | "LocalFileTimeToFileTime" => {
            let v = m.r64(a)?;
            m.w64(b, v)?;
            ret!(1)
        }
        "OutputDebugStringA" | "OutputDebugStringW" => ret!(0),
        "SetThreadDescription" => ret!(0),
        "GetProcessAffinityMask" => {
            if b != 0 {
                m.w64(b, 1)?;
            }
            if c != 0 {
                m.w64(c, 1)?;
            }
            ret!(1)
        }
        "GetCurrentProcessorNumber" => ret!(0),
        "GetActiveProcessorCount" | "GetMaximumProcessorCount" => ret!(1),
        "GetLogicalProcessorInformation" | "GetLogicalProcessorInformationEx" => err(m, 122, 0),
        "GetProcessTimes" | "GetThreadTimes" => {
            let now = filetime();
            for p in [b, c, d, m.arg(4)?] {
                if p != 0 {
                    m.w64(p, now)?;
                }
            }
            ret!(1)
        }
        "GetModuleFileNameA" => {
            let s = if a == 0 {
                "C:\\game\\game.exe"
            } else {
                "C:\\game\\GameAssembly.dll"
            };
            copy_ansi(m, s, b, c)
        }
        "GetCurrentDirectoryA" => copy_ansi(m, "C:\\game", b, a),
        "GetTempPathA" => copy_ansi(m, "C:\\game\\Temp\\", b, a),
        "GetEnvironmentVariableA" => err(m, 203, 0),
        "GetFullPathNameA" => {
            let p = m.cstr(a)?;
            let p = if p.contains(':') {
                p
            } else {
                format!("C:\\game\\{p}")
            };
            copy_ansi(m, &p, c, b)
        }
        "IsProcessorFeaturePresent" => ret!(matches!(a, 6 | 10)),
        "IsDebuggerPresent" => ret!(0),
        "GetLastError" => ret!(m.threads[me].error),
        "SetLastError" => {
            m.threads[me].error = a as u32;
            ret!(0)
        }
        "EncodePointer" | "DecodePointer" => ret!(a),
        "SetUnhandledExceptionFilter" => ret!(0),
        "InitializeSListHead" => {
            m.w64(a, 0)?;
            m.w64(a + 8, 0)?;
            ret!(0)
        }
        "InterlockedFlushSList" => {
            let v = m.r64(a + 8)? & !15;
            m.w64(a, 0)?;
            m.w64(a + 8, 0)?;
            ret!(v)
        }
        "GetStartupInfoW" => {
            m.write(a, &[0; 104])?;
            m.w32(a, 104)?;
            ret!(0)
        }
        "GetStdHandle" => {
            let n = a as u32;
            ret!(m.handle(Object::Std(n)))
        }
        "SetStdHandle" => ret!(1),
        "GetFileType" => ret!(if matches!(m.objects.get(&a), Some(Object::File { .. })) {
            1
        } else {
            2
        }),
        "GetConsoleMode" => err(m, 6, 0),
        "GetConsoleOutputCP" => ret!(65001),
        "GetCommandLineA" => ret!(m.new_cstr("C:\\game\\game.exe")?),
        "GetCommandLineW" => ret!(m.new_wstr("C:\\game\\game.exe")?),
        "GetEnvironmentStringsW" => ret!(m.alloc(8)?),
        "FreeEnvironmentStringsW" => ret!(1),
        "GetEnvironmentVariableW" => err(m, 203, 0),
        "SetEnvironmentVariableW" => ret!(1),
        "GetACP" | "GetOEMCP" => ret!(1252),
        "IsValidCodePage" => ret!(1),
        "GetCPInfo" => {
            m.write(b, &[0; 20])?;
            m.w32(b, if a as u32 == 65001 { 4 } else { 1 })?;
            m.write(b + 4, b"?")?;
            ret!(1)
        }
        "GetModuleFileNameW" => {
            let s = if a == 0 {
                "C:\\game\\game.exe"
            } else {
                "C:\\game\\GameAssembly.dll"
            };
            copy_wide(m, s, b, c)
        }
        "GetModuleHandleW" | "LoadLibraryExW" | "LoadLibraryW" => {
            let n = if a == 0 {
                String::new()
            } else {
                m.wstr(a)?.to_lowercase()
            };
            if a == 0 {
                ret!(0x1_4000_0000u64)
            } else if n.starts_with("kernel32") {
                ret!(0x7ffe_0000_0000u64)
            } else {
                err(m, 126, 0)
            }
        }
        "GetModuleHandleExW" => {
            let v = m.image.0;
            m.w64(c, if a & 4 != 0 { v } else { 0 })?;
            ret!(a & 4 != 0)
        }
        "FreeLibrary" => ret!(1),
        "GetProcAddress" => {
            let n = m.cstr(b)?;
            if matches!(
                n.as_str(),
                "FlsAlloc"
                    | "FlsFree"
                    | "FlsGetValue"
                    | "FlsSetValue"
                    | "InitializeCriticalSectionEx"
                    | "TryEnterCriticalSection"
                    | "TryAcquireSRWLockExclusive"
                    | "TryAcquireSRWLockShared"
                    | "InitOnceExecuteOnce"
                    | "InitOnceBeginInitialize"
                    | "InitOnceComplete"
                    | "WaitOnAddress"
                    | "WakeByAddressSingle"
                    | "WakeByAddressAll"
                    | "LCMapStringEx"
                    | "CompareStringEx"
                    | "CompareStringOrdinal"
                    | "GetLocaleInfoEx"
                    | "GetUserDefaultLocaleName"
                    | "GetSystemDefaultLocaleName"
                    | "IsValidLocaleName"
                    | "ResolveLocaleName"
                    | "LCIDToLocaleName"
                    | "LocaleNameToLCID"
                    | "GetSystemTimePreciseAsFileTime"
                    | "GetSystemTimeAsFileTime"
                    | "GetTickCount64"
                    | "SetThreadDescription"
            ) {
                ret!(m.stub(&n))
            } else {
                err(m, 127, 0)
            }
        }
        "GetVersionExW" => {
            m.w32(a + 4, 10)?;
            m.w32(a + 8, 0)?;
            m.w32(a + 12, 19045)?;
            m.w32(a + 16, 2)?;
            m.write(a + 20, &[0; 256])?;
            ret!(1)
        }
        "GetSystemInfo" | "GetNativeSystemInfo" => {
            m.write(a, &[0; 48])?;
            m.w32(a, 9)?;
            m.w32(a + 4, 4096)?;
            m.w64(a + 8, 0x10000)?;
            m.w64(a + 16, 0x7ffe_ffff_ffff)?;
            m.w64(a + 24, 1)?;
            m.w32(a + 32, 1)?;
            m.w32(a + 36, 8664)?;
            m.w32(a + 40, 0x10000)?;
            ret!(0)
        }
        "GetComputerNameW" | "GetUserNameW" => {
            let n = m.r32(b)? as u64;
            let r = copy_wide(m, "player", a, n)?;
            m.w32(b, 7)?;
            let _ = r;
            ret!(1)
        }
        "GetCurrentDirectoryW" => copy_wide(m, "C:\\game", b, a),
        "GetTempPathW" => copy_wide(m, "C:\\game\\Temp\\", b, a),
        "GetProcessHeap" => ret!(0x10_0000),
        "HeapQueryInformation" => ret!(0),
        "HeapAlloc" => ret!(m.alloc(c)?),
        "GlobalAlloc" => ret!(m.alloc(b)?),
        "CoTaskMemAlloc" => ret!(m.alloc(a)?),
        "HeapFree" => {
            if c != 0 && !m.dealloc(c) {
                return bad(format!("HeapFree of unknown {c:#x}"));
            }
            ret!(1)
        }
        "GlobalFree" | "CoTaskMemFree" => {
            m.dealloc(a);
            ret!(0)
        }
        "HeapSize" => ret!(m.heap.get(&c).copied().unwrap_or(u64::MAX)),
        "HeapReAlloc" => {
            let n = m.heap.get(&c).copied().unwrap_or(0);
            let v = m.read(c, n.min(d) as usize)?;
            let at = m.alloc(d)?;
            m.write(at, &v)?;
            m.dealloc(c);
            ret!(at)
        }
        "VirtualAlloc" => {
            let kind = c as u32;
            if a != 0 && kind & 0x1000 != 0 {
                ret!(a & !0xfff)
            } else {
                ret!(m.region(b)?)
            }
        }
        "VirtualFree" => {
            if c & 0x8000 != 0 {
                m.release(a);
            }
            ret!(1)
        }
        "VirtualProtect" => {
            if d != 0 {
                m.w32(d, 4)?; // PAGE_READWRITE
            }
            ret!(1)
        }
        "VirtualQuery" => {
            let r = m
                .regions
                .range(..=a)
                .next_back()
                .map(|(s, n)| (*s, *n))
                .filter(|(s, n)| a < s + n);
            let (img, isz) = m.image;
            let page = a & !0xfff;
            let (base, size, state, prot, ty) = if let Some((s, n)) = r {
                (s, s + n - page, 0x1000, 4, 0x20000)
            } else if a >= img && a < img + isz {
                (img, img + isz - page, 0x1000, 4, 0x100_0000)
            } else {
                (0, 0x10000, 0x10000, 1, 0)
            };
            m.write(b, &[0; 48])?;
            m.w64(b, page)?;
            m.w64(b + 8, base)?;
            m.w32(b + 16, prot)?;
            m.w64(b + 24, size)?;
            m.w32(b + 32, state)?;
            m.w32(b + 36, prot)?;
            m.w32(b + 40, ty)?;
            ret!(48)
        }
        "TlsAlloc" | "FlsAlloc" => {
            m.tls.push(Some(()));
            ret!(m.tls.len() - 1)
        }
        "TlsFree" | "FlsFree" => ret!(1),
        "TlsGetValue" | "FlsGetValue" => {
            let t = m.threads[me].teb;
            let v = m.r64(t + 0x1480 + 8 * (a & 0xff))?;
            m.threads[me].error = 0;
            ret!(v)
        }
        "TlsSetValue" | "FlsSetValue" => {
            let t = m.threads[me].teb;
            m.w64(t + 0x1480 + 8 * (a & 0xff), b)?;
            ret!(1)
        }
        // Text.
        "MultiByteToWideChar" => {
            let at = c;
            let len = d as i32;
            let mut v = if len < 0 {
                let mut s = m.cstr_bytes(at)?;
                s.push(0);
                s
            } else {
                m.read(at, len as usize)?
            };
            let w: Vec<u16> = if a as u32 == 65001 {
                String::from_utf8_lossy(&v).encode_utf16().collect()
            } else {
                v.drain(..).map(u16::from).collect()
            };
            let (out, cap) = (m.arg(4)?, m.arg(5)? & 0xffff_ffff);
            if cap == 0 {
                return ret!(w.len());
            }
            if cap < w.len() as u64 {
                return err(m, 122, 0);
            }
            let b: Vec<u8> = w.iter().flat_map(|c| c.to_le_bytes()).collect();
            m.write(out, &b)?;
            ret!(w.len())
        }
        "WideCharToMultiByte" => {
            let len = d as i32;
            let mut w = vec![];
            if len < 0 {
                let mut p = c;
                loop {
                    let x = m.r16(p)?;
                    w.push(x);
                    if x == 0 {
                        break;
                    }
                    p += 2;
                }
            } else {
                for i in 0..len as u64 {
                    w.push(m.r16(c + 2 * i)?);
                }
            }
            let v: Vec<u8> = if a as u32 == 65001 {
                String::from_utf16_lossy(&w).into_bytes()
            } else {
                w.iter()
                    .map(|&x| if x < 256 { x as u8 } else { b'?' })
                    .collect()
            };
            let (out, cap) = (m.arg(4)?, m.arg(5)? & 0xffff_ffff);
            if cap == 0 {
                return ret!(v.len());
            }
            if cap < v.len() as u64 {
                return err(m, 122, 0);
            }
            m.write(out, &v)?;
            ret!(v.len())
        }
        "GetStringTypeW" => {
            for i in 0..c & 0xffff_ffff {
                let ch = m.r16(b + 2 * i)?;
                let k = char::from_u32(ch as u32).unwrap_or('\0');
                let mut t = 0u16;
                if k.is_uppercase() {
                    t |= 1
                }
                if k.is_lowercase() {
                    t |= 2
                }
                if k.is_ascii_digit() {
                    t |= 4
                }
                if k.is_whitespace() {
                    t |= 8
                }
                if k.is_ascii_punctuation() {
                    t |= 16
                }
                if k.is_control() {
                    t |= 32
                }
                if k == ' ' || k == '\t' {
                    t |= 64
                }
                if k.is_ascii_hexdigit() {
                    t |= 128
                }
                if k.is_alphabetic() {
                    t |= 256
                }
                m.write(d + 2 * i, &t.to_le_bytes())?;
            }
            ret!(1)
        }
        "LCMapStringEx" | "LCMapStringW" => {
            let mut w = vec![];
            let len = d as i32;
            if len < 0 {
                return bad("LCMapString of a terminated string");
            }
            for i in 0..len as u64 {
                w.push(m.r16(c + 2 * i)?);
            }
            let map = |x: u16| {
                let k = char::from_u32(x as u32).unwrap_or('\0');
                let r = if b & 0x200 != 0 {
                    k.to_uppercase().next()
                } else if b & 0x100 != 0 {
                    k.to_lowercase().next()
                } else {
                    Some(k)
                };
                r.filter(|r| (*r as u32) < 0x10000 && k != '\0')
                    .map_or(x, |r| r as u16)
            };
            let (out, cap) = (m.arg(4)?, m.arg(5)? & 0xffff_ffff);
            if cap == 0 {
                return ret!(w.len());
            }
            let v: Vec<u8> = w.into_iter().map(map).flat_map(u16::to_le_bytes).collect();
            m.write(out, &v)?;
            ret!(v.len() / 2)
        }
        "GetUserDefaultLCID" | "GetThreadLocale" => ret!(0x409),
        // Locks, waits and threads.
        "InitializeCriticalSection"
        | "InitializeCriticalSectionAndSpinCount"
        | "InitializeCriticalSectionEx"
        | "InitializeSRWLock"
        | "InitializeConditionVariable" => ret!(1),
        "DeleteCriticalSection" => {
            m.locks.remove(&a);
            ret!(0)
        }
        "EnterCriticalSection" => match m.locks.get_mut(&a) {
            None => {
                m.locks.insert(a, (me, 1));
                ret!(0)
            }
            Some((o, n)) if *o == me => {
                *n += 1;
                ret!(0)
            }
            _ => wait(m, Wait::Critical(a), u64::MAX),
        },
        "TryEnterCriticalSection" => match m.locks.get_mut(&a) {
            None => {
                m.locks.insert(a, (me, 1));
                ret!(1)
            }
            Some((o, n)) if *o == me => {
                *n += 1;
                ret!(1)
            }
            _ => ret!(0),
        },
        "LeaveCriticalSection" => {
            if let Some((_, n)) = m.locks.get_mut(&a) {
                *n -= 1;
                if *n == 0 {
                    m.locks.remove(&a);
                }
            }
            ret!(0)
        }
        "AcquireSRWLockExclusive" | "AcquireSRWLockShared" => {
            let w = Wait::Srw(a, name.ends_with("Shared"));
            match ready(m, me, &w)? {
                Some(_) => ret!(0),
                None => wait(m, w, u64::MAX),
            }
        }
        "TryAcquireSRWLockExclusive" | "TryAcquireSRWLockShared" => {
            let w = Wait::Srw(a, name.ends_with("Shared"));
            ret!(ready(m, me, &w)?.is_some())
        }
        "ReleaseSRWLockExclusive" => {
            m.srw.remove(&a);
            ret!(0)
        }
        "ReleaseSRWLockShared" => {
            if let Some(v) = m.srw.get_mut(&a) {
                *v -= 1;
            }
            ret!(0)
        }
        "InitOnceExecuteOnce" => {
            let state = m.r64(a)?;
            if state & 2 != 0 {
                if d != 0 {
                    m.w64(d, state & !3)?;
                }
                return ret!(1);
            }
            let ctx = if d != 0 { d } else { m.alloc(8)? };
            let ok = m.call(b, &[a, c, ctx])?;
            if ok != 0 {
                let val = m.r64(ctx)?;
                m.w64(a, (val & !3) | 2)?;
            }
            if d == 0 {
                m.dealloc(ctx);
            }
            ret!(ok != 0)
        }
        "InitOnceBeginInitialize" => {
            let state = m.r64(a)?;
            if state & 2 != 0 {
                m.w32(c, 0)?;
                if d != 0 {
                    m.w64(d, state & !3)?;
                }
                ret!(1)
            } else if b & 1 != 0 {
                // INIT_ONCE_CHECK_ONLY
                m.w32(c, 0)?;
                err(m, 0, 0)
            } else {
                m.w32(c, 1)?;
                ret!(1)
            }
        }
        "InitOnceComplete" => {
            if b & 4 == 0 {
                // Not INIT_ONCE_INIT_FAILED
                m.w64(a, (c & !3) | 2)?;
            }
            ret!(1)
        }
        "WaitOnAddress" => {
            let size = (c as usize).clamp(1, 8);
            let current = m.read(a, size)?;
            let undesired = m.read(b, size)?;
            if current != undesired {
                ret!(1)
            } else {
                wait(
                    m,
                    Wait::Address {
                        addr: a,
                        size,
                        undesired,
                    },
                    d,
                )
            }
        }
        "WakeByAddressSingle" | "WakeByAddressAll" => {
            let n = m
                .threads
                .iter()
                .filter(|t| matches!(&t.waiting, Some((Wait::Address { addr, .. }, _)) if *addr == a))
                .count() as u32;
            m.address_wakes.insert(
                a,
                if name.ends_with("All") {
                    n
                } else {
                    n.min(m.address_wakes.get(&a).copied().unwrap_or(0) + 1)
                },
            );
            ret!(0)
        }
        "SleepConditionVariableCS" => {
            m.locks.remove(&b);
            wait(m, Wait::Condition { var: a, cs: b }, c)
        }
        "WakeConditionVariable" | "WakeAllConditionVariable" => {
            let n = m
                .threads
                .iter()
                .filter(
                    |t| matches!(&t.waiting, Some((Wait::Condition { var, .. }, _)) if *var == a),
                )
                .count() as u32;
            m.signals.insert(
                a,
                if name.contains("All") {
                    n
                } else {
                    n.min(m.signals.get(&a).copied().unwrap_or(0) + 1)
                },
            );
            ret!(0)
        }
        "CreateEventW" => ret!(m.handle(Object::Event {
            manual: b as u32 != 0,
            set: c as u32 != 0
        })),
        "CreateMutexW" => ret!(m.handle(Object::Mutex {
            owner: (b as u32 != 0).then_some(me),
            count: (b as u32 != 0) as u32
        })),
        "CreateSemaphoreW" => ret!(m.handle(Object::Semaphore {
            count: b as i32 as i64,
            max: c as i32 as i64
        })),
        "SetEvent" | "ResetEvent" => {
            if let Some(Object::Event { set, .. }) = m.objects.get_mut(&a) {
                *set = name == "SetEvent";
            }
            ret!(1)
        }
        "ReleaseSemaphore" => {
            if let Some(Object::Semaphore { count, max }) = m.objects.get_mut(&a) {
                let old = *count;
                *count = (old + b as i32 as i64).min(*max);
                if c != 0 {
                    m.w32(c, old as u32)?;
                }
            }
            ret!(1)
        }
        "ReleaseMutex" => {
            if let Some(Object::Mutex { owner, count }) = m.objects.get_mut(&a) {
                *count -= 1;
                if *count == 0 {
                    *owner = None
                }
            }
            ret!(1)
        }
        "?Baselib_SystemSemaphore_Create@il2cpp_baselib@@YA?AUBaselib_SystemSemaphore_Handle@1@XZ" =>
        {
            ret!(m.handle(Object::Semaphore {
                count: 0,
                max: i64::MAX
            }))
        }
        "?Baselib_SystemSemaphore_CreateInplace@il2cpp_baselib@@YA?AUBaselib_SystemSemaphore_Handle@1@PEAX@Z" =>
        {
            ret!(m.handle(Object::Semaphore {
                count: 0,
                max: i64::MAX
            }))
        }
        "?Baselib_SystemSemaphore_TryAcquire@il2cpp_baselib@@YA_NUBaselib_SystemSemaphore_Handle@1@@Z" =>
        {
            let w = Wait::Semaphore(a);
            ret!(ready(m, me, &w)?.is_some())
        }
        "?Baselib_Thread_YieldExecution@il2cpp_baselib@@YAXXZ" => wait(m, Wait::Yield, 0),
        "?Baselib_SystemSemaphore_Acquire@il2cpp_baselib@@YAXUBaselib_SystemSemaphore_Handle@1@@Z" => {
            wait(m, Wait::Semaphore(a), u64::MAX)
        }
        "?Baselib_SystemSemaphore_Release@il2cpp_baselib@@YAXUBaselib_SystemSemaphore_Handle@1@I@Z" =>
        {
            if let Some(Object::Semaphore { count, .. }) = m.objects.get_mut(&a) {
                *count += b as u32 as i64;
            }
            ret!(0)
        }
        "?Baselib_SystemSemaphore_Free@il2cpp_baselib@@YAXUBaselib_SystemSemaphore_Handle@1@@Z"
        | "?Baselib_SystemSemaphore_FreeInplace@il2cpp_baselib@@YAXUBaselib_SystemSemaphore_Handle@1@@Z" =>
        {
            m.objects.remove(&a);
            ret!(0)
        }
        "WaitForSingleObjectEx" => wait(
            m,
            Wait::Handles {
                handles: vec![a],
                all: false,
            },
            b,
        ),
        "WaitForMultipleObjectsEx" => {
            let mut handles = vec![];
            for i in 0..a & 0xff {
                handles.push(m.r64(b + 8 * i)?);
            }
            wait(
                m,
                Wait::Handles {
                    handles,
                    all: c as u32 != 0,
                },
                d,
            )
        }
        "Sleep" | "SleepEx" => {
            if a as u32 == 0 {
                wait(m, Wait::Yield, 0)
            } else {
                wait(
                    m,
                    Wait::Handles {
                        handles: vec![],
                        all: false,
                    },
                    a,
                )
            }
        }
        "SwitchToThread" => wait(m, Wait::Yield, 0),
        "CreateThread" => {
            let flags = m.arg(4)? as u32;
            let out = m.arg(5)?;
            let id = m.spawn(c, d, b, flags & 4 != 0)?;
            if out != 0 {
                m.w32(out, 0x1000 + 4 * id as u32)?;
            }
            ret!(m.threads[id].handle)
        }
        "ResumeThread" => {
            if let Some(Object::Thread(t)) = m.objects.get(&a) {
                let t = *t;
                m.threads[t].suspended = false;
            }
            ret!(1)
        }
        "SuspendThread" => match m.objects.get(&a) {
            Some(Object::Thread(t)) => {
                let t = *t;
                if t == me {
                    return bad("guest thread suspends itself");
                }
                ret!(std::mem::replace(&mut m.threads[t].suspended, true))
            }
            _ => err(m, 6, 0xffff_ffffu32 as u64),
        },
        "GetThreadContext" => {
            let Some(Object::Thread(t)) = m.objects.get(&a) else {
                return err(m, 6, 0);
            };
            let t = *t;
            let mine = m.vm.cpu.regs.clone();
            if t != me {
                m.vm.cpu.regs = m.threads[t].regs.clone();
            }
            let x = unwind::Context::capture(m);
            m.vm.cpu.regs = mine;
            x.store(m, b)?;
            ret!(1)
        }
        "SetThreadPriority" => ret!(1),
        "GetThreadPriority" => ret!(0),
        "GetExitCodeThread" => {
            let v = match m.objects.get(&a) {
                Some(Object::Thread(t)) => m.threads[*t].done.unwrap_or(259),
                _ => 259,
            };
            m.w32(b, v as u32)?;
            ret!(1)
        }
        "DuplicateHandle" => {
            let h = if b == u64::MAX - 1 {
                m.threads[me].handle
            } else {
                b
            };
            m.w64(d, h)?;
            ret!(1)
        }
        "CloseHandle" | "FindClose" => {
            if !matches!(m.objects.get(&a), Some(Object::Thread(_))) {
                m.objects.remove(&a);
            }
            ret!(1)
        }
        "CoInitializeEx" | "CoUninitialize" => ret!(0),
        "CoGetContextToken" => {
            // An IUnknown standing for the apartment; it lives as long as the guest.
            let table = m.alloc(40)?;
            for (i, f) in [
                "IUnknown::QueryInterface",
                "IUnknown::AddRef",
                "IUnknown::Release",
                "IComThreadingInfo::GetCurrentApartmentType",
                "IComThreadingInfo::GetCurrentThreadType",
            ]
            .iter()
            .enumerate()
            {
                let s = m.stub(f);
                m.w64(table + 8 * i as u64, s)?;
            }
            let o = m.alloc(8)?;
            m.w64(o, table)?;
            m.w64(a, o)?;
            ret!(0)
        }
        "IUnknown::QueryInterface" => {
            m.w64(c, a)?;
            ret!(0)
        }
        "IComThreadingInfo::GetCurrentApartmentType" => {
            m.w32(b, 1)?;
            ret!(0)
        }
        "IComThreadingInfo::GetCurrentThreadType" => {
            m.w32(b, 0)?;
            ret!(0)
        }
        "IUnknown::AddRef" | "IUnknown::Release" => ret!(1),
        "CoCreateFreeThreadedMarshaler" => ret!(0x8000_4001u32),
        "ws2_32.dll#115" => {
            m.write(b, &[0; 408])?;
            m.write(b, &[2, 2, 2, 2])?;
            ret!(0)
        }
        "ws2_32.dll#116" => ret!(0),
        // Files, read only.
        "CreateFileW" => {
            if b & 0x4000_0000 != 0 {
                return err(m, 5, u64::MAX);
            }
            let p = m.wstr(a)?;
            match local(&p).and_then(|p| m.files.read(&p)) {
                Some(data) => {
                    m.threads[me].error = 0;
                    ret!(m.handle(Object::File { data, pos: 0 }))
                }
                None => err(m, 2, u64::MAX),
            }
        }
        "CreateFileA" => {
            if b & 0x4000_0000 != 0 {
                return err(m, 5, u64::MAX);
            }
            let p = m.cstr(a)?;
            match local(&p).and_then(|p| m.files.read(&p)) {
                Some(data) => {
                    m.threads[me].error = 0;
                    ret!(m.handle(Object::File { data, pos: 0 }))
                }
                None => err(m, 2, u64::MAX),
            }
        }
        "GetFileAttributesW" | "GetFileAttributesA" => {
            let p = if name.ends_with('W') {
                m.wstr(a)?
            } else {
                m.cstr(a)?
            };
            let Some(s) = local(&p).and_then(|p| m.files.stat(&p)) else {
                return err(m, 2, 0xffff_ffffu32 as u64);
            };
            ret!(match s {
                Stat::Directory => 0x10,
                Stat::File(_) => 0x80,
            })
        }
        "GetFileSizeEx" => match m.objects.get(&a) {
            Some(Object::File { data, .. }) => {
                let n = data.len() as u64;
                m.w64(b, n)?;
                ret!(1)
            }
            _ => err(m, 6, 0),
        },
        "GetFileInformationByHandleEx" => {
            let Some(Object::File { data, .. }) = m.objects.get(&a) else {
                return err(m, 6, 0);
            };
            let n = data.len() as u64;
            if b as u32 != 1 {
                return bad(format!("GetFileInformationByHandleEx class {b}"));
            }
            m.write(c, &[0; 24])?;
            m.w64(c, (n + 4095) & !4095)?;
            m.w64(c + 8, n)?;
            m.w32(c + 16, 1)?;
            ret!(1)
        }
        "FlushFileBuffers" => ret!(1),
        "ReadFile" => {
            let Some(Object::File { data, pos, .. }) = m.objects.get_mut(&a) else {
                return err(m, 6, 0);
            };
            let s = (*pos as usize).min(data.len());
            let n = (c as u32 as usize).min(data.len() - s);
            let v = data[s..s + n].to_vec();
            *pos += n as u64;
            m.write(b, &v)?;
            if d != 0 {
                m.w32(d, n as u32)?;
            }
            ret!(1)
        }
        "WriteFile" | "WriteConsoleW" => {
            if !matches!(m.objects.get(&a), Some(Object::Std(_))) {
                return err(m, 5, 0);
            }
            let v = m.read(b, c as u32 as usize)?;
            eprint!("{}", String::from_utf8_lossy(&v));
            if d != 0 {
                m.w32(d, c as u32)?;
            }
            ret!(1)
        }
        "SetFilePointerEx" => {
            let Some(Object::File { data, pos, .. }) = m.objects.get_mut(&a) else {
                return err(m, 6, 0);
            };
            let from = match d as u32 {
                0 => 0,
                1 => *pos as i64,
                _ => data.len() as i64,
            };
            *pos = (from + b as i64).max(0) as u64;
            let v = *pos;
            if c != 0 {
                m.w64(c, v)?;
            }
            ret!(1)
        }
        "CreateFileMappingW" => match m.objects.get(&a) {
            Some(Object::File { data, .. }) => {
                let v = data.clone();
                ret!(m.handle(Object::Mapping(v)))
            }
            _ => err(m, 6, 0),
        },
        "MapViewOfFile" => {
            let Some(Object::Mapping(v)) = m.objects.get(&a) else {
                return err(m, 6, 0);
            };
            let v = v.clone();
            let off = ((c & 0xffff_ffff) << 32 | d & 0xffff_ffff) as usize;
            let n = m.arg(4)? as usize;
            let n = if n == 0 {
                v.len() - off
            } else {
                n.min(v.len() - off)
            };
            let at = m.region(n as u64)?;
            m.write(at, &v[off..off + n])?;
            ret!(at)
        }
        "UnmapViewOfFile" => ret!(m.release(a)),
        "GetFileAttributesExW" => {
            let p = m.wstr(a)?;
            let Some(s) = local(&p).and_then(|p| m.files.stat(&p)) else {
                return err(m, 2, 0);
            };
            let (kind, n) = match s {
                Stat::Directory => (0x10, 0),
                Stat::File(n) => (0x80, n),
            };
            m.write(c, &[0; 36])?;
            m.w32(c, kind)?;
            m.w32(c + 28, (n >> 32) as u32)?;
            m.w32(c + 32, n as u32)?;
            ret!(1)
        }
        "GetFullPathNameW" => {
            let p = m.wstr(a)?;
            let p = if p.contains(':') {
                p
            } else {
                format!("C:\\game\\{p}")
            };
            copy_wide(m, &p, c, b)
        }
        "IsValidLocale" | "IsValidLocaleName" => ret!(1),
        "EnumSystemLocalesW" => ret!(1),
        "GetUserDefaultLocaleName" | "GetSystemDefaultLocaleName" => {
            copy_wide(m, "en-US", a, b)?;
            ret!(6)
        }
        "ResolveLocaleName" => {
            copy_wide(m, "en-US", b, c)?;
            ret!(6)
        }
        "LCIDToLocaleName" => {
            copy_wide(m, "en-US", b, c)?;
            ret!(6)
        }
        "LocaleNameToLCID" => ret!(0x409),
        "GetLocaleInfoW" | "GetLocaleInfoEx" => {
            let k = b as u32;
            let Some(text) = locale(k & 0xffff) else {
                return bad(format!("{name} {k:#x}"));
            };
            if k & 0x2000_0000 != 0 {
                if d > 0 {
                    m.w32(c, text.parse().unwrap_or(0))?;
                }
                return ret!(2);
            }
            if d == 0 {
                return ret!(text.len() + 1);
            }
            copy_wide(m, text, c, d)?;
            ret!(text.len() + 1)
        }
        "CompareStringOrdinal" => {
            let ignore = m.arg(4)? as u32 != 0;
            let mut x = read_wchars(m, a, b as i32)?;
            let mut y = read_wchars(m, c, d as i32)?;
            if ignore {
                for v in x.iter_mut().chain(&mut y) {
                    *v = char::from_u32(*v as u32)
                        .and_then(|ch| ch.to_uppercase().next())
                        .filter(|ch| (*ch as u32) < 65536)
                        .map_or(*v, |ch| ch as u16);
                }
            }
            ret!(match x.cmp(&y) {
                std::cmp::Ordering::Less => 1,
                std::cmp::Ordering::Equal => 2,
                _ => 3,
            })
        }
        "CompareStringW" | "CompareStringEx" => {
            let (p, n) = (m.arg(4)?, m.arg(5)? as i32);
            let mut x = read_wchars(m, c, d as i32)?;
            let mut y = read_wchars(m, p, n)?;
            if b & 1 != 0 {
                for v in x.iter_mut().chain(&mut y) {
                    *v = char::from_u32(*v as u32)
                        .and_then(|c| c.to_uppercase().next())
                        .filter(|c| (*c as u32) < 65536)
                        .map_or(*v, |c| c as u16)
                }
            }
            ret!(match x.cmp(&y) {
                std::cmp::Ordering::Less => 1,
                std::cmp::Ordering::Equal => 2,
                _ => 3,
            })
        }
        "GetTimeZoneInformation" | "GetDynamicTimeZoneInformation" => {
            m.write(a, &[0; 172])?;
            ret!(0)
        }
        "CryptAcquireContextW" => {
            m.w64(a, 0x55)?;
            ret!(1)
        }
        "CryptReleaseContext" => ret!(1),
        "CryptGenRandom" => {
            use std::collections::hash_map::RandomState;
            use std::hash::BuildHasher;
            let len = b as u32 as usize;
            let mut v = Vec::with_capacity(len);
            let mut i = 0u64;
            while v.len() < len {
                let word = RandomState::new().hash_one(i).to_le_bytes();
                let take = (len - v.len()).min(8);
                v.extend_from_slice(&word[..take]);
                i += 1;
            }
            m.write(c, &v)?;
            ret!(1)
        }
        // Exceptions.
        "RaiseException" => {
            let n = (c as u32).min(15) as u64;
            let mut info = vec![];
            for i in 0..n {
                info.push(m.r64(d + 8 * i)?);
            }
            unwind::raise(m, a as u32, b as u32, &info)
        }
        "RtlUnwindEx" => unwind::unwind(m, a, b, c, d),
        "RtlUnwind" => unwind::unwind(m, a, b, c, d),
        "RtlPcToFileHeader" => {
            let (s, n) = m.image;
            let v = if a >= s && a < s + n { s } else { 0 };
            m.w64(b, v)?;
            ret!(v)
        }
        "RtlLookupFunctionEntry" => {
            let e = unwind::lookup(m, a)?;
            let s = m.image.0;
            m.w64(b, if e.is_some() { s } else { 0 })?;
            ret!(e.unwrap_or(0))
        }
        "RtlCaptureContext" => {
            let c = unwind::Context::caller(m)?;
            c.store(m, a)?;
            ret!(0)
        }
        "RtlVirtualUnwind" => {
            let ctx = m.arg(4)?;
            let (data, est) = (m.arg(5)?, m.arg(6)?);
            let mut x = unwind::Context::load(m, ctx)?;
            x.rip = c;
            let f = unwind::step(m, &mut x, a & 2 != 0)?;
            x.store(m, ctx)?;
            m.w64(est, f.establisher)?;
            let (h, p) = f.handler.unwrap_or((0, 0));
            if data != 0 {
                m.w64(data, p)?;
            }
            ret!(h)
        }
        "RtlCaptureStackBackTrace" => {
            let mut x = unwind::Context::caller(m)?;
            let mut n = 0;
            for i in 0..(a + b) & 0xffff {
                if x.rip >= STUBS {
                    break;
                }
                if i >= a {
                    m.w64(c + 8 * n, x.rip)?;
                    n += 1;
                }
                unwind::step(m, &mut x, false)?;
            }
            ret!(n)
        }
        "MessageBoxA" => {
            let (x, y) = (m.cstr(b)?, m.cstr(c)?);
            bad(format!("guest message box: {y}: {x}"))
        }
        "TerminateProcess" | "ExitProcess" => {
            bad(format!("guest ended the process\n{}", m.backtrace()))
        }
        _ => bad(format!(
            "{name}({a:#x}, {b:#x}, {c:#x}, {d:#x}) is not implemented\n{}",
            m.backtrace()
        )),
    }
}
fn copy_ansi(m: &mut Machine, s: &str, at: u64, cap: u64) -> Res<Out> {
    let mut b = s.as_bytes().to_vec();
    b.push(0);
    if cap < b.len() as u64 {
        return err(m, 122, b.len() as u64);
    }
    m.write(at, &b)?;
    Ok(Out::Ret(b.len() as u64 - 1))
}

fn read_wchars(m: &mut Machine, at: u64, n: i32) -> Res<Vec<u16>> {
    let mut v = vec![];
    let mut i = 0;
    loop {
        if n >= 0 && i >= n as u64 {
            break;
        }
        let x = m.r16(at + 2 * i)?;
        if n < 0 && x == 0 {
            break;
        }
        v.push(x);
        i += 1;
    }
    Ok(v)
}

fn civil_from_days(z: i64) -> (u16, u16, u16, u16) {
    let dow = ((z + 4).rem_euclid(7)) as u16;
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year as u16, m as u16, d as u16, dow)
}

impl Machine {
    pub fn cstr_bytes(&mut self, mut at: u64) -> Res<Vec<u8>> {
        let mut v = vec![];
        loop {
            let b = self.read(at, 1)?[0];
            if b == 0 {
                return Ok(v);
            }
            v.push(b);
            at += 1;
        }
    }
}
