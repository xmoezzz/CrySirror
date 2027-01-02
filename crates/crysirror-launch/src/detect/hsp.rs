// SPDX-License-Identifier: MPL-2.0
use super::*;

pub(super) fn detect(
    dir: &SourcePath,
    names: &[String],
    name: &str,
    entry: Option<&str>,
) -> Result<Option<Plan>> {
    let selected = entry.filter(|e| {
        e.to_ascii_lowercase().ends_with(".ax") || e.to_ascii_lowercase().ends_with(".dpm")
    });
    let ini = find(names, "hsp3dish.ini");
    let settings = || -> Result<Vec<u8>> {
        let Some(file) = ini else { return Ok(vec![]) };
        let reader = metadata_file(dir, file)?.into_reader();
        Ok(crysirror_resource::io::read_all(
            reader.as_ref(),
            64 * 1024,
        )?)
    };
    let plan =
        |path: &str, object: String, canvas: [u32; 2], packed: bool| -> Result<Option<Plan>> {
            let config = crysirror_hsp::Config {
                entry: object,
                canvas,
            };
            let mounts = if packed {
                vec![ArchiveMount {
                    source: path.to_owned(),
                    target: "hsp-pack".into(),
                    fallback: false,
                    options: json!({"format":"hsp/dpm"}),
                }]
            } else {
                vec![]
            };
            Ok(Some(Plan {
                engine: "Hot Soup Processor",
                project: project(name, canvas, "hsp", serde_json::to_value(config)?),
                profiles: Default::default(),
                mounts,
                evidence: std::iter::once(path)
                    .chain(ini.map(String::as_str))
                    .map(|path| FileEvidence {
                        path: path.to_owned(),
                        identity: None,
                    })
                    .collect(),
            }))
        };
    let mut objects = with_ext(names, "ax");
    let object = match selected {
        Some(s) => find(names, s).filter(|p| p.to_ascii_lowercase().ends_with(".ax")),
        None => {
            find(names, "start.ax").or_else(|| objects.next().filter(|_| objects.next().is_none()))
        }
    };
    if let Some(file) = object {
        let reader = metadata_file(dir, file)?.into_reader();
        let mut magic = [0; 4];
        if reader.len()? >= 4 && {
            crysirror_resource::read_exact_at(reader.as_ref(), 0, &mut magic)?;
            &magic == b"HSP3"
        } {
            let canvas = crysirror_hsp::inspect_with_ini(reader.as_ref(), &settings()?)?;
            return plan(file, file.clone(), canvas, false);
        }
    }
    for file in with_ext(names, "dpm")
        .filter(|p| selected.is_none_or(|s| p.eq_ignore_ascii_case(s)))
        .take(64)
    {
        let reader = metadata_file(dir, file)?.into_reader();
        let mut magic = [0; 4];
        if reader.len()? < 4 {
            continue;
        }
        crysirror_resource::read_exact_at(reader.as_ref(), 0, &mut magic)?;
        if !matches!(&magic, b"DPM2" | b"DPMX") {
            continue;
        }
        let archive = novel::archive(dir, file, "hsp/dpm")?;
        if let Some(row) = archive
            .entries()
            .iter()
            .find(|e| e.path.eq_ignore_ascii_case("start.ax"))
        {
            let source = archive.open(row.id, &novel::companions(dir, file))?;
            let canvas = crysirror_hsp::inspect_with_ini(source.as_ref(), &settings()?)?;
            return plan(file, format!("hsp-pack/{}", row.path), canvas, true);
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::service::{InputFrame, buttons};
    use std::fs;

    // Test program compiled from our own HSP sample. It fills a three-cell
    // array in a repeat loop, calls a subroutine returning a(2)+2, takes an
    // error path unless stat is six, then stops for an OK click and waits 20ms.
    fn program() -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[..4].copy_from_slice(b"HSP3");
        for (offset, word) in [
            (4, 0x360u32),
            (8, 1),
            (12, 382),
            (16, 128),
            (20, 202),
            (24, 330),
            (28, 26),
            (32, 356),
            (36, 24),
            (40, 380),
            (44, 2),
            (88, 0x20000),
        ] {
            b[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
        let cs: [u16; 101] = [
            0x2009, 42, 0x1004, 0, 0x5004, 0x140, 0x5004, 240, 0x200f, 9, 1, 0, 0x5004, 3, 0x200f,
            4, 7, 0, 0x1004, 3, 0x2001, 0, 0, 40, 14, 4, 0, 41, 0, 8, 14, 4, 4, 2, 0, 2, 0x200f, 5,
            0x200f, 1, 7, 1, 0x200b, 0, 10, 14, 3, 4, 6, 0, 9, 0x200f, 0, 7, 2, 0x2009, 0, 0x1002,
            0, 0x4007, 3, 0x200f, 17, 0x200f, 0, 7, 4, 0x2009, 15, 0x1002, 3, 0x200f, 7, 0x1004, 2,
            0x200f, 16, 0x200f, 2, 1, 0, 0, 40, 4, 2, 0, 41, 4, 2, 0, 0, 0x2009, 3, 0x1002, 8,
            0x200f, 17, 0x200f, 0, 7, 5,
        ];
        b.extend(cs.into_iter().flat_map(u16::to_le_bytes));
        b.extend_from_slice(b"OK\0done\0unexpected result\0");
        b.extend(
            [38u32, 77, 91, 67, 61, 95]
                .into_iter()
                .flat_map(u32::to_le_bytes),
        );
        b.extend([255, 255]);
        b
    }
    fn pack(modern: bool) -> Vec<u8> {
        let code = program();
        let mut b = vec![0u8; if modern { 80 } else { 48 }];
        if modern {
            b[..4].copy_from_slice(b"DPM2");
            b[4] = 1;
            b[8] = 64;
            b[12] = 80;
            b[36] = 1;
            b[40..48].copy_from_slice(&(code.len() as u64).to_le_bytes());
            b[65..73].copy_from_slice(b"start.ax");
        } else {
            b[..4].copy_from_slice(b"DPMX");
            b[4] = 48;
            b[8] = 1;
            b[16..24].copy_from_slice(b"start.ax");
            b[32..36].fill(255);
            b[44..48].copy_from_slice(&(code.len() as u32).to_le_bytes());
        }
        b.extend(code);
        b
    }
    #[test]
    fn dish_settings_and_explicit_screen() -> Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(
            dir.path().join("HSP3DISH.INI"),
            b"; settings\r\nwx=320\r\nwy=480\r\n",
        )?;
        let mut b = program();
        b[88..92].copy_from_slice(&0x21000u32.to_le_bytes());
        b[92..96].copy_from_slice(&112u32.to_le_bytes());
        b[112..121].copy_from_slice(b"hsp3dish\0");
        let file = dir.path().join("start.ax");
        let canvas = || -> Result<serde_json::Value> {
            let plan = super::super::detect(dir.path())?;
            Ok(plan.project["clients"][0]["config"]["canvas"].clone())
        };
        fs::write(&file, &b)?;
        assert_eq!(canvas()?, json!([320, 240]));
        b[132..134].copy_from_slice(&1u16.to_le_bytes());
        fs::write(&file, &b)?;
        assert_eq!(canvas()?, json!([320, 480]));
        fs::write(dir.path().join("HSP3DISH.INI"), b"wx=100000\nwy=720\n")?;
        assert_eq!(canvas()?, json!([640, 720]));
        b[88..92].copy_from_slice(&0x20000u32.to_le_bytes());
        fs::write(&file, &b)?;
        assert_eq!(canvas()?, json!([640, 480]));
        Ok(())
    }
    #[test]
    fn boot_click_and_restore() -> Result<()> {
        for (name, bytes) in [
            ("START.AX", program()),
            ("data.dpm", pack(false)),
            ("new.DPM", pack(true)),
        ] {
            let game = tempfile::tempdir()?;
            let state = tempfile::tempdir()?;
            fs::write(game.path().join(name), bytes)?;
            let plan = super::super::detect(game.path())?;
            assert_eq!(
                plan.project["clients"][0]["config"]["canvas"],
                json!([320, 240])
            );
            let mut registry = crysirror_runtime::AdapterRegistry::default();
            crysirror_hsp::register(&mut registry)?;
            let rt = crysirror_runtime::Runtime::with_asset_root(
                serde_json::from_value(plan.project.clone())?,
                game.path(),
                state.path(),
                registry,
            )?;
            let mut core = crate::core::bootstrap(rt, &plan)?;
            let rt = core.rt();
            let idle = |rt: &mut crysirror_runtime::Runtime| -> Result<()> {
                for _ in 0..30 {
                    rt.tick(16, InputFrame::default())?;
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Ok(())
            };
            idle(rt)?;
            assert!(!rt.all_halted());
            let save = rt.snapshot()?;
            for round in 0..2 {
                if round == 1 {
                    rt.restore(&save)?;
                    idle(rt)?;
                }
                for x in [180, 8] {
                    rt.tick(
                        10,
                        InputFrame {
                            pointer_x: x,
                            pointer_y: 6,
                            buttons_pressed: buttons::MOUSE_LEFT,
                            ..Default::default()
                        },
                    )?;
                    assert!(!rt.all_halted());
                }
                rt.tick(10, InputFrame::default())?;
                assert!(!rt.all_halted());
                rt.tick(11, InputFrame::default())?;
                assert!(rt.all_halted(), "{name}");
            }
        }
        Ok(())
    }
    #[test]
    fn reject_invalid_code_and_unrelated_extensions() -> Result<()> {
        let game = tempfile::tempdir()?;
        let file = game.path().join("start.ax");
        fs::write(&file, b"MZ unrelated")?;
        let dir = SourcePath::local(game.path());
        assert!(detect(&dir, &["start.ax".into()], "test", None)?.is_none());
        for (offset, bad) in [(16, 0xffffffffu32), (356, 1), (12, 2048)] {
            let mut b = program();
            b[offset..offset + 4].copy_from_slice(&bad.to_le_bytes());
            fs::write(&file, b)?;
            assert!(super::super::detect(game.path()).is_err());
        }
        Ok(())
    }
}
