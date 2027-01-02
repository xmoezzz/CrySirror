// SPDX-License-Identifier: MPL-2.0
//! HGIMG4 script-visible transform nodes. IDs index the guest pool only.
use super::*;
use command::Host;
use glam::{Mat3, Quat, Vec3};
pub(crate) mod bundle;
mod clips;
mod events;
mod geometry;
mod physics;
mod projection;
pub(crate) mod shader;
use geometry::{Geometry, Material, Model};
use projection::Camera;
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Sprite {
    source: i32,
    params: [i32; 3],
    angles: [f32; 4],
}

#[derive(Serialize, Deserialize)]
struct Node {
    #[serde(default)]
    playback: clips::Playback,
    #[serde(default)]
    bundle: Arc<bundle::Bundle>,
    #[serde(default)]
    detached: bool,
    #[serde(default)]
    physics: Option<physics::Binding>,
    #[serde(default)]
    model: Option<Model>,
    #[serde(default)]
    light: Option<Light>,
    #[serde(default)]
    sprite: Option<Sprite>,
    #[serde(default)]
    camera: Option<Camera>,
    tracks: [Option<(i32, u32)>; 4],
    origins: BTreeMap<i32, [f32; 3]>,
    name: String,
    prm: [i32; 14],
    render: [i32; 2],
    channels: [[f32; 4]; 8],
}
impl Node {
    fn new(id: i32) -> Self {
        let mut channels = [[0.; 4]; 8];
        channels[1][3] = 1.;
        channels[2] = [1.; 4];
        Self {
            playback: Default::default(),
            bundle: Default::default(),
            detached: false,
            physics: None,
            model: None,
            light: None,
            sprite: None,
            camera: None,
            tracks: [None; 4],
            origins: Default::default(),
            name: String::new(),
            prm: [0, 0, 1, 0, id, 0, 0, 0, -1, -1, -1, -1, 255, 0],
            render: [1; 2],
            channels,
        }
    }
    fn position(&self) -> Vec3 {
        Vec3::from_slice(&self.channels[0])
    }
    fn read(&self, m: i32) -> Result<[f32; 4]> {
        if let Some(s) = self.sprite {
            if matches!(m, 9..=11) {
                return Ok(s.angles);
            }
            ensure!(m != 1 && m != 12, "sprite has no 3D orientation");
        }
        match m {
            0..=3 | 5..=7 => Ok(self.channels[m as usize]),
            // The Dish getter starts with a zero-initialized Vector4.
            // EFX and AXANG do not supply components in this profile.
            4 | 8 => Ok([0.; 4]),
            9 => {
                let [x, y, z, w] = self.channels[1];
                let a = |n: f32, d: f32| (2. * f64::from(n)).atan2(1. - 2. * f64::from(d)) as f32;
                Ok([
                    a(w * x + y * z, x * x + y * y),
                    (2. * f64::from(w * y - z * x)).clamp(-1., 1.).asin() as f32,
                    a(w * z + x * y, y * y + z * z),
                    0.,
                ])
            }
            12 => Ok((Quat::from_array(self.channels[1]) * Vec3::NEG_Z)
                .extend(1.)
                .to_array()),
            _ => bail!("unavailable HGIMG4 read channel {m}"),
        }
    }
    fn write(&mut self, m: i32, v: [f32; 4], add: bool) -> Result<()> {
        ensure!(v.iter().all(|n| n.is_finite()), "invalid HGIMG4 transform");
        if let Some(s) = &mut self.sprite {
            if matches!(m, 9..=11) {
                for (n, x) in s.angles.iter_mut().zip(v) {
                    *n = if add { *n + x } else { x };
                }
                return Ok(());
            }
            ensure!(m != 1, "sprite has no quaternion");
        }
        // Caller resolves the target first. Keep the native channel
        // semantics even during event playback. 0xcc addresses FORWARD
        // (12), which can be read but has no additive rotation.
        if matches!(m, 4 | 8) || (add && m == 12) {
            return Ok(());
        }
        if matches!(m, 1 | 9..=11) {
            let mut q = if add {
                Quat::from_array(self.channels[1])
            } else {
                Quat::IDENTITY
            };
            if m == 1 {
                q *= Quat::from_array(v)
            } else {
                let order = match (m, add) {
                    (10, true) => [1, 2, 0],
                    (10, false) => [1, 0, 2],
                    (11, _) => [2, 1, 0],
                    _ => [0, 1, 2],
                };
                if add {
                    for i in order {
                        q *= Quat::from_axis_angle([Vec3::X, Vec3::Y, Vec3::Z][i], v[i]);
                    }
                } else {
                    // Assignment goes through a matrix decomposition. Direct
                    // quaternion products can shift a 256-step angle by one.
                    let rotations = [
                        Mat3::from_rotation_x(v[0]),
                        Mat3::from_rotation_y(v[1]),
                        Mat3::from_rotation_z(v[2]),
                    ];
                    let matrix = order
                        .into_iter()
                        .fold(Mat3::IDENTITY, |m, i| m * rotations[i]);
                    let [x, y, z] =
                        [matrix.x_axis, matrix.y_axis, matrix.z_axis].map(Vec3::normalize);
                    let trace = x.x + y.y + z.z + 1.;
                    q = if trace > 1. {
                        let s = 0.5 / trace.sqrt();
                        Quat::from_xyzw((y.z - z.y) * s, (z.x - x.z) * s, (x.y - y.x) * s, 0.25 / s)
                    } else {
                        let mut r = Quat::from_mat3(&Mat3::from_cols(x, y, z));
                        let major = if x.x > y.y && x.x > z.z {
                            r.x
                        } else if y.y > z.z {
                            r.y
                        } else {
                            r.z
                        };
                        if major < 0. {
                            r = -r
                        }
                        r
                    }
                }
            }
            ensure!(q.is_finite(), "rotation overflow");
            self.channels[1] = q.to_array();
        } else {
            ensure!(
                matches!(m, 0 | 2 | 3 | 5..=7),
                "unavailable HGIMG4 write channel {m}"
            );
            let dst = &mut self.channels[m as usize];
            let mut next = if add {
                std::array::from_fn(|i| dst[i] + v[i])
            } else {
                v
            };
            if m == 0 || m == 2 {
                next[3] = if m == 2 { 1. } else { 0. }
            }
            ensure!(next.iter().all(|n| n.is_finite()), "transform overflow");
            *dst = next;
        }
        Ok(())
    }
    fn step(&mut self, border: [[f32; 3]; 2]) -> bool {
        let mode = self.prm[3];
        if self.prm[13] != 0 {
            let a = self.prm[12].saturating_add(self.prm[13]);
            if a <= 0 {
                return false;
            }
            if a > 255 {
                self.prm[13] = 0
            }
            self.prm[12] = a.min(255);
        }
        if mode & 512 != 0 {
            if self.prm[5] <= 0 {
                return false;
            }
            self.prm[5] -= 1;
        }
        let mut pos = self.channels[0];
        for (i, x) in pos[..3].iter_mut().enumerate() {
            if mode & 32 != 0 {
                *x += self.channels[3][i]
            }
            if mode & 128 != 0 && (*x < border[0][i] || *x > border[1][i]) {
                if mode & 64 != 0 {
                    *x = x.max(border[0][i]).min(border[1][i]);
                    self.channels[3][i] *= -1.;
                } else if mode & 32768 != 0 {
                    self.prm[3] |= 1;
                    return true;
                } else {
                    return false;
                }
            }
        }
        self.channels[0] = pos;
        true
    }
}

