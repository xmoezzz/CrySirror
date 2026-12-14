//! Checked code-relative addresses for Silky's MES/LIB instruction stream.
pub(crate) mod machine;
use crate::profile;
use anyhow::{Context, Result, ensure};

fn string_at<'a>(bytes: &mut &'a [u8]) -> Result<&'a [u8]> {
    let end = bytes
        .iter()
        .take(1024)
        .position(|&c| c == 0)
        .context("unterminated MES text")?;
    let (field, rest) = bytes.split_at(end);
    *bytes = &rest[1..];
    Ok(field)
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Instruction<'a> {
    pub(crate) pc: usize,
    pub(crate) op: u8,
    pub(crate) integer: i32,
    pub(crate) string: &'a [u8],
}

impl Instruction<'_> {
    pub(crate) fn int(self, expected: i32) -> bool {
        self.op == 0x32 && self.integer == expected
    }
}

pub(crate) fn instruction<'a>(
    code: &'a [u8],
    pc: usize,
    cursor: &mut &'a [u8],
) -> Result<Instruction<'a>> {
    let (&op, rest) = cursor.split_first().context("truncated MES instruction")?;
    *cursor = rest;
    let mut ins = Instruction {
        pc,
        op,
        ..Default::default()
    };
    match op {
        10 | 11 | 51 => ins.string = string_at(cursor)?,
        1 | 20 | 21 | 22 | 25 | 26 | 27 | 50 => {
            let (argument, rest) = cursor.split_at_checked(4).context("short MES operand")?;
            ins.integer = i32::from_be_bytes(argument.try_into()?);
            *cursor = rest;
        }
        28 => {
            let (&argument, rest) = cursor.split_first().context("short MES byte")?;
            ins.integer = i32::from(argument);
            *cursor = rest;
        }
        _ => {}
    }
    ensure!(pc < code.len(), "MES instruction outside module");
    Ok(ins)
}

#[derive(Debug)]
pub(crate) struct Module {
    name: String,
    bytes: Vec<u8>,
    body: usize,
    pub(crate) digest: [u8; 32],
    starts: Vec<u32>,
    labels: Vec<u32>,
}

#[derive(Clone, Copy)]
pub(crate) enum ChoiceIndex {
    AfterMarker,
    PrimaryLabel,
}

impl Module {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn parse(name: &str, bytes: Vec<u8>) -> Result<Self> {
        Self::checked(name, bytes, ChoiceIndex::AfterMarker)
    }

    pub(crate) fn checked(name: &str, bytes: Vec<u8>, index: ChoiceIndex) -> Result<Self> {
        ensure!(
            bytes.len() <= 2 << 20,
            "{name}: module exceeds profile limit"
        );
        let code = profile::code(&bytes).with_context(|| format!("{name}: MES header"))?;
        let body = bytes.len() - code.len();
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(&bytes).into();
        let primary_end = 8 + 4 * u32::from_le_bytes(bytes[..4].try_into()?) as usize;
        let secondary: Vec<_> = bytes[primary_end..body].chunks_exact(4)
            .map(|v| u32::from_le_bytes(v.try_into().unwrap())).collect();
        let mut seen_secondary = vec![false; secondary.len()];
        let labels: Vec<u32> = bytes[8..primary_end]
            .chunks_exact(4)
            .map(|v| u32::from_le_bytes(v.try_into().unwrap()))
            .collect();
        let mut starts = Vec::new();
        let mut targets = Vec::new();
        let mut seen = vec![false; labels.len()];
        let mut cursor = code;
        while !cursor.is_empty() {
            let pc = code.len() - cursor.len();
            let op = cursor[0];
            ensure!(
                matches!(op, 0x00..=0x06 | 0x0a..=0x11 | 0x14..=0x1c |
                0x32..=0x43),
                "{name}:{pc:#x}: unsupported MES opcode {op:#04x}"
            );
            let ins = instruction(code, pc, &mut cursor)
                .with_context(|| format!("{name}:{pc:#x}: decoding opcode {op:#04x}"))?;
            starts.push(pc as u32);
            match ins.op {
                0x14..=0x16 | 0x1b => targets.push((pc, ins.op, ins.integer)),
                0x1a => {
                    let id = ins.integer as usize;
                    // 1a identifies a choice, it does not branch. Some compilers
                    // fill this index from the primary table instead of PC+5.
                    let target = match index {
                        ChoiceIndex::AfterMarker => (code.len() - cursor.len()) as u32,
                        ChoiceIndex::PrimaryLabel => {
                            ensure!(cursor.first() == Some(&0x19), "{name}:{pc:#x}: expected label after choice");
                            *labels.get(id).context("choice primary label outside table")?
                        }
                    };
                    ensure!(secondary.get(id) == Some(&target) && !seen_secondary[id],
                        "{name}:{pc:#x}: choice label does not match header");
                    seen_secondary[id] = true;
                }
                0x19 => {
                    let id = ins.integer as usize;
                    ensure!(
                        labels.get(id) == Some(&(pc as u32)),
                        "{name}:{pc:#x}: label {} does not match header",
                        ins.integer
                    );
                    seen[id] = true;
                }
                _ => {}
            }
        }
        ensure!(
            seen.iter().chain(&seen_secondary).all(|&present| present),
            "{name}: missing label instruction"
        );
        for (pc, op, target) in targets {
            ensure!(
                target >= 0 && starts.binary_search(&(target as u32)).is_ok(),
                "{name}:{pc:#x}: opcode {op:#04x} targets {target:#x} outside instruction boundaries"
            );
        }
        Ok(Self {
            name: name.to_owned(),
            bytes,
            body,
            digest,
            starts,
            labels,
        })
    }

