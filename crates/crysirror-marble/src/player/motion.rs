// SPDX-License-Identifier: MPL-2.0
//! Marble64 004492a4/0044994c/00449d74 and Marble65
//! 0044c5e4/0044cc8c/0044d0bc. The native argument buffer has 32 fields.
//! Keep portrait movement in S080..S099 and use the shared raster worker
//! for the two planes of a manpu or efxanim sheet.
use super::*;
use crysirror_core::image_processing::{ImageJob, ImageProcessState};

#[derive(Serialize, Deserialize)]
pub(super) struct Move {
    start: [i32; 2],
    end: [i32; 2],
    ticks: u32,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Slide {
    actors: Vec<Move>,
    elapsed: u32,
}
impl Slide {
    fn base(count: usize) -> usize {
        [0, 80, 81, 83, 86][count]
    }
    pub fn valid(&self) -> bool {
        (1..=4).contains(&self.actors.len())
    }
    fn advance(&mut self, v: &mut Variables, steps: u64) -> bool {
        let base = Self::base(self.actors.len());
        self.elapsed = self
            .elapsed
            .saturating_add(steps.min(u32::MAX.into()) as u32);
        let mut moving = false;
        for (i, actor) in self.actors.iter().enumerate() {
            let p = self.elapsed.min(actor.ticks);
            moving |= p < actor.ticks;
            for axis in 0..2 {
                let initial = actor.start[axis];
                let delta = actor.end[axis].wrapping_sub(initial);
                v.system[base + i + 10 * axis] = if actor.ticks == 0 {
                    initial
                } else {
                    initial.wrapping_add(
                        (i64::from(delta) * i64::from(p) / i64::from(actor.ticks)) as i32,
                    )
                };
            }
        }
        moving
    }
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Motion {
    slide: Option<Slide>,
    frames: Vec<Image>,
    next: usize,
    interval: u32,
    // The sheet selection and retention flag are remembered across calls.
    retained: Option<Image>,
    retain: bool,
}
impl Motion {
    pub fn valid(&self) -> bool {
        self.slide.as_ref().is_none_or(Slide::valid)
            && self.frames.len() <= 100
            && self.next <= self.frames.len()
            && (self.frames.is_empty() || self.interval > 0)
            && self
                .frames
                .iter()
                .chain(self.retained.iter())
                .all(|i| i.valid() && i.size[0] % 2 == 0)
    }
    pub fn reset(&mut self) {
        self.retained = None;
    }
    pub fn portrait_change(&mut self, masks: &mut Masks) {
        if !self.retain {
            self.reset();
            masks.reset();
        }
    }
    pub fn slide(&mut self, v: &Variables, names: &[&str]) -> Result<()> {
        ensure!(
            (4..=16).contains(&names.len()) && names.len() % 4 == 0,
            "sprmv needs 1–4 name,x,y,ticks groups"
        );
        let base = Slide::base(names.len() / 4);
        let actors = names
            .chunks_exact(4)
            .enumerate()
            .map(|(i, f)| {
                let ticks = f[3].parse::<i32>()?;
                Ok(Move {
                    start: [v.system[base + i], v.system[base + 10 + i]],
                    end: [f[1].parse()?, f[2].parse()?],
                    ticks: ticks.max(0) as u32,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        self.slide = Some(Slide { actors, elapsed: 0 });
        Ok(())
    }
    pub fn portraits_ready(&mut self, now: u64, deadline: &mut u64, v: &mut Variables) {
        if let Some(slide) = &mut self.slide {
            if slide.advance(v, 0) {
                *deadline = now.saturating_add(30)
            } else {
                self.slide = None
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Masks {
    job: Option<ImageJob>,
    // Retire only after presentation removed the preceding layer.
    shown: Option<(String, [i32; 4])>,
    retire: Vec<String>,
    serial: u32,
    transient: bool,
}
impl Masks {
    pub fn pending(&self) -> bool {
        self.job.is_some()
    }
    pub fn reset(&mut self) {
        if let Some((path, _)) = self.shown.take() {
            self.retire.push(path);
        }
        self.job = None;
    }
    pub fn release(&mut self, h: &mut dyn HostServices, id: ClientId) -> Result<()> {
        for name in self.retire.drain(..) {
            h.release_image_resource(id, &name)?;
        }
        Ok(())
    }
    pub fn draw(&self, ops: &mut Vec<serde_json::Value>) {
        if let Some((asset, rect)) = &self.shown {
            ops.push(json!({"op":"put","layer":{"id":197,"order":[190,1],"rect":rect,"paint":{"kind":"image","asset":asset}}}));
        }
    }
    fn request(
        &mut self,
        h: &mut dyn HostServices,
        id: ClientId,
        sheet: &Image,
        transient: bool,
    ) -> Result<()> {
        let [width, height] = sheet.size;
        ensure!(width % 2 == 0, "Marble opacity sheet width");
        self.transient = transient;
        self.job = Some(skin::planes(h, id, &sheet.name, width / 2, height, true)?);
        Ok(())
    }
}
impl Player {
    pub(super) fn portrait_load(
        &mut self,
        h: &mut dyn HostServices,
        fields: &[&str],
    ) -> Result<()> {
        ensure!(fields.len() <= 4, "Marble portrait slot limit");
        let mut names = Vec::new();
        for name in fields {
            ensure!(
                *name == "" || component(name).is_ok(),
                "invalid Marble portrait"
            );
            names.push(name.to_string());
        }
        let old = self.state.portraits.clone();
        let fs = h.storage(self.id)?;
        self.loading = Some(self.pool.spawn(move |cancel| {
            let mut out = Vec::new();
            let mut missing = Vec::new();
            let sets = if names.iter().any(|s| s.starts_with('#')) {
                let file = fs.open_asset(&VfsPath::new(Mount::Asset, "_SPRSET.S")?)?;
                let bytes =
                    crysirror_resource::io::read_all_checked(file.as_ref(), 4 << 20, &|| {
                        cancel.check()
                    })?;
                Some(Script::parse(&bytes)?)
            } else {
                None
            };
            for (i, name) in names.iter().enumerate() {
                cancel.check()?;
                let image = match name.as_str() {
                    "" => None,
                    "-" => old.get(i).cloned().flatten(),
                    _ if name.starts_with('#') => {
                        let sets = sets.as_ref().unwrap();
                        let mut rows = sets
                            .lines
                            .iter()
                            .skip(sets.label(&name[1..])?)
                            .take_while(|s| !s.starts_with(':') && !s.is_empty());
                        let base = component(rows.next().context("missing Marble sprite base")?)?;
                        let mut image = Image::read(fs.as_ref(), format!("gra/{base}"))?;
                        if let Some(row) = rows.next() {
                            let mut f = row.split(',');
                            let patch =
                                component(f.next().context("missing Marble sprite patch")?)?;
                            let x = f.next().context("missing sprite X")?.parse()?;
                            let y = f.next().context("missing sprite Y")?.parse()?;
                            ensure!(
                                f.next().is_none() && rows.next().is_none(),
                                "invalid Marble sprite patch"
                            );
                            let src = Image::read(fs.as_ref(), format!("gra/{patch}"))?;
                            image.masks[1] = src.masks[0];
                            image.patch = Some((src.name, [x, y, src.size[0], src.size[1]]));
                            ensure!(image.valid(), "Marble patch exceeds portrait");
                        }
                        Some(image)
                    }
                    _ => match Image::read(fs.as_ref(), format!("gra/{name}")) {
                        Ok(image) => Some(image),
                        // 00442098 reports an absent archive entry before touching
                        // the cached portrait. Invalid image data is still an error.
                        Err(e)
                            if name.starts_with(['b', 'B'])
                                && matches!(e.downcast_ref::<Error>(), Some(Error::NotFound)) =>
                        {
                            missing.push(name.clone());
                            old.get(i).cloned().flatten()
                        }
                        Err(e) => return Err(e),
                    },
                };
                out.push(image);
            }
            Ok(Prepared::Portraits(out, missing))
        })?);
        Ok(())
    }
    pub(super) fn move_portraits(&mut self, h: &mut dyn HostServices, arg: &str) -> Result<()> {
        let fields = arg.split([',', ':']).map(str::trim).collect::<Vec<_>>();
        self.state.motion.slide(&self.state.vars, &fields)?;
        let names = fields.iter().copied().step_by(4).collect::<Vec<_>>();
        self.portrait_load(h, &names)
    }
    pub(super) fn manpu(&mut self, h: &mut dyn HostServices, arg: &str) -> Result<()> {
        let f = arg.split([',', ':']).map(str::trim).collect::<Vec<_>>();
        ensure!(
            matches!(f.len(), 1 | 2 | 4),
            "manpu expects sheet[,keep[,x,y]]"
        );
        let path = format!("gra/{}", component(f[0])?);
        if f.len() >= 2 {
            self.state.motion.retain = f[1].parse::<i32>()? == 1;
        }
        if f.len() == 4 {
            self.state.vars.system[32] = f[2].parse()?;
            self.state.vars.system[33] = f[3].parse()?;
        }
        let fs = h.storage(self.id)?;
        self.loading = Some(self.pool.spawn(move |cancel| {
            cancel.check()?;
            Ok(Prepared::Manpu(Image::read(fs.as_ref(), path)?))
        })?);
        Ok(())
    }
    pub(super) fn efxanim(&mut self, h: &mut dyn HostServices, arg: &str) -> Result<()> {
        let mut f = arg.split(',').map(str::trim);
        let stem = component(f.next().unwrap_or(""))?.to_owned();
        let ms = f
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("50")
            .parse::<u32>()?;
        ensure!(ms > 0, "efxanim needs a positive delay");
        let mut frames = Vec::new();
        for v in f.take(101) {
            if v.is_empty() {
                break;
            }
            let n = v.parse::<i32>()?;
            if n < 0 {
                break;
            }
            ensure!(frames.len() < 100, "Marble frame count");
            frames.push(n);
        }
        if frames.is_empty() {
            frames.extend(0..100);
        }
        let fs = h.storage(self.id)?;
        self.loading = Some(self.pool.spawn(move |cancel| {
            let mut images = Vec::new();
            for n in frames {
                cancel.check()?;
                let name = format!("gra/{stem}_{n:03}");
                if !fs.exists(&VfsPath::new(Mount::Asset, &name)?) {
                    break;
                }
                let image = Image::read(fs.as_ref(), name)?;
                ensure!(
                    image.size == [1600, 600],
                    "efxanim expected two 800x600 planes"
                );
                images.push(image);
            }
            ensure!(!images.is_empty(), "missing Marble animation {stem}");
            Ok(Prepared::Efx(images, ms))
        })?);
        Ok(())
    }
    pub(super) fn begin_frames(&mut self, images: Vec<Image>, ms: u32) {
        self.state.motion.interval = ms;
        self.state.motion.frames = images;
        self.state.motion.next = 0;
    }
    pub(super) fn begin_manpu(&mut self, image: Image, h: &mut dyn HostServices) -> Result<()> {
        self.masks.request(h, self.id, &image, false)?;
        self.state.motion.retained = Some(image);
        Ok(())
    }
    pub(super) fn motion_tick(&mut self, h: &mut dyn HostServices) -> Result<Option<VmYield>> {
        let now = h.now_ms();
        let s = &mut self.state;
        let m = &mut s.motion;
        if let Some(slide) = &mut m.slide {
            if now < s.deadline {
                return Ok(Some(VmYield::WaitUntil(s.deadline)));
            }
            self.dirty = true;
            let steps = (now - s.deadline) / 30 + 1;
            if slide.advance(&mut s.vars, steps) {
                s.deadline = s.deadline.saturating_add(steps.saturating_mul(30));
                return Ok(Some(VmYield::WaitUntil(s.deadline)));
            }
            m.slide = None;
            return Ok(Some(VmYield::BudgetExhausted));
        }
        if let Some(job) = &mut self.masks.job {
            let img = match job.poll()? {
                ImageProcessState::Pending => return Ok(Some(VmYield::BudgetExhausted)),
                ImageProcessState::Ready(img) => img,
                ImageProcessState::Failed(reason) => bail!("Marble mask: {reason}"),
            };
            self.masks.reset();
            self.masks.serial = self.masks.serial.wrapping_add(1);
            let uploaded =
                h.publish_image_resource(self.id, 0x100 + (self.masks.serial & 1), img)?;
            let [x, y] = if self.masks.transient {
                [0, 0]
            } else {
                [s.vars.system[32], s.vars.system[33]]
            };
            let [w, h] = uploaded.size.map(|n| n as i32);
            self.masks.shown = Some((uploaded.path.relative().to_owned(), [x, y, w, h]));
            self.dirty = true;
            if self.masks.transient {
                s.deadline = now.saturating_add(u64::from(m.interval));
                return Ok(Some(VmYield::WaitUntil(s.deadline)));
            }
            return Ok(Some(VmYield::BudgetExhausted));
        }
        if !m.frames.is_empty() {
            if now < s.deadline {
                return Ok(Some(VmYield::WaitUntil(s.deadline)));
            }
            if let Some(image) = m.frames.get(m.next) {
                self.masks.request(h, self.id, image, true)?;
                m.next += 1;
            } else {
                m.frames.clear();
                m.next = 0;
                self.masks.reset();
                self.dirty = true;
            }
            return Ok(Some(VmYield::BudgetExhausted));
        }
        if self.masks.shown.is_none()
            && let Some(image) = &m.retained
        {
            self.masks.request(h, self.id, image, false)?;
            return Ok(Some(VmYield::BudgetExhausted));
        }
        Ok(None)
    }
}
