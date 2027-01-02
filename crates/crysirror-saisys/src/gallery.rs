// SPDX-License-Identifier: MPL-2.0
//! TForm 0x4394A8..0x439CCD lays out a four-by-four sheet. The portable
//! profile records displayed backgrounds. Only entries with matching
//! thumbnail and full-size files can be opened in the gallery.
use super::*;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Album {
    entries: Vec<String>,
    page: usize,
    picture: Option<usize>,
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn rect(i: usize) -> [i32; 4] {
    [
        48 + (i % 4) as i32 * 144,
        64 + (i % 16 / 4) as i32 * 96,
        96,
        72,
    ]
}

impl Album {
    pub(super) fn valid(&self) -> bool {
        self.entries.len() <= 1024
            && self.entries.iter().all(|n| valid_name(n))
            && self.page <= self.entries.len().saturating_sub(1) / 16
            && self
                .picture
                .is_none_or(|i| i < self.entries.len() && i / 16 == self.page)
    }

    fn layers(&self, graphics: &str) -> Vec<Value> {
        if let Some(i) = self.picture {
            return vec![image(1, &format!("{graphics}/{}", self.entries[i]), None)];
        }
        let mut layers = vec![image(1, &format!("{graphics}/bbook000"), None)];
        for (i, name) in self
            .entries
            .iter()
            .skip(self.page * 16)
            .take(16)
            .enumerate()
        {
            let mut op = image(100 + i as u32, &format!("cat/{name}"), None);
            op["layer"]["rect"] = json!(rect(i));
            layers.push(op);
        }
        layers
    }

    fn select(&mut self, x: i32, y: i32) -> bool {
        if self.picture.take().is_some() {
            return true;
        }
        if !(0..640).contains(&x) || !(0..480).contains(&y) {
            return false;
        }
        if x < 32 && self.page > 0 {
            self.page -= 1;
        } else if x >= 608 && (self.page + 1) * 16 < self.entries.len() {
            self.page += 1;
        } else {
            for i in self.page * 16..self.entries.len().min((self.page + 1) * 16) {
                let [l, t, w, h] = rect(i);
                if (l..l + w).contains(&x) && (t..t + h).contains(&y) {
                    self.picture = Some(i);
                    return true;
                }
            }
            return false;
        }
        true
    }
}

impl Player {
    pub(super) fn open_album(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let storage = h.storage(self.id)?;
        let graphics = self.cfg.graphics.clone();
        let seen = self
            .state
            .progress
            .as_ref()
            .context("missing SaiSys profile")?
            .seen
            .clone();
        if self.pool.is_none() {
            self.pool = Some(TaskPool::new("saisys", 1, 2)?);
        }
        self.album_job = Some(self.pool.as_ref().unwrap().spawn(move |cancel| {
            cancel.check()?;
            let mut album = Album::default();
            for name in seen {
                cancel.check()?;
                if storage
                    .metadata(Mount::Asset, &format!("cat/{name}"))?
                    .is_some_and(|f| !f.is_directory)
                    && storage
                        .metadata(Mount::Asset, &format!("{graphics}/{name}"))?
                        .is_some_and(|f| !f.is_directory)
                {
                    album.entries.push(name);
                }
            }
            Ok(album)
        })?);
        self.state.page = Page::Album;
        self.state.hover = None;
        self.shown = None;
        Ok(())
    }
    pub(super) fn gallery(
        &mut self,
        h: &mut dyn HostServices,
        f: InputFrame,
        keys: u64,
    ) -> Result<VmYield> {
        let mut dirty = self.shown.is_none();
        if let Some(job) = &mut self.album_job {
            let Some(album) = job.poll_owner()? else {
                return Ok(VmYield::BudgetExhausted);
            };
            self.album_job = None;
            self.state.album = album;
            dirty = true;
        } else {
            let left = keys & buttons::MOUSE_LEFT != 0;
            let back = keys & (buttons::MOUSE_RIGHT | buttons::ESCAPE) != 0;
            if back
                || left
                    && self.state.album.picture.is_none()
                    && (420..624).contains(&f.pointer_x)
                    && (0..50).contains(&f.pointer_y)
            {
                if self.state.album.picture.take().is_none() {
                    self.state.page = Page::Extra;
                    self.state.album = Album::default();
                    self.state.clock = None;
                    self.shown = None;
                    return self.title(h, f, 0);
                }
                dirty = true;
            } else if left {
                dirty |= self.state.album.select(f.pointer_x, f.pointer_y)
            }
        }
        if dirty {
            self.layers(h, self.state.album.layers(&self.cfg.graphics))?;
            self.shown = Some((Page::Album, None));
        }
        Ok(VmYield::WaitForInput)
    }
}

#[test]
fn gallery_cells_pages_and_exit() {
    let mut a = Album {
        entries: (0..17).map(|n| format!("img{n}")).collect(),
        ..Default::default()
    };
    assert!(a.valid());
    assert_eq!(a.layers("grd").len(), 17);
    assert!(!a.select(144, 64));
    assert!(a.select(48, 64));
    assert_eq!(a.layers("grd")[0]["layer"]["paint"]["asset"], "grd/img0");
    assert!(a.select(0, 0));
    assert!(a.select(608, 240));
    assert_eq!(a.layers("grd").len(), 2);
    assert!(a.select(48, 64));
    assert_eq!(a.picture, Some(16));
    assert!(a.select(0, 0));
    assert!(a.select(31, 479));
    assert_eq!(a.page, 0);
    assert!(!valid_name("../image"));
}
