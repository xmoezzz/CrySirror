// SPDX-License-Identifier: MPL-2.0
//! Note selection aliases a variable cell. Retain the previous selection,
//! not a copied buffer, for noteunsel.
use super::*;
type Slot = (usize, usize);
#[derive(Default, Serialize, Deserialize)]
pub struct Selection {
    current: Option<Slot>,
    previous: Option<Slot>,
}
fn lines(s: &str) -> impl Iterator<Item = &str> {
    s.split_inclusive('\n')
}
impl Machine {
    pub fn text_cell(&self, (id, i): Slot) -> Result<&str> {
        match self.vars.get(id).and_then(|a| a.cells.get(i)) {
            Some(V::S(v)) => Ok(v),
            _ => bail!("expected a string cell"),
        }
    }
    pub fn selected(&self) -> Result<Slot> {
        self.selection.current.context("no selected note")
    }
    pub fn query_note(&self, k: i32, v: &[V], utf8: bool) -> Result<V> {
        let s = self.text_cell(self.selected()?)?;
        if k == 14 {
            return Ok(V::I(match arg(v, 0, 0) {
                0 => lines(s).count() as i32,
                1 => value::encoded(s, utf8).len() as i32,
                _ => bail!("unknown noteinfo mode"),
            }));
        }
        let needle = string(v, 0)?;
        let mode = arg(v, 1, 0);
        ensure!((0..=2).contains(&mode), "bad notefind mode");
        let i = lines(s).position(|line| {
            let row = line.trim_end_matches(['\r', '\n']);
            match mode {
                0 => row == needle,
                1 => row.starts_with(&needle),
                _ => row.contains(&needle),
            }
        });
        Ok(V::I(i.map_or(-1, |n| n as i32)))
    }
    pub fn note(
        &mut self,
        p: &Program,
        mut host: Option<&mut command::Host<'_>>,
        k: i32,
        s: &mut &[Token],
    ) -> Result<()> {
        match k {
            0x22 => {
                let t = take(s)?;
                let slot = self.address(p, host.as_deref_mut(), t, s, 0)?;
                if self.text_cell(slot).is_err() {
                    self.set(slot.0, slot.1, vec![V::S(String::new())])?;
                }
                self.selection.previous = self.selection.current.replace(slot);
            }
            0x28 => self.selection.current = self.selection.previous,
            0x23 | 0x24 => {
                let v = self.args(p, host.as_deref_mut(), s, false, 0)?;
                let slot = self.selected()?;
                let mut old = self.text_cell(slot)?.to_string();
                let idx = if k == 0x23 {
                    arg(&v, 1, -1)
                } else {
                    arg(&v, 0, 0)
                };
                let n = if idx < 0 {
                    lines(&old).count()
                } else {
                    idx as usize
                };
                let at = lines(&old).take(n).map(str::len).sum::<usize>();
                if at == old.len() && idx >= 0 && n > lines(&old).count() {
                    return Ok(());
                }
                let replace = k == 0x24 || arg(&v, 2, 0) != 0;
                let end = at
                    + if replace {
                        lines(&old[at..]).next().map_or(0, str::len)
                    } else {
                        0
                    };
                let mut insert = String::new();
                if k == 0x23 {
                    if at == old.len() && at != 0 && !old.ends_with('\n') {
                        insert.push_str("\r\n");
                    }
                    insert.push_str(&string(&v, 0)?);
                    insert.push_str("\r\n");
                }
                old.replace_range(at..end, &insert);
                self.set(slot.0, slot.1, vec![V::S(old)])?;
            }
            0x29 | 0x2b => {
                let t = take(s)?;
                let (id, i) = self.address(p, host.as_deref_mut(), t, s, 0)?;
                let v = self.args(p, host.as_deref_mut(), s, false, 0)?;
                let text = if k == 0x29 {
                    let row = arg(&v, 1, 0) as usize;
                    lines(self.text_cell(self.selected()?)?)
                        .nth(row)
                        .unwrap_or("")
                        .trim_end_matches(['\r', '\n'])
                        .to_owned()
                } else {
                    let old = self.text_cell((id, i))?;
                    let needle = string(&v, 1)?;
                    let replacement = string(&v, 2)?;
                    ensure!(!needle.is_empty(), "empty strrep pattern");
                    let n = old.matches(&needle).count();
                    ensure!(
                        n.checked_mul(replacement.len())
                            .is_some_and(|len| len <= 1 << 20),
                        "strrep output limit"
                    );
                    let result = old.replace(&needle, &replacement);
                    self.stat = n as i32;
                    result
                };
                self.set(id, i, vec![V::S(text)])?;
            }
            0x2a => {
                let t = take(s)?;
                let slot = self.address(p, host.as_deref_mut(), t, s, 0)?;
                let mut depth = 0;
                let end = s
                    .iter()
                    .enumerate()
                    .find_map(|(i, t)| {
                        if i > 0 && depth == 0 && t.comma {
                            return Some(i);
                        }
                        if t.is(0, 40) {
                            depth += 1
                        } else if t.is(0, 41) {
                            depth -= 1
                        }
                        None
                    })
                    .context("split needs a destination")?;
                let input = self.args(p, host.as_deref_mut(), &mut &s[..end], false, 0)?;
                *s = &s[end..];
                let sep = string(&input, 1)?;
                ensure!(!sep.is_empty(), "empty split separator");
                let mut dst = vec![];
                while !s.is_empty() {
                    let t = take(s)?;
                    dst.push(self.address(p, host.as_deref_mut(), t, s, 0)?);
                }
                let parts = self
                    .text_cell(slot)?
                    .split(&sep)
                    .take(65537)
                    .map(|s| V::S(s.to_owned()))
                    .collect::<Vec<_>>();
                ensure!(parts.len() <= 65536, "too many split fields");
                self.stat = parts.len() as i32;
                for (j, &(id, i)) in dst.iter().enumerate() {
                    let values = if j >= parts.len() {
                        vec![V::S(String::new())]
                    } else if j + 1 == dst.len() {
                        parts[j..].to_vec()
                    } else {
                        vec![parts[j].clone()]
                    };
                    self.set(id, i, values)?;
                }
            }
            _ => bail!("bad HSP note command"),
        }
        Ok(())
    }
}
