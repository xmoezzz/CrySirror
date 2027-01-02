// SPDX-License-Identifier: MPL-2.0
//! A single explicitly selected container needs no VM startup script. Only
//! installations with an unambiguous archive family get an automatic fallback.
use super::*;
use crate::source_path::SourcePath;
use crysirror_resource::FormatRegistry;
use crysirror_runtime::vfs::DiskVfs;

fn source(dir: &SourcePath, state: &Path, engine: &str) -> Result<Source> {
    let client = ClientId(1);
    let installation = if let Some(local) = dir.local_path() {
        let mut vfs = DiskVfs::new(local, state)?;
        vfs.register(client, "unpack", "archive")?;
        vfs.storage(client)?
    } else {
        dir.storage()?
    };
    let images = crysirror_runtime::assets::Assets::from_storage(installation.clone())?.decoders;
    Ok(Source {
        client,
        engine: engine.into(),
        providers: vec![],
        storage: installation.clone(),
        installation,
        images,
        config: Value::Null,
        warnings: vec![],
        unity: Default::default(),
    })
}

pub(super) fn registry() -> Result<FormatRegistry> {
    let mut formats = FormatRegistry::default();
    crysirror_formats_arc::register(&mut formats)?;
    formats.register(Arc::new(crysirror_artemis::pfs::Pf8))?;
    formats.register(Arc::new(LucaPak))?;
    Ok(formats)
}

/// Decode context that can open files beside the container.
pub(super) fn context(source: &Source, name: &str, cancel: &Cancellation) -> DecodeContext {
    let mut cx = DecodeContext::new(source.client).with_cancellation(cancel.clone());
    cx.source_name = Some(name.into());
    let root = source.installation.clone();
    cx.resolver = Some(Arc::new(move |path: &str| {
        Ok(root.open_read(&VfsPath::new(Mount::Asset, path)?)?)
    }));
    cx
}

pub(super) fn mount(
    source: &Source,
    formats: &FormatRegistry,
    name: &str,
    format: &str,
    cancel: &Cancellation,
) -> Result<Arc<dyn VfsProvider>> {
    canonical(name)?;
    let file = source.reader(name)?;
    if format == "kid/lnk" {
        return native::kid(name, file);
    }
    let cx = context(source, name, cancel);
    let (_, bank) = formats.open(file, Some(format), &cx)?;
    Ok(Arc::new(ArchiveMount::new(bank, cx)?))
}

pub(super) fn single(
    dir: &SourcePath,
    name: &str,
    format: &str,
    state: &Path,
    cancel: &Cancellation,
) -> Result<Catalog> {
    let id = match format.split('/').next().unwrap_or(format) {
        "kirikiri" => "krkr",
        "real-live" => "reallive",
        "purple-software" => "cmvs",
        other => other,
    };
    let mut s = source(dir, state, id)?;
    s.providers
        .push(mount(&s, &registry()?, name, format, cancel)?);
    s.index(cancel)
}

pub(super) fn fallback(
    dir: &SourcePath,
    entry: Option<&str>,
    state: &Path,
    cancel: &Cancellation,
    err: anyhow::Error,
) -> Result<Catalog> {
    if let Some(report) = err.downcast_ref::<crate::detect::RecognitionOnly>()
        && matches!(
            report.engine,
            "yaneurao" | "ikura" | "lightvn" | "bruns" | "marble" | "saisys" | "eagls" | "lcscript"
        )
    {
        return source(dir, state, report.engine)?.scan(cancel);
    }
    if let Some(name) = entry.filter(|p| extension(p) == "xp3") {
        return single(dir, name, "kirikiri/xp3", state, cancel)
            .with_context(|| format!("game detection: {err:#}"));
    }
    let mut s = source(dir, state, "propeller")?;
    let mut names = s.installation.list(Mount::Asset, "")?;
    names.sort_unstable();
    let propeller = ["Scenario.mpk", "System.mpk"]
        .iter()
        .all(|n| names.iter().any(|f| f.eq_ignore_ascii_case(n)));
    let (ext, format) = if propeller {
        ("mpk", "propeller/mpk")
    } else if entry.is_none() && names.iter().any(|n| extension(n) == "xp3") {
        // A folder of independent volumes may have no startup script.
        // Keep the launch error visible if none can be opened independently.
        s.engine = "krkr".into();
        ("xp3", "kirikiri/xp3")
    } else {
        return Err(err);
    };
    let formats = registry()?;
    let mut movies = Vec::new();
    for (index, name) in names
        .into_iter()
        .filter(|p| extension(p) == ext)
        .enumerate()
    {
        cancel.check()?;
        ensure!(index < 256, "too many {ext} volumes");
        if propeller {
            let mut head = [0; 4];
            if s.reader(&name)?.read_at(0, &mut head)? == 4 && head == [0, 0, 1, 0xba] {
                movies.push(name);
                continue;
            }
        }
        match mount(&s, &formats, &name, format, cancel) {
            Ok(p) => s.providers.push(p),
            Err(e) => s.warnings.push(format!("{name}: {e:#}")),
        }
    }
    if s.providers.is_empty() {
        return Err(err).context(s.warnings.join(", "));
    }
    if !movies.is_empty() {
        let root = s.installation.clone();
        s.providers.push(native::Members::provider(
            "loose-files",
            movies,
            move |path| Ok(root.open_read(&VfsPath::new(Mount::Asset, path)?)?),
        )?);
    }
    s.index(cancel)
}
