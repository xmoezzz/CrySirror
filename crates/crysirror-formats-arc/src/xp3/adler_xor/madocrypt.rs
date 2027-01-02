// MadoCrypt archive evidence follows xp3-brute PR #4 (docs/third-party/xp3-brute.txt).
use super::*;

/// Known first bytes of the files with an extension.
const HEADERS: &[(&str, &[&[u8]])] = &[
    ("tlg", &[b"TLG0.0\0sds\x1a", b"TLG5.0\0raw\x1a", b"TLG6.0\0raw\x1a", b"KBAD100\0"]),
    ("png", &[b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"]),
    // Version 0, first page, position 0.
    ("ogg", &[b"OggS\0\x02\0\0\0\0\0\0\0\0"]),
];
fn headers(path: &str) -> &'static [&'static [u8]] {
    let extension = path.rsplit_once('.').map_or("", |(_, extension)| extension);
    HEADERS
        .iter()
        .find(|(known, _)| extension.eq_ignore_ascii_case(known))
        .map_or(&[], |(_, headers)| headers)
}
const PERIODS: [usize; 2] = [31, 32];
const PROBE_BYTES: u64 = 256 * 1024 * 1024;

fn from_header(raw: &[u8], hash: u32, magic: &[u8]) -> Option<u32> {
    if raw.len() < magic.len() {
        return None;
    }
    let state = u32::from_le_bytes(std::array::from_fn(|i| raw[i] ^ magic[i]));
    if state >> 31 != state & 1 {
        return None;
    }
    let seed = (state ^ hash) & 0x7fff_ffff;
    let stream = key(seed ^ hash);
    magic
        .iter()
        .enumerate()
        .all(|(i, &b)| raw[i] ^ stream[i] == b)
        .then_some(seed)
}

fn infer(base: &ParsedArchive, ids: &BTreeSet<u32>, ctx: &DecodeContext) -> Result<Option<(u32, usize)>> {
    let mut votes = BTreeMap::new();
    let mut budget = PROBE_BYTES;
    // Each vote decodes a whole entry, so the smallest entries come first.
    let mut samples: Vec<_> = base
        .entries
        .iter()
        .filter(|e| {
            ids.contains(&e.id) && !headers(&e.path).is_empty() && e.size >= 8
        })
        .collect();
    samples.sort_unstable_by_key(|e| (e.size, e.id));
    for e in samples.into_iter().take(32) {
        ctx.check_cancelled()?;
        if e.size > budget {
            continue;
        }
        budget -= e.size;
        let Ok(raw) = base.open(e.id, ctx) else {
            continue;
        };
        let mut head = [0; 16];
        let n = e.size.min(head.len() as u64) as usize;
        if crysirror_resource::read_exact_at(raw.as_ref(), 0, &mut head[..n]).is_err() {
            continue;
        }
        let hash = base.xp3(e.id).context("missing XP3 Adler-32")?.adler32;
        for header in headers(&e.path) {
            if let Some(seed) = from_header(&head[..n], hash, header) {
                for period in PERIODS {
                    let key = repeated(key(seed ^ hash), period);
                    let Ok((plain, decoded)) = checksums(raw.as_ref(), e.size, &key, ctx) else {
                        break;
                    };
                    if plain != hash && decoded == hash {
                        *votes.entry((seed, period)).or_insert(0usize) += 1;
                    }
                }
                break;
            }
        }
        // Two entries that agree on one seed and period are enough. A tie, which
        // entries shorter than a period leave open, needs another entry.
        let mut passing = votes.iter().filter(|(_, count)| **count >= 2);
        if let (Some((found, _)), None) = (passing.next(), passing.next()) {
            return Ok(Some(*found));
        }
    }
    Ok(None)
}

fn validates(
    base: &ParsedArchive,
    ids: &BTreeSet<u32>,
    (seed, period): (u32, usize),
    ctx: &DecodeContext,
) -> Result<bool> {
    let mut sorted: Vec<_> = base
        .entries
        .iter()
        .filter(|e| ids.contains(&e.id) && e.size > 0)
        .collect();
    sorted.sort_unstable_by_key(|e| (e.size, e.id));
    let mut budget = PROBE_BYTES;
    let mut matches = 0;
    for e in sorted {
        if e.size > budget || matches == 3 {
            break;
        }
        budget -= e.size;
        let hash = base.xp3(e.id).context("missing XP3 Adler-32")?.adler32;
        let raw = base.open(e.id, ctx)?;
        let key = repeated(key(seed ^ hash), period);
        let (plain, decoded) = checksums(raw.as_ref(), e.size, &key, ctx)?;
        if plain == hash {
            continue;
        }
        if decoded != hash {
            return Ok(false);
        }
        matches += 1;
    }
    Ok(matches > 0)
}

fn recover(
    base: &ParsedArchive,
    protected: &BTreeSet<u32>,
    ctx: &DecodeContext,
) -> Result<Option<(u32, usize)>> {
    if let Some(found) = infer(base, protected, ctx)? {
        if validates(base, protected, found, ctx)? {
            return Ok(Some(found));
        }
    }
    for sibling in ["fgimage.xp3", "arc/fgimage.xp3"] {
        ctx.check_cancelled()?;
        if ctx.source_name.as_deref().is_some_and(|p| {
            p.rsplit('/')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(sibling))
        }) {
            continue;
        }
        let Ok(source) = ctx.open_sibling(sibling) else {
            continue;
        };
        let Ok(mut index) = parse_index(source, ctx) else {
            continue;
        };
        if index.hxv4.is_some() || !index.specials.is_empty() {
            continue;
        }
        let ids = take_protected(&mut index.archive);
        if let Some(found) = infer(&index.archive, &ids, ctx)? {
            if validates(&base, protected, found, ctx)? {
                return Ok(Some(found));
            }
        }
    }
    Ok(None)
}

