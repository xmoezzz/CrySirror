// SPDX-License-Identifier: MPL-2.0
//! Standalone, stored HSP packs. Positions in both directory formats are
//! relative to the start of file data, not the start of the volume.
use super::*;
pub(super) static FORMATS: &[Legacy] = &[Legacy {
    id: "hsp/dpm",
    probe: Some(|s| Ok(magic(s, 0, b"DPMX")? || magic(s, 0, b"DPM2")?)),
    open,
}];

fn open(s: &dyn AssetReader, cx: &DecodeContext) -> Result<Vec<Row>> {
    let h = bytes(s, 0, 16, 16)?;
    let modern = &h[..4] == b"DPM2";
    ensure!(modern || &h[..4] == b"DPMX", "invalid HSP pack");
    let (start, count, strings, base) = if modern {
        (32, le32(&h, 4)?, le32(&h, 8)?, le32(&h, 12)?)
    } else {
        (16, le32(&h, 8)?, le32(&h, 4)?, le32(&h, 4)?)
    };
    limits(cx, count as usize)?;
    let (strings, base) = (u64::from(strings), u64::from(base));
    let end = start + 32 * u64::from(count);
    let size = length(s)?;
    ensure!(
        count > 0 && end <= strings && strings <= base && base <= size,
        "HSP pack directory bounds"
    );
    let table = index(s, cx, start, base - start)?;
    let names = &table[(strings - start) as usize..];
    let string = |id: u32| -> Result<String> {
        let raw = names.get(id as usize..).context("DPM2 name offset")?;
        let n = raw
            .iter()
            .take(4096)
            .position(|&x| x == 0)
            .context("unterminated DPM2 name")?;
        Ok(std::str::from_utf8(&raw[..n])?.to_owned())
    };
    let mut rows = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for row in table[..(end - start) as usize].chunks_exact(32) {
        cx.check_cancelled()?;
        let (path, off, len) = if modern {
            ensure!(le32(row, 28)? == 0, "unsupported protected DPM2 member");
            let file = string(le32(row, 4)?)?;
            let dir = le32(row, 24)?;
            let path = if dir == 0 {
                file
            } else {
                format!("{}/{}", string(dir)?.trim_end_matches(['/', '\\']), file)
            };
            (
                path,
                u64::from_le_bytes(row[16..24].try_into()?),
                u64::from_le_bytes(row[8..16].try_into()?),
            )
        } else {
            ensure!(le32(row, 20)? == 0, "unsupported protected DPMX member");
            (
                sjis(zstr(&row[..16]))?,
                u64::from(le32(row, 24)?),
                u64::from(le32(row, 28)?),
            )
        };
        let path = path.replace('\\', "/");
        ensure!(
            path.len() <= 4096
                && !path.contains(':')
                && path.split('/').all(|c| !matches!(c, "" | "." | ".."))
                && seen.insert(path.to_ascii_lowercase()),
            "invalid or duplicate HSP pack path"
        );
        ensure!(
            off <= size - base && len <= size - base - off,
            "HSP member outside volume"
        );
        rows.push(Row::raw(path, base + off, len));
    }
    Ok(rows)
}
