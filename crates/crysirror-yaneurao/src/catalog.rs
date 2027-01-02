// SPDX-License-Identifier: MPL-2.0
//! Native gallery and replay indices are independent of SCR label order.
use super::*;

#[derive(Default)]
pub(super) struct Catalog {
    cg: Vec<String>,
    replay: Vec<(String, String)>,
}
impl Catalog {
    pub fn read(t: &calendar::Tables) -> Result<Self> {
        let mut c = Self::default();
        for n in 0..512 {
            let name = t.name(0xbf4d8 + n * 4)?;
            if name.is_empty() {
                break;
            }
            ensure!(!name.contains(['/', '\\', ':']), "invalid gallery name");
            c.cg.push(name);
        }
        for n in 0..248 {
            let at = 0xc21d0 + 16 * n;
            let id = t.word(at)? as u16;
            if id == 0xffff {
                break;
            }
            ensure!(id as usize == n, "unexpected replay table order");
            let name = t.name(at + 8)?;
            let title = t.caption(at + 12)?;
            c.replay.push((name, title));
        }
        Ok(c)
    }
    pub fn mark(&self, file: &mut save::File, name: &str, replay: bool) {
        let id = if replay {
            self.replay.iter().position(|(key, _)| key == name)
        } else {
            self.cg
                .iter()
                .position(|key| key.eq_ignore_ascii_case(name))
        };
        if let Some(n) = id {
            file.mark(replay, n)
        }
    }
    pub fn items<'a>(&'a self, file: &save::File, replay: bool) -> Vec<(&'a str, &'a str)> {
        if replay {
            self.replay
                .iter()
                .enumerate()
                .filter(|(i, (key, _))| !key.is_empty() && file.unlocked(true, *i))
                .map(|(_, (name, title))| (name.as_str(), title.as_str()))
                .collect()
        } else {
            self.cg
                .iter()
                .enumerate()
                .filter(|(i, _)| file.unlocked(false, *i))
                .map(|(_, name)| (name.as_str(), name.as_str()))
                .collect()
        }
    }
}
impl Player {
    pub(super) fn enabled(&self, n: usize) -> bool {
        match n {
            0 => true,
            1 => self.has_slots(),
            2 => self.file.has_cg(),
            3 => self.file.finished(),
            _ => false,
        }
    }
    pub(super) fn browse(
        &mut self,
        h: &mut dyn HostServices,
        keys: u64,
        [x, y]: [i32; 2],
    ) -> Result<()> {
        let replay = self.state.page == Page::Replay;
        if keys & (buttons::MOUSE_RIGHT | buttons::ESCAPE) != 0 {
            if self.state.preview {
                self.state.preview = false;
                self.dirty = true;
                return Ok(());
            }
            return self.enter_title(h);
        }
        let items = self.catalog.items(&self.file, replay);
        let len = items.len();
        if len == 0 {
            return Ok(());
        }
        let old = self.state.selected;
        let mut n = old.min(len - 1);
        let step = if self.state.preview { 1 } else { 10 };
        if keys & buttons::LEFT != 0 {
            n = n.saturating_sub(step)
        }
        if keys & buttons::RIGHT != 0 {
            n = (n + step).min(len - 1)
        }
        if keys & buttons::UP != 0 {
            n = (n + len - 1) % len
        }
        if keys & buttons::DOWN != 0 {
            n = (n + 1) % len
        }
        if keys & buttons::MOUSE_LEFT != 0 && !self.state.preview {
            if y >= 440 {
                if x < 200 {
                    n = n.saturating_sub(10)
                } else if x >= 440 {
                    n = (n + 10).min(len - 1)
                } else {
                    return self.enter_title(h);
                }
                self.state.selected = n;
                self.dirty = true;
                return Ok(());
            }
            if !(48..592).contains(&x) || !(60..440).contains(&y) {
                return Ok(());
            }
            n = n / 10 * 10 + ((y - 60) / 38) as usize;
            if n >= len {
                return Ok(());
            }
        }
        self.state.selected = n;
        self.dirty |= old != n;
        if keys & ADVANCE != 0 {
            self.dirty = true;
            if replay {
                let name = items[n].0.to_owned();
                self.state.calendar = Default::default();
                self.state.cpu = Cpu::default();
                self.state.replaying = true;
                self.label(&name)?;
            } else {
                self.state.preview = !self.state.preview;
            }
        }
        Ok(())
    }
}
