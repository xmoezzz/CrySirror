// SPDX-License-Identifier: MPL-2.0
//! Probe only the selected engine's native volumes and resource directories.
//! The installation view excludes archive overlays, so exported loose files
//! cannot accidentally resolve to a different copy in a patch.
use super::native::Members;
use super::*;
use crysirror_core::service::AssetReader;
use std::collections::BTreeSet;

pub(super) type Reader = Arc<dyn AssetReader>;
pub(super) type Provider = Arc<dyn VfsProvider>;

fn folders(engine: &str) -> &'static [&'static str] {
    match engine {
        "saisys" => &["grd", "cat", "midi", "wav", "scn"],
        "bruns" => &["scene", "voice", "music", "effect", "parts", "image"],
        "lightvn" => &[
            "data", "scripts", "images", "bgm", "voices", "movies", "sfx",
        ],
        "eagls" => &["cg", "wave", "script", "movie"],
        "marble" | "lcscript" => &[],
        "ikura" => &["cdda"],
        "yaneurao" => &["grp", "interface", "cfg", "snd"],
        "unity" | "amanatsu" => &[
            "abdata",
            "lib",
            "assetbundles",
            "streamingassets",
            "contents",
        ],
        "ai5win" => &["data", "arc", "voice", "bgm", "se", "movie", "mes", "bg"],
        "bgi" => &["data", "arc", "movie", "script"],
        "leaf" => &[
            "pak", "ic", "movie", "script", "ck-gal", "sdt", "bak", "char", "grp", "bgm", "se",
            "voice", "mov",
        ],
        "luca" => &["files"],
        "mages" => &["data", "movie"],
        "bishop" => &["data"],
        "cmvs" => &["data", "pack", "movie"],
        "rfvp" | "softpal" => &["data", "pack", "pac", "movie", "bgm", "voice", "se", "cg"],
        "system3" | "system35" | "system4" => &["gamedata", "data", "movie", "bgm"],
        "reallive" | "avg32" | "siglus" => &[
            "dat", "g00", "pdt", "grp", "gan", "koe", "mov", "movie", "wav", "bgm", "voice", "se",
            "sound", "seen", "anima", "anm", "data",
        ],
        "rmmv" => &["www", "data", "js", "img", "audio", "movies", "effects"],
        "rgss" => &["data", "graphics", "audio", "movies"],
        "rpg2k" => &[
            "backdrop",
            "battle",
            "battle2",
            "battlecharset",
            "battleweapon",
            "charset",
            "chipset",
            "faceset",
            "frame",
            "gameover",
            "monster",
            "movie",
            "music",
            "panorama",
            "picture",
            "sound",
            "system",
            "system2",
            "title",
        ],
        "cocos2d" => &[
            "res",
            "src",
            "assets",
            "resources",
            "script",
            "scripts",
            "frameworks",
        ],
        "tyrano" => &[
            "resources",
            "data",
            "tyrano",
            "www",
            "package.nw",
            "app",
            "public",
        ],
        "yuris" | "yuris-yst" | "yuris-ys119" => &[
            "ysbin", "script", "system", "data", "bg", "image", "cg", "se", "voice", "bgm", "movie",
        ],
        "vnm" => &[
            "resources",
            "data",
            "js",
            "scripts",
            "graphics",
            "audio",
            "movies",
        ],
        "renpy" => &["game"],
        "wolf" => &["data"],
        "pasture" => &["pic", "system", "shaders", "sound", "bgm", "se"],
        "illusion" => &["data", "datafile", "maps", "sound"],
        "krkr" => &[
            "data", "scenario", "image", "fgimage", "bgimage", "sound", "bgm", "voice", "video",
        ],
        "circus" => &[
            "advdata", "music", "data", "mes", "bgm", "voice", "se", "movie", "grp", "cg", "system",
        ],
        "nscripter" => &[
            "data", "image", "bg", "fg", "bgm", "voice", "se", "sound", "movie", "script",
        ],
        "entisgls" | "entisgds" => &[
            "system", "data", "image", "graphic", "sound", "movie", "script", "bgm", "voice",
        ],
        "yuuki" => &[
            "graphic", "graphics", "bgm", "sound", "image", "images", "voice", "music", "movie",
            "data", "picture",
        ],
        "flash" => &["data", "assets", "images", "movies", "sound"],
        _ => &[
            "data", "res", "assets", "bg", "cg", "image", "images", "graphic", "graphics", "voice",
            "sound", "bgm", "se", "audio", "movie", "movies", "video", "scenario", "script",
            "scripts", "mes",
        ],
    }
}

