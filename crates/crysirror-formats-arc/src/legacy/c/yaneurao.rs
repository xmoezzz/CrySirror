// SPDX-License-Identifier: MPL-2.0
//! Plain YanePack and SQDARC. See the crate README for layout references.
use super::*;

pub(super) fn dat(s: &dyn AssetReader, cx: &DecodeContext) -> Result<Vec<Row>> {
    let header = bytes(s, 0, 12, 12)?;
    let count = u64::from(le32(&header, 8)?);
    // Native volume lookup at 0x421bb0 chooses three record widths.
    let (name_len, stride) = match &header[..8] {
        b"yanepack" => (32, 40),
        b"yanepkEx" => (32, 44),
        b"yanepkDx" | b"PackDat3" => (256, 268),
        _ => anyhow::bail!("unrecognized YanePack header"),
    };
    ensure!(count != 0, "empty YanePack");
    limits(cx, count as usize)?;
    let size = count * stride as u64;
    let table = index(s, cx, 12, size)?;
    table
        .chunks_exact(stride)
        .map(|record| {
            cx.check_cancelled()?;
            let path = sjis(zstr(&record[..name_len]))?.replace('\\', "/");
            ensure!(!path.is_empty(), "empty YanePack path");
            let fields = &record[name_len..];
            let offset = u64::from(le32(fields, 0)?);
            let logical = u64::from(le32(fields, 4)?);
            let stored = if stride == 40 {
                logical
            } else {
                u64::from(le32(fields, 8)?)
            };
            ensure!(offset >= 12 + size, "YanePack member overlaps index");
            if logical == stored {
                return Ok(Row::raw(path, offset, stored));
            }
            let plan = if header.starts_with(b"PackDat3") {
                Plan::Unsupported("compressed PackDat3 member")
            } else {
                Plan::Lzss(serde_json::Value::Null)
            };
            Ok(Row::packed(path, offset, stored, logical, plan))
        })
        .collect()
}

pub(super) fn sda(s: &dyn AssetReader, cx: &DecodeContext) -> Result<Vec<Row>> {
    ensure!(magic(s, 0, b"SQDARC")?, "missing SQDARC signature");
    let groups = u32_at(s, 16)?;
    limits(cx, groups as usize)?;
    let mut budget = u64::from(groups) * 24;
    let dirs = index(s, cx, 20, budget)?;
    let mut rows = Vec::new();
    for group in dirs.chunks_exact(24) {
        cx.check_cancelled()?;
        let start = u64::from(le32(group, 0)?);
        let count = le32(group, 4)?;
        if count == 0 {
            continue;
        }
        ensure!(
            start >= 20 + dirs.len() as u64,
            "SQDARC table overlaps directory"
        );
        limits(
            cx,
            rows.len()
                .checked_add(count as usize)
                .context("SQDARC count overflow")?,
        )?;
        let size = u64::from(count) * 48;
        budget = budget.checked_add(size).context("SQDARC index overflow")?;
        ensure!(
            budget <= cx.limits.max_index_size,
            "SQDARC index byte limit"
        );
        let folder = sjis(zstr(&group[8..18]))?;
        let suffix = sjis(zstr(&group[18..22]))?;
        let suffix = suffix.trim_start_matches('.');
        ensure!(
            !suffix.contains(['/', '\\', ':']),
            "invalid SQDARC extension"
        );
        let files = index(s, cx, start, size)?;
        for file in files.chunks_exact(48) {
            let name = sjis(zstr(&file[..40]))?;
            ensure!(
                !name.is_empty()
                    && !name.contains(['/', '\\', ':'])
                    && !matches!(name.as_str(), "." | ".."),
                "invalid SQDARC filename"
            );
            let stem = name
                .rsplit_once('.')
                .map_or(name.as_str(), |(base, _)| base);
            let mut path = if folder.is_empty() {
                String::new()
            } else {
                format!("{folder}/")
            };
            path.push_str(stem);
            if !suffix.is_empty() {
                path.push('.');
                path.push_str(suffix);
            }
            rows.push(Row::raw(
                path,
                le32(file, 40)?.into(),
                le32(file, 44)?.into(),
            ));
        }
    }
    ensure!(!rows.is_empty(), "empty SQDARC");
    Ok(rows)
}
