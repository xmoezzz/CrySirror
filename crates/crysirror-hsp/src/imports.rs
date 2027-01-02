// SPDX-License-Identifier: MPL-2.0
//! Recognize specific statement signatures in the standard headers. FINFO
//! indices vary with the imports used by each program. No DLL is opened.
use super::*;
#[derive(Clone, Copy)]
pub(super) enum Binding {
    Obaq(i32),
    AppData,
}
const COMMANDS: [&str; 50] = [
    "qreset",
    "qterm",
    "qexec",
    "qdraw",
    "qview",
    "qsetreq",
    "qgetreq",
    "qborder",
    "qgravity",
    "qcnvaxis",
    "qgetaxis",
    "qaddpoly",
    "qdel",
    "qpos",
    "qgetpos",
    "qweight",
    "qgetweight",
    "qspeed",
    "qgetspeed",
    "qgroup",
    "qgetgroup",
    "qtype",
    "qgettype",
    "qstat",
    "qgetstat",
    "qcollision",
    "qgetcol",
    "qgetcol2",
    "qgetcol3",
    "qmat",
    "qmat2",
    "qmat3",
    "qgetmat",
    "qgetmat2",
    "qgetmat3",
    "quser",
    "quser2",
    "qgetuser",
    "qgetuser2",
    "qdamper",
    "qgetdamper",
    "qpush",
    "qblast",
    "qaddmodel",
    "qfind",
    "qnext",
    "qinertia",
    "qgetinertia",
    "qgetversion",
    "qinner",
];
fn word(bytes: &[u8], i: usize) -> usize {
    u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize
}
pub(crate) fn imports(
    libs: &[u8],
    functions: &[u8],
    params: &[u8],
    data: &[u8],
) -> BTreeMap<i32, Binding> {
    let string = |pos| -> Option<&[u8]> {
        let bytes = data.get(pos..)?;
        let len = bytes.iter().take(64).position(|&b| b == 0)?;
        Some(&bytes[..len])
    };
    let libs = libs.as_chunks::<16>().0;
    let params = params.as_chunks::<8>().0;
    functions
        .as_chunks::<28>()
        .0
        .iter()
        .enumerate()
        .filter_map(|(index, f)| {
            let lib = libs.get(u16::from_le_bytes([f[0], f[1]]) as usize)?;
            let library = string(word(lib, 4))?;
            if library.eq_ignore_ascii_case(b"kernel32")
                && word(lib, 0) == 1
                && i16::from_le_bytes([f[2], f[3]]) == -3
                && word(f, 8) == 3
                && word(f, 16) == 12
                && word(f, 20) & 2 != 0
                && string(word(f, 12))? == b"GetEnvironmentVariableA"
                && params
                    .get(word(f, 4)..)?
                    .get(..3)?
                    .iter()
                    .enumerate()
                    .all(|(i, field)| {
                        i16::from_le_bytes([field[0], field[1]]) == -14 && word(field, 4) == i * 4
                    })
            {
                return Some((index as i32, Binding::AppData));
            }
            if word(lib, 0) != 1
                || !library.eq_ignore_ascii_case(b"obaq.dll")
                || i16::from_le_bytes([f[2], f[3]]) != -5
                || word(f, 8) != 4
                || word(f, 20) & 2 == 0
            {
                return None;
            }
            let name = string(word(f, 12))?;
            let k = COMMANDS.iter().position(|s| s.as_bytes() == name)?;
            let types = match k {
                1 | 2 => [4, 4, 4, 4],
                3 => [-9, 4, 4, 4],
                _ => [-17, -19, -19, -19],
            };
            let fields = params.get(word(f, 4)..)?.get(..4)?;
            let mut offset = 0;
            for (field, ty) in fields.iter().zip(types) {
                let actual = i16::from_le_bytes([field[0], field[1]]);
                if (actual != ty && !(actual == 8 && ty == 4)) || word(field, 4) != offset {
                    return None;
                }
                offset += if actual == 8 { 8 } else { 4 };
            }
            (offset == word(f, 16)).then_some((index as i32, Binding::Obaq(k as i32)))
        })
        .collect()
}

