// SPDX-License-Identifier: MPL-2.0
//! YanePack is an SDK facility. Require the SCR interpreter and its title assets too.
use super::*;
use crysirror_yaneurao::Config;
use std::io::Read;

pub(super) fn detect(
    dir: &SourcePath,
    names: &[String],
    name: &str,
    selected: Option<&str>,
) -> Result<Option<Plan>> {
    let (Some(script), Some(data)) = (find(names, "scr.scd"), find(names, "data.dat")) else {
        return detect_scenario_bank(dir, names, name, selected);
    };
    let mut header = [0; 16];
    let mut script_file = metadata_file(dir, script)?;
    if script_file.read_exact(&mut header).is_err()
        || !crysirror_yaneurao::valid_header(&header, script_file.metadata()?.len())
    {
        return Ok(None);
    }
    let mut program = None;
    for path in with_ext(names, "exe")
        .filter(|path| {
            selected.is_none_or(|s| {
                path.eq_ignore_ascii_case(s)
                    || s.eq_ignore_ascii_case("itufuru.exe") && path.eq_ignore_ascii_case("it.exe")
            })
        })
        .take(32)
    {
        if !(4096..=16 << 20).contains(&metadata_file(dir, path)?.metadata()?.len()) {
            continue;
        }
        let image = read_bounded(dir, path, 16 << 20)?;
        if image.starts_with(b"MZ")
            && [
                b"YANEAPPLICATION\0".as_slice(),
                b"yanepkDx\0",
                b"sys_pt\\title_b.bmp\0",
                b"PR00\0",
            ]
            .iter()
            .all(|sig| image.windows(sig.len()).any(|w| w == *sig))
        {
            program = Some(path.clone());
            break;
        }
    }
    let Some(exe) = program else { return Ok(None) };
    let mut mounts = vec![];
    let mut evidence = vec![
        FileEvidence {
            path: exe.clone(),
            identity: None,
        },
        FileEvidence {
            path: script.clone(),
            identity: None,
        },
    ];
    for (path, target) in [
        (Some(data), "data"),
        (find(names, "vdata.dat"), "vdata"),
        (find(names, "rdata.dat"), "rdata"),
    ] {
        let Some(path) = path else { continue };
        let bank = novel::archive(dir, path, "yumemiru/dat")?;
        if target == "data" {
            for file in [
                "sys_pt/title_b.bmp",
                "sys_pt/s_menu01.yga",
                "sys_pt/s_menu02.yga",
                "sys_pt/s_menu03.yga",
                "sys_pt/s_menu04.yga",
            ] {
                ensure!(
                    bank.entries()
                        .iter()
                        .any(|e| e.path.replace('\\', "/").eq_ignore_ascii_case(file)),
                    "Yaneurao missing {file}"
                );
            }
        }
        evidence.push(FileEvidence {
            path: path.clone(),
            identity: None,
        });
        mounts.push(ArchiveMount {
            source: path.clone(),
            target: target.into(),
            fallback: false,
            options: json!({"format":"yumemiru/dat"}),
        });
    }
    let config = Config {
        executable: exe,
        script: script.clone(),
        system: find(names, "user.dat").cloned(),
        movie: find(names, "sdata").and_then(|root| {
            ["m00t.ogv", "m00t.avi"]
                .into_iter()
                .map(|file| format!("{root}/{file}"))
                .find(|p| dir.join(p).is_file())
        }),
    };
    Ok(Some(Plan {
        engine: "yaneurao",
        project: project(name, [640, 480], "yaneurao", serde_json::to_value(config)?),
        mounts,
        profiles: Default::default(),
        evidence,
    }))
}

