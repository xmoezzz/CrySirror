// SPDX-License-Identifier: MPL-2.0
//! AX optional records. DSINDEX counts offsets, VARFIX counts bytes.
use super::*;

type Keys = BTreeMap<(usize, i32), i32>;
#[derive(Default, Debug)]
pub struct Options {
    pub strings: Option<Arc<Keys>>,
    pub fixed: BTreeMap<usize, V>,
}

impl Options {
    pub fn parse(mut bytes: &[u8], data: &[u8], vars: usize) -> Result<Self> {
        let mut result = Self::default();
        let mut budget = ax::MAX as usize;
        let word = |b: &[u8]| u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
        while !bytes.is_empty() {
            ensure!(bytes.len() >= 4, "short AX option");
            let tag = word(bytes);
            let count = tag >> 16;
            let kind = tag & 65535;
            if kind == 0 {
                break;
            }
            let size = if kind == 1 { count * 4 } else { count };
            let body = bytes.get(4..4 + size).context("truncated AX option")?;
            bytes = &bytes[4 + size..];
            match kind {
                1 => {
                    let mut keys = Keys::new();
                    for offset in body.as_chunks::<4>().0 {
                        let at = word(offset);
                        let text = data.get(at..).context("DSINDEX offset")?;
                        let n = text
                            .iter()
                            .take(budget)
                            .position(|&b| b == 0)
                            .context("DSINDEX string bounds")?;
                        budget -= n + 1;
                        let sum = text[..n].iter().enumerate().fold(0i32, |s, (i, &b)| {
                            s.wrapping_add(i as i32 + 1 + 7 * b as i32)
                        });
                        keys.entry((n + 1, sum)).or_insert(at as i32);
                    }
                    result.strings = Some(Arc::new(keys));
                    // 3.8b2 advances the option cursor by count / 4 words.
                    // A zero there terminates option loading before VARFIX.
                    // Never interpret other DS offsets as record headers.
                    if count > 0 && word(&body[(count / 4) * 4..]) == 0 {
                        break;
                    }
                }
                2 => {
                    ensure!(size == 8 && word(body) < vars, "invalid AX fixed variable");
                    let v = match word(&body[4..]) {
                        1 => V::Label(u32::MAX),
                        2 => V::S(String::new()),
                        3 => V::F(0.),
                        4 => V::I(0),
                        5 => V::Object(0),
                        8 => V::Wide(0),
                        t => bail!("unknown AX variable type {t}"),
                    };
                    result.fixed.insert(word(body), v);
                }
                _ => bail!("unsupported AX option {kind}"),
            }
        }
        Ok(result)
    }
}

pub fn parse_map(
    bytes: &[u8],
    utf8: bool,
    keys: &Keys,
    strict: bool,
) -> Result<Option<BTreeMap<i32, String>>> {
    let text = ax::decode(bytes.split(|&b| b == 0).next().unwrap_or_default(), utf8)?;
    let mut values = BTreeMap::new();
    let mut seen = false;
    for record in text.split("&&&&dsmap:").skip(1) {
        let Some((header, value)) = record.split_once('\n') else {
            return Ok(None);
        };
        let mut fields = header.trim_end().split(',');
        let length = fields.next().and_then(|s| s.parse().ok());
        // Offsets may move between builds. Match the original byte length and sum.
        let sum = fields.nth(1).and_then(|s| s.parse().ok());
        seen = true;
        if let Some(&at) = length.zip(sum).and_then(|k| keys.get(&k)) {
            let value = value
                .strip_suffix("\r\n")
                .or_else(|| value.strip_suffix('\n'))
                .unwrap_or(value);
            values.entry(at).or_insert_with(|| value.to_owned());
        } else if strict {
            return Ok(None);
        }
    }
    Ok(seen.then_some(values))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_validate_byte_and_word_counts() {
        for words in [
            &[0x10001u32][..],
            &[0x10001, 2],
            &[0x80002, 1, 2],
            &[0x40002, 0],
        ] {
            let bytes: Vec<_> = words.iter().flat_map(|n| n.to_le_bytes()).collect();
            assert!(Options::parse(&bytes, b"x\0", 1).is_err());
        }
    }

    #[test]
    fn map_matches_source_bytes_once() -> Result<()> {
        let bytes = [1, 0, 2, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0];
        let opts = Options::parse(&bytes, b"ab\0ba\0", 0)?;
        let keys = opts.strings.unwrap();
        let bytes = b"&&&&dsmap:3,3,1368\r\nfirst\r\nline\r\n&&&&dsmap:3,0,1368\r\nsecond\r\n";
        let values = parse_map(bytes, true, &keys, true)?.unwrap();
        assert_eq!(values, BTreeMap::from([(0, "first\r\nline".to_owned())]));
        Ok(())
    }
}