impl Machine {
    /// Bind the output operand directly. No address is materialized, and
    /// environment values from the process never enter script storage.
    pub(super) fn app_data(
        &mut self,
        p: &Program,
        h: &mut command::Host,
        s: &mut &[Token],
    ) -> Result<()> {
        let [mut key, mut buffer, mut size]: [&[Token]; 3] = modules::args(s, false)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("invalid environment query"))?;
        let key = string(&self.tail_args(p, h, &mut key)?, 0)?;
        ensure!(
            key.eq_ignore_ascii_case("APPDATA"),
            "only client APPDATA is available"
        );
        ensure!(
            take(&mut buffer)?.is(13, 12) && expr::group(&mut buffer)?,
            "expected varptr output binding"
        );
        let slot = self.operand(p, h, &mut buffer)?;
        ensure!(
            take(&mut buffer)?.is(0, 41)
                && buffer.is_empty()
                && matches!(self.vars[slot.0].cells[slot.1], V::S(_)),
            "invalid APPDATA destination"
        );
        let capacity = arg(&self.tail_args(p, h, &mut size)?, 0, 0);
        let path = APPDATA;
        if capacity < path.len() as i32 {
            self.stat = path.len() as i32;
            return Ok(());
        }
        let mut bytes = self.block(slot, p.utf8)?;
        bytes
            .get_mut(..path.len())
            .context("short APPDATA destination")?
            .copy_from_slice(path);
        self.commit_block(slot, bytes, p.utf8)?;
        self.stat = (path.len() - 1) as i32;
        Ok(())
    }
}

// Function tokens live outside both guest storage and the window handle
// range. Validation is repeated on invocation, including after restoration.
const IMPORT_BASE: i32 = 0x72000000;
const APPDATA: &[u8] = b"game:/.\0";
impl Program {
    pub fn import_address(&self, index: i32) -> Result<i32> {
        ensure!(
            matches!(self.imports.get(&index), Some(Binding::AppData)),
            "unbound HSP procedure"
        );
        Ok(IMPORT_BASE + index)
    }
}
impl Machine {
    pub fn indirect(&mut self, p: &Program, id: usize, args: &[V]) -> Result<V> {
        ensure!(
            (2..=3).contains(&args.len()) && args[1].int() == 3,
            "unsupported callfunc argument layout"
        );
        let token = i32::try_from(args[0].wide())?;
        let index = token
            .checked_sub(IMPORT_BASE)
            .context("invalid import token")?;
        ensure!(p.import_address(index)? == token, "invalid procedure");
        let wide = p.status & 0x40000 != 0;
        let bytes = self.block((id, 0), p.utf8)?;
        let mut params = [0i64; 3];
        if wide {
            for (i, word) in bytes
                .get(..24)
                .context("short callfunc arguments")?
                .as_chunks::<8>()
                .0
                .iter()
                .enumerate()
            {
                params[i] = i64::from_le_bytes(*word);
            }
        } else {
            for (i, word) in bytes
                .get(..12)
                .context("short callfunc arguments")?
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
            {
                params[i] = u32::from_le_bytes(*word) as i64;
            }
        }
        let result_type = arg(args, 2, 4);
        ensure!(
            result_type == 4 || wide && result_type == 8,
            "unsupported APPDATA return type"
        );
        let [key, destination, capacity] = params;
        self.require_appdata(key)?;
        let size = APPDATA.len() as i32;
        let n = if capacity >= i64::from(size) {
            self.write_address(destination, APPDATA)?;
            size - 1
        } else {
            size
        };
        Ok(if result_type == 8 {
            V::Wide(n.into())
        } else {
            V::I(n)
        })
    }
}
