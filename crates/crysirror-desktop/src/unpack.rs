// SPDX-License-Identifier: MPL-2.0
//! Export the individual archive providers, before overlay precedence. A worker
//! owns the catalogue, decoder snapshot, output capability and cancellation.
use anyhow::{Context, Result, ensure};
use cap_std::fs::{Dir, OpenOptions};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::ClientStorage,
    state::ClientId,
    vfs::VfsProvider,
};
use crysirror_image::{DecoderRegistry, MAX_DECODED_BYTES};
use crysirror_resource::{ArchiveFormat, ArchiveMount, DecodeContext, luca_pak::LucaPak};
use crysirror_tasks::Cancellation;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

mod direct;
mod discovery;
mod native;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
pub(super) mod panel;
mod unity;

#[derive(clap::Args)]
pub(super) struct Options {
    /// Installed game folder, executable, or a single archive.
    game: PathBuf,
    /// Open a single archive with a registered format ID (for example kirikiri/xp3).
    #[arg(long)]
    archive_format: Option<String>,
    /// Create a new output directory. Defaults to GAME-unpacked beside the game.
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Show this engine's available archives and filters without exporting.
    #[arg(long)]
    list: bool,
    /// One source name from --list. Omit to extract every indexed archive.
    #[arg(long)]
    archive: Option<String>,
    /// all, images, audio, video, scripts, other, or an extension such as .cpb.
    #[arg(long, default_value = "all")]
    scope: String,
    /// Keep member bytes or convert images to PNG and preserve other types.
    #[arg(long, value_enum, default_value = "original")]
    format: Format,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
enum Format {
    Original,
    Png,
}

#[derive(Deserialize)]
struct Request {
    output: PathBuf,
    archive: Option<String>,
    scope: String,
    format: Format,
}

struct Source {
    client: ClientId,
    engine: String,
    providers: Vec<Arc<dyn VfsProvider>>,
    storage: Arc<dyn ClientStorage>,
    images: DecoderRegistry,
    config: Value,
    installation: Arc<dyn ClientStorage>,
    warnings: Vec<String>,
    unity: unity::Cache,
}

impl Source {
    fn snapshot(rt: &crysirror_runtime::Runtime) -> Result<Self> {
        let index = rt
            .project
            .clients
            .iter()
            .position(|c| c.name == "game")
            .or_else(|| (rt.project.clients.len() == 1).then_some(0))
            .context("Select a single game to unpack")?;
        let client = ClientId((index + 1) as u32);
        let c = &rt.project.clients[index];
        Ok(Self {
            client,
            engine: c.adapter.clone(),
            // Launch mounts expose bare Marble stems. Export reopens the
            // volumes to add the extension that belongs to each of them.
            providers: if c.adapter == "marble" {
                Vec::new()
            } else {
                rt.host.fs.archive_providers(client)
            },
            storage: rt.host.fs.storage(client)?,
            images: rt.assets.decoders.clone(),
            config: c.config.clone(),
            installation: rt.host.fs.installation(client)?,
            warnings: Vec::new(),
            unity: Default::default(),
        })
    }

