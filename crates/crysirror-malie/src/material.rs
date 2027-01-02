// SPDX-License-Identifier: MPL-2.0
//! Original Ragnarok 4EE960 reads its caller-owned archive key at RVA3A60A4
//! and rotation operands at the four verified instruction RVAs below.
//! Read PE data only; no key bytes, EXE code or proprietary files are shipped.
use anyhow::{ensure, Result};
use crysirror_resource::pe::PeData;
/// The cipher name for the `malie/libp` format and its key material.
pub fn archive_key(executable: &[u8]) -> Result<(&'static str, Vec<u8>)> {
    let pe = PeData::parse(executable)?;
    if let Some(key) = camellia_key(&pe, executable) {
        return Ok(("camellia", key));
    }
    let expected = [
        0xf6, 0x88, 0x83, 0x99, 0x90, 0xc4, 0xb8, 0x38, 0xc0, 0x80, 0x55, 0x78, 0xd5, 0x2c, 0x67,
        0x21, 0x3a, 0x13, 0xaf, 0xa9, 0x4f, 0x68, 0x49, 0x1c, 0xfe, 0x03, 0xee, 0x3d, 0xb8, 0xa2,
        0x58, 0x92,
    ];
    ensure!(
        pe.sha256() == expected,
        "Malie executable profile is unknown; archive material must be audited for this build"
    );
    let mut material = pe.rva_slice(0x3a60a4, 32)?.to_vec();
    for rva in [0xee9bc, 0xee9f1, 0xeea28, 0xeea60] {
        material.extend_from_slice(pe.rva_slice(rva, 4)?);
    }
    Ok(("cfi", material))
}
/// Older programs give a static 16-byte key to the Camellia key schedule in
/// one small function that forwards its two arguments behind the key.
fn camellia_key(pe: &PeData, executable: &[u8]) -> Option<Vec<u8>> {
    // The code before the key address, between it and the call, and after the call.
    const SHAPES: [[&[u8]; 3]; 2] = [
        // mov eax,[esp+8]; mov ecx,[esp+4]; push KEY | push eax; push ecx; call | add esp,C; ret
        [&[0x8b, 0x44, 0x24, 8, 0x8b, 0x4c, 0x24, 4, 0x68], &[0x50, 0x51, 0xe8], &[0x83, 0xc4, 0x0c, 0xc3]],
        // push ebp; mov ebp,esp; push KEY | push [ebp+C]; push [ebp+8]; call | add esp,C; pop ebp; ret
        [&[0x55, 0x8b, 0xec, 0x68], &[0xff, 0x75, 0x0c, 0xff, 0x75, 8, 0xe8], &[0x83, 0xc4, 0x0c, 0x5d, 0xc3]],
    ];
    let pushed = |at: usize, [head, arguments, tail]: [&[u8]; 3]| {
        let (address, rest) = executable[at..].strip_prefix(head)?.split_first_chunk::<4>()?;
        let call = rest.strip_prefix(arguments)?;
        call.get(4..)?.starts_with(tail).then_some(u32::from_le_bytes(*address))
    };
    let keys: std::collections::BTreeSet<&[u8]> = (0..executable.len())
        .flat_map(|at| SHAPES.iter().filter_map(move |shape| pushed(at, *shape)))
        .filter_map(|address| pe.va_slice(address.into(), 16).ok())
        // The same frame around another call can push a table or zeros.
        .filter(|key| key.iter().collect::<std::collections::BTreeSet<_>>().len() >= 8)
        .collect();
    (keys.len() == 1).then(|| keys.into_iter().next().unwrap().to_vec())
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A PE file with one section: the key and then one function for each address.
    fn executable(key: &[u8; 16], pushed: &[u32]) -> Vec<u8> {
        let mut b = vec![0; 0x600];
        b[..2].copy_from_slice(b"MZ");
        b[0x3c] = 0x80;
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        b[0x86] = 1;
        b[0x94] = 224;
        let opt = 0x98;
        b[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
        for (at, value) in [(28, 0x400000u32), (32, 0x1000), (36, 0x200), (56, 0x2000), (60, 0x400), (92, 16)] {
            b[opt + at..opt + at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let row = opt + 224;
        b[row..row + 5].copy_from_slice(b".text");
        for (at, value) in [(8, 0x200u32), (12, 0x1000), (16, 0x200), (20, 0x400)] {
            b[row + at..row + at + 4].copy_from_slice(&value.to_le_bytes());
        }
        b[0x400..0x410].copy_from_slice(key);
        for (i, address) in pushed.iter().enumerate() {
            // The two forms of the function take turns.
            let (head, tail): (&[u8], &[u8]) = if i % 2 == 0 {
                (&[0x8b, 0x44, 0x24, 8, 0x8b, 0x4c, 0x24, 4, 0x68], &[0x50, 0x51, 0xe8, 0, 0, 0, 0, 0x83, 0xc4, 0x0c, 0xc3])
            } else {
                (&[0x55, 0x8b, 0xec, 0x68], &[0xff, 0x75, 0x0c, 0xff, 0x75, 8, 0xe8, 0, 0, 0, 0, 0x83, 0xc4, 0x0c, 0x5d, 0xc3])
            };
            b[0x420 + i * 32..][..24].copy_from_slice(&[head, &address.to_le_bytes(), tail].concat());
        }
        b
    }
    #[test]
    fn a_camellia_key_comes_from_the_program() {
        let key = *b"sixteen byte key";
        let found = archive_key(&executable(&key, &[0x40_1000])).unwrap();
        assert_eq!(found, ("camellia", key.to_vec()));
        // The other form, next to a function that pushes zeros.
        let found = archive_key(&executable(&key, &[0x40_1100, 0x40_1000])).unwrap();
        assert_eq!(found, ("camellia", key.to_vec()));
        // Two different keys: nobody can say which one the archives use.
        assert!(archive_key(&executable(&key, &[0x40_1000, 0x40_1001])).is_err());
        assert!(archive_key(&executable(&key, &[])).is_err());
    }
}