pub(in crate::xp3) fn open_auto(
    mut base: ParsedArchive,
    ctx: &DecodeContext,
) -> Result<Box<dyn Archive>> {
    for (entry, plan) in base.entries.iter().zip(&base.plans) {
        if matches!(
            plan,
            EntryPlan::Segments {
                encrypted: true,
                ..
            }
        ) && ctx
            .pipeline(base.format, entry)
            .map_or(true, |pipeline| !pipeline.is_empty())
        {
            return Ok(Box::new(base));
        }
    }
    let protected = take_protected(&mut base);
    if !protected.is_empty() {
        // An inconclusive optional probe leaves the existing encrypted-entry
        // reader in charge, including its error on an unconfigured filter.
        let candidate = recover(&base, &protected, ctx);
        ctx.check_cancelled()?;
        if let Ok(Some((seed, period))) = candidate {
            return Ok(Box::new(AdlerArchive {
                base,
                protected,
                mado: Some((seed, period)),
                report: serde_json::json!({"family":"MadoCrypt","period":period}),
            }));
        }
        for id in protected {
            if let EntryPlan::Segments { encrypted, .. } = &mut base.plans[id as usize] {
                *encrypted = true;
            }
        }
    }
    Ok(Box::new(base))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xp3::cxdec::tests::xp3_archive;
    use crysirror_core::{service::MemoryAssetReader, state::ClientId};

    fn memory(bytes: Vec<u8>) -> Arc<dyn AssetReader> {
        Arc::new(MemoryAssetReader(bytes.into()))
    }
    fn file(
        name: &'static str,
        body: &[u8],
        seed: Option<u32>,
    ) -> (&'static str, Vec<u8>, u32, bool) {
        let mut bytes = body.to_vec();
        let mut adler = Adler::default();
        adler.update(body);
        let hash = adler.finish();
        if let Some(seed) = seed {
            apply(&key(seed ^ hash), 0, &mut bytes);
        }
        (name, bytes, hash, true)
    }

    #[test]
    fn companion_requires_independent_checksum_and_preserves_flagged_plaintext() {
        let seed = 0x1234567;
        let a = file("a.tlg", b"TLG6.0\0raw\x1a0123456789", Some(seed));
        let b = file(
            "b.tlg",
            b"KBAD100\0synthetic foreground definition",
            Some(seed),
        );
        let foreground = xp3_archive(&[a.clone(), b]);
        let plain = (0..2048).map(|n| (n * 17) as u8).collect::<Vec<_>>();
        let mut ctx = DecodeContext::new(ClientId(1));
        ctx.source_name = Some("data.xp3".into());
        ctx.resolver = Some(Arc::new(
            move |name: &str| -> Result<Arc<dyn AssetReader>> {
                ensure!(name == "arc/fgimage.xp3", "unexpected dependency");
                Ok(memory(foreground.clone()))
            },
        ));
        for (target_seed, accepted) in [(seed, true), (seed ^ 8, false)] {
            let target = xp3_archive(&[
                file("startup.tjs", &plain, Some(target_seed)),
                file("clear.bin", b"clear", None),
            ]);
            let archive = Xp3.open(memory(target), &ctx).unwrap();
            let reader = archive.open(0, &ctx);
            assert_eq!(reader.is_ok(), accepted);
            if let Ok(reader) = reader {
                let mut part = [0; 91];
                crysirror_resource::read_exact_at(reader.as_ref(), 127, &mut part).unwrap();
                assert_eq!(part.as_slice(), &plain[127..218]);
                assert_eq!(
                    read_all(archive.open(1, &ctx).unwrap().as_ref(), 5).unwrap(),
                    b"clear"
                );
            }
        }
        ctx.resolver = None;
        let single = Xp3.open(memory(xp3_archive(&[a])), &ctx).unwrap();
        assert!(single.open(0, &ctx).is_err());
    }

    /// An archive that has no TLG picture proves its seed with PNG pictures or
    /// Ogg sounds.
    #[test]
    fn png_and_ogg_headers_prove_a_seed_too() {
        let (seed, script) = (0x2abb_ccdd, b"Scripts.execStorage(\"system/Initialize.tjs\");");
        let picture = |n: u8| [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &[n; 40]].concat();
        let sound = |n: u8| [b"OggS\0\x02\0\0\0\0\0\0\0\0".as_slice(), &[n; 50]].concat();
        for bodies in [[picture(1), picture(2)], [sound(3), sound(4)], [picture(5), sound(6)]] {
            let name = |body: &[u8]| if body[0] == b'O' { "x.ogg" } else { "x.PNG" };
            let archive = xp3_archive(&[
                file("startup.tjs", script, Some(seed)),
                file(name(&bodies[0]), &bodies[0], Some(seed)),
                file(name(&bodies[1]), &bodies[1], Some(seed)),
            ]);
            let ctx = DecodeContext::new(ClientId(1));
            let archive = Xp3.open(memory(archive), &ctx).unwrap();
            let opened = archive.open(0, &ctx).unwrap();
            assert_eq!(read_all(opened.as_ref(), 100).unwrap(), script);
        }
    }

    struct Counted(Arc<dyn AssetReader>, std::sync::atomic::AtomicU64);
    impl AssetReader for Counted {
        fn len(&self) -> crysirror_core::Result<u64> {
            self.0.len()
        }
        fn read_at(&self, offset: u64, out: &mut [u8]) -> crysirror_core::Result<usize> {
            let n = self.0.read_at(offset, out)?;
            self.1.fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
            Ok(n)
        }
    }

    /// Opening an archive must not read its large pictures to find the seed.
    #[test]
    fn two_small_pictures_prove_a_seed_without_the_large_ones() {
        let seed = 0x2abb_ccdd;
        let body = |n: u8, size| [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &vec![n; size]].concat();
        let large = 1 << 20;
        let archive = xp3_archive(&[
            file("large.png", &body(1, large), Some(seed)),
            file("a.png", &body(2, 300), Some(seed)),
            file("b.png", &body(3, 300), Some(seed)),
            file("c.png", &body(4, 300), Some(seed)),
        ]);
        let ctx = DecodeContext::new(ClientId(1));
        let source = Arc::new(Counted(memory(archive), Default::default()));
        let archive = Xp3.open(source.clone(), &ctx).unwrap();
        assert!(source.1.load(std::sync::atomic::Ordering::Relaxed) < large as u64 / 2);
        let opened = archive.open(0, &ctx).unwrap();
        assert_eq!(read_all(opened.as_ref(), 2 << 20).unwrap(), body(1, large));
    }

    /// Short files cannot show the period: both periods have the same 31 bytes.
    #[test]
    fn the_checksums_choose_a_period_of_32_bytes() {
        let seed = 0x2abb_ccdd;
        let body = |n: u8| [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &[n; 300]].concat();
        for period in PERIODS {
            let protect = |name: &'static str, body: Vec<u8>| {
                let (name, mut bytes, hash, flag) = file(name, &body, None);
                apply(&repeated(key(seed ^ hash), period), 0, &mut bytes);
                (name, bytes, hash, flag)
            };
            let script = (0..500).map(|n| n as u8).collect::<Vec<_>>();
            let archive = xp3_archive(&[
                protect("startup.tjs", script.clone()),
                protect("a.png", body(1)),
                protect("b.png", body(2)),
            ]);
            let ctx = DecodeContext::new(ClientId(1));
            let archive = Xp3.open(memory(archive), &ctx).unwrap();
            assert_eq!(archive.entry_metadata(0)["adler_xor"]["period"], period);
            let opened = archive.open(0, &ctx).unwrap();
            assert_eq!(read_all(opened.as_ref(), 500).unwrap(), script);
        }
    }
}
