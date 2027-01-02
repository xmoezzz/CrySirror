// SPDX-License-Identifier: MPL-2.0
//! TyranoScript projects: `data/scenario/first.ks` with the engine in
//! `tyrano/plugins/kag/`, at the game directory or in the packaged
//! application folder (`resources/app`, `www`, `package.nw`). The release
//! is the profile whose tag set matches the shipped `kag.tag*.js`; the
//! engine's own `readme.txt` ("TyranoScript … Ver4.50") chooses between
//! equal matches and is used when no engine tags are recognizable; the
//! frame is `Config.tjs` `scWidth`/`scHeight`; the first scenario is
//! index.html's `#first_scenario_file` value, else first.ks.
use super::*;
use crate::source_path::SourceFile;
use crysirror_core::state::ClientId;
use crysirror_resource::{ArchiveFormat, AssetIo, DecodeContext};
use std::{io::Read, sync::Arc};

fn read_limited(path: SourcePath, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    SourceFile::open(path)?
        .take(limit)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// "VerX.YZ" from the engine's `readme.txt` (its opening names
/// TyranoScript; a game's own readme does not count).
fn engine_readme_version(bytes: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).to_ascii_lowercase();
    if !head.contains("tyranoscript") {
        return None;
    }
    let at = head.find("ver")? + 3;
    let v: String = head[at..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let (major, minor) = v.split_once('.')?;
    (major.parse::<u32>().is_ok_and(|m| (2..100).contains(&m)) && !minor.is_empty()).then_some(v)
}

pub(super) fn detect(dir: &SourcePath, names: &[String], name: &str) -> Result<Option<Plan>> {
    for prefix in ["", "resources/app", "www", "package.nw", "app", "public"] {
        let base = if prefix.is_empty() {
            dir.clone()
        } else {
            dir.join(prefix)
        };
        if !base.is_dir() {
            continue;
        }
        if base.join("data/scenario/first.ks").is_file() && base.join("tyrano/plugins/kag").is_dir()
        {
            return plan(
                name,
                prefix,
                Vec::new(),
                listing(&base.join("tyrano/plugins/kag"))?,
                |path, limit| {
                    let file = base.join(path);
                    file.is_file()
                        .then(|| read_limited(file, limit))
                        .transpose()
                },
            );
        }
    }
    let mut sources = Vec::new();
    if let Some(resources) = find(names, "resources").filter(|r| dir.join(r).is_dir()) {
        if let Some(file) = find(&listing(&dir.join(resources))?, "app.asar") {
            sources.push(format!("{resources}/{file}"));
        }
    }
    for file in ["package.nw", "app.nw"] {
        sources.extend(find(names, file).cloned());
    }
    sources.extend(with_ext(names, "exe").cloned());
    for source in sources {
        if !dir.join(&source).is_file() {
            continue;
        }
        let root = dir.canonicalize()?;
        let open = move |path: &str| -> Result<Arc<dyn crysirror_core::service::AssetReader>> {
            let file = root.join(path).canonicalize()?;
            ensure!(
                file.starts_with(&root),
                "Tyrano package escapes game directory"
            );
            Ok(SourceFile::open(file)?.into_reader())
        };
        let reader = open(&source)?;
        if source.to_ascii_lowercase().ends_with(".exe")
            && !crysirror_formats_arc::tyrano::has_zip_end(reader.as_ref())?
        {
            continue;
        }
        let mut cx = DecodeContext::new(ClientId(1));
        cx.source_name = Some(source.clone());
        cx.resolver = Some(Arc::new(open));
        let format = crysirror_formats_arc::tyrano::Package;
        let archive = format
            .open(reader, &cx)
            .with_context(|| format!("read {source}"))?;
        let files = archive.entries();
        for entry in files {
            let Some(root) = entry
                .path
                .to_ascii_lowercase()
                .strip_suffix("data/scenario/first.ks")
                .map(str::len)
            else {
                continue;
            };
            let prefix = &entry.path[..root];
            if !prefix.is_empty() && !prefix.ends_with('/') {
                continue;
            }
            let kag = format!("{prefix}tyrano/plugins/kag/").to_ascii_lowercase();
            let scripts: Vec<_> = files
                .iter()
                .filter_map(|e| {
                    e.path
                        .to_ascii_lowercase()
                        .strip_prefix(&kag)
                        .map(str::to_owned)
                })
                .collect();
            if scripts.is_empty() {
                continue;
            }
            let mount = ArchiveMount {
                source: source.clone(),
                target: String::new(),
                fallback: false,
                options: json!({"format":format.id()}),
            };
            let result = plan(
                name,
                prefix.trim_end_matches('/'),
                vec![mount],
                scripts,
                |path, limit| {
                    let wanted = format!("{prefix}{path}");
                    let Some(e) = files.iter().find(|e| e.path.eq_ignore_ascii_case(&wanted))
                    else {
                        return Ok(None);
                    };
                    let mut bytes = Vec::new();
                    AssetIo::new(archive.open(e.id, &cx)?)?
                        .take(limit)
                        .read_to_end(&mut bytes)?;
                    Ok(Some(bytes))
                },
            )?;
            if result.is_some() {
                return Ok(result);
            }
        }
    }
    Ok(None)
}

fn plan(
    name: &str,
    prefix: &str,
    mounts: Vec<ArchiveMount>,
    scripts: Vec<String>,
    read: impl Fn(&str, u64) -> Result<Option<Vec<u8>>>,
) -> Result<Option<Plan>> {
    let text = |path: &str| -> Result<Option<String>> {
        Ok(read(path, 8 << 20)?.map(|v| String::from_utf8_lossy(&v).into_owned()))
    };
    let mut tags = std::collections::BTreeSet::new();
    for f in scripts {
        if f.starts_with("kag.tag") && f.ends_with(".js") && !f.contains('/') {
            if let Some(js) = text(&format!("tyrano/plugins/kag/{f}"))? {
                tags.extend(crysirror_tyrano::profile::defined_tags(&js));
            }
        }
    }
    let profiles = crysirror_tyrano::profile::Profiles::builtin();
    let Some(matched) = profiles.match_tags(&tags) else {
        return Ok(None);
    };
    let version = read("readme.txt", 4096)
        .ok()
        .flatten()
        .as_deref()
        .and_then(engine_readme_version)
        .filter(|v| profiles.fits_as_well(v, &matched, &tags))
        .unwrap_or(matched);
    let cfg = text("data/system/Config.tjs")?
        .map(|v| crysirror_tyrano::parse_config(&v))
        .unwrap_or_default();
    let dim = |k: &str, d: u32| {
        cfg.get(k)
            .and_then(|v| v.trim().parse::<f32>().ok())
            .map_or(d, |v| v as u32)
    };
    let canvas = [dim("scWidth", 640), dim("scHeight", 480)];
    let mut first = "first.ks".to_owned();
    if let Some(raw) = text("index.html")? {
        // Commented-out markup does not count.
        let mut html = String::new();
        let mut rest = raw.as_str();
        while let Some(p) = rest.find("<!--") {
            html.push_str(&rest[..p]);
            rest = rest[p..].find("-->").map_or("", |e| &rest[p + e + 3..]);
        }
        html.push_str(rest);
        if let Some(at) = html.find("first_scenario_file") {
            let tag = &html[html[..at].rfind('<').unwrap_or(at)..];
            let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
            if let Some(v) = tag.find("value=") {
                let rest = tag[v + 6..].trim_start_matches(['"', '\'']);
                let val: String = rest
                    .chars()
                    .take_while(|c| *c != '"' && *c != '\'' && !c.is_whitespace())
                    .collect();
                if !val.is_empty() && !val.contains("://") {
                    first = val;
                }
            }
        }
    }
    let title = cfg
        .get("System.title")
        .cloned()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| name.to_owned());
    Ok(Some(Plan {
        engine: "tyranoscript",
        project: project(
            &title,
            canvas,
            crysirror_tyrano::ENGINE_ID,
            json!({"version": version, "root": prefix, "canvas": canvas, "first": first}),
        ),
        profiles: Default::default(),
        mounts,
        evidence: Vec::new(),
    }))
}