    fn scan(mut self, cancel: &Cancellation) -> Result<Catalog> {
        self.discover(cancel)?;
        self.index(cancel)
    }
    fn index(mut self, cancel: &Cancellation) -> Result<Catalog> {
        let mut packs = Vec::new();
        let mut extensions = std::collections::BTreeSet::new();
        let mut bytes = 0usize;
        for provider in self.providers {
            cancel.check()?;
            let name = provider
                .container_source()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("archive-{}", packs.len() + 1));
            let point = if self.engine == "cyberworks" {
                self.storage.container_mount(&name)?.unwrap_or_default()
            } else {
                String::new()
            };
            let transient = provider.kind() == "unity-volume";
            let files = match provider.list() {
                Ok(files) => files,
                Err(e) if transient => {
                    cancel.check()?;
                    self.warnings.push(format!("{name}: {e}"));
                    continue;
                }
                Err(e) => return Err(e).with_context(|| format!("list {name}")),
            };
            let initial = bytes;
            let mut scopes = BTreeMap::new();
            for path in &files {
                cancel.check()?;
                bytes = bytes.saturating_add(path.len() + size_of::<String>());
                ensure!(
                    bytes <= 128 * 1024 * 1024,
                    "archive listing exceeds 128 MiB"
                );
                canonical(path)?;
                let ext = extension(path);
                let kind = member_category(&self.engine, &name, &point, path, &ext);
                *scopes.entry(kind.to_owned()).or_default() += 1;
                if !ext.is_empty()
                    && ext.len() <= 24
                    && ext.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                {
                    if extensions.len() < 256 || extensions.contains(&ext) {
                        extensions.insert(ext.clone());
                        *scopes.entry(format!(".{ext}")).or_default() += 1;
                    }
                }
            }
            if !files.is_empty() {
                let count = files.len();
                let files = if transient {
                    bytes = initial;
                    Vec::new()
                } else {
                    files
                };
                packs.push(Pack {
                    count,
                    name,
                    point,
                    provider,
                    files,
                    scopes,
                });
            }
        }
        ensure!(
            !packs.is_empty(),
            "{} has no exportable resources in this installation{}",
            self.engine,
            self.warnings
                .first()
                .map(|s| format!(" ({s})"))
                .unwrap_or_default()
        );
        Ok(Catalog {
            nanpa: self.config["title"] == "nanpa2",
            engine: self.engine,
            images: self.images,
            warnings: self.warnings,
            installation: self.installation,
            unity: self.unity,
            packs,
        })
    }
}

fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
fn member_category(engine: &str, pack: &str, point: &str, path: &str, ext: &str) -> &'static str {
    if engine == "lightvn"
        && ext == "txt"
        && path
            .split('/')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("Shaders"))
    {
        return "other";
    }
    category(engine, pack, point, ext)
}
fn category(engine: &str, pack: &str, point: &str, ext: &str) -> &'static str {
    // Cyberworks numbers different media with the same .dat extension.
    // Its detector classifies each index before mounting it.
    if engine == "cyberworks" {
        match point {
            "cyber-scripts" => return "scripts",
            "cyber-pictures" => return "images",
            "cyber-audio" => return "audio",
            "cyber-movies" => return "video",
            _ => {}
        }
    }
    match (engine, ext) {
        ("hsp", "ax") | ("yaneurao" | "yumemiru", "scd" | "html") => "scripts",
        ("yaneurao" | "yumemiru", "yga" | "epf") => "images",
        ("ikura", "isf") | ("bruns", "bso") | ("lcscript", "snx") | ("eagls", "dat") => "scripts",
        ("ikura", "gg0" | "gg1" | "gg2" | "gg3" | "ggd") | ("marble", "prs") | ("eagls", "gr") => {
            "images"
        }
        ("bruns", "um3") | ("marble", "way") => "audio",
        (
            "ai5win",
            "gp4" | "akb" | "gcc" | "gpr" | "mmo" | "g16" | "g24" | "g32" | "gpx" | "vsp" | "pms"
            | "gp8" | "g00",
        )
        | ("pasture", "tad")
        | ("rpg2k", "xyz")
        | ("unity" | "amanatsu", "texture2d") => "images",
        ("ai5win", "vsd") | ("flash", "swf") => "video",
        ("ai5win", _) if matches!(extension(pack).as_str(), "awd" | "awf") => "audio",
        ("siglus", "scn" | "ss")
        | ("cmvs", "ps2" | "ps3" | "psb")
        | ("softpal", "src")
        | ("avg32", "txt")
        | ("rfvp", "hcb")
        | ("system3", "adv")
        | ("system35", "sco")
        | ("system4", "ain")
        | ("unity" | "amanatsu", "textasset")
        | ("rgss", "rxdata" | "rvdata" | "rvdata2")
        | ("rmmv" | "vnm", "json")
        | ("rpg2k", "lmu" | "ldb" | "lmt")
        | ("wolf", "mps" | "common") => "scripts",
        ("unity" | "amanatsu", "audioclip") | ("siglus", "owp" | "nwa" | "ovk") => "audio",
        ("circus", "pcm") => "audio",
        ("cyberworks", "a0") | ("yuris-ys119", "dat") | ("cocos2d", "luac" | "jsc") => "scripts",
        ("cocos2d", _) if pack.eq_ignore_ascii_case("res/framework_precompiled.zip") => "scripts",
        ("yuris" | "yuris-yst", "yst" | "ybn") => "scripts",
        ("yuuki", "yne")
        | ("entisgls", "csx")
        | ("entisgds", "gde")
        | ("nscripter", "dat" | "nt2" | "nt3")
        | ("wolf", "dat") => "scripts",
        ("flash", "swfsound") => "audio",
        ("flash", "avm1" | "doabc") | ("propeller", "msc") => "scripts",
        ("flash", "swfvideo") | ("propeller", "mpk") => "video",
        // Stuff uses .ogv for Vorbis in its voice, music and effect banks.
        ("propeller", "ogv")
            if ["v.mpk", "m.mpk", "se.mpk", "system.mpk"]
                .iter()
                .any(|name| pack.eq_ignore_ascii_case(name)) =>
        {
            "audio"
        }
        ("propeller", "mgr") => "images",
        ("bgi", "_bp" | "_bs" | "bgi") => "scripts",
        ("luca", _)
            if pack
                .rsplit('/')
                .next()
                .is_some_and(|p| p.eq_ignore_ascii_case("script.pak")) =>
        {
            "scripts"
        }
        ("nexas", "bin") if pack.eq_ignore_ascii_case("Script.pac") => "scripts",
        ("leaf", "bnr" | "sdt" | "scc")
        | ("kid", "scr")
        | ("azsystem", "asb")
        | ("mages", "sc3" | "mes") => "scripts",
        ("luca", _) => {
            let filename = pack.rsplit('/').next().unwrap_or(pack).to_ascii_uppercase();
            match filename.as_str() {
                "MUSIC.PAK" | "SE.PAK" | "SYSSE.PAK" | "VOICE.PAK" | "SYSVOICE.PAK"
                | "VOICE0.PAK" | "VOICE2.PAK" => "audio",
                "BGMOVIE.PAK" => "video",
                "BGCG.PAK" | "CHARCG.PAK" | "EVENTCG.PAK" | "FACECG.PAK" | "GENCG.PAK"
                | "OTHCG.PAK" | "SYSCG.PAK" | "SYSCG2.PAK" => "images",
                _ => category("", pack, point, ext),
            }
        }
        ("kid", "waf") => "audio",
        ("kid", "cps" | "prt") | ("azsystem", "cpb") | ("nexas", "grp") => "images",
        (
            _,
            "png" | "bmp" | "jpg" | "jpeg" | "webp" | "tga" | "gif" | "dds" | "tlg" | "g00" | "hg2"
            | "hg3" | "qnt" | "pdt" | "pna" | "gpd" | "agf" | "gal" | "eri" | "cbg" | "crx" | "mng"
            | "psd" | "avif" | "wip" | "pgd" | "pvr" | "gim" | "cz" | "cz0" | "cz1" | "cz2" | "cz3"
            | "cz4",
        ) => "images",
        (
            _,
            "ogg" | "wav" | "mp3" | "flac" | "opus" | "aac" | "wma" | "m4a" | "hca" | "adx" | "at3"
            | "nwa" | "wa" | "koe" | "mid" | "midi" | "bgm" | "sli",
        ) => "audio",
        (
            _,
            "mp4" | "mkv" | "avi" | "webm" | "ogv" | "mpg" | "mpeg" | "wmv" | "usm" | "m2v" | "mov"
            | "thp",
        ) => "video",
        (
            _,
            "ks" | "tjs" | "txt" | "lua" | "nut" | "js" | "rpy" | "rpyc" | "spt" | "asd" | "asb"
            | "ybn" | "scn" | "ss" | "scr" | "mes" | "mjo" | "s",
        ) => "scripts",
        _ => "other",
    }
}
fn canonical(path: &str) -> Result<()> {
    ensure!(
        VfsPath::new(Mount::Asset, path)?.relative() == path,
        "noncanonical archive member"
    );
    Ok(())
}
struct Pack {
    point: String,
    name: String,
    provider: Arc<dyn VfsProvider>,
    files: Vec<String>,
    count: usize,
    scopes: BTreeMap<String, usize>,
}
struct Catalog {
    nanpa: bool,
    engine: String,
    images: DecoderRegistry,
    packs: Vec<Pack>,
    installation: Arc<dyn ClientStorage>,
    warnings: Vec<String>,
    unity: unity::Cache,
}
impl Catalog {
    fn summary(&self) -> Value {
        let archives = self
            .packs
            .iter()
            .map(|p| json!({"name":p.name,"count":p.count,"scopes":p.scopes}))
            .collect::<Vec<_>>();
        json!({"engine":self.engine,"archives":archives, "warnings":self.warnings})
    }
    fn export(
        &self,
        request: &Request,
        cancel: &Cancellation,
        mut progress: impl FnMut(usize, usize, &str),
    ) -> Result<Report> {
        struct Retire<'a>(&'a unity::Cache);
        impl Drop for Retire<'_> {
            fn drop(&mut self) {
                self.0.clear();
            }
        }
        let _retire = Retire(&self.unity);
        let scope = request.scope.to_ascii_lowercase();
        let selected = |pack: &Pack| {
            request
                .archive
                .as_ref()
                .is_none_or(|name| name == &pack.name)
        };
        let total: usize = self
            .packs
            .iter()
            .filter(|p| selected(p))
            .map(|p| {
                if scope == "all" {
                    p.count
                } else {
                    p.scopes.get(&scope).copied().unwrap_or_default()
                }
            })
            .sum();
        ensure!(
            total > 0,
            "no matching files; inspect the available archives and scopes first"
        );
        cancel.check()?;
        std::fs::create_dir(&request.output)
            .with_context(|| format!("create new output directory {}", request.output.display()))?;
        let root = Dir::open_ambient_dir(&request.output, cap_std::ambient_authority())?;
        let mut report = Report::default();
        let mut buffer = vec![0; 256 * 1024];
        for (index, pack) in self.packs.iter().enumerate() {
            if !selected(pack) {
                continue;
            }
            let leaf = pack.name.rsplit('/').next().unwrap_or("archive");
            let directory = format!("{:03}-{}", index + 1, leaf);
            canonical(&directory)?;
            if scope != "all" && !pack.scopes.contains_key(&scope) {
                continue;
            }
            let refreshed;
            let files = if pack.files.is_empty() {
                refreshed = pack.provider.list()?;
                ensure!(
                    refreshed.len() == pack.count,
                    "{} changed since scan",
                    pack.name
                );
                &refreshed
            } else {
                &pack.files
            };
            for path in files {
                cancel.check()?;
                let ext = extension(path);
                let kind = member_category(&self.engine, &pack.name, &pack.point, path, &ext);
                if scope != "all" && scope != kind && scope.strip_prefix('.') != Some(ext.as_str())
                {
                    continue;
                }
                progress(report.written + report.failed, total, path);
                let png = request.format == Format::Png && kind == "images" && ext != "png";
                let result = write_entry(
                    &self.engine,
                    &root,
                    &directory,
                    pack,
                    path,
                    png.then_some(self),
                    cancel,
                    &mut buffer,
                );
                match result {
                    Ok(()) => report.written += 1,
                    Err(err) => {
                        cancel.check()?;
                        report.failed += 1;
                        let reason = format!("{} / {path}: {err:#}", pack.name);
                        if report.first_error.is_none() {
                            report.first_error = Some(reason.clone())
                        }
                        log::warn!("{reason}");
                    }
                }
            }
        }
        progress(total, total, "");
        Ok(report)
    }
}

