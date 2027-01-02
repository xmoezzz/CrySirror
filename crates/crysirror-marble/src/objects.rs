// SPDX-License-Identifier: MPL-2.0
//! Object subdispatch at 0042c410 / 0042cce4. The ordinary and buffered
//! operations use the same 32 slots. Keep only client-relative names and
//! dimensions. Host layer resources own the decoded backing.
use super::{expression::Variables, player::component};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const NAMES: [&str; 10] = [
    "load ", "del ", "set ", "era ", "b_make", "b_end", "b_reset", "b_set ", "b_show", "fix",
];
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Image {
    pub name: String,
    pub size: [i32; 2],
    #[serde(default)]
    pub masks: [bool; 2],
    #[serde(default)]
    pub patch: Option<(String, [i32; 4])>,
}
impl Image {
    // 00423b38 looks for a separate intensity plane by changing the
    // initial B of a portrait to M. Both assets remain VFS references.
    pub fn mask_name(name: &str) -> Option<String> {
        let stem = name.strip_prefix("gra/")?.strip_prefix(['B', 'b'])?;
        Some(format!("gra/M{stem}"))
    }
    pub fn valid(&self) -> bool {
        let [w, h] = self.size;
        self.patch.as_ref().is_none_or(|(path, [x, y, a, b])| {
            path.strip_prefix("gra/")
                .is_some_and(|n| component(n).is_ok())
                && *x >= 0
                && *y >= 0
                && *a > 0
                && *b > 0
                && x.checked_add(*a).is_some_and(|n| n <= w)
                && y.checked_add(*b).is_some_and(|n| n <= h)
        }) && w > 0
            && h > 0
            && w <= 65535
            && h <= 65535
            && i64::from(w) * i64::from(h) <= 16 << 20
            && self
                .name
                .strip_prefix("gra/")
                .is_some_and(|n| component(n).is_ok())
    }
    pub fn read(fs: &dyn crysirror_core::service::ClientStorage, name: String) -> Result<Self> {
        use crysirror_core::path::{Mount, VfsPath};
        let f = fs.open_asset(&VfsPath::new(Mount::Asset, &name)?)?;
        let mut header = [0u8; 16];
        crysirror_resource::read_exact_at(f.as_ref(), 0, &mut header)?;
        ensure!(&header[..2] == b"YB", "unsupported Marble image header");
        let w = u16::from_le_bytes([header[12], header[13]]);
        let h = u16::from_le_bytes([header[14], header[15]]);
        let masked = Self::mask_name(&name)
            .map(|path| VfsPath::new(Mount::Asset, &path))
            .transpose()?
            .is_some_and(|path| fs.exists(&path));
        let image = Self {
            name,
            size: [w.into(), h.into()],
            masks: [masked, false],
            patch: None,
        };
        ensure!(image.valid(), "invalid Marble image metadata");
        Ok(image)
    }
}
// 00429074 uses two exclusive source corners followed by a destination.
#[derive(Serialize, Deserialize)]
pub(super) struct Part {
    pub image: Image,
    pub coords: [i32; 6],
}
impl Part {
    pub fn valid(&self) -> bool {
        let [x, y, right, bottom, _, _] = self.coords;
        self.image.valid()
            && x >= 0
            && y >= 0
            && right > x
            && bottom > y
            && right <= self.image.size[0]
            && bottom <= self.image.size[1]
    }
    pub fn layer(&self, id: u32, [sx, sy]: [i32; 2]) -> serde_json::Value {
        let [x, y, right, bottom, dx, dy] = self.coords;
        let [w, h] = self.image.size.map(|i| i as f32);
        let uv = [
            x as f32 / w,
            y as f32 / h,
            right as f32 / w,
            bottom as f32 / h,
        ];
        serde_json::json!({"op":"put","layer":{"id":id,"order":[id,id],"rect":[dx.wrapping_add(sx),dy.wrapping_add(sy),right-x,bottom-y],"uv":uv,"paint":{"kind":"image","asset":self.image.name}}})
    }
}
pub(super) enum Prepared {
    Manpu(Image),
    Efx(Vec<Image>, u32),
    Object(u8, Image),
    Direct(Image, [i32; 2], u64),
    Overlay(Image),
    Wipe(Image),
    Scroll(Image, u8, u32),
    Parts(Image, Option<Image>),
    Portraits(Vec<Option<Image>>, Vec<String>),
}
// 00424210 centers each portrait at S080..S089, then applies its Y offset.
// A gap still takes a position. In the four-slot normal order the last
// two vertical offsets are exchanged by the x86 renderer.
pub(super) fn portraits(count: usize, reverse: bool) -> &'static [(usize, usize, usize)] {
    match (count, reverse) {
        (1, _) => &[(0, 80, 90)],
        (2, false) => &[(0, 81, 91), (1, 82, 92)],
        (2, true) => &[(1, 82, 92), (0, 81, 91)],
        (3, _) => &[(0, 83, 93), (2, 85, 95), (1, 84, 94)],
        (4, false) => &[(0, 86, 96), (1, 87, 97), (3, 89, 98), (2, 88, 99)],
        (4, true) => &[(3, 89, 99), (2, 88, 98), (0, 86, 96), (1, 87, 97)],
        _ => &[],
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Instance {
    pub image: Image,
    pub x: i32,
    pub y: i32,
    fixed: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Objects {
    slots: BTreeMap<u8, Image>,
    pub visible: Vec<Instance>,
    buffered: Option<Vec<Instance>>,
    #[serde(default)]
    buffer_base: Option<String>,
}
pub(super) enum Change {
    Unchanged,
    Load(u8, String),
    Draw(u32),
    Show(Option<String>),
}
impl Objects {
    pub fn loaded(&mut self, id: u8, image: Image) {
        self.slots.insert(id, image);
    }
    pub fn fix(&mut self) {
        for item in &mut self.visible {
            item.fixed = true;
        }
    }
    pub fn valid(&self) -> bool {
        self.buffer_base
            .as_ref()
            .is_none_or(|stem| self.buffered.is_some() && component(stem).is_ok())
            && self.slots.keys().all(|slot| *slot < 32)
            && self
                .slots
                .values()
                .chain(
                    self.visible
                        .iter()
                        .chain(self.buffered.iter().flatten())
                        .map(|v| &v.image),
                )
                .all(Image::valid)
            && self.visible.len() <= 128
            && self.buffered.as_ref().is_none_or(|v| v.len() <= 128)
    }
    pub fn command(
        &mut self,
        vars: &mut Variables,
        arg: &str,
        profile: crate::Profile,
    ) -> Result<Change> {
        let (cmd, prefix) = NAMES
            .iter()
            .enumerate()
            .find(|(_, name)| {
                arg.get(..name.len())
                    .is_some_and(|s| s.eq_ignore_ascii_case(name))
            })
            .context("unknown Marble obj_ selector")?;
        let mut fields = arg[prefix.len()..].trim().split(',').map(str::trim);
        match cmd {
            4 => {
                // 0042d5f2 reads an optional background into the reset
                // source. 0042cd11 in Marble64 only allocates the buffer.
                if self.buffered.is_none() {
                    let base = arg[prefix.len()..].trim();
                    if profile == crate::Profile::Marble65 && !base.is_empty() {
                        self.buffer_base = Some(component(base)?.to_owned());
                    }
                    self.buffered = Some(Vec::new());
                }
                return Ok(Change::Unchanged);
            }
            5 => {
                self.buffered = None;
                self.buffer_base = None;
                return Ok(Change::Unchanged);
            }
            6 => {
                if let Some(buf) = &mut self.buffered {
                    if self.buffer_base.is_some() {
                        buf.clear()
                    } else {
                        buf.clone_from(&self.visible)
                    }
                }
                return Ok(Change::Unchanged);
            }
            8 => {
                if let Some(buf) = &self.buffered {
                    self.visible.clone_from(buf);
                    return Ok(Change::Show(self.buffer_base.clone()));
                }
                return Ok(Change::Unchanged);
            }
            _ => {}
        }
        let id = vars.eval(fields.next().context("missing object slot")?)?;
        ensure!((0..32).contains(&id), "Marble object slot {id}");
        let id = id as u8;
        if cmd == 0 {
            let name = component(fields.next().context("missing object asset")?)?;
            ensure!(fields.next().is_none(), "unsupported object load options");
            return Ok(Change::Load(id, format!("gra/{name}")));
        }
        if cmd == 1 {
            self.slots.remove(&id);
            return Ok(Change::Unchanged);
        }
        let x = vars.eval(fields.next().context("missing object x")?)?;
        let y = vars.eval(fields.next().context("missing object y")?)?;
        // SET, FIX and ERA pass a fourth expression to the elapsed-time
        // wait (0042d373 -> 00425dc8, 0042ca9f -> 00425388).
        let delay = if let Some(param) = fields.next() {
            let ms = u32::try_from(vars.eval(param)?).context("negative Marble object delay")?;
            ensure!(
                (cmd != 7 || ms == 0) && fields.next().is_none(),
                "unexpected Marble object operand"
            );
            ms
        } else {
            0
        };
        let Some(image) = self.slots.get(&id) else {
            return Ok(Change::Unchanged);
        };
        if cmd == 3 {
            let at = self
                .visible
                .iter()
                .rposition(|o| !o.fixed && o.x == x && o.y == y && image.name == o.image.name);
            if let Some(at) = at {
                self.visible.remove(at);
            }
            return Ok(Change::Draw(delay));
        }
        let list = match cmd {
            7 => {
                let Some(buf) = &mut self.buffered else {
                    return Ok(Change::Unchanged);
                };
                buf
            }
            2 | 9 => &mut self.visible,
            _ => bail!("unsupported object command"),
        };
        ensure!(list.len() < 128, "Marble display list capacity");
        list.push(Instance {
            image: image.clone(),
            x,
            y,
            fixed: cmd == 9,
        });
        Ok(if cmd == 7 {
            Change::Unchanged
        } else {
            Change::Draw(delay)
        })
    }
}
#[test]
fn native_object_selectors() {
    let mut obj = Objects::default();
    let mut v = Variables::default();
    let Change::Load(id, name) = obj
        .command(&mut v, "load 7,A", crate::Profile::Marble64)
        .unwrap()
    else {
        panic!("load")
    };
    assert_eq!(id, 7);
    obj.loaded(
        id,
        Image {
            name,
            size: [20, 30],
            masks: [false; 2],
            patch: None,
        },
    );
    for c in [
        "set 7,5,2",
        "era 7,5,2",
        "fix 7,2,3",
        "b_make",
        "b_reset",
        "b_set 7,10,20",
        "del 7",
    ] {
        obj.command(&mut v, c, crate::Profile::Marble64).unwrap();
    }
    assert_eq!(obj.visible.len(), 1);
    obj.command(&mut v, "b_show", crate::Profile::Marble64)
        .unwrap();
    obj.command(&mut v, "b_end", crate::Profile::Marble64)
        .unwrap();
    assert_eq!(obj.visible.len(), 2);
    assert_eq!(obj.visible[1].x, 10);
    assert!(obj.slots.is_empty());
    assert!(
        obj.command(&mut v, "load 32,B", crate::Profile::Marble64)
            .is_err()
    );
    assert!(
        obj.command(&mut v, "load 1,../B", crate::Profile::Marble64)
            .is_err()
    );
}
