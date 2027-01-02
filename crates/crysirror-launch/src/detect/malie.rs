//! Verified Ragnarok EXEC/CFI profile. Archives remain in place; keys are read
//! only from the selected caller-owned executable, never written to a sidecar.
use super::*;
use crysirror_core::{service::AssetReader, state::ClientId};
use crysirror_resource::{DecodeContext, MemoryKeyProvider};
use crysirror_translation::malie::{self as patches, PROFILE as OVERRIDE_PROFILE};
use std::{
    io::{Read, Seek, SeekFrom},
    sync::{Arc, Mutex},
};
struct Reader(Mutex<crate::source_path::SourceFile>);
impl AssetReader for Reader {
    fn len(&self) -> crysirror_core::Result<u64> {
        self.0
            .lock()
            .map_err(|_| crysirror_core::Error::Invalid("Malie source lock"))?
            .metadata()
            .map(|m| m.len())
            .map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
    fn read_at(&self, at: u64, out: &mut [u8]) -> crysirror_core::Result<usize> {
        let mut f = self
            .0
            .lock()
            .map_err(|_| crysirror_core::Error::Invalid("Malie source lock"))?;
        f.seek(SeekFrom::Start(at))
            .and_then(|_| f.read(out))
            .map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
}
fn reader(root: &SourcePath, name: &str) -> Result<Arc<dyn AssetReader>> {
    let path = root.join(name).canonicalize()?;
    ensure!(path.starts_with(root), "Malie source escapes selected game");
    Ok(Arc::new(Reader(Mutex::new(
        crate::source_path::SourceFile::open(path)?,
    ))))
}
fn override_mounts(root: &SourcePath, names: &[String]) -> Result<(Vec<ArchiveMount>, Value)> {
    let format = crysirror_formats_arc::legacy_archive(patches::FORMAT)
        .context("Malie LIBP shared format unavailable")?;
    let (files, profile) = patches::load(names, ClientId(1), format.as_ref(), |name| {
        if !root.join(name).metadata()?.is_file() {
            return Ok(None);
        }
        reader(root, name).map(Some)
    })?;
    let mounts = files.into_iter().map(|source| ArchiveMount {
        fallback: false,
        source,
        target: String::new(),
        options: json!({"format":patches::FORMAT,"profile":OVERRIDE_PROFILE}),
    }).collect();
    Ok((mounts, profile))
}
pub(super) fn detect(dir: &SourcePath, names: &[String], name: &str) -> Result<Option<Plan>> {
    let (Some(exe), Some(ini)) = (find(names, "malie.exe"), find(names, "malie.ini")) else {
        return Ok(None);
    };
    // Smaller releases have one `data.dat`.
    if find(names, "data1.dat").is_none() && find(names, "data.dat").is_none() {
        return Ok(None);
    }
    let root = dir.canonicalize()?;
    let bytes = crysirror_resource::read_all(reader(&root, exe)?.as_ref(), 16 * 1024 * 1024)?;
    let (encryption, material) = crysirror_malie::material::archive_key(&bytes)?;
    let mut cx = DecodeContext::new(ClientId(1));
    cx.limits.max_entries = 200_000;
    let keys = Arc::new(MemoryKeyProvider::default());
    keys.insert(ClientId(1), "malie-game", material)?;
    cx.keys = keys;
    let mut params = json!({"encryption":encryption,"key_id":"malie-game"});
    if encryption == "cfi" {
        params["data_alignment"] = json!(4096);
    }
    cx.parameters.insert("malie/libp".into(), params.clone());
    let bytes = crysirror_resource::read_all(reader(&root, ini)?.as_ref(), 1024 * 1024)?;
    let text = encoding_rs::SHIFT_JIS.decode(&bytes).0.into_owned();
    let mut section = String::new();
    let mut settings = std::collections::BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_ascii_lowercase();
        } else if section == "system" {
            if let Some((k, v)) = line.split_once('=') {
                settings.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
    }
    let size = [
        settings
            .get("screenwidth")
            .context("Malie ScreenWidth")?
            .parse::<u32>()?,
        settings
            .get("screenheight")
            .context("Malie ScreenHeight")?
            .parse::<u32>()?,
    ];
    ensure!(
        size.iter().all(|v| (1..=8192).contains(v)),
        "Malie canvas budget"
    );
    let format = crysirror_formats_arc::legacy_archive("malie/libp")
        .context("Malie LIBP shared format unavailable")?;
    let mut archives: Vec<_> = names
        .iter()
        .filter(|s| s.starts_with("data") && s.ends_with(".dat"))
        .collect();
    archives.sort_by_key(|s| {
        s.trim_start_matches("data")
            .trim_end_matches(".dat")
            .parse::<u32>()
            .unwrap_or(u32::MAX)
    });
    let mut mounts = Vec::new();
    let mut verified = false;
    let mut font = None;
    for file in archives {
        let archive = format.open(reader(&root, file)?, &cx)?;
        for entry in archive.entries() {
            if entry.path.eq_ignore_ascii_case("data/system/exec.dat") {
                let bytes = crysirror_resource::read_all(
                    archive.open(entry.id, &cx)?.as_ref(),
                    64 * 1024 * 1024,
                )?;
                let program = crysirror_malie::program::Program::parse(&bytes)?;
                ensure!(
                    program.labels.contains_key("main"),
                    "Malie main label missing"
                );
                verified = true;
            }
            if entry.path.eq_ignore_ascii_case("data/font/telopminpro.otf") {
                font = Some(entry.path.clone());
            }
        }
        mounts.push(ArchiveMount {
            fallback: false,
            source: file.clone(),
            target: "".into(),
            options: json!({"format":"malie/libp","profile":"malie"}),
        });
    }
    ensure!(verified, "Malie EXEC startup resource missing");
    // Override packs mount after the base data archives: later VFS mounts
    // shadow earlier ones, so every `*-loc.pack` entry overrides `data*.dat`.
    let (overrides, override_profile) = override_mounts(&root, names)?;
    let mut profiles = std::collections::BTreeMap::from([(
        "malie".into(),
        json!({"parameters":{"malie/libp":params},"limits":{"max_entries":200_000}}),
    )]);
    if !overrides.is_empty() {
        profiles.insert(OVERRIDE_PROFILE.into(), override_profile);
        mounts.extend(overrides);
    }
    let mut project = project(
        name,
        size,
        "malie",
        json!({"executable":exe,"canvas":size,"font":"malie-default","title":settings.get("title")}),
    );
    if let Some(font) = font {
        project["clients"][0]["config"]["font_source"] = json!(font);
    }
    Ok(Some(Plan {
        engine: "Malie",
        project,
        profiles,
        mounts,
        evidence: Vec::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::{
        path::{Mount, VfsPath},
        service::FileSystem,
    };
    use crysirror_resource::ArchiveMount as ResourceArchiveMount;
    use crysirror_runtime::vfs::DiskVfs;

    const FILE_FLAG: u32 = 0x10000;
    const OFFSET_UNIT: usize = 1024;
    const DATA_ALIGNMENT: usize = 4096;

    enum Entry {
        Dir(std::collections::BTreeMap<String, Entry>),
        File(Vec<u8>),
    }

    fn record(name: &str, flags: u32, offset: u32, size: u32) -> [u8; 32] {
        let mut out = [0u8; 32];
        let raw = name.as_bytes();
        assert!(raw.len() < 20, "fixture name fits LIBP");
        out[..raw.len()].copy_from_slice(raw);
        out[20..24].copy_from_slice(&flags.to_le_bytes());
        out[24..28].copy_from_slice(&offset.to_le_bytes());
        out[28..32].copy_from_slice(&size.to_le_bytes());
        out
    }

    struct Layout {
        records: Vec<(String, u32, u32, u32)>,
        units: Vec<u32>,
        payload: Vec<u8>,
        cursor: usize,
    }

    impl Layout {
        fn place(&mut self, data: &[u8]) -> u32 {
            let unit = self.cursor.div_ceil(OFFSET_UNIT);
            let position = unit * OFFSET_UNIT;
            self.payload.resize(position, 0u8);
            self.payload.extend_from_slice(data);
            self.cursor = position + data.len();
            self.units.push(unit as u32);
            (self.units.len() - 1) as u32
        }

        fn fill(&mut self, index: usize, node: &std::collections::BTreeMap<String, Entry>) {
            let start = self.records.len();
            let mut subdirs = Vec::new();
            for (name, value) in node {
                match value {
                    Entry::Dir(child) => {
                        subdirs.push((self.records.len(), child));
                        self.records.push((name.clone(), 0, 0, 0));
                    }
                    Entry::File(data) => {
                        let unit = self.place(data);
                        self.records
                            .push((name.clone(), FILE_FLAG, unit, data.len() as u32));
                    }
                }
            }
            self.records[index].2 = start as u32;
            self.records[index].3 = (self.records.len() - start) as u32;
            for (child_index, child) in subdirs {
                self.fill(child_index, child);
            }
        }
    }

    /// Build an unencrypted LIBP archive in the same layout the localization
    /// writer emits for `*-loc.pack`.
    fn libp(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tree: std::collections::BTreeMap<String, Entry> = Default::default();
        for (path, data) in entries {
            let mut parts = path.split('/').peekable();
            let mut node = &mut tree;
            while let Some(part) = parts.next() {
                if parts.peek().is_none() {
                    node.insert(part.to_string(), Entry::File(data.to_vec()));
                    break;
                }
                let child = node
                    .entry(part.to_string())
                    .or_insert_with(|| Entry::Dir(Default::default()));
                node = match child {
                    Entry::Dir(inner) => inner,
                    Entry::File(_) => panic!("fixture path conflict"),
                };
            }
        }
        let mut layout = Layout {
            records: vec![(String::new(), 0, 0, 0)],
            units: Vec::new(),
            payload: Vec::new(),
            cursor: 0,
        };
        layout.fill(0, &tree);
        let mut table = Vec::new();
        for (name, flags, offset, size) in &layout.records {
            table.extend_from_slice(&record(name, *flags, *offset, *size));
        }
        for unit in &layout.units {
            table.extend_from_slice(&unit.to_le_bytes());
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"LIBP");
        out.extend_from_slice(&(layout.records.len() as u32).to_le_bytes());
        out.extend_from_slice(&(layout.units.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&table);
        out.resize(
            (out.len() + DATA_ALIGNMENT - 1) / DATA_ALIGNMENT * DATA_ALIGNMENT,
            0,
        );
        out.extend_from_slice(&layout.payload);
        out.resize((out.len() + 15) / 16 * 16, 0);
        out
    }

    fn write_file(root: &SourcePath, name: &str, bytes: &[u8]) {
        let dir = root.local_path().expect("local fixture root");
        std::fs::write(dir.join(name), bytes).unwrap();
    }

    #[test]
    fn valid_override_pack_registers_unencrypted_profile_and_mounts_after_base() {
        let temp = tempfile::tempdir().unwrap();
        let root = SourcePath::local(temp.path()).canonicalize().unwrap();
        write_file(
            &root,
            "alpha-loc.pack",
            &libp(&[("data/script/main.ms", b"override text")]),
        );
        write_file(
            &root,
            "beta-loc.pack",
            &libp(&[("data/script/other.ms", b"more override text")]),
        );
        std::fs::create_dir(
            root.local_path()
                .expect("local fixture root")
                .join("dir-loc.pack"),
        )
        .unwrap();
        let names: Vec<String> = [
            "data1.dat",
            "alpha-loc.pack",
            "beta-loc.pack",
            "dir-loc.pack",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();

        let (overrides, profile) = override_mounts(&root, &names).unwrap();
        assert_eq!(overrides.len(), 2);
        assert_eq!(overrides[0].source, "alpha-loc.pack");
        assert_eq!(overrides[1].source, "beta-loc.pack");
        for mount in &overrides {
            assert!(!mount.fallback);
            assert_eq!(mount.target, "");
            assert_eq!(mount.options["format"], "malie/libp");
            assert_eq!(mount.options["profile"], OVERRIDE_PROFILE);
        }
        assert_eq!(profile["parameters"]["malie/libp"]["data_alignment"], 4096);
        assert!(
            profile["parameters"]["malie/libp"]
                .get("encryption")
                .is_none()
        );
        assert!(profile["parameters"]["malie/libp"].get("key_id").is_none());
        assert_eq!(profile["limits"]["max_entries"], 200_000);
    }

    #[test]
    fn override_pack_shadows_base_archive_in_vfs_mount_order() {
        let temp = tempfile::tempdir().unwrap();
        let root = SourcePath::local(temp.path()).canonicalize().unwrap();
        write_file(
            &root,
            "data1.dat",
            &libp(&[
                ("data/script/main.ms", b"original text"),
                ("data/script/extra.ms", b"base only"),
            ]),
        );
        write_file(
            &root,
            "a-loc.pack",
            &libp(&[("data/script/main.ms", b"first")]),
        );
        write_file(
            &root,
            "z-loc.pack",
            &libp(&[("data/script/main.ms", b"translated")]),
        );
        let names = ["z-loc.pack".into(), "data1.dat".into(), "a-loc.pack".into()];
        let (overrides, profile) = override_mounts(&root, &names).unwrap();
        let format = crysirror_formats_arc::legacy_archive(patches::FORMAT).unwrap();
        let assets = tempfile::tempdir().unwrap();
        let writable = tempfile::tempdir().unwrap();
        let mut vfs = DiskVfs::new(assets.path(), writable.path()).unwrap();
        vfs.register(ClientId(1), "malie", "harness").unwrap();
        let path = VfsPath::new(Mount::Asset, "data/script/main.ms").unwrap();
        let sources =
            std::iter::once("data1.dat").chain(overrides.iter().map(|m| m.source.as_str()));
        let mut seen = Vec::new();
        for name in sources {
            let mut cx = DecodeContext::new(ClientId(1));
            cx.parameters.insert(
                patches::FORMAT.into(),
                profile["parameters"][patches::FORMAT].clone(),
            );
            let archive = format.open(reader(&root, name).unwrap(), &cx).unwrap();
            let mount = ResourceArchiveMount::new(archive, cx).unwrap();
            vfs.mount_provider(ClientId(1), "", Arc::new(mount))
                .unwrap();
            seen.push(vfs.read(ClientId(1), &path).unwrap());
        }
        assert_eq!(
            seen,
            [
                b"original text".to_vec(),
                b"first".to_vec(),
                b"translated".to_vec()
            ]
        );
        let extra = VfsPath::new(Mount::Asset, "data/script/extra.ms").unwrap();
        assert_eq!(vfs.read(ClientId(1), &extra).unwrap(), b"base only");
    }

    #[test]
    fn corrupt_override_packs_return_named_errors() {
        let temp = tempfile::tempdir().unwrap();
        let root = SourcePath::local(temp.path()).canonicalize().unwrap();
        let valid = libp(&[("data/script/main.ms", b"translated")]);

        write_file(&root, "magic-loc.pack", b"not a LIBP");
        let names: Vec<String> = vec!["magic-loc.pack".into()];
        let error = override_mounts(&root, &names).unwrap_err().to_string();
        assert!(
            error.contains("magic-loc.pack"),
            "error must name the override pack: {error}"
        );

        // Truncated index: valid signature but the directory table is cut off.
        write_file(&root, "trunc-loc.pack", &valid[..24]);
        let names: Vec<String> = vec!["trunc-loc.pack".into()];
        let error = override_mounts(&root, &names).unwrap_err().to_string();
        assert!(
            error.contains("trunc-loc.pack"),
            "error must name the truncated override pack: {error}"
        );

        // Valid container with an empty top directory exposes no entries.
        let empty = libp(&[]);
        write_file(&root, "empty-loc.pack", &empty);
        let names: Vec<String> = vec!["empty-loc.pack".into()];
        let error = override_mounts(&root, &names).unwrap_err().to_string();
        assert!(
            error.contains("empty-loc.pack"),
            "error must name the empty override pack: {error}"
        );
    }

    #[test]
    fn remote_override_opens_only_named_share_files() {
        let pack = libp(&[("data/script/main.ms", b"translated")]);
        let share = patch_share(&[("text-LOC.PACK", &pack)]);
        let (mounted, _) = override_mounts(&share, &listing(&share).unwrap()).unwrap();
        assert_eq!(mounted[0].source, "text-LOC.PACK");
        for name in [
            "missing-loc.pack",
            "../escaped-loc.pack",
            "dir/bad-loc.pack",
        ] {
            let err = override_mounts(&share, &[name.to_string()]).unwrap_err();
            assert!(err.to_string().contains(name), "{err}");
        }
    }
}
