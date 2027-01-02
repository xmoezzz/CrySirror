// SPDX-License-Identifier: MPL-2.0
use super::*;

fn word(r: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        r.get(at..at + 2).context("short SCD operand")?.try_into()?,
    ))
}
fn string(r: &[u8], start: usize) -> Result<String> {
    let bytes = r.get(start..).context("short SCD buffer")?;
    decode(bytes.split(|b| *b == 0).next().unwrap_or_default())
}
fn flag(n: u16) -> Result<u16> {
    ensure!(n < 640, "invalid SCD flag {n}");
    Ok(n)
}
fn jump(r: &[u8], offset: usize, pc: usize) -> Result<usize> {
    let target = word(r, offset + 2)? as usize;
    match r[offset] {
        0 => Ok(target),
        1 => Ok(pc + target),
        mode => bail!("SCD jump mode {mode}"),
    }
}
// The dispatch table uses a record index. Text has a variable byte length,
// whereas choice captions occupy fixed buffers even on a two-choice page.
pub(super) fn parse(bytes: &[u8]) -> Result<Vec<Op>> {
    ensure!(
        word(bytes, 2)? == 4 && word(bytes, 0)? as usize + 4 == bytes.len(),
        "bad SCD header"
    );
    let mut rest = &bytes[4..];
    let mut ops = Vec::new();
    while !rest.is_empty() {
        let n = *rest.get(1).context("truncated SCD header")? as usize;
        ensure!(
            n >= 2 && n <= rest.len() && ops.len() < 4096,
            "invalid SCD record {}",
            ops.len()
        );
        let (r, next) = rest.split_at(n);
        rest = next;
        let op = r[0];
        let arg = || word(r, 2);
        let item = match op {
            0 => Op::Return,
            1 | 2 => Op::Line(string(r, 4)?),
            3 => Op::ClearText,
            4 => Op::Branch(flag(arg()?)?, word(r, 4)?.into(), jump(r, 8, ops.len())?),
            5 => Op::Jump(jump(r, 2, ops.len())?),
            6 | 8 | 10..=12 => {
                // The layer operand is independent of the portrait anchor.
                let (layer, x) = match op {
                    6 => (0, 320),
                    8 => (4, 320),
                    _ => {
                        arg()?;
                        ensure!((1..=3).contains(&r[2]), "bad SCD actor layer");
                        (usize::from(r[2]), 160 * i32::from(13 - op))
                    }
                };
                let name = string(r, 8)?;
                ensure!(!name.contains(['/', '\\', ':']), "bad gr name");
                Op::Image(layer, x, format!("gr/{name}"))
            }
            7 => Op::Clear(0),
            9 => Op::Clear(4),
            13 => {
                arg()?;
                ensure!((1..=3).contains(&r[3]), "bad SCD clear layer");
                Op::Clear(r[3] as usize)
            }
            14 => {
                arg()?;
                Op::Effect(r[2], r[3])
            }
            15 | 16 | 25 => {
                let name = string(r, 4)?;
                ensure!(!name.contains(['/', '\\', ':']), "bad sound name");
                let (channel, bank) = if op == 16 { (2, "v") } else { (1, "gr") };
                Op::Audio(channel, format!("{bank}/{name}.wav"), op == 25)
            }
            17 => Op::Cd(arg()? as u8),
            18 => Op::Stop(0),
            19 => Op::Flag(flag(arg()?)?, None),
            20 | 21 => Op::Flag(
                flag(arg()?)?,
                Some(i32::from(word(r, 4)?) * if op == 20 { 1 } else { -1 }),
            ),
            22 => Op::Delay(arg()?),
            23 => {
                let count = usize::from(arg()?);
                ensure!((1..=3).contains(&count), "bad SCD choice count");
                let mut items = vec![];
                for i in 0..count {
                    let at = 4 + i * 56;
                    let caption = string(r.get(at..at + 52).context("short SCD choice")?, 0)?;
                    items.push((caption, jump(r, at + 52, ops.len())?));
                }
                Op::Select(items)
            }
            24 => Op::Scene(arg()?),
            26 => Op::Stop(1),
            27 => Op::Shake(arg()?, word(r, 4)?),
            28 => Op::Mark(flag(arg()?)?),
            29 => Op::Day(arg()?),
            30 => Op::Interlude(arg()?),
            31 => Op::Finish,
            32 => Op::Ending,
            _ => bail!("unsupported SCD opcode {op:#x} at {}", ops.len()),
        };
        ops.push(item);
    }
    Ok(ops)
}

pub(super) fn validate(scripts: &BTreeMap<u16, Vec<Op>>) -> Result<()> {
    for (&id, ops) in scripts {
        for (pc, op) in ops.iter().enumerate() {
            let valid = match op {
                Op::Jump(n) | Op::Branch(_, _, n) => *n < ops.len(),
                Op::Select(items) => items.iter().all(|(_, n)| *n < ops.len()),
                Op::Scene(n) => scripts.contains_key(n),
                _ => true,
            };
            ensure!(valid, "bad SCD target in script {id} record {pc}");
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn record_operands() {
        let ops = parse(&[
            18, 0, 4, 0, 19, 4, 0, 1, 5, 8, 1, 0, 1, 0, 0, 0, 1, 6, 0, 0, b'X', 0,
        ])
        .unwrap();
        assert!(matches!(ops.as_slice(),[Op::Flag(256,None),Op::Jump(2),Op::Line(s)] if s=="X"));
        for r in [
            &[2, 0, 4, 0, 6, 2][..],
            &[2, 0, 4, 0, 0, 0],
            &[4, 0, 4, 0, 19, 4, 128, 2],
        ] {
            assert!(parse(r).is_err())
        }
    }

    #[test]
    fn choice_targets_are_records_not_byte_offsets() {
        let mut file = vec![0; 4 + 172 + 2];
        file[..8].copy_from_slice(&[174, 0, 4, 0, 23, 172, 2, 0]);
        for (i, ch) in [b'A', b'B'].into_iter().enumerate() {
            file[8 + 56 * i] = ch;
            file[62 + 56 * i] = i as u8;
        }
        file[177] = 2;
        let code = parse(&file).unwrap();
        assert!(
            matches!(&code[0],Op::Select(items) if items==&[("A".to_owned(),0),("B".to_owned(),1)])
        );
        validate(&BTreeMap::from([(0, code)])).unwrap();
        file[62] = 172;
        assert!(validate(&BTreeMap::from([(0, parse(&file).unwrap())])).is_err());
    }

    #[test]
    fn portrait_anchor_does_not_select_the_layer() {
        let mut data = vec![48, 0, 4, 0, 10, 44, 2, 0];
        data.resize(48, 0);
        data.extend([13, 4, 0, 2]);
        assert!(matches!(
            parse(&data).unwrap().as_slice(),
            [Op::Image(2, 480, _), Op::Clear(2)]
        ));
    }
}
