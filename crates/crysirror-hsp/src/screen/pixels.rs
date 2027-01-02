// SPDX-License-Identifier: MPL-2.0
//! Paint and capture jobs hold the VM at the statement boundary. Shapes use
//! the shared vector service and all readback comes from the selected Canvas.
use super::*;
use crysirror_core::{
    image_processing::{ImageJob, ImageProcessState, rgba_pixel_at},
    vector_scene::*,
};
use crysirror_image::vector_geometry::{gdi_ellipse, rectangle};

pub(super) enum Job {
    Feedback(ImageJob, i32, Option<Vec<V>>),
    Shape(ImageJob, [i32; 4]),
    Read(ImageJob, Option<VfsPath>),
    Bitmap(ImageJob, usize, [u32; 2]),
    Image(
        String,
        i32,
        i32,
        Arc<dyn crysirror_core::service::ImageMetadata>,
    ),
}
pub(super) fn hsv(h: i32, s: i32, v: i32) -> [u8; 4] {
    // HSP uses six 32-step sectors, rounding to the nearest channel.
    let h = h.rem_euclid(192);
    let (s, v) = (s & 255, v & 255);
    let level = |d| ((v * (8160 - s * d) + 4080) / 8160) as u8;
    let (a, b, c, d) = (v as u8, level(32), level(h % 32), level(32 - h % 32));
    let [r, g, b] = match h / 32 {
        0 => [a, d, b],
        1 => [c, a, b],
        2 => [b, a, d],
        3 => [b, c, a],
        4 => [d, b, a],
        _ => [a, b, c],
    };
    [r, g, b, 255]
}
impl Windows {
    pub(super) fn read_bitmap(
        &mut self,
        h: &mut command::Host,
        var: usize,
        size: [u32; 2],
    ) -> Result<()> {
        let src = self.selected;
        let [w, height] = self.entries[&src].screen.size;
        ensure!(
            size[0] <= w as u32 && size[1] <= height as u32,
            "bitmap read outside active canvas"
        );
        self.drain(src)?;
        self.flush(h.h, h.id)?;
        let job =
            h.h.begin_canvas_region_image(h.id, src as u32 + 1, [0, 0, size[0], size[1]])?;
        self.job = Some(Job::Bitmap(job, var, size));
        Ok(())
    }
    pub fn preparing(&self) -> bool {
        self.job.is_some()
    }
    pub fn poll_image(
        &mut self,
        h: &mut dyn HostServices,
        id: ClientId,
        stat: &mut i32,
        io: &mut Option<Task<files::Completion>>,
        pool: &TaskPool,
    ) -> Result<bool> {
        let Some(job) = self.job.take() else {
            return Ok(true);
        };
        let result = match job {
            Job::Image(ref name, index, mode, ref meta) => {
                if !meta.prepare_metadata(name)? {
                    self.job = Some(job);
                    return Ok(false);
                }
                let size = meta.size(name)?;
                ensure!(
                    size.iter().all(|n| (1..=8192).contains(n)),
                    "image dimensions"
                );
                let size = size.map(|n| n as i32);
                let selected = self.selected;
                let target = if index >= 0 { index } else { selected };
                if index >= 0 {
                    ensure!(selected != target, "celload replaces selected screen");
                    self.create(index, size, 0, [0, 0], true)?;
                    self.selected = selected;
                    *stat = index;
                } else if mode != 1 {
                    let win = &self.entries[&target];
                    self.create(
                        target,
                        size,
                        if win.visible { 0 } else { 2 },
                        win.pos,
                        win.buffer,
                    )?;
                }
                let screen = &mut self.entries.get_mut(&target).unwrap().screen;
                if index >= 0 {
                    // A loaded cell preserves source alpha. Its temporary blank
                    // buffer must not turn transparent texels opaque.
                    screen.pending.clear();
                    screen.reset = true;
                    screen.count = 0;
                    screen.content_bytes = 0;
                }
                screen.layer(
                    [0, 0, size[0], size[1]],
                    json!({"kind":"image","asset":name,"tint":[255,255,255,255]}),
                )?;
                if index >= 0 || mode != 1 {
                    screen.image = Some(name.clone());
                }
                return Ok(true);
            }
            Job::Feedback(mut task, src, args) => match task.poll()? {
                ImageProcessState::Pending => {
                    self.job = Some(Job::Feedback(task, src, args));
                    return Ok(false);
                }
                ImageProcessState::Failed(e) => bail!("offscreen readback failed {e}"),
                ImageProcessState::Ready(image) => {
                    ensure!(image.client() == id, "wrong offscreen owner");
                    let uploaded = h.publish_image_resource(id, 1, image)?;
                    self.retire.insert(uploaded.path.relative().to_owned(), src);
                    let s = &mut self
                        .entries
                        .get_mut(&src)
                        .context("missing feedback source")?
                        .screen;
                    s.reset = true;
                    s.count = 0;
                    s.content_bytes = 0;
                    s.layer([0,0,s.size[0],s.size[1]],json!({"kind":"image","asset":uploaded.path.relative(),"tint":[255,255,255,255]}))?;
                    s.image = Some(uploaded.path.relative().to_owned());
                    if let Some(args) = args {
                        self.blit(0x1e, &args)?;
                    } else {
                        self.drain(src)?;
                    }
                    true
                }
            },
            Job::Shape(mut task, rect) => match task.poll()? {
                ImageProcessState::Pending => {
                    self.job = Some(Job::Shape(task, rect));
                    return Ok(false);
                }
                ImageProcessState::Failed(e) => bail!("vector shape failed {e}"),
                ImageProcessState::Ready(image) => {
                    ensure!(image.client() == id, "wrong shape owner");
                    let uploaded = h.publish_image_resource(id, 1, image)?;
                    self.retire
                        .insert(uploaded.path.relative().to_owned(), self.selected);
                    self.entries.get_mut(&self.selected).unwrap().screen.layer(rect,json!({"kind":"image","asset":uploaded.path.relative(),"tint":[255,255,255,255]}))?;
                    true
                }
            },
            Job::Bitmap(mut task, var, size) => match task.poll()? {
                ImageProcessState::Pending => {
                    self.job = Some(Job::Bitmap(task, var, size));
                    false
                }
                ImageProcessState::Failed(e) => bail!("bitmap readback failed {e}"),
                ImageProcessState::Ready(image) => {
                    ensure!(
                        image.client() == id && image.size() == size,
                        "invalid bitmap capture"
                    );
                    *io = Some(pool.spawn(move |cancel| {
                        let row = size[0] as usize * 4;
                        let data = image.rgba();
                        ensure!(data.len() == row * size[1] as usize, "short bitmap capture");
                        // The GL profile returns RGBA in bottom-to-top row order.
                        let mut out = Vec::with_capacity(data.len());
                        for line in data.chunks_exact(row).rev() {
                            cancel.check()?;
                            out.extend_from_slice(line);
                        }
                        Ok(files::Completion::bitmap(var, out))
                    })?);
                    false
                }
            },
            Job::Read(mut task, path) => match task.poll()? {
                ImageProcessState::Pending => {
                    self.job = Some(Job::Read(task, path));
                    return Ok(false);
                }
                ImageProcessState::Failed(e) => bail!("Canvas readback failed {e}"),
                ImageProcessState::Ready(image) => {
                    ensure!(image.client() == id, "wrong capture owner");
                    if let Some(path) = path {
                        let fs = h.storage(id)?;
                        *io = Some(pool.spawn(move |cancel| {
                            use crysirror_image::bmp_encode::{BmpDepth, encode_bmp};
                            cancel.check()?;
                            let [w, h] = image.size();
                            ensure!(u64::from(w) * u64::from(h) <= 16 << 20, "BMP size limit");
                            let bytes = encode_bmp(w, h, &image.rgba(), BmpDepth::Bgr24)?;
                            cancel.check()?;
                            fs.write_atomic(&path, &bytes)?;
                            Ok(files::Completion::default())
                        })?);
                        false
                    } else {
                        let mut rgb = rgba_pixel_at(image.size(), &image.rgba(), [0, 0])?
                            .context("empty pget")?;
                        rgb[3] = 255;
                        self.entries.get_mut(&self.selected).unwrap().screen.rgb = rgb;
                        true
                    }
                }
            },
        };
        Ok(result)
    }
    // Alternating render targets must not retain every previous frame as a
    // nested snapshot. Freeze the completed source before queuing the copy.
    pub fn feedback(&mut self, h: &mut command::Host, args: &[V]) -> Result<bool> {
        let src = arg(args, 0, 0);
        if src == self.selected
            || !self.entries[&self.selected].offscreen
            || !self
                .entries
                .get(&src)
                .is_some_and(|w| w.offscreen && w.screen.image.is_none())
        {
            return Ok(false);
        }
        self.drain(src)?;
        self.flush(h.h, h.id)?;
        self.job = Some(Job::Feedback(
            h.h.begin_canvas_image(h.id, src as u32 + 1)?,
            src,
            Some(args.to_vec()),
        ));
        Ok(true)
    }
    pub fn target_image(&self, src: i32) -> Result<String> {
        let w = self.entries.get(&src).context("missing HGIMG4 buffer")?;
        ensure!(
            w.offscreen && src != self.selected,
            "invalid HGIMG4 render target"
        );
        w.screen
            .image
            .clone()
            .context("HGIMG4 texture requires a completed frame")
    }
    pub fn freeze_target(&mut self, h: &mut command::Host, src: i32) -> Result<()> {
        let w = self.entries.get(&src).context("missing HGIMG4 buffer")?;
        ensure!(w.offscreen, "HGIMG4 texture requires screen_offscreen");
        if w.screen.image.is_none() {
            self.drain(src)?;
            self.flush(h.h, h.id)?;
            self.job = Some(Job::Feedback(
                h.h.begin_canvas_image(h.id, src as u32 + 1)?,
                src,
                None,
            ));
        }
        Ok(())
    }
    pub fn pixel_op(
        &mut self,
        h: &mut command::Host,
        k: i32,
        v: &[V],
        quad: Option<[[i32; 4]; 2]>,
    ) -> Result<()> {
        let a = |i, d| arg(v, i, d);
        let id = self.selected;
        let screen = &self.entries[&id].screen;
        let [w, height] = screen.size;
        let rgb = screen.rgb;
        if matches!(k, 0x17 | 0x3c) {
            let name = asset(h.root, &string(v, 0)?)?;
            let index = if k == 0x3c {
                ensure!(a(2, 0) == 0, "unsupported celload mode");
                if a(1, -1) < 0 {
                    self.info(25, InputFrame::default())?
                } else {
                    a(1, 0)
                }
            } else {
                -1
            };
            ensure!(k != 0x3c || (1..256).contains(&index), "invalid celload ID");
            let mode = if k == 0x17 { a(1, 0) } else { 2 };
            ensure!((0..=2).contains(&mode), "invalid picload mode");
            self.job = Some(Job::Image(name, index, mode, h.h.image_metadata(h.id)?));
            return Ok(());
        }
        if matches!(k, 0xd | 0x21) {
            let [x, y] = screen.pos;
            self.drain(id)?;
            self.flush(h.h, h.id)?;
            let capture = id as u32 + 1;
            self.job = Some(if k == 0xd {
                let (x, y) = (a(0, x), a(1, y));
                ensure!(
                    (0..w).contains(&x) && (0..height).contains(&y),
                    "pget outside canvas"
                );
                Job::Read(
                    h.h.begin_canvas_region_image(h.id, capture, [x as u32, y as u32, 1, 1])?,
                    None,
                )
            } else {
                let path = files::save_path(&string(v, 0)?)?;
                Job::Read(h.h.begin_canvas_image(h.id, capture)?, Some(path))
            });
            return Ok(());
        }
        let (x, y) = (a(0, 0), a(1, 0));
        let rect = if let Some([xs, ys]) = quad {
            let x = *xs.iter().min().unwrap();
            let y = *ys.iter().min().unwrap();
            [
                x,
                y,
                xs.iter().max().unwrap().saturating_sub(x),
                ys.iter().max().unwrap().saturating_sub(y),
            ]
        } else if k == 0x12 {
            let (r, b) = (a(2, w), a(3, height));
            [
                x.min(r),
                y.min(b),
                r.abs_diff(x) as i32,
                b.abs_diff(y) as i32,
            ]
        } else {
            [x, y, a(2, w), a(3, height)]
        };
        let [x, y, w, height] = rect;
        ensure!(
            (1..=8192).contains(&w) && (1..=8192).contains(&height) && w * height <= 16 << 20,
            "shape bounds"
        );
        let bounds = [0., 0., w as f32, height as f32];
        let transform = [1., 0., 0., 1., 0., 0.];
        let commands = if let Some([xs, ys]) = quad {
            let pt = |i: usize| [(xs[i] - x) as f32, (ys[i] - y) as f32];
            vec![
                PathCommand::Move { to: pt(0) },
                PathCommand::Line { to: pt(1) },
                PathCommand::Line { to: pt(2) },
                PathCommand::Line { to: pt(3) },
                PathCommand::Close,
            ]
        } else if k == 0x12 {
            gdi_ellipse(bounds)
        } else {
            rectangle(bounds)?
        };
        let brush = if k == 0x38 {
            let color = |i: usize| {
                if v.get(i).is_none_or(|n| matches!(n, V::Omitted)) {
                    rgb
                } else {
                    let c = a(i, 0);
                    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
                }
            };
            let end = match a(4, 0) {
                0 => [w as f32, 0.],
                1 => [0., height as f32],
                _ => bail!("unsupported gradient direction"),
            };
            VectorBrush::LinearGradient {
                start: [0.; 2],
                end,
                stops: vec![
                    VectorGradientStop {
                        offset: 0.,
                        color: color(5),
                    },
                    VectorGradientStop {
                        offset: 1.,
                        color: color(6),
                    },
                ],
                spread: VectorSpread::Pad,
                transform,
            }
        } else {
            VectorBrush::Solid { color: rgb }
        };
        let outline = k == 0x12 && a(4, 1) == 0;
        let stroke = outline.then(|| VectorStroke {
            brush: brush.clone(),
            width: 1.,
            cap: VectorLineCap::Butt,
            join: VectorLineJoin::Round,
            miter_limit: 4.,
            dash: vec![],
            dash_offset: 0.,
            start_cap: None,
            end_cap: None,
            inset: true,
            outset: false,
            side: 0,
            compound: vec![],
            min_device_width: 0.,
        });
        let node = VectorNode::Path {
            commands,
            transform,
            fill: (!outline).then_some(brush),
            stroke,
            even_odd: false,
            anti_alias: false,
        };
        let spec = VectorSceneSpec {
            size: [w as u32, height as u32],
            clear: [0; 4],
            bitmaps: BTreeMap::new(),
            nodes: vec![node],
        };
        self.job = Some(Job::Shape(
            h.h.image_metadata(h.id)?.begin_vector_scene(spec)?,
            rect,
        ));
        Ok(())
    }
}
