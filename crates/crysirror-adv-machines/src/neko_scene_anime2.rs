// SPDX-License-Identifier: MPL-2.0
//! 2017 CTalkCgImageAnime2 (VT 69976C). #anime_text contains atlas
//! coordinates and per-frame timing, not a numbered file template.
use super::*;

#[cfg(test)]
#[path = "neko_scene_anime2_tests.rs"]
mod tests;

#[derive(Default)]
pub(crate) struct AnimeCatalog(BTreeMap<usize, Result<Definition, String>>);

#[derive(Clone, Serialize, Deserialize)]
struct Atlas {
    image: String,
    grid: [i32; 2],
    size: [i32; 2],
}

struct Definition {
    atlases: Vec<Atlas>,
    frames: Vec<Frame>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Frame {
    #[serde(default)]
    sheet: usize,
    cell: [i32; 2],
    offset: [i32; 2],
    alpha: u8,
    ticks: i32,
}

// Follow the same mount and graph/ search order as Player::load_picture.
// Resolve all #init paths and read only geometry on the script worker.
// The frame loop must not stat, list or decode a sheet.
fn resolve(fs: &dyn ClientStorage, roots: &[String], name: &str, picture: bool) -> Result<String> {
    let name = name.replace('\\', "/");
    let name = VfsPath::new(Mount::Asset, &name)?.relative().to_owned();
    let dirs: &[&str] = if picture { &["graph", ""] } else { &[""] };
    for root in std::iter::once("")
        .chain(roots.iter().map(String::as_str))
        .chain(["__neko"])
    {
        'dir: for dir in dirs {
            let full = [root, *dir, &name]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("/");
            if fs.exists(&VfsPath::new(Mount::Asset, &full)?) {
                return Ok(full);
            }
            let mut path = String::new();
            for part in full.split('/') {
                let entries = match fs.list(Mount::Asset, &path) {
                    Ok(v) => v,
                    Err(crysirror_core::Error::NotFound) => continue 'dir,
                    Err(e) => return Err(e.into()),
                };
                let Some(actual) = entries.into_iter().find(|v| v.eq_ignore_ascii_case(part))
                else {
                    continue 'dir;
                };
                if !path.is_empty() {
                    path.push('/');
                }
                path += &actual;
            }
            return Ok(path);
        }
    }
    anyhow::bail!("missing LoadAnime2 resource {name}")
}
impl Definition {
    fn read(fs: &dyn ClientStorage, name: &str, roots: &[String]) -> Result<Self> {
        let path = resolve(fs, roots, name, false)?;
        let mut def = Self::parse(&read(fs, &path)?)?;
        for sheet in &mut def.atlases {
            sheet.image = resolve(fs, roots, &sheet.image, true)?;
            sheet.size = size(fs, &sheet.image)?;
        }
        Ok(def)
    }
    // 5A1E8F header, 5A2012 #init and 5A209E #frame. Each frame
    // occupies 0x1C bytes; the two position components become floats.
    fn parse(data: &[u8]) -> Result<Self> {
        let mut lines = data.split(|&c| c == b'\n').filter_map(|line| {
            let line = line
                .windows(2)
                .position(|s| s == b"//")
                .map_or(line, |i| &line[..i]);
            let fields = line
                .split(|c| c.is_ascii_whitespace() || *c == b',')
                .filter(|v| !v.is_empty())
                .take(10)
                .collect::<Vec<_>>();
            (!fields.is_empty()).then_some(fields)
        });
        ensure!(
            lines.next().is_some_and(|f| f[0] == b"#anime_text"),
            "bad LoadAnime2 header"
        );
        let mut atlases = Vec::new();
        let mut frames = Vec::new();
        for fields in lines {
            let num = |i: usize| -> Result<i32> {
                Ok(std::str::from_utf8(fields.get(i).context("short LoadAnime2 row")?)?.parse()?)
            };
            match fields[0] {
                b"#init" => {
                    ensure!(atlases.len() < 256, "LoadAnime2 atlas limit");
                    let grid = [num(2)?, num(3)?];
                    ensure!(
                        grid.iter().all(|&v| (1..=16384).contains(&v)),
                        "invalid LoadAnime2 grid"
                    );
                    let path = sjis(fields[1])?.replace('\\', "/");
                    VfsPath::new(Mount::Asset, &path)?;
                    atlases.push(Atlas {
                        image: path,
                        grid,
                        size: [0; 2],
                    });
                }
                b"#frame" => {
                    ensure!(frames.len() < 4096, "LoadAnime2 frame limit");
                    let ticks = num(7)?;
                    ensure!(ticks > 0, "nonpositive LoadAnime2 frame duration");
                    frames.push(Frame {
                        sheet: usize::try_from(num(1)?)?,
                        cell: [num(2)?, num(3)?],
                        offset: [num(4)?, num(5)?],
                        alpha: num(6)? as u8,
                        ticks,
                    });
                }
                _ => anyhow::bail!("unknown LoadAnime2 directive"),
            }
        }
        ensure!(!atlases.is_empty(), "LoadAnime2 missing #init");
        ensure!(
            frames.iter().all(|f| f.sheet < atlases.len()),
            "invalid LoadAnime2 sheet index"
        );
        ensure!(!frames.is_empty(), "LoadAnime2 missing #frame");
        Ok(Self { atlases, frames })
    }
}
impl Script {
    // Read on the script worker. An unavailable, unreachable scene asset
    // should only fail execution when its node actually runs.
    pub(crate) fn load_anime2(&mut self, fs: &dyn ClientStorage, roots: &[String]) {
        for node in self.nodes.values() {
            if node.op == 97 {
                let def = sjis(&self.bytes[node.strings[1].clone()])
                    .and_then(|name| Definition::read(fs, &name, roots));
                self.anime2
                    .0
                    .insert(node.branches_at, def.map_err(|e| format!("{e:#}")));
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Track {
    // Retain the original fields for saves with a single sheet.
    grid: [i32; 2],
    #[serde(default)]
    first_size: Option<[i32; 2]>,
    #[serde(default)]
    extra: Vec<Atlas>,
    #[serde(default)]
    blend: i32,
    frames: Vec<Frame>,
    speed: i32,
    looping: bool,
    frame: usize,
    elapsed: f32,
}
impl Track {
    pub(super) fn valid(&self) -> bool {
        self.grid.iter().all(|&v| (1..=16384).contains(&v))
            && self.extra.len() < 256
            && (0..=2).contains(&self.blend)
            && (self.extra.is_empty() || self.first_size.is_some())
            && self
                .first_size
                .is_none_or(|size| size.iter().all(|&v| (1..=16384).contains(&v)))
            && self.extra.iter().all(|a| {
                VfsPath::new(Mount::Asset, &a.image).is_ok()
                    && a.grid
                        .iter()
                        .chain(&a.size)
                        .all(|&v| (1..=16384).contains(&v))
            })
            && (0..=60000).contains(&self.speed)
            && self.frames.len() <= 4096
            && self
                .frames
                .iter()
                .all(|f| f.ticks > 0 && f.sheet <= self.extra.len())
            && self
                .frames
                .get(self.frame)
                .is_some_and(|f| (0.0..f.ticks as f32).contains(&self.elapsed))
    }
    pub(super) fn sized(&self, sp: &mut Sprite) -> Result<()> {
        let [w, h] = sp.size.context("unsized LoadAnime2 atlas")?;
        ensure!(
            w > 0 && h > 0 && self.first_size.is_none_or(|sz| sz == [w, h]),
            "invalid or changed LoadAnime2 dimensions"
        );
        self.crop(sp);
        Ok(())
    }
    fn crop(&self, sp: &mut Sprite) {
        let Some([w, h]) = sp.size else { return };
        let [nx, ny] = self.grid;
        // Keep the sprite attached to the first texture and its full size
        // for placement (5A2415). draw() supplies fractional UVs, including
        // for sheets that are not evenly divisible by the declared grid.
        sp.crop = Some([0, 0, (w / nx).max(1), (h / ny).max(1)]);
    }
    pub(super) fn advance(&mut self, id: i32, scene: &mut Scene) -> bool {
        let Some(sp) = scene.sprites.get_mut(&id) else {
            return false;
        };
        if sp.size.is_none() {
            return true;
        }
        // 5A22B1 divides by 1000. 5A2490 consumes all elapsed frame
        // durations, carrying the remainder through a wrap. Non-looping
        // streams call +E0 to release their texture on the last boundary.
        self.elapsed += self.speed as f32 / 1000.;
        let old = self.frame;
        while self.elapsed >= self.frames[self.frame].ticks as f32 {
            self.elapsed -= self.frames[self.frame].ticks as f32;
            self.frame += 1;
            if self.frame == self.frames.len() {
                if !self.looping {
                    scene.remove(id);
                    return false;
                }
                self.frame = 0;
            }
        }
        if self.frame != old {
            self.crop(sp);
            scene.dirty = true;
        }
        true
    }
    pub(super) fn draw(&self, key: u32, layers: &mut Layers, canvas: [u32; 2]) {
        let Some(layer) = layers.get_mut(&key) else {
            return;
        };
        // 5A267F frame offset; 5A2AF7..5A2B83 normal blend uses
        // canvas_width/1280 and the low byte of the frame's alpha.
        let f = &self.frames[self.frame];
        let other = f.sheet.checked_sub(1).map(|idx| &self.extra[idx]);
        let grid = other.map_or(self.grid, |a| a.grid);
        if let Some(atlas) = other {
            layer["paint"]["asset"] = json!(atlas.image);
        }
        let [x, y] = std::array::from_fn(|i| f.cell[i].clamp(0, grid[i] - 1));
        // 461660..4616AF clamp the cell, then divide the two *edges*
        // independently by the grid size (no integer truncation of UVs).
        layer["uv"] = json!([
            x as f32 / grid[0] as f32,
            y as f32 / grid[1] as f32,
            (x + 1) as f32 / grid[0] as f32,
            (y + 1) as f32 / grid[1] as f32
        ]);
        for i in 0..4 {
            let mut n = layer["rect"][i].as_f64().unwrap_or_default();
            if i < 2 {
                n += f.offset[i] as f64;
            } else if let Some(first) = self.first_size {
                let axis = i - 2;
                let src = other.map_or(first, |a| a.size);
                let base = (first[axis] / self.grid[axis]).max(1);
                n = n * src[axis] as f64 / grid[axis] as f64 / base as f64;
            }
            let scaled = (n * canvas[0] as f64 / 1280.) as i32;
            layer["rect"][i] = json!(if i < 2 { scaled } else { scaled.max(1) });
        }
        if self.blend == 0 {
            layer["paint"]["tint"][3] = json!(f.alpha);
        } else {
            super::apply_color_blend(layer, self.blend == 2);
        }
    }
}

pub(super) fn execute(script: &Script, node: &Node, s: &mut State) -> Result<Output> {
    let a = &node.args;
    let id = slot(a[3])?;
    // 403F64 maps VK_CONTROL to held action 4. In ordinary skip-all
    // mode 463FFB returns true; 4E0F3E and the alternate virtual entry
    // 4E3151 delete the layer even if no animation metadata is available.
    if s.neko.skipping_effects() {
        s.neko.actions.forget(id);
        s.neko.fx.forget(id);
        s.scene.remove(id);
        return Ok(Output::Continue);
    }
    // 4E0F84 speed, 4E0F79 loop flag, 4E0FA0 blend selector.
    ensure!(
        (0..=2).contains(&a[10]),
        "unsupported LoadAnime2 blend {}",
        a[10]
    );
    ensure!((0..=60000).contains(&a[8]), "unsupported LoadAnime2 speed");
    let offset = match a[0] {
        0 => None,
        1 => Some(0),
        2 => Some(-256),
        3 => Some(256),
        _ => anyhow::bail!("unsupported LoadAnime2 anchor"),
    };
    let def = script
        .anime2
        .0
        .get(&node.branches_at)
        .context("LoadAnime2 catalog unavailable")?
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let canvas = s.neko.canvas;
    ensure!(
        canvas.iter().all(|&n| (1..=16384).contains(&n)),
        "invalid LoadAnime2 canvas"
    );
    s.scene.remove(id);
    s.scene.set_sprite(id, a[1], a[2]);
    s.neko.fx.forget(id);
    let actions = &mut s.neko.actions;
    actions.forget(id);
    actions.placement = offset.map(|dx| (id, dx, canvas.map(|n| n as i32)));
    actions.anime2.insert(
        id,
        Track {
            grid: def.atlases[0].grid,
            first_size: (def.atlases[0].size != [0; 2]).then_some(def.atlases[0].size),
            extra: def.atlases[1..].to_vec(),
            blend: a[10],
            frames: def.frames.clone(),
            speed: a[8],
            looping: a[11] != 0,
            frame: 0,
            elapsed: 0.,
        },
    );
    Ok(Output::Picture(id, def.atlases[0].image.clone()))
}
