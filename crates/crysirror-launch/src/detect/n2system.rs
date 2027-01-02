//! Installed N2System NSS/NPA layout. Original archives remain mounted; only
//! bounded indexes, system.ini and the startup NSS are read during detection.
//! The tables of the archives come from the game's own program file, or from
//! material files of the player; the plan only names where they are.
use super::*;
use crysirror_n2system::{
    archive::{self, ArchiveMaterial},
    npa_tables::{PROGRAM_LIMIT, Samples, Tables},
};
use crysirror_core::{service::AssetReader, state::ClientId};
use crysirror_resource::DecodeContext;
use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom},
    sync::{Arc, Mutex},
};
struct Reader(Mutex<crate::source_path::SourceFile>);
impl AssetReader for Reader {
    fn len(&self) -> crysirror_core::Result<u64> {
        self.0
            .lock()
            .map_err(|_| crysirror_core::Error::Invalid("N2System archive lock"))?
            .metadata()
            .map(|m| m.len())
            .map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
    fn read_at(&self, at: u64, out: &mut [u8]) -> crysirror_core::Result<usize> {
        let mut file = self
            .0
            .lock()
            .map_err(|_| crysirror_core::Error::Invalid("N2System archive lock"))?;
        file.seek(SeekFrom::Start(at))
            .and_then(|_| file.read(out))
            .map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
}
fn reader(root: &SourcePath, name: &str) -> Result<Arc<dyn AssetReader>> {
    let path = root.join(name).canonicalize()?;
    ensure!(
        path.starts_with(root.canonicalize()?),
        "N2System resource escapes selected game"
    );
    Ok(Arc::new(Reader(Mutex::new(
        crate::source_path::SourceFile::open(path)?,
    ))))
}
fn ini(text: &str) -> BTreeMap<(String, String), String> {
    let mut result = BTreeMap::new();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].into();
        } else if let Some((key, value)) = line.split_once('=') {
            result.insert(
                (section.clone(), key.trim().to_ascii_lowercase()),
                value.trim().into(),
            );
        }
    }
    result
}
/// Characters that may pass the right edge of a text box: those that must not
/// start a line, without those that must not end one.
fn hanging(settings: &BTreeMap<(String, String), String>) -> String {
    let text = |key: &str| settings.get(&("テキスト".to_owned(), key.to_owned())).map_or("", String::as_str);
    text("bad_start").chars().filter(|c| !text("bad_end").contains(*c)).collect()
}
#[test]
fn hanging_characters_come_from_the_text_settings() {
    let settings = ini("[テキスト]\nbad_start = 。、「\nbad_end = （「\n");
    assert_eq!(hanging(&settings), "。、");
    assert_eq!(hanging(&ini("")), "");
}
fn canvas(source: &crysirror_n2system::source::Source) -> Result<[u32; 2]> {
    use crysirror_n2system::{
        source::{Expr, Statement},
        value::Value,
    };
    fn statements(body: &[Statement], votes: &mut BTreeMap<[u32; 2], usize>) {
        for statement in body {
            match statement {
                Statement::Eval(Expr::Call(name, args)) if name == "CreateColor" => {
                    if let (
                        Some(Expr::Literal(Value::Number(w))),
                        Some(Expr::Literal(Value::Number(h))),
                    ) = (args.get(4), args.get(5))
                    {
                        if *w >= 640. && *w <= 8192. && *h >= 360. && *h <= 8192. {
                            *votes.entry([*w as u32, *h as u32]).or_default() += 1;
                        }
                    }
                }
                Statement::Block(body) | Statement::Case(_, body) => statements(body, votes),
                Statement::If(_, yes, no) => {
                    statements(std::slice::from_ref(yes.as_ref()), votes);
                    if let Some(no) = no {
                        statements(std::slice::from_ref(no.as_ref()), votes);
                    }
                }
                Statement::While(_, body) => statements(std::slice::from_ref(body.as_ref()), votes),
                Statement::Select(cases) => {
                    for (_, body) in cases {
                        statements(body, votes)
                    }
                }
                _ => {}
            }
        }
    }
    // This is startup-script evidence for the authored canvas, not a claim
    // that every N2System revision shares a hard-coded screen resolution.
    let mut votes = BTreeMap::new();
    for routine in &source.routines {
        statements(&routine.body, &mut votes);
    }
    votes.into_iter().max_by_key(|(_,count)|*count).map(|(size,_)|size).context("N2System canvas unavailable in startup script; explicit project configuration required")
}
fn small(root: &SourcePath, name: &str, limit: u64) -> Result<Vec<u8>> {
    crysirror_resource::read_all(reader(root, name)?.as_ref(), limit)
}
/// Where the tables of the archives are, and the tables. None: the archives
/// are not encrypted.
fn material(root: &SourcePath, names: &[String]) -> Result<Option<(ArchiveMaterial, Tables)>> {
    let mut place = ArchiveMaterial::default();
    if root.join(&place.permutation).is_file() && root.join(&place.data_key).is_file() {
        let tables = Tables {
            archive: archive::permutation(&small(root, &place.permutation, 256)?)?,
            word: archive::data_word(&small(root, &place.data_key, 4)?)?,
            packet: None,
        };
        return Ok(Some((place, tables)));
    }
    let archives = archive::sample_archives(names)
        .into_iter()
        .map(|name| reader(root, name))
        .collect::<Result<Vec<_>>>()?;
    let Some(samples) = Samples::read(&archives)? else {
        return Ok(None);
    };
    for program in with_ext(names, "exe") {
        let source = reader(root, program)?;
        if source.len()? > PROGRAM_LIMIT {
            continue;
        }
        let bytes = crysirror_resource::read_all(source.as_ref(), PROGRAM_LIMIT)?;
        if let Some(tables) = samples.find(&bytes)? {
            place.program = Some(program.clone());
            return Ok(Some((place, tables)));
        }
    }
    bail!(
        "N2System: the game's own program file (.exe) is missing; its archives can only be read with it. Copy the original program into the game folder"
    )
}
pub(super) fn detect(dir: &SourcePath, names: &[String], name: &str) -> Result<Option<Plan>> {
    let Some(nss) = find(names, "nss.npa") else {
        return Ok(None);
    };
    let Some(system) = find(names, "system.npa") else {
        return Ok(None);
    };
    let root = dir.canonicalize()?;
    let format = crysirror_formats_arc::legacy_archive("nitroplus/npa")
        .context("shared NPA format missing")?;
    let mut context = DecodeContext::new(ClientId(1));
    let material = material(&root, names)?;
    if let Some((_, tables)) = &material {
        context.keys = archive::keys(ClientId(1), tables)?;
    }
    context.parameters.insert(
        "nitroplus/npa".into(),
        archive::profile()["parameters"]["nitroplus/npa"].clone(),
    );
    let system_archive = format.open(reader(&root, system)?, &context)?;
    let entry = system_archive
        .entries()
        .iter()
        .find(|e| e.path.eq_ignore_ascii_case("system.ini"))
        .context("N2System system.ini missing from system archive")?;
    let bytes = crysirror_resource::read_all(
        system_archive.open(entry.id, &context)?.as_ref(),
        1024 * 1024,
    )?;
    let (text, _, errors) = encoding_rs::SHIFT_JIS.decode(&bytes);
    ensure!(!errors, "N2System system.ini encoding");
    let settings = ini(&text);
    let start = settings
        .get(&("スクリプト".into(), "start".into()))
        .context("N2System startup script setting missing")?
        .replace('\\', "/");
    let stem = start.strip_prefix("nss/").unwrap_or(&start);
    let scripts = format.open(reader(&root, nss)?, &context)?;
    let entry = scripts
        .entries()
        .iter()
        .find(|e| e.path.eq_ignore_ascii_case(stem))
        .context("N2System startup NSS missing")?;
    let bytes =
        crysirror_resource::read_all(scripts.open(entry.id, &context)?.as_ref(), 8 * 1024 * 1024)?;
    let (text, _, errors) = encoding_rs::SHIFT_JIS.decode(&bytes);
    ensure!(!errors, "N2System startup NSS encoding");
    let source = crysirror_n2system::source::Source::parse(&text)?;
    let size = canvas(&source)?;
    let mut project = project(
        name,
        size,
        "n2system",
        json!({"entry":stem,"script_root":"nss","encoding":"shift-jis","canvas":size,"font":"default","platform":100,"archive_material":material.map(|(place,_)|place)}),
    );
    let mut fonts = BTreeMap::new();
    for entry in system_archive.entries() {
        if Path::new(&entry.path).extension().is_some_and(|e| {
            e.to_str().is_some_and(|e| {
                e.eq_ignore_ascii_case("otf")
                    || e.eq_ignore_ascii_case("ttf")
                    || e.eq_ignore_ascii_case("ttc")
            })
        }) {
            let path = format!("system/{}", entry.path);
            fonts.entry("default".to_owned()).or_insert(path.clone());
            fonts.insert(format!("n2-font-{}",fonts.len()), path);
        }
    }
    // These faces live inside system.npa. Project fonts load before archive
    // publication; the dormant adapter registers its scoped faces afterwards.
    // A game without own faces uses Windows fonts: "default" is then the font
    // that the player or the host selects.
    project["clients"][0]["config"]["font_sources"] = serde_json::to_value(fonts)?;
    let mut mounts = Vec::new();
    for (bank, target) in [
        ("nss", "nss"),
        ("system", "system"),
        ("cg", "cg"),
        ("cg2", "cg"),
        ("sound", "sound"),
        ("voice", "voice"),
    ] {
        if let Some(file) = find(names, &format!("{bank}.npa")) {
            mounts.push(ArchiveMount {
                fallback: false,
                source: file.clone(),
                target: target.into(),
                options: json!({"format":"nitroplus/npa","profile":"n2system"}),
            });
        }
    }
    project["clients"][0]["config"]["hanging"] = hanging(&settings).into();
    Ok(Some(Plan {
        engine: "N2System",
        project,
        profiles: BTreeMap::from([("n2system".into(), archive::profile())]),
        mounts,
        evidence: Vec::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An encrypted archive of one file. The made-up program table is T(x) =
    /// x + 1, so that the archive table is x - 1; the data word is zero.
    fn archive(name: &str, text: &str) -> Vec<u8> {
        let (plain, _, _) = encoding_rs::SHIFT_JIS.encode(text);
        // A zlib stream with one stored block.
        let mut packed = vec![0x78, 0x01, 0x01];
        packed.extend((plain.len() as u16).to_le_bytes());
        packed.extend((!(plain.len() as u16)).to_le_bytes());
        packed.extend(plain.iter());
        let (a, b) = plain.iter().fold((1u32, 0u32), |(a, b), v| {
            let a = (a + u32::from(*v)) % 65521;
            (a, (b + a) % 65521)
        });
        packed.extend((b << 16 | a).to_be_bytes());
        let sum = name.bytes().fold(0u8, |sum, b| sum.wrapping_add(b));
        let shift = 0u8
            .wrapping_sub(sum)
            .wrapping_mul(name.len() as u8)
            .wrapping_add(1)
            .wrapping_mul(plain.len() as u8);
        for (i, b) in packed.iter_mut().take(0x1000 + name.len()).enumerate() {
            *b = b.wrapping_add(shift).wrapping_add(i as u8).wrapping_add(1);
        }
        let mut index = (name.len() as u32).to_le_bytes().to_vec();
        index.extend(name.bytes().enumerate().map(|(i, b)| {
            b.wrapping_sub((i as u8).wrapping_mul(0xfc)).wrapping_add(1)
        }));
        index.push(2);
        for field in [0, 0, packed.len(), plain.len()] {
            index.extend((field as u32).to_le_bytes());
        }
        let mut out = b"NPA\x01\0\0\0\x01\0\0\0\x01\0\0\0\x01\x01".to_vec();
        for field in [1, 0, 1, 0, 0, index.len()] {
            out.extend((field as u32).to_le_bytes());
        }
        out.extend(index);
        out.extend(packed);
        out
    }
    #[test]
    fn the_program_gives_the_tables_and_a_game_without_faces_uses_the_default_font() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let write = |name: &str, bytes: &[u8]| std::fs::write(dir.path().join(name), bytes);
        write("system.npa", &archive("system.ini", "[スクリプト]\nstart=nss/boot.nss\n"))?;
        let script = "chapter main\n{\n\tCreateColor(\"a\", 100, 0, 0, 1024, 576, \"BLACK\");\n}\n";
        write("nss.npa", &archive("boot.nss", script))?;
        write("helper.exe", b"MZ")?;
        let plan = || {
            let root = SourcePath::local(dir.path());
            detect(&root, &listing(&root)?, "game")
        };
        let error = format!("{:#}", plan().unwrap_err());
        assert!(error.contains("own program file (.exe) is missing"), "{error}");

        let mut program = b"MZ".to_vec();
        program.extend((0..=255u8).map(|i| i.wrapping_add(1)));
        write("game.exe", &program)?;
        let project = plan()?.unwrap().project;
        assert_eq!(project["canvas"], json!([1024, 576]));
        let config = &project["clients"][0]["config"];
        assert_eq!(config["archive_material"]["program"], "game.exe");
        assert_eq!(config["font_sources"], json!({}));
        assert_eq!(config["font"], "default");
        Ok(())
    }
}