pub(super) fn private(name: &str) -> bool {
    name.starts_with('.')
        || matches!(name, "save" | "saves" | "savedata" | "save_data")
        || name.strip_prefix("save").is_some_and(|r| {
            r.starts_with(['.', '_', '-']) || r.as_bytes().first().is_some_and(u8::is_ascii_digit)
        })
        || matches!(
            name,
            "userdata"
                | "user"
                | "users"
                | "backup"
                | "cache"
                | "logs"
                | "log"
                | "config"
                | "preferences"
                | "profile"
                | "plugins"
                | "managed"
                | "monobleedingedge"
                | "node_modules"
                | "fonts"
                | "font"
                | "manual"
                | "screenshots"
                | "gallerydata"
                | "persistent"
                | "temp"
                | "tmp"
        )
}

fn loose(engine: &str, path: &str, ext: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    if matches!(
        name,
        "seen.txt"
            | "license.txt"
            | "readme.txt"
            | "config.json"
            | "settings.json"
            | "package.json"
    ) {
        return false;
    }
    if matches!(ext, "txt" | "json" | "js" | "dat") {
        return match engine {
            "saisys" => path.starts_with("scn/") && ext == "txt",
            "eagls" => path.starts_with("script/") && ext == "dat",
            "lightvn" => path.starts_with("scripts/") && ext == "txt",
            "rmmv" | "vnm" | "cocos2d" | "tyrano" => {
                matches!(ext, "json" | "js" | "txt") && path.contains('/')
            }
            "reallive" | "avg32" => name.starts_with("seen") && ext == "txt",
            "yuris" => {
                ext == "txt"
                    && (path.contains("/script/userscript/") || path == "system/ysconfig.txt")
            }
            "yuris-ys119" => path.starts_with("ysbin/") && ext == "dat",
            "nscripter" => {
                matches!(name, "nscript.dat" | "pscript.dat")
                    || (ext == "txt" && name.trim_end_matches(".txt").parse::<u32>().is_ok())
            }
            "pasture" => path == "system/system.dat",
            "wolf" => path.starts_with("data/") && ext == "dat",
            "illusion" => name.starts_with("gmap") && ext == "dat",
            _ => false,
        };
    }
    match (engine, ext) {
        ("unity" | "amanatsu", _) => {
            path.contains("streamingassets/") && category(engine, "", "", ext) != "other"
        }
        ("saisys", "") => path.starts_with("grd/") || path.starts_with("cat/"),
        ("lightvn", "mcdat") => path.starts_with("data/_/"),
        ("eagls", "ani") | ("saisys", "scn") | ("bruns", "cfg") => true,
        ("krkr", "xp3") => false,
        ("nscripter", "nscript" | "nt2" | "nt3")
        | ("siglus", "gan" | "anm" | "gan2")
        | ("wolf", "common" | "mps" | "project")
        | ("rmmv", "rpgmvp" | "rpgmvo" | "rpgmvm" | "png_" | "ogg_")
        | ("illusion", "cam" | "pp" | "lst")
        | ("pasture", "hlsl")
        | ("ai5win", "a" | "a6" | "ani")
        | ("rfvp", "hzc" | "hzm")
        | ("reallive", "gan" | "anm")
        | ("cocos2d", "plist" | "csb" | "luac" | "jsc" | "atlas")
        | ("renpy", "rpy" | "rpyc" | "rpym" | "rpymc") => true,
        _ => category(engine, "", "", ext) != "other",
    }
}

impl Source {
    pub(super) fn reader(&self, path: &str) -> Result<Reader> {
        Ok(self
            .installation
            .open_read(&VfsPath::new(Mount::Asset, path)?)?)
    }

