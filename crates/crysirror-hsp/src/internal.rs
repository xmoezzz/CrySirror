// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_scene::easing::{Curve, Side, ease};
#[derive(Default, Serialize, Deserialize)]
pub struct Internals {
    #[serde(skip)]
    pub external: Option<Box<dyn crysirror_core::service::DesktopRequestJob>>,
    #[serde(default)]
    pub automation: automation::Automation,
    #[serde(default)]
    pub display: Option<bool>,
    #[serde(default)]
    pub media: BTreeMap<String, desktop::Device>,
    #[serde(default)]
    pub addresses: pointers::Addresses,
    #[serde(default)]
    pub stick_last: i32,
    #[serde(default)]
    pub extended: u64,
    #[serde(skip)]
    pub extended_pressed: u64,
    #[serde(default)]
    pub translations: BTreeMap<i32, String>,
    pub sorted: Vec<usize>,
    pub range: [f64; 2],
    pub curve: i32,
    pub directory: String,
    #[serde(default)]
    pub pack: Vec<String>,
    #[serde(skip)]
    pub mounted: BTreeMap<String, Arc<crysirror_resource::ArchiveMount>>,
    pub command_line: String,
    pub properties: BTreeMap<usize, i32>,
    pub entry: Option<String>,
    pub next: Option<(String, String)>,
    pub clear: [i32; 2],
    pub touch: Option<[i32; 2]>,
    pub memory: Option<Vec<u8>>,
    pub strsize: i32,
    pub error: i32,
    pub dialog: bool,
    pub exit_handler: Option<(u32, bool, bool)>,
    pub close_pending: bool,
    pub interrupt_window: i32,
    pub commands: BTreeMap<i32, (u32, bool, bool)>,
    pub commands_disabled: bool,
    pub resumes: BTreeMap<usize, (bool, Option<u64>)>,
    pub error_handler: Option<(u32, bool, bool)>,
    pub irq: [i32; 3],
    pub callbacks: [Option<(u32, bool, bool)>; 2],
    pub aliases: BTreeMap<usize, (usize, usize)>,
}
impl Internals {
    pub fn ease(&self, v: &[V], float: bool) -> Result<V> {
        let input = v.first().context("missing ease time")?;
        let t = if float {
            let scale = v.get(1).map_or(1., V::float);
            if scale == 0. {
                return Ok(V::F(0.));
            }
            input.float() / scale
        } else {
            let n = arg(v, 1, -1);
            input.int() as f64 / if n > 0 { n as f64 } else { 4096. }
        };
        let mirroring = self.curve & 4096 != 0;
        let reverse = mirroring && (t.trunc() as i32) & 1 != 0;
        let t = if mirroring {
            t.fract()
        } else {
            t.clamp(0., 1.)
        };
        let n = self.curve & 4095;
        let u = match n {
            1..=12 => ease(
                [Curve::Quad, Curve::Cubic, Curve::Quart, Curve::Bounce][(n as usize - 1) / 3],
                [Side::In, Side::Out, Side::InOut][(n as usize - 1) % 3],
                t,
            ),
            13..=15 => {
                let x = match n {
                    13 => 1. - t,
                    14 => t,
                    _ => (2. * t - 1.).abs(),
                };
                let phase = 8. * x * x;
                let tri = if phase as i32 & 1 == 0 {
                    phase.fract()
                } else {
                    1. - phase.fract()
                };
                x * (tri - 0.5)
            }
            _ => t,
        };
        let [lo, hi] = self.range;
        let result = if reverse {
            hi + (lo - hi) * u
        } else {
            lo + (hi - lo) * u
        };
        Ok(if float {
            V::F(result)
        } else {
            V::I(result as i32)
        })
    }
}
pub fn path_part(mut name: String, mode: i32) -> String {
    if mode & 16 != 0 {
        name.make_ascii_lowercase()
    }
    let split = name.rfind(['\\', '/']).map_or(0, |i| i + 1);
    let (directory, file) = name.split_at(split);
    let suffix = file.rfind('.').map_or("", |i| &file[i..]);
    let base = if mode & 8 != 0 {
        file
    } else if mode & 32 != 0 {
        directory
    } else {
        &name
    };
    match mode & 7 {
        1 => base.strip_suffix(suffix).unwrap_or(base),
        2 => suffix,
        _ => base,
    }
    .to_owned()
}
impl Machine {
    pub fn sort(
        &mut self,
        p: &Program,
        h: &mut command::Host,
        k: i32,
        s: &mut &[Token],
    ) -> Result<()> {
        let t = take(s)?;
        let (id, at) = self.address(p, Some(h), t, s, 0)?;
        let v = self.args(p, Some(h), s, false, 0)?;
        let n = arg(&v, 1, 0);
        if k == 0x30 {
            ensure!(!self.internal.sorted.is_empty(), "sortget before sort");
            let i = self.internal.sorted.get(n as usize).copied().unwrap_or(0);
            return self.set(id, at, vec![V::I(i as i32)]);
        }
        let cells = &self.vars[id].cells;
        let mut entries: Vec<V> = if k == 0x2f {
            let V::S(text) = &cells[at] else {
                bail!("sortnote expects a string")
            };
            text.lines()
                .take(65537)
                .map(|l| V::S(l.to_owned()))
                .collect()
        } else {
            ensure!(self.vars[id].dim[1] == 0, "sort expects a vector");
            cells.clone()
        };
        ensure!(
            !entries.is_empty() && entries.len() <= 65536,
            "sort size limit"
        );
        let mut order = (0..entries.len()).collect::<Vec<_>>();
        if k == 0x2d {
            ensure!(
                entries.iter().all(|v| matches!(v, V::I(_) | V::F(_))),
                "sortval expects numbers"
            );
            order.sort_by(|&x, &y| entries[x].float().total_cmp(&entries[y].float()));
        } else {
            ensure!(
                entries.iter().all(|v| matches!(v, V::S(_))),
                "sortstr expects strings"
            );
            let keys = entries
                .iter()
                .map(|v| value::encoded(&v.text(), p.utf8))
                .collect::<Vec<_>>();
            order.sort_by(|&x, &y| keys[x].cmp(&keys[y]));
        }
        if n != 0 {
            order.reverse();
        }
        let values = if k == 0x2f {
            let mut s = String::new();
            for &i in &order {
                s.push_str(&entries[i].text());
                s.push_str("\r\n");
            }
            vec![V::S(s)]
        } else {
            order
                .iter()
                .map(|&i| std::mem::replace(&mut entries[i], V::Omitted))
                .collect()
        };
        self.set(id, if k == 0x2f { at } else { 0 }, values)?;
        self.internal.sorted = order;
        Ok(())
    }
    pub fn callback(
        &mut self,
        p: &Program,
        h: &mut command::Host,
        k: i32,
        s: &mut &[Token],
    ) -> Result<()> {
        let method = if s.first().is_some_and(|t| t.kind == 15) {
            let mode = take(s)?.value;
            ensure!((0..=1).contains(&mode), "bad callback type");
            mode == 1
        } else {
            false
        };
        let v = self.args(p, Some(h), s, false, 0)?;
        if k == 4 {
            let window = self.gfx.info(3, self.input)?;
            let msg = arg(&v, 1, 0);
            let key = window << 16 | msg;
            match v.first() {
                Some(V::I(on)) if msg == 0 => self.internal.commands_disabled = *on == 0,
                Some(V::I(on)) => {
                    self.internal
                        .commands
                        .get_mut(&key)
                        .context("unknown oncmd message")?
                        .2 = *on != 0
                }
                Some(V::Label(target)) => {
                    ensure!(
                        matches!(msg, 0x201 | 0x202 | 0x204 | 0x205),
                        "unsupported oncmd message {msg}"
                    );
                    self.internal.commands.insert(key, (*target, method, true));
                }
                _ => bail!("invalid oncmd handler"),
            }
            return Ok(());
        }
        let slot = if k == 0 {
            &mut self.internal.exit_handler
        } else if k == 1 {
            &mut self.internal.error_handler
        } else {
            &mut self.internal.callbacks[k as usize - 2]
        };
        match v.as_slice() {
            [V::Label(t)] => *slot = Some((*t, method, true)),
            [V::I(i)] => {
                if let Some(handler) = slot {
                    handler.2 = *i != 0;
                }
            }
            _ => bail!("invalid HSP interrupt"),
        }
        Ok(())
    }
    pub fn window_event(&mut self, f: InputFrame, released: u64) -> Result<bool> {
        use buttons::*;
        let window = self.gfx.info(2, f)?;
        let (pc, call, params) = if std::mem::take(&mut self.internal.close_pending) {
            let Some((pc, call, true)) = self.internal.exit_handler else {
                return Ok(false);
            };
            (pc, call, [0, window, 0])
        } else {
            if self.internal.commands_disabled || self.internal.commands.is_empty() {
                return Ok(false);
            }
            let msg = if f.buttons_pressed & MOUSE_LEFT != 0 {
                0x201
            } else if released & MOUSE_LEFT != 0 {
                0x202
            } else if f.buttons_pressed & MOUSE_RIGHT != 0 {
                0x204
            } else if released & MOUSE_RIGHT != 0 {
                0x205
            } else {
                return Ok(false);
            };
            let Some(&(pc, call, true)) = self.internal.commands.get(&(window << 16 | msg)) else {
                return Ok(false);
            };
            let down = f.buttons_down | f.buttons_pressed;
            let mask = [MOUSE_LEFT, MOUSE_RIGHT, SHIFT, CTRL]
                .iter()
                .enumerate()
                .fold(0, |n, (i, &b)| if down & b != 0 { n | 1 << i } else { n });
            let [x, y] = self.gfx.client_mouse(window, f);
            self.internal.interrupt_window = window;
            (pc, call, [msg, mask, (x & 65535) | (y << 16)])
        };
        self.jump(pc, call)?;
        if call {
            self.internal
                .resumes
                .insert(self.calls.len(), (self.stopped, self.deadline));
        }
        self.internal.irq = params;
        self.stopped = false;
        self.deadline = None;
        Ok(true)
    }
    pub fn interrupt(&mut self, f: InputFrame) -> Result<()> {
        use buttons::*;
        let down = f.buttons_down | f.buttons_pressed;
        let click = f.buttons_pressed & (MOUSE_LEFT | MOUSE_RIGHT) != 0;
        let Some((pc, call, true)) = self.internal.callbacks[usize::from(click)] else {
            return Ok(());
        };
        if click {
            let mask = [MOUSE_LEFT, MOUSE_RIGHT, SHIFT, CTRL]
                .iter()
                .enumerate()
                .fold(0, |n, (i, &b)| if down & b != 0 { n | 1 << i } else { n });
            let [x, y] = self.gfx.mouse(f);
            self.internal.irq = [
                if f.buttons_pressed & MOUSE_LEFT != 0 {
                    0
                } else {
                    3
                },
                mask,
                (x & 65535) | (y << 16),
            ];
        } else {
            let Some(vk) = (8..=123).find(|&k| {
                command::key(k, f.buttons_pressed, self.internal.extended_pressed).unwrap_or(false)
            }) else {
                return Ok(());
            };
            self.internal.irq = [
                match vk {
                    8 | 9 | 13 | 27 | 32 | 48..=57 | 65..=90 => vk,
                    _ => 0,
                },
                vk,
                1,
            ];
        }
        self.stopped = false;
        self.deadline = None;
        self.jump(pc, call)
    }
}