// The SDK supplies container and window helpers. Its users do not necessarily
// share an interpreter. Require both the interpreter's lookup strings and a
// scenario from its own bank before reporting either earlier profile.
fn detect_scenario_bank(
    dir: &SourcePath,
    names: &[String],
    name: &str,
    selected: Option<&str>,
) -> Result<Option<Plan>> {
    let (source, extension, signatures): (_, _, &[&[u8]]) = if let Some(scn) =
        find(names, "scn.dat")
        && find(names, "cfg.dat").is_some()
        && find(names, "interface").is_some()
    {
        (
            scn,
            "html",
            &[b"scn/", b"StandCharaIn", b"NamePlate", b"FaceMark"],
        )
    } else if let Some(sc) = find(names, "sc.dat")
        && find(names, "gr.dat").is_some()
        && find(names, "v.dat").is_some()
    {
        (sc, "scd", &[b"sc/scr%d.scd", b"gr/I0.yga"])
    } else {
        return Ok(None);
    };
    for exe in with_ext(names, "exe")
        .filter(|p| selected.is_none_or(|s| p.eq_ignore_ascii_case(s)))
        .take(32)
    {
        if !(4096..=16 << 20).contains(&metadata_file(dir, exe)?.metadata()?.len()) {
            continue;
        }
        let image = read_bounded(dir, exe, 16 << 20)?;
        if crysirror_resource::pe::PeData::parse(&image).is_err()
            || ![b"YANEAPPLICATION\0".as_slice(), b"yanepkEx\0"]
                .iter()
                .chain(signatures)
                .all(|s| image.windows(s.len()).any(|window| window == *s))
        {
            continue;
        }
        let archive = novel::archive(dir, source, "yumemiru/dat")?;
        let mut scenarios = archive.entries().iter().filter(|e| {
            e.path
                .rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case(extension))
        });
        let Some(first) = scenarios.next() else {
            continue;
        };
        if !(4..=2 << 20).contains(&first.size) {
            continue;
        }
        let reader = archive.open(first.id, &novel::companions(dir, source))?;
        let bytes = crysirror_resource::io::read_all(reader.as_ref(), 2 << 20)?;
        if !matches_scenario(extension, &bytes) {
            continue;
        }
        let mut banks = Vec::new();
        let roots = if extension == "html" {
            &["scn.dat", "cfg.dat"][..]
        } else {
            &["sc.dat", "gr.dat", "v.dat"][..]
        };
        for root in roots {
            banks.push(find(names, root).context("missing YaneSDK bank")?.clone());
        }
        if extension == "html" {
            for folder in ["grp", "interface", "cfg"] {
                if let Some(actual) = find(names, folder) {
                    collect_banks(dir, actual, 2, &mut banks)?;
                }
            }
        }
        let mut evidence = vec![FileEvidence {
            path: exe.clone(),
            identity: None,
        }];
        let mut mounts = Vec::new();
        for path in banks {
            let target = path[..path.len() - 4].to_ascii_lowercase();
            evidence.push(FileEvidence {
                path: path.clone(),
                identity: None,
            });
            mounts.push(ArchiveMount {
                source: path,
                target,
                fallback: false,
                options: json!({"format":"yumemiru/dat"}),
            });
        }
        let config = Config {
            executable: exe.clone(),
            script: source.clone(),
            system: None,
            movie: None,
        };
        return Ok(Some(Plan {
            engine: "yaneurao",
            project: project(name, [640, 480], "yaneurao", serde_json::to_value(config)?),
            mounts,
            evidence,
            profiles: Default::default(),
        }));
    }
    Ok(None)
}

fn collect_banks(
    root: &SourcePath,
    folder: &str,
    depth: usize,
    out: &mut Vec<String>,
) -> Result<()> {
    for file in novel::child(root, folder)? {
        let path = format!("{folder}/{file}");
        if depth > 0 && root.join(&path).is_dir() {
            collect_banks(root, &path, depth - 1, out)?;
        } else if file.to_ascii_lowercase().ends_with(".dat") {
            let mut magic = [0; 8];
            if metadata_file(root, &path)?.read_exact(&mut magic).is_ok()
                && matches!(&magic, b"yanepack" | b"yanepkEx")
            {
                ensure!(out.len() < 128, "too many YaneSDK banks");
                out.push(path);
            }
        }
    }
    Ok(())
}

fn matches_scenario(extension: &str, bytes: &[u8]) -> bool {
    match extension {
        "html" => {
            bytes.starts_with(b"<!DOCTYPE")
                && bytes.windows(6).any(|s| s.eq_ignore_ascii_case(b"<body>"))
        }
        "scd" => {
            bytes.len() > 4
                && bytes[2..4] == [4, 0]
                && usize::from(u16::from_le_bytes([bytes[0], bytes[1]])) == bytes.len() - 4
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_scd_is_distinct_from_scr() {
        let file = [2, 0, 4, 0, 10, 4];
        assert!(matches_scenario("scd", &file));
        assert!(!matches_scenario("scd", &file[..5]));
        assert!(!matches_scenario("scd", b"SCR\0test"));
        assert!(!crysirror_yaneurao::valid_header(&file, file.len() as u64));
    }

    #[test]
    fn html_profile_requires_a_document() {
        assert!(matches_scenario("html", b"<!DOCTYPE html><HTML><BODY>"));
        assert!(!matches_scenario("html", b"<body>"));
        assert!(!matches_scenario("html", b"<!DOCTYPE html>"));
    }
}