    pub(super) fn discover(&mut self, cancel: &Cancellation) -> Result<()> {
        cancel.check()?;
        let mut pending = vec![String::new()];
        let mut files = BTreeSet::new();
        let mut count = 0usize;
        let mut bytes = 0usize;
        let mounted: BTreeSet<_> = self
            .providers
            .iter()
            .filter_map(|p| p.container_source().map(str::to_ascii_lowercase))
            .collect();
        let engine = self.engine.as_str();
        let known = folders(engine);
        let project_root = self.config["root"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let data_dir = self.config["data_dir"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        while let Some(dir) = pending.pop() {
            cancel.check()?;
            let children = self.installation.list(Mount::Asset, &dir)?;
            for name in children {
                cancel.check()?;
                count += 1;
                ensure!(
                    count <= 1_000_000,
                    "installation listing exceeds entry limit"
                );
                let lower = name.to_ascii_lowercase();
                if private(&lower) || name.contains(['/', '\\']) {
                    continue;
                }
                let path = if dir.is_empty() {
                    name
                } else {
                    format!("{dir}/{name}")
                };
                let key = path.to_ascii_lowercase();
                if mounted.contains(&key) {
                    continue;
                }
                // An ERIS project names its own asset root. A sibling ysbin
                // can belong to a separate compiled project.
                if engine == "yuris"
                    && !project_root.is_empty()
                    && !Path::new(&key).starts_with(&project_root)
                    && !Path::new(&project_root).starts_with(&key)
                    && !matches!(key.as_str(), "system" | "system/ysconfig.txt")
                {
                    continue;
                }
                let ext = extension(&path);
                let unity_root = matches!(engine, "unity" | "amanatsu")
                    && (lower.ends_with("_data")
                        || data_dir.starts_with(&format!("{key}/"))
                        || data_dir == key);
                let project_folder = matches!(engine, "yuris" | "cocos2d" | "rmmv" | "tyrano")
                    && project_root.split('/').next() == Some(lower.as_str());
                let allowed_dir = !dir.is_empty()
                    || known.contains(&lower.as_str())
                    || unity_root
                    || project_folder;
                let candidate = native_file(engine, &key, &ext);
                let is_loose = loose(engine, &key, &ext);
                if !allowed_dir && !candidate && !is_loose {
                    continue;
                }
                canonical(&path)?;
                let Some(meta) = self.installation.metadata(Mount::Asset, &path)? else {
                    continue;
                };
                if meta.is_directory {
                    if allowed_dir {
                        ensure!(
                            path.matches('/').count() < 24,
                            "resource directory nesting exceeds limit"
                        );
                        pending.push(path);
                    }
                } else if candidate || is_loose {
                    bytes = bytes.saturating_add(path.len() + 64);
                    ensure!(
                        bytes <= 64 * 1024 * 1024,
                        "installation listing exceeds byte limit"
                    );
                    files.insert((path, candidate));
                }
            }
        }

        // With an index, export logical assets once. The generic export
        // worker opens each physical reader using the logical member name.
        if engine == "lightvn"
            && let Some((index, _)) = files
                .iter()
                .find(|(p, _)| p.eq_ignore_ascii_case("Data/_/0.mcdat"))
        {
            let reader = self.reader(index)?;
            match crysirror_formats_arc::protected::mcdat_index(reader, &|| cancel.check()) {
                Ok(entries) => {
                    let root = self.installation.clone();
                    let entries = entries.into_iter().filter(|(name, _)| {
                        !name
                            .split('/')
                            .any(|part| private(&part.to_ascii_lowercase()))
                    });
                    self.providers
                        .push(Members::indexed(index, entries, move |physical| {
                            Ok(root.open_read(&VfsPath::new(Mount::Asset, physical)?)?)
                        })?);
                    files.retain(|(path, _)| {
                        !path.to_ascii_lowercase().starts_with("data/_/")
                            || extension(path) != "mcdat"
                    });
                }
                Err(err) => {
                    cancel.check()?;
                    self.warnings.push(format!("{index}: {err:#}"));
                }
            }
        }
        let mut pictures = Vec::new();
        let mut loose_files = Vec::new();
        for (path, native) in files {
            cancel.check()?;
            // Extensionless TScenario resources are ordinary image files.
            // Keep only the mapping, not hundreds of open file handles.
            if engine == "saisys" && extension(&path).is_empty() {
                let mut head = [0; 8];
                let file = self.reader(&path)?;
                crysirror_resource::read_exact_at(file.as_ref(), 0, &mut head)?;
                let ext = if head == *b"\x89PNG\r\n\x1a\n" {
                    "png"
                } else if &head[..2] == b"BM" {
                    "bmp"
                } else {
                    self.warnings
                        .push(format!("unknown image header in {path}"));
                    continue;
                };
                pictures.push((format!("{path}.{ext}"), path));
                continue;
            }
            if !native {
                loose_files.push(path);
                continue;
            }
            let result = self.native_bank(&path, cancel);
            cancel.check()?;
            match result {
                Ok(Some(provider)) => {
                    ensure!(self.providers.len() < 32768, "too many sources");
                    self.providers.push(provider)
                }
                Ok(None) => {}
                Err(err) => self.warnings.push(format!("{path}: {err:#}")),
            }
        }
        if !pictures.is_empty() {
            let root = self.installation.clone();
            self.providers
                .push(Members::indexed("pictures", pictures, move |path| {
                    Ok(root.open_read(&VfsPath::new(Mount::Asset, path)?)?)
                })?);
        }
        if !loose_files.is_empty() {
            let root = self.installation.clone();
            self.providers.push(Members::provider(
                "loose-files",
                loose_files,
                move |path| Ok(root.open_read(&VfsPath::new(Mount::Asset, path)?)?),
            )?);
        }
        Ok(())
    }
}

fn native_file(engine: &str, path: &str, ext: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    match engine {
        "marble" => ext == "mbl" && path.starts_with("mg_"),
        "hsp" => ext == "dpm",
        "yaneurao" => ext == "dat"
            && (matches!(path, "scn.dat" | "cfg.dat" | "sc.dat" | "gr.dat" | "v.dat")
                || path.starts_with("grp/") || path.starts_with("interface/")
                || path.starts_with("cfg/")),
        "ikura" => matches!(path, "data" | "isf" | "ggd" | "voice" | "se" | "wmsc"),
        "lightvn" => ext == "vndat" && path.starts_with("data/"),
        "eagls" => ext == "pak" && path.contains('/'),
        // Volumes have no extension. A companion LST names their members.
        "lcscript" => ext.is_empty() && !path.contains('/'),
        "unity" | "amanatsu" => unity::candidate(path, name, ext),
        "cocos2d" => path == "res/framework_precompiled.zip",
        "artemis" => {
            path == "root.pfs"
                || path
                    .strip_prefix("root.pfs.")
                    .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        }
        "circus" => matches!(ext, "pck" | "crm") || name == "voice.dat",
        "flash" => ext == "swf",
        "illusion" => ext == "ix",
        "ai5win" => matches!(ext, "arc" | "awd" | "awf" | "dat"),
        "avg32" => matches!(ext, "pak" | "pacl" | "dat"),
        "bgi" => ext == "arc",
        "bishop" => ext == "bsa",
        "cmvs" => ext == "cpz",
        "kid" => matches!(ext, "dat" | "lnk" | "afs"),
        "leaf" => ext == "pak",
        "luca" => path.starts_with("files/") && ext == "pak" && !path.starts_with("files/font"),
        "mages" => matches!(ext, "cpk" | "mpk"),
        "reallive" => name == "seen.txt",
        "rfvp" => ext == "bin",
        "siglus" => {
            matches!(
                name,
                "scene.pck" | "scene-loc.pck" | "scenezh.pck" | "sceneen.pck"
            ) || matches!(ext, "ovk" | "nwk")
        }
        "softpal" => ext == "pac",
        "srpgstudio" => matches!(name, "runtime.rts" | "data.dts"),
        "system3" => name.starts_with('a') && matches!(ext, "dat" | "pat") || name == "gdisk.dat",
        "system35" => matches!(ext, "ald" | "alk"),
        "entisgls" | "entisgds" => ext == "noa",
        _ => false,
    }
}