#[derive(Default, serde::Serialize)]
struct Report {
    written: usize,
    failed: usize,
    first_error: Option<String>,
}

fn write_entry(
    engine: &str,
    root: &Dir,
    folder: &str,
    pack: &Pack,
    path: &str,
    png: Option<&Catalog>,
    cancel: &Cancellation,
    buf: &mut [u8],
) -> Result<()> {
    canonical(path)?;
    cancel.check()?;
    let reader = crysirror_formats_arc::protected::open(
        engine,
        path,
        pack.provider.open(path)?,
        MAX_DECODED_BYTES as u64,
        &|| cancel.check(),
    )?;
    let output = if png.is_some() {
        format!("{folder}/{path}.png")
    } else if matches!(extension(path).as_str(), "mcdat" | "um3") {
        // These suffixes hide the media type.
        let mut head = [0; 16];
        let size = reader.len()?.min(16) as usize;
        crysirror_resource::read_exact_at(reader.as_ref(), 0, &mut head[..size])?;
        match crysirror_formats_arc::protected::media_extension(&head[..size]) {
            Some(ext) => format!("{folder}/{path}.{ext}"),
            None => format!("{folder}/{path}"),
        }
    } else {
        format!("{folder}/{path}")
    };
    let parent = Path::new(&output).parent().context("output directory")?;
    root.create_dir_all(parent)?;
    let mut file = root.open_with(&output, OpenOptions::new().write(true).create_new(true))?;
    let result = (|| -> Result<()> {
        if let Some(catalog) = png {
            let image = if matches!(catalog.engine.as_str(), "unity" | "amanatsu")
                && path.ends_with(".texture2d")
            {
                catalog
                    .unity
                    .texture(&catalog.installation, &pack.name, path)?
            } else {
                let bytes = crysirror_resource::io::read_all_checked(
                    reader.as_ref(),
                    MAX_DECODED_BYTES as u64,
                    &|| cancel.check(),
                )?;
                cancel.check()?;
                if catalog.engine == "luca" && bytes.starts_with(b"CZ") {
                    crysirror_image::luca_cz::CzImage::decode(&bytes)?.into_surface()?
                } else if catalog.engine == "kid"
                    && (bytes.starts_with(b"PRT\0") || bytes.starts_with(b"CPS\0"))
                {
                    let unpacked;
                    let data = if bytes.starts_with(b"CPS\0") {
                        unpacked = crysirror_kid::cps::unpack(&bytes)?;
                        &unpacked
                    } else {
                        &bytes
                    };
                    let pic = crysirror_kid::prt::decode(data)?;
                    crysirror_image::ImageSurface {
                        width: pic.width,
                        height: pic.height,
                        rgba: pic.rgba,
                    }
                } else if catalog.engine == "leaf" && extension(path) == "tga" {
                    // Leaf character sheets can omit the TGA pixel depth.
                    ensure!(
                        bytes.len() >= 18 && bytes.len() >= 18 + usize::from(bytes[0]),
                        "truncated TGA header"
                    );
                    let pic = crysirror_leaf::image::tga(&bytes)?;
                    crysirror_image::ImageSurface {
                        width: pic.width,
                        height: pic.height,
                        rgba: pic.rgba,
                    }
                } else if catalog.engine == "ai5win"
                    && let Some(kind) = crysirror_ai5win::formats::picture::Kind::of(path, &bytes)
                {
                    native::elf_picture(kind, &bytes, catalog.nanpa)?
                } else {
                    let source = |name: &str| pack.provider.read(name);
                    catalog
                        .images
                        .decode_with(path, &bytes, Some(&source), None, None)?
                }
            };
            cancel.check()?;
            let encoded = crysirror_image::encode_png(&image)?;
            cancel.check()?;
            file.write_all(&encoded)?;
        } else {
            let len = reader.len()?;
            let mut offset = 0;
            while offset < len {
                cancel.check()?;
                let n = (len - offset).min(buf.len() as u64) as usize;
                crysirror_resource::read_exact_at(reader.as_ref(), offset, &mut buf[..n])?;
                file.write_all(&buf[..n])?;
                offset += n as u64;
            }
        }
        file.flush()?;
        Ok(())
    })();
    drop(file);
    if result.is_err() {
        let _ = root.remove_file(&output);
    }
    result
}