#[derive(Serialize, Deserialize)]
pub struct Scene {
    #[serde(default)]
    detached: bool,
    #[serde(default)]
    log: String,
    #[serde(default = "log_default")]
    pub log_write: i32,
    #[serde(default = "variable_time")]
    pub fixed_ms: i32,
    #[serde(default)]
    sampler: u64,
    #[serde(skip)]
    solver: Option<crysirror_physics::PhysicsWorld>,
    #[serde(skip)]
    last_step: Option<u64>,
    #[serde(default)]
    fraction: u64,
    #[serde(skip)]
    last_animation: Option<u64>,
    #[serde(default)]
    geometry: Geometry,
    #[serde(default)]
    materials: BTreeMap<i32, Material>,
    #[serde(default)]
    pub(crate) user_shader: Option<shader::Shader>,
    #[serde(default)]
    pub(crate) user_files: [String; 3],
    #[serde(default)]
    proxies: BTreeMap<i32, (i32, Option<usize>)>,
    #[serde(default)]
    touch: Option<(i32, Option<usize>)>,
    #[serde(default = "default_lights")]
    lights: [Vec<i32>; 3],
    #[serde(default)]
    camera: i32,
    #[serde(default)]
    viewport: Option<[i32; 4]>,
    events: BTreeMap<i32, events::Event>,
    nodes: BTreeMap<i32, Node>,
    pool: [i32; 2],
    selected: [i32; 2],
    search: [i32; 3],
    border: [[f32; 3]; 2],
}
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Light {
    kind: usize,
    range: f32,
    inner: f32,
    outer: f32,
}
fn variable_time() -> i32 {
    -1
}
fn log_default() -> i32 {
    1
}
fn default_lights() -> [Vec<i32>; 3] {
    [vec![1], vec![], vec![]]
}
impl Default for Scene {
    fn default() -> Self {
        let mut camera = Node::new(0);
        camera.channels[0][2] = 100.;
        camera.camera = Some(Camera {
            planes: [45., 0., 0.5, 768.],
            orthographic: false,
        });
        let mut light = Node::new(1);
        light.light = Some(Light::default());
        light.channels[1] = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_4).to_array();
        light.channels[3] = [0.25, 0.25, 0.25, 1.];
        light.channels[5] = [1.; 4];
        Self {
            detached: false,
            log: String::new(),
            log_write: 1,
            fixed_ms: -1,
            sampler: 0,
            solver: None,
            last_step: None,
            fraction: 0,
            last_animation: None,
            geometry: Default::default(),
            materials: Default::default(),
            user_shader: None,
            user_files: Default::default(),
            proxies: Default::default(),
            touch: None,
            lights: default_lights(),
            camera: 0,
            viewport: None,
            events: Default::default(),
            nodes: BTreeMap::from([(0, camera), (1, light)]),
            selected: [0; 2],
            pool: [0, 1024],
            search: [0; 3],
            border: [[-50., 0., -50.], [50., 100., 50.]],
        }
    }
}
fn key(i: i32) -> i32 {
    match i {
        0x100002 => 0,
        0x100003 => 1,
        _ => i,
    }
}
impl Scene {
    pub(crate) fn advance_clips(&mut self, now: u64) -> Result<()> {
        let ms = u64::try_from(self.fixed_ms)
            .unwrap_or_else(|_| now.saturating_sub(self.last_animation.unwrap_or(now)));
        self.last_animation = Some(now);
        for n in self
            .nodes
            .values_mut()
            .filter(|n| !n.bundle.tracks.is_empty())
        {
            n.playback.advance(&n.bundle.tracks, ms)?;
        }
        Ok(())
    }
    pub fn valid(&self) -> bool {
        self.log.len() <= 1 << 20
            && self.events.len() <= 1024
            && self.geometry.valid()
            && self.materials.len() + self.proxies.len() <= 256
            && !self.lights[0].is_empty()
            && self.lights.iter().all(|set| set.len() <= 9)
            && self.pool[0] >= 0
            && self.pool[0] <= self.pool[1]
            && self.pool[1] <= 1024
            && self.nodes.iter().all(|(id, n)| {
                (0..1024).contains(id)
                    && n.playback.valid()
                    && n.bundle.tree.len() <= 1024
                    && n.bundle.tracks.len() <= 512
                    && n.bundle.tracks.iter().all(clips::Track::valid)
                    && n.bundle.parts.len() <= 128
                    && n.bundle.parts.iter().all(|(name, m)| {
                        name.len() <= 4096 && m.geometry.valid() && m.lights.len() <= 27
                    })
                    && n.model
                        .as_ref()
                        .is_none_or(|m| m.geometry.valid() && m.lights.len() <= 27)
                    && n.light.is_none_or(|l| l.kind < 3)
                    && n.physics.as_ref().is_none_or(physics::Binding::valid)
                    && n.name.len() <= 4096
                    && n.channels.iter().flatten().all(|x| x.is_finite())
            })
    }
    fn allocate(&mut self) -> Option<i32> {
        let id = (self.pool[0]..self.pool[1]).find(|i| !self.nodes.contains_key(i))?;
        self.nodes.insert(
            id,
            Node {
                detached: self.detached,
                ..Node::new(id)
            },
        );
        Some(id)
    }
    fn get(&self, id: i32) -> Result<&Node> {
        self.nodes
            .get(&key(id))
            .ok_or_else(|| GuestFault(3, "missing HGIMG4 node").into())
    }
    fn node(&mut self, id: i32) -> Result<&mut Node> {
        self.nodes
            .get_mut(&key(id))
            .ok_or_else(|| GuestFault(3, "missing HGIMG4 node").into())
    }
    fn find(&self, v: &[V], nearest: bool) -> Result<i32> {
        let id = key(arg(v, 0, 0));
        let Some(me) = self.nodes.get(&id) else {
            return Ok(-1);
        };
        let mut group = if nearest { arg(v, 1, 0) } else { 0 };
        if group == 0 {
            group = me.prm[7]
        }
        let mut radius = if nearest {
            v.get(2).map_or(10., V::float)
        } else {
            v.get(1).map_or(1., V::float)
        } as f32;
        let start = if nearest { 0 } else { arg(v, 2, 0) };
        let count = if nearest { -1 } else { arg(v, 3, -1) };
        ensure!(
            start >= 0 && radius >= 0.,
            "HGIMG4 unsupported collision range"
        );
        let end = if count < 0 {
            1024
        } else {
            start.saturating_add(count).min(1024)
        };
        let mut found = -1;
        for i in start..end {
            let Some(other) = self.nodes.get(&i) else {
                continue;
            };
            if id == i || other.prm[6] & group == 0 {
                continue;
            }
            if me.sprite.is_some() != other.sprite.is_some() {
                continue;
            }
            let delta = (me.position() - other.position()).abs();
            let d = if me.sprite.is_some() {
                delta.x.min(delta.y)
            } else {
                delta.length()
            };
            if !nearest
                && if me.sprite.is_some() {
                    delta.x.max(delta.y) < radius
                } else {
                    d <= radius
                }
            {
                return Ok(i - start);
            }
            if d < radius {
                found = other.prm[4];
                radius = d
            }
        }
        Ok(found)
    }
}