#[test]
fn nw_packages_keep_the_project_prefix() -> Result<()> {
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for path in [
        "Game/Data/scenario/FIRST.ks",
        "Game/Tyrano/plugins/kag/kag.tag.js",
    ] {
        zip.start_file(path, options)?;
        zip.write_all(b" ")?;
    }
    zip.start_file("Game/readme.txt", options)?;
    zip.write_all(b"TyranoScript Ver5.00")?;
    let payload = zip.finish()?.into_inner();
    for file in ["app.nw", "PACKAGE.NW", "game.exe"] {
        let dir = tempfile::tempdir()?;
        let mut data = Vec::new();
        if file.ends_with(".exe") {
            data.extend(b"MZstub");
        }
        data.extend_from_slice(&payload);
        std::fs::write(dir.path().join(file), data)?;
        let plan = detect(&SourcePath::local(dir.path()), &[file.into()], "test")?
            .context("missing Tyrano plan")?;
        assert_eq!(plan.project["clients"][0]["config"]["root"], "Game");
        assert_eq!(plan.project["clients"][0]["config"]["version"], "5.00");
        assert!(plan.profiles.is_empty());
        assert_eq!(plan.mounts[0].source, file);
        assert_eq!(plan.mounts[0].options["format"], "tyrano/package");
    }
    Ok(())
}

#[test]
fn shipped_tyrano_tags_override_an_outdated_readme() -> Result<()> {
    let profile = crysirror_tyrano::profile::Profiles::builtin().select("4.61")?;
    let tags = profile
        .tags
        .keys()
        .map(|name| format!("tyrano.plugin.kag.tag.{name} = {{}};"))
        .collect::<String>();
    let detected = plan("test", "", vec![], vec!["kag.tag.js".into()], |path, _| {
        Ok(match path {
            "readme.txt" => Some(b"TyranoScript Ver4.50".to_vec()),
            "tyrano/plugins/kag/kag.tag.js" => Some(tags.as_bytes().to_vec()),
            _ => None,
        })
    })?
    .context("missing Tyrano plan")?;
    assert_eq!(detected.project["clients"][0]["config"]["version"], "4.61");
    Ok(())
}