    pub(crate) fn code(&self) -> &[u8] {
        &self.bytes[self.body..]
    }

    pub(crate) fn label(&self, id: usize) -> Result<usize> {
        self.labels
            .get(id)
            .map(|&pc| pc as usize)
            .with_context(|| format!("{}: no label {id}", self.name))
    }

    pub(crate) fn fetch(&self, pc: usize) -> Result<(Instruction<'_>, usize)> {
        let index = u32::try_from(pc)
            .ok()
            .and_then(|p| self.starts.binary_search(&p).ok())
            .with_context(|| format!("{}:{pc:#x}: invalid instruction PC", self.name))?;
        let end = self
            .starts
            .get(index + 1)
            .map_or(self.code().len(), |&p| p as usize);
        let mut cursor = &self.code()[pc..end];
        let ins = instruction(self.code(), pc, &mut cursor)?;
        Ok((ins, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(body: &[u8]) -> Vec<u8> {
        [vec![0; 8], body.to_vec()].concat()
    }

    #[test]
    #[ignore = "requires external unpacked Fuyukuru modules"]
    fn installed_indexed_modules() -> Result<()> {
        let mut checked = 0;
        for entry in std::fs::read_dir(std::env::var("FUYUKURU_SCRIPTS")?)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_ascii_uppercase();
            if name == "_SAMPLE.MES" || !name.ends_with(".MES") && !name.ends_with(".LIB") { continue; }
            let m = Module::checked(&name, std::fs::read(entry.path())?, ChoiceIndex::PrimaryLabel)?;
            if name == "LIBLARY.LIB" { machine::Library::load(m)?; }
            checked += 1;
        }
        assert_eq!(checked, 58);
        Ok(())
    }

    #[test]
    fn secondary_indices_have_one_verified_layout_per_profile() {
        let mut fixture = vec![2,0,0,0, 1,0,0,0, 0,0,0,0, 10,0,0,0, 0,0,0,0,
                               0x19,0,0,0,0, 0x1a,0,0,0,0, 0x19,0,0,0,1, 0];
        let indexed = |b| Module::checked("test", b, ChoiceIndex::PrimaryLabel);
        assert!(indexed(fixture.clone()).is_ok());
        assert!(Module::parse("test", fixture.clone()).is_err());
        fixture[16] = 10;
        assert!(Module::parse("test", fixture.clone()).is_ok());
        assert!(indexed(fixture.clone()).is_err());
        for bad in [1, 5, 11, 255] {
            fixture[16] = bad;
            assert!(indexed(fixture.clone()).is_err());
            assert!(Module::parse("test", fixture.clone()).is_err());
        }
        fixture[16] = 0;
        fixture[29] = 2;
        assert!(indexed(fixture).is_err());
    }

    #[test]
    fn multiplication_leaves_the_following_bitwise_or_as_an_instruction() {
        let module = Module::parse("expression", script(&[0x36, 0x3d, 0])).unwrap();
        assert_eq!(module.fetch(0).unwrap().1, 1);
        assert_eq!(module.fetch(1).unwrap().0.op, 0x3d);
    }

    #[test]
    fn loaded_addresses_are_code_relative_and_branches_cannot_enter_operands() {
        let mut bytes = vec![1, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0];
        bytes.extend_from_slice(&[0x15, 0, 0, 0, 5, 0x19, 0, 0, 0, 0, 0]);
        let module = Module::parse("fixture", bytes.clone()).unwrap();
        assert_eq!(module.label(0).unwrap(), 5);
        assert_eq!(module.fetch(5).unwrap().1, 10);
        assert!(module.fetch(6).is_err());
        bytes[16] = 4;
        assert!(
            Module::parse("fixture", bytes)
                .unwrap_err()
                .to_string()
                .contains("boundaries")
        );
    }

    #[test]
    fn damaged_operands_and_unknown_instructions_report_module_and_pc() {
        for code in [&[0, 0x32, 1][..], &[0, 0x33, b'a'], &[0, 0xff]] {
            let error = format!("{:#}", Module::parse("broken", script(code)).unwrap_err());
            assert!(error.contains("broken:0x1"), "{error}");
        }
        assert!(Module::parse("bad table", vec![255; 12]).is_err());
    }

    #[test]
    fn installed_story_and_library_validate_when_available() {
        let Some(dir) = std::env::var_os("KIMATEN_SCENE_SCRIPTS") else {
            return;
        };
        for (name, expected) in [("01.MES", 492), ("01_02.MES", 761), ("LIBLARY.LIB", 0)] {
            let data = std::fs::read(std::path::Path::new(&dir).join(name)).unwrap();
            let module = Module::parse(name, data).unwrap();
            assert_eq!(module.labels.len(), expected);
            if name == "01.MES" {
                assert_eq!(module.label(142).unwrap(), 0xa2ee);
                assert_eq!(module.fetch(0xa3c8).unwrap().0.op, 0x18);
            }
        }
    }
}