impl Machine {
    pub fn gp(&mut self, p: &Program, h: &mut Host, k: i32, s: &mut &[Token]) -> Result<()> {
        if k == 0xfb {
            let mut fields = modules::args(s, false)?.into_iter();
            let mut field = fields.next().context("missing matrix target")?;
            let id = arg(&self.args(p, Some(h), &mut field, false, 0)?, 0, 0);
            let mut field = fields.next().context("missing matrix parameter")?;
            let name = string(&self.tail_args(p, h, &mut field)?, 0)?;
            let mut field = fields.next().context("missing matrix array")?;
            let (var, _) = self.operand(p, h, &mut field)?;
            ensure!(
                field.is_empty()
                    && self.vars[var].dim[0] >= 16
                    && matches!(self.vars[var].cells[0], V::F(_)),
                "expected double matrix array"
            );
            let mut field = fields.next().unwrap_or_default();
            let count = arg(&self.tail_args(p, h, &mut field)?, 0, 1);
            ensure!(fields.next().is_none(), "unexpected matrix arguments");
            let mat = if id & 0x200000 != 0 {
                if count < 1 {
                    self.stat = -2;
                    return Ok(());
                }
                self.gp
                    .material_mut(id)?
                    .context("missing matrix material")?
            } else {
                let Some(model) = self.gp.node(id)?.model.as_mut() else {
                    self.stat = -1;
                    return Ok(());
                };
                &mut model.material
            };
            ensure!(
                count == 1 && name == "u_worldViewProjectionMatrix",
                "unsupported HGIMG4 matrix binding"
            );
            let cells = self.vars[var]
                .cells
                .get(..16)
                .context("short HGIMG4 matrix")?;
            let columns = std::array::from_fn(|i| cells[(i % 4) * 4 + i / 4].float() as f32);
            ensure!(
                columns.iter().all(|v| v.is_finite()),
                "invalid matrix value"
            );
            mat.wvp = Some(columns);
            self.stat = 0;
            return Ok(());
        }
        if k == 0x157 {
            return self.contact_info(p, h, s);
        }
        if k == 0xd8 {
            return self.gp_coordinates(p, h, s);
        }
        let getter = matches!(k,0x80..=0x89|0x90..=0x97|0x10f);
        if getter {
            let mut fields = modules::args(s, false)?.into_iter();
            let mut field = fields.next().context("missing node index")?;
            let id = arg(&self.args(p, Some(h), &mut field, false, 0)?, 0, 0);
            let mut slots = vec![];
            for mut field in fields {
                slots.push(self.operand(p, h, &mut field)?);
                ensure!(field.is_empty(), "invalid HGIMG4 result variable");
            }
            ensure!(
                slots.len() == if k == 0x81 { 4 } else { 3 },
                "bad vector result arity"
            );
            let data = self
                .gp
                .read_vector(id, if k == 0x10f { 9 } else { k & 15 })?;
            for ((id, at), x) in slots.into_iter().zip(data) {
                let v = match k {
                    0x10f => V::I((x * (256. / std::f32::consts::TAU)) as i32),
                    0x90..=0x97 => V::I(x as i32),
                    _ => V::F(x.into()),
                };
                self.set(id, at, vec![v])?;
            }
            return Ok(());
        }
        let dest = if matches!(
            k,
            0xf8|0x75|0x10d|0xf6|0x156|0x158|0x15f|0x71..=0x73|0x76..=0x78|0xfe|0x154|0x155|0x159|0x104 | 0x64 | 0x74 | 0x79 | 0x6c | 0x6f | 0x7f | 0xd2..=0xd4 | 0xd9 | 0xdb | 0xde
        ) {
            Some(self.operand(p, h, s)?)
        } else {
            None
        };
        let args = if dest.is_some() {
            self.tail_args(p, h, s)?
        } else {
            self.args(p, Some(h), s, false, 0)?
        };
        let a = |i, d| arg(&args, i, d);
        let (id, y, z) = (a(0, 0), a(1, 0), a(2, 0));
        let xyz = |start: usize| -> [f32; 4] {
            std::array::from_fn(|i| {
                if i == 3 {
                    1.
                } else {
                    args.get(start + i).map_or(0., V::float) as f32
                }
            })
        };
        if matches!(k, 0x73 | 0xfd) {
            let mut paths = self.gp.user_files.clone();
            for (i, path) in paths.iter_mut().enumerate() {
                if args.get(i).is_some_and(|x| !matches!(x, V::Omitted)) {
                    *path = string(&args, i)?;
                }
            }
            return self.load_shader(h, dest, paths, a(3, -1), a(4, 0));
        }
        if k == 0x75 {
            ensure!(
                args.get(2).is_none_or(|v| v.text().is_empty()),
                "custom GPB defines unavailable"
            );
            return self.load_bundle(
                h,
                dest.context("missing GPB result")?,
                &string(&args, 0)?,
                args.get(1).map(V::text).unwrap_or_default(),
            );
        }
        let scene = &mut self.gp;
        let mut result = None;
        match k {
            0x60 => {
                self.gfx.reset_buffers();
                if id == 1 {
                    for n in scene.nodes.values_mut() {
                        n.detached = true;
                    }
                } else {
                    *scene = Scene {
                        log: std::mem::take(&mut scene.log),
                        log_write: scene.log_write,
                        fixed_ms: scene.fixed_ms,
                        ..Scene::default()
                    };
                }
            }
            0xf7..=0xfa => {
                (self.stat, result) = if let Some(n) = scene.nodes.get_mut(&id) {
                    n.playback.command(k, &args)?
                } else {
                    (-1, (k == 0xf8).then_some(V::I(0)))
                };
            }
            0x62 => scene.detached = id < 0,
            0xf6 => result = Some(V::S(scene.log.clone())),
            0xff => {
                use std::fmt::Write;
                if scene.log_write != 0 {
                    for n in scene
                        .nodes
                        .values()
                        .filter(|n| !n.detached && n.sprite.is_none())
                    {
                        if let Some(m) = &n.model {
                            writeln!(
                                scene.log,
                                "pickupNode -- #model {} (deep:0)(part:{})",
                                n.name, m.parts
                            )?;
                        } else {
                            writeln!(scene.log, "pickupNode -- #node {} (deep:0)", n.name)?;
                        }
                        let mut last = None;
                        for (name, m) in &n.bundle.parts {
                            if last != Some(name) {
                                writeln!(
                                    scene.log,
                                    "pickupNode -- #model {name} (deep:1)(part:{})",
                                    m.parts
                                )?;
                                last = Some(name);
                            }
                        }
                        ensure!(scene.log.len() <= 1 << 20, "HGIMG4 report size limit");
                    }
                }
            }
            0x61 => {
                let flags = a(0, -1);
                ensure!(y & 0xff0000 == 0, "unavailable HGIMG4 render group");
                if flags & 1 != 0 {
                    scene.update(&mut self.seed)?;
                    ensure!(scene.valid(), "HGIMG4 transform overflow");
                }
                scene.render_models(&mut self.gfx, flags)?;
                for (bit, late) in [(4, false), (16, true)] {
                    if flags & bit == 0 {
                        continue;
                    }
                    for n in scene.nodes.values() {
                        let Some(s) = n.sprite else { continue };
                        let [_, cell, mode] = s.params;
                        let mode = match mode {
                            2 => 1,
                            4 => 3,
                            other => other,
                        };
                        let alpha = n.prm[12];
                        if n.prm[2] == 0
                            || n.prm[3] & 1 != 0
                            || alpha <= 0
                            || late != (alpha < 255 || n.prm[3] & 0x4000 != 0)
                        {
                            continue;
                        }
                        self.gfx.draw(
                            0x11,
                            &[n.channels[0][0] as i32, n.channels[0][1] as i32].map(V::I),
                            h.root,
                        )?;
                        self.gfx
                            .draw(0x20, &[mode, 32, 32, alpha].map(V::I), h.root)?;
                        self.gfx.draw(
                            0x3e,
                            &[
                                V::I(s.source),
                                V::I(cell),
                                V::F(n.channels[2][0].into()),
                                V::F(n.channels[2][1].into()),
                                V::F(s.angles[2].into()),
                            ],
                            h.root,
                        )?;
                    }
                }
            }
            0x63 | 0x15c | 0x15d => {
                let node = scene.node(id)?;
                let dst = match y {
                    2..=7 | 12 | 13 => &mut node.prm[y as usize],
                    256..=258 => {
                        &mut node
                            .sprite
                            .as_mut()
                            .context("sprite parameter on node")?
                            .params[y as usize - 256]
                    }
                    _ => bail!("unsupported object parameter {y}"),
                };
                *dst = match k {
                    0x15c => *dst | z,
                    0x15d => *dst & !z,
                    _ => z,
                };
                if y == 2 {
                    *dst = *dst as i16 as i32;
                    if *dst == 0 {
                        scene.drop_node(key(id));
                    }
                }
            }
            0x64 => {
                let n = scene.get(id)?;
                result = Some(V::I(match y {
                    2..=13 => n.prm[y as usize],
                    256..=258 => {
                        n.sprite.context("sprite parameter on node")?.params[y as usize - 256]
                    }
                    _ => bail!("unsupported object parameter {y}"),
                }));
            }
            0x71 | 0x72 | 0x10d => {
                let slot = scene.free_material();
                if let Some(slot) = slot {
                    let mut mat = Material::new(if k == 0x71 { a(0, -1) } else { -1 }, y)?;
                    if k == 0x10d {
                        self.gfx.freeze_target(h, id)?;
                        mat.target = Some(id);
                        mat.sampler = scene.next_sampler()?;
                    } else if k == 0x72 {
                        mat.texture = Some(asset(h.root, &string(&args, 0)?)?);
                        mat.sampler = scene.next_sampler()?;
                    }
                    scene.materials.insert(slot, mat);
                }
                result = Some(V::I(slot.unwrap_or(-1)));
            }
            0x76..=0x78 | 0x155 => result = Some(V::I(scene.create_model(k, &args)?)),
            0xfc | 0x15b | 0x15e => {
                if k == 0x15b && z & 0x400000 != 0 {
                    self.gfx.freeze_target(h, z & 0xfffff)?;
                }
                self.stat = scene.texture_parameter(k, id, &args, h.root)?;
            }
            0x68 | 0x69 | 0xf4 | 0xf5 | 0x15a => {
                let name = string(&args, 1)?;
                if let Some(shader) = self.gfx.shader_mut(id) {
                    self.stat = shader.parameter(k, &name, &args)?;
                    return Ok(());
                }
                let mat = scene.material_mut(id)?;
                if let Some(mat) = mat {
                    if k != 0x69
                        && let Some(shader) = mat.shader.as_mut()
                    {
                        self.stat = shader.parameter(k, &name, &args)?;
                        return Ok(());
                    }
                    let [x, y, z, _] = xyz(2);
                    match (k, name.as_str()) {
                        (0x68, "u_ambientColor") => mat.ambient = Some([x, y, z]),
                        (0xf5, "u_diffuseColor") => {
                            mat.color = [x, y, z];
                            mat.opacity = args.get(5).map_or(0., V::float) as f32;
                        }
                        (0xf4, "u_specularExponent") => {
                            ensure!(x >= 0., "invalid specular exponent");
                            mat.exponent = x;
                        }
                        (0x15a, "u_textureOffset") => mat.offset = [x, y],
                        (0x15a, "u_textureRepeat") => mat.scale = [x, y],
                        (0x69, key) => {
                            let mask = match key.to_ascii_lowercase().as_str() {
                                "cullface" => 4,
                                "depthtest" => 8,
                                "depthwrite" => 16,
                                _ => bail!("unsupported HGIMG4 render state {key}"),
                            };
                            let flag = string(&args, 2)?;
                            if flag.eq_ignore_ascii_case("true") {
                                mat.flags &= !mask;
                            } else if flag.eq_ignore_ascii_case("false") {
                                mat.flags |= mask;
                            } else {
                                bail!("invalid render state {flag}")
                            }
                        }
                        _ => bail!("unsupported HGIMG4 material parameter {name}"),
                    }
                    self.stat = 0;
                } else {
                    self.stat = -1;
                }
            }
            0x7a => {
                let f = |i, d| match args.get(i) {
                    None | Some(V::Omitted) => d,
                    Some(v) => v.float() as f32,
                };
                let light = Light {
                    kind: if matches!(y, 1 | 2) { y as usize } else { 0 },
                    range: f(2, 1.),
                    inner: f(3, 0.5),
                    outer: f(4, 1.),
                };
                ensure!(light.kind == 0 || light.range > 0., "invalid light range");
                ensure!(
                    light.kind != 2 || light.inner.cos() > light.outer.cos(),
                    "invalid spot cone"
                );
                let index = if id < 0 {
                    scene.allocate().context("HGIMG4 light pool exhausted")?
                } else {
                    id
                };
                let n = scene.node(index)?;
                ensure!(n.sprite.is_none(), "sprite cannot hold light");
                if id < 0 {
                    n.channels[1] = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_4).to_array();
                }
                n.light = Some(light);
                n.channels[3] = [0.25, 0.25, 0.25, 1.];
                n.channels[5] = [1.; 4];
            }
            0x66 => {
                if id >= 0 {
                    ensure!((0..10).contains(&y), "invalid light slot");
                    let light = scene.get(id)?.light.context("node does not own a light")?;
                    if let Some(slot) = scene.lights[light.kind].get_mut(y as usize) {
                        *slot = key(id);
                    }
                }
            }
            0x150 => {
                scene.lights =
                    std::array::from_fn(|i| vec![1; a(i, -1).clamp(i32::from(i == 0), 9) as usize]);
            }
            0x151 => {
                let lights = scene.lights.iter().flatten().copied().collect();
                if let Some(m) = scene.nodes.get_mut(&id).and_then(|n| n.model.as_mut()) {
                    m.lights = lights;
                }
                self.stat = 0;
            }
            0x152 => scene.geometry = Default::default(),
            0x153 => self.stat = scene.geometry.polygon([id, y, z, a(3, -1)])?,
            0x154 => {
                result = Some(V::I(scene.geometry.add(std::array::from_fn(|i| {
                    args.get(i).map_or(0., V::float) as f32
                }))?))
            }
            0xfe if y == 1 => result = Some(V::I(self.gfx.screen_material(id))),
            0xfe => {
                ensure!(y == 0, "HGIMG4 native texture ID unavailable");
                result = Some(V::I(scene.nodes.get(&id).map_or(-1, |n| n.prm[9])));
            }
            0x159 => {
                let name = if args.len() > 2 {
                    string(&args, 2)?
                } else {
                    String::new()
                };
                (self.stat, result) = scene.node_info(id, y, &name)?;
            }
            0x67 => {
                ensure!(scene.get(id)?.camera.is_some(), "node has no camera");
                scene.camera = key(id);
            }
            0x6a => {
                let [w, h] = self.gfx.current().size;
                scene.viewport = Some([id, y, a(2, w), a(3, h)]);
            }
            0x6b => {
                let name = string(&args, 1)?;
                ensure!(name.len() <= 4096, "node name too long");
                scene.node(id)?.name = name;
            }
            0x6c => result = Some(V::S(scene.get(id)?.name.clone())),
            0x6d => {
                let [x, y, z, _] = xyz(0);
                scene.border = match a(3, 0) {
                    0 => [[-x / 2., -y / 2., -z / 2.], [x / 2., y / 2., z / 2.]],
                    1 => [[x, y, z], scene.border[1]],
                    2 => [scene.border[0], [x, y, z]],
                    _ => bail!("invalid border mode"),
                };
            }
            0x6e => scene.search = [0, id, y],
            0x6f => {
                let [start, exclude, group] = scene.search;
                let mut found = -1;
                for (&idx, n) in scene.nodes.range(start..) {
                    scene.search[0] = idx + 1;
                    if group == 0 || n.prm[6] & group != 0 && n.prm[3] & exclude == 0 {
                        found = n.prm[4];
                        break;
                    }
                }
                if found == -1 {
                    scene.search[0] = 1024
                }
                result = Some(V::I(found));
            }
            0x70 => {
                scene.drop_node(id);
            }
            0x7b => {
                let mode = &mut scene.node(id)?.prm[3];
                self.stat = *mode;
                *mode = match z {
                    0 => *mode | y,
                    1 => *mode & !y,
                    _ => y,
                };
            }
            0x7d | 0xf0 | 0xf2 | 0x156 | 0x158 | 0x15f => {
                result = scene.physics_op(k, &args, h.id, h.now, &mut self.stat)?
            }
            0x7c => {
                let n = scene.node(id)?;
                ensure!(n.sprite.is_none(), "sprite has no camera axis");
                let target = Vec3::from_slice(&xyz(1));
                let back = (n.position() - target).normalize_or_zero();
                // The original decomposer leaves the identity quaternion in
                // place when the look-at basis contains a zero-length axis.
                n.channels[1] = if let Some(right) = Vec3::Y.cross(back).try_normalize() {
                    Quat::from_mat3(&Mat3::from_cols(right, back.cross(right), back))
                } else {
                    Quat::IDENTITY
                }
                .to_array();
            }
            0x7e => {
                let defaults = [45., 1.5, 0.5, 768.];
                let planes = std::array::from_fn(|i| match args.get(i + 1) {
                    Some(v) if *v != V::Omitted => v.float() as f32,
                    _ => defaults[i],
                });
                ensure!(
                    planes.iter().all(|p| p.is_finite() && *p > 0.) && planes[2] < planes[3],
                    "invalid camera frustum"
                );
                let id = if id < 0 {
                    scene.allocate().context("HGIMG4 object pool exhausted")?
                } else {
                    id
                };
                let n = scene.node(id)?;
                ensure!(n.sprite.is_none(), "sprite cannot host a camera");
                n.camera = Some(Camera {
                    planes,
                    orthographic: a(5, 0) != 0,
                });
                n.channels[0] = [0., 0., 100., 1.];
            }
            0x74 | 0x79 | 0x7f => {
                if k == 0x79 {
                    self.gfx.cell_size(id)?;
                }
                let mut next = None;
                if k != 0x74 || scene.nodes.contains_key(&id) {
                    next = scene.allocate();
                    if let Some(i) = next {
                        if k == 0x74 {
                            let src = scene.get(id)?;
                            let mut n = Node {
                                detached: scene.detached,
                                ..Node::new(i)
                            };
                            if let Some(s) = src.sprite {
                                n.sprite = Some(Sprite {
                                    source: s.source,
                                    params: [i, s.params[1], s.params[2]],
                                    angles: [0.; 4],
                                });
                                n.prm[3] = 256;
                            } else {
                                n.name = src.name.clone();
                                n.channels[..3].copy_from_slice(&src.channels[..3]);
                                n.render = src.render;
                                n.model = src.model.clone();
                                n.bundle = src.bundle.clone();
                                n.playback = src.playback.clone();
                                n.prm[8] = src.prm[8];
                                n.prm[9] = src.prm[9];
                                for p in [3, 5, 6, 7, 12, 13] {
                                    n.prm[p] = src.prm[p];
                                }
                            }
                            n.prm[3] |= y;
                            scene.nodes.insert(i, n);
                            if a(2, -1) >= 0 {
                                scene.event(0x100, &[V::I(i), V::I(z), V::I(-1)], self.stat)?;
                            }
                        } else if k == 0x79 {
                            let n = scene.node(i)?;
                            n.sprite = Some(Sprite {
                                source: id,
                                params: [i, y, a(2, 3)],
                                angles: [0.; 4],
                            });
                            n.prm[3] |= 256;
                        }
                    }
                }
                result = Some(V::I(next.unwrap_or(-1)));
            }
            0xa0..=0xa7 | 0xd7 => scene.selected = [id, if k == 0xd7 { y } else { k & 15 }],
            0xb0..=0xbb | 0xc0..=0xca | 0xcc => {
                let mut v = xyz(1);
                if k == 0xb1 {
                    v[3] = args.get(4).map_or(0., V::float) as f32
                }
                scene.write_vector(id, k & 15, v, k >= 0xc0)?;
            }
            0xd0..=0xd4 => {
                let [node, moc] = scene.selected;
                let n = scene.node(node)?;
                if let Some((i, _)) = dest {
                    if self.vars[i].cells[0].ty() != 3 {
                        self.set(i, 0, vec![V::F(0.); 4])?;
                    } else if self.vars[i].dim[0] < 4 {
                        let at = self.vars[i].dim[0];
                        self.set(i, at, vec![V::F(0.); 4 - at])?;
                    }
                    if k == 0xd4 {
                        let data = self.gp.get(node)?.read(moc)?;
                        return self.set(i, 0, data.map(|f| V::F(f.into())).to_vec());
                    }
                    let v = std::array::from_fn(|j| self.vars[i].cells[j].float() as f32);
                    self.gp.node(node)?.write(moc, v, k == 0xd3)?;
                } else {
                    n.write(moc, xyz(0), k == 0xd1)?;
                }
            }
            0xd5 | 0xd6 => scene.node(id)?.write(
                9,
                [y, z, a(3, 0), 0].map(|i| i as f32 * (std::f32::consts::TAU / 256.)),
                k == 0xd6,
            )?,
            0xd9 | 0xde => result = Some(V::I(scene.find(&args, k == 0xde)?)),
            0xda => scene.node(id)?.prm[6..8].copy_from_slice(&[y, z]),
            0xdb => {
                let n = scene.get(id)?;
                result = Some(match y {
                    0 | 1 => V::I(n.prm[y as usize + 6]),
                    2 | 3 => V::I(n.render[y as usize - 2]),
                    _ => bail!("unavailable collision field {y}"),
                });
            }
            0xdc => {
                self.stat = if scene.nodes.contains_key(&key(id)) {
                    0
                } else {
                    -1
                }
            }
            0xf1 => {
                let end = if a(1, -1) < 0 {
                    1024
                } else {
                    id.saturating_add(y)
                };
                ensure!(
                    (0..1024).contains(&id) && end <= 1024,
                    GuestFault(3, "bad object pool")
                );
                scene.pool = [id, end];
            }
            0xf3 => scene.node(id)?.prm[12] = a(1, 255).clamp(0, 255),
            0x104 => result = Some(V::I(scene.next_event())),
            0x100..=0x103 | 0x105..=0x10a | 0x110..=0x13c => {
                self.stat = scene.event(k, &args, self.stat)?
            }
            0x10e => scene.node(id)?.render = [a(1, 1), a(2, 1)],
            _ => bail!("unsupported HGIMG4 operation {k:#x}"),
        }
        if let Some(value) = result {
            let (id, at) = dest.context("missing output slot")?;
            self.set(id, at, vec![value])?;
        }
        Ok(())
    }
}
