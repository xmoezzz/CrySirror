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
        return Ok(None);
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