pub(super) fn run(options: Options) -> Result<()> {
    thread::Builder::new()
        .name("crysirror-unpack".into())
        .spawn(move || worker(options))?
        .join()
        .map_err(|_| anyhow::anyhow!("unpack worker panicked"))?
}

fn worker(options: Options) -> Result<()> {
    let (dir, entry) = super::resolve_input(options.game)?;
    let state = tempfile::tempdir()?;
    let cancel = Cancellation::default();
    let mut catalog = if let Some(format) = options.archive_format.as_deref() {
        direct::single(
            &dir,
            entry
                .as_deref()
                .context("--archive-format requires a file")?,
            format,
            state.path(),
            &cancel,
        )?
    } else {
        match super::detect::detect_source_with_entry(&dir, entry.as_deref()) {
            Ok(plan) => {
                let mut project = serde_json::from_value(plan.project.clone())?;
                let rt = if let Some(local) = dir.local_path() {
                    super::integrated_roots::bind(&mut project, local, state.path(), None)?;
                    crysirror_runtime::Runtime::with_asset_root(
                        project,
                        local,
                        state.path(),
                        super::adapter_registry()?,
                    )?
                } else {
                    super::provider_runtime(&dir, project, state.path(), None)?
                };
                let mut core = crysirror_launch::core::prepare_resources(rt, &plan, || false)?;

                Source::snapshot(core.rt())?.scan(&cancel)?
            }
            Err(err) => direct::fallback(&dir, entry.as_deref(), state.path(), &cancel, err)?,
        }
    };
    let single = entry.as_deref().filter(|name| {
        options.archive_format.is_some() || matches!(extension(name).as_str(), "xp3" | "swf")
    });
    if let Some(name) = single {
        catalog.packs.retain(|p| p.name.eq_ignore_ascii_case(name));
        ensure!(
            !catalog.packs.is_empty(),
            "selected archive {name} was not indexed"
        );
    }
    if options.list {
        println!("{}", serde_json::to_string_pretty(&catalog.summary())?);
        return Ok(());
    }
    for warning in &catalog.warnings {
        eprintln!("Skipped: {warning}");
    }
    let output = match options.output {
        Some(dir) => dir,
        None => {
            let local = dir.local_path().context("network games require --output")?;
            let mut name = local
                .file_name()
                .context("specify --output")?
                .to_os_string();
            if let Some(entry) = single {
                name = entry.into();
            }
            name.push("-unpacked");
            local.with_file_name(name)
        }
    };
    let request = Request {
        output,
        archive: options.archive,
        scope: options.scope,
        format: options.format,
    };
    let mut last = std::time::Instant::now();
    let report = catalog.export(&request, &cancel, |done, total, path| {
        if last.elapsed().as_millis() > 500 {
            eprintln!("{done}/{total} {path}");
            last = std::time::Instant::now();
        }
    })?;
    println!("{}", json!({"output":request.output,"report":report}));
    ensure!(
        report.failed == 0,
        "{} files failed; {}",
        report.failed,
        report.first_error.unwrap_or_default()
    );
    ensure!(
        request.archive.is_some() || catalog.warnings.is_empty(),
        "{} sources skipped",
        catalog.warnings.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests;
