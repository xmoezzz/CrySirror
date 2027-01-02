// SPDX-License-Identifier: MPL-2.0
//! Keep guest body parameters and results in the VM snapshot. Shared solver
//! handles never escape the owning VM and are rebuilt after a restore.
use super::*;
use crysirror_physics::{
    BodyDesc, BodyKey, BodyKind, ColliderDesc, PhysicsWorld, Pose, QueryOptions, Shape, WorldConfig,
};

#[derive(Serialize, Deserialize)]
pub(super) struct Binding {
    half: Vec3,
    mass: f32,
    friction: f32,
    bounce: f32,
    damping: [f32; 2],
    velocity: [Vec3; 2],
    gravity: Vec3,
    enabled: bool,
    kinematic: bool,
    locked: [[bool; 3]; 2],
    center: Vec3,
    pending: Vec<(i32, Vec3, Vec3)>,
    contacts: Vec<(i32, [f32; 4])>,
}
fn body_key(id: i32) -> BodyKey {
    BodyKey {
        id: id as u32,
        generation: 1,
    }
}
impl Node {
    fn pose(&self) -> Pose {
        Pose {
            translation: self.position(),
            rotation: Quat::from_array(self.channels[1]),
        }
    }
    fn sync(&self, id: i32, world: &mut PhysicsWorld) -> Result<()> {
        let Some(b) = &self.physics else {
            return Ok(());
        };
        let kind = if b.kinematic {
            BodyKind::KinematicPosition
        } else if b.mass > 0. {
            BodyKind::Dynamic
        } else {
            BodyKind::Fixed
        };
        let desc = BodyDesc {
            kind,
            pose: self.pose(),
            linear_velocity: b.velocity[0],
            angular_velocity: b.velocity[1],
            mass: (b.mass > 0.).then_some(b.mass),
            gravity_scale: 0.,
            linear_damping: b.damping[0],
            angular_damping: b.damping[1],
            enabled: b.enabled,
            locked_translation: b.locked[0],
            locked_rotation: b.locked[1],
            ..Default::default()
        };
        let collider = ColliderDesc {
            shape: Shape::Cuboid {
                half_extents: b.half,
            },
            local_pose: Pose::at(-b.center),
            tag: id as u32,
            friction: b.friction,
            restitution: b.bounce,
            all_contacts: true,
            ..Default::default()
        };
        world.upsert(body_key(id), &desc, &[collider])?;
        Ok(())
    }
    fn bind(&mut self, mass: f32, friction: f32, flags: i32) -> Result<i32> {
        let Some(m) = &self.model else { return Ok(-1) };
        self.physics = None;
        if flags == -1 {
            return Ok(-1);
        }
        ensure!(
            flags & !3 == 0 && mass >= 0. && friction >= 0.,
            "invalid HGIMG4 rigid body parameters"
        );
        let floor = self.prm[8] == 2;
        let mut extent = Vec3::ZERO;
        for p in &m.geometry.points {
            extent = extent.max(Vec3::from_slice(p).abs());
        }
        if m.custom {
            let (lo, hi) = m
                .geometry
                .points
                .iter()
                .flat_map(|p| &p[..3])
                .fold((0f32, 0f32), |(l, h), &v| (l.min(v), h.max(v)));
            extent = Vec3::splat((hi - lo) * 0.5);
        }
        if flags & 1 == 0 {
            extent *= Vec3::from_slice(&self.channels[2]).abs();
        }
        // Zero-width plates need a finite thickness in the shared solver.
        self.physics = Some(Binding {
            half: extent.max(Vec3::splat(0.0001)),
            mass,
            friction,
            bounce: if floor { 0.75 } else { 0.5 },
            damping: if floor { [0.025, 0.16] } else { [0.1, 0.5] },
            velocity: [Vec3::ZERO; 2],
            gravity: Vec3::new(0., -9.8, 0.),
            enabled: true,
            kinematic: false,
            locked: [[false; 3]; 2],
            center: Vec3::ZERO,
            pending: vec![],
            contacts: vec![],
        });
        Ok(0)
    }
}
impl Binding {
    pub(super) fn valid(&self) -> bool {
        self.half.is_finite()
            && self.half.min_element() > 0.
            && self.mass >= 0.
            && self.pending.len() <= 4096
            && self.contacts.len() <= 16384
    }
    fn param(&mut self, k: i32, v: Vec3) -> Result<i32> {
        match k {
            0 => self.enabled = v.x != 0.,
            1 => {
                self.friction = v.x;
                self.bounce = v.y;
            }
            2 => self.damping = [v.x, v.y],
            3 => self.kinematic = v.x != 0.,
            4 => bail!("anisotropic friction requires per-axis solver support"),
            5 => self.gravity = v,
            6 | 7 => {
                ensure!(
                    v.to_array().iter().all(|&x| x == 0. || x == 1.),
                    "fractional rigid body axis factors"
                );
                self.locked[k as usize - 6] = v.to_array().map(|x| x == 0.);
            }
            8 => self.velocity[1] = v,
            9 => self.velocity[0] = v,
            10 => self.center = v,
            _ => return Ok(-1),
        }
        Ok(0)
    }
}
impl Scene {
    pub(crate) fn advance_physics(&mut self, client: ClientId, now: u64) -> Result<()> {
        if !self.nodes.values().any(|n| n.physics.is_some()) {
            self.solver = None;
            self.last_step = None;
            self.fraction = 0;
            return Ok(());
        }
        let elapsed = now.saturating_sub(self.last_step.replace(now).unwrap_or(now));
        // SYSREQ_FIXEDFRAME supplies milliseconds per controller update.
        let elapsed = u64::try_from(self.fixed_ms).unwrap_or(elapsed);
        let ticks = elapsed.min(1000) * 60 + self.fraction % 1000;
        self.fraction = ticks % 1000;
        if ticks < 1000 {
            return Ok(());
        }
        if self.solver.is_none() {
            self.solver = Some(PhysicsWorld::new(client.0, WorldConfig::default())?);
        }
        let world = self.solver.as_mut().unwrap();
        for k in world.keys().collect::<Vec<_>>() {
            if self
                .nodes
                .get(&(k.id as i32))
                .is_none_or(|n| n.physics.is_none())
            {
                world.remove(k)?;
            }
        }
        for (&i, n) in &self.nodes {
            n.sync(i, world)?;
        }
        for (&i, n) in &mut self.nodes {
            let Some(b) = &mut n.physics else { continue };
            let handle = world.handle(body_key(i)).context("unbound HGIMG4 body")?;
            world.clear_forces(handle)?;
            if b.mass > 0. && b.enabled && !b.kinematic {
                world.force(handle, b.gravity * b.mass, None)?;
                for (mode, v, work) in b.pending.drain(..) {
                    let pos = (mode >= 4).then(|| Vec3::from_slice(&n.channels[0]) + work);
                    match mode {
                        0 | 4 => world.force(handle, v, pos)?,
                        1 | 5 => world.impulse(handle, v, pos)?,
                        2 | 3 => world.torque(handle, v, mode == 3)?,
                        _ => bail!("invalid physics action"),
                    }
                }
            }
            b.pending.clear();
        }
        for _ in 0..(ticks / 1000).min(10) {
            world.step_fixed(1. / 60.)?;
        }
        world.drain_events();
        for (&id, n) in &mut self.nodes {
            let Some(b) = &mut n.physics else { continue };
            let state = world.state(world.handle(body_key(id)).context("missing physics body")?)?;
            n.channels[0] = state.pose.translation.extend(0.).to_array();
            n.channels[1] = state.pose.rotation.to_array();
            b.velocity = [state.linear_velocity, state.angular_velocity];
        }
        Ok(())
    }
    pub(super) fn physics_op(
        &mut self,
        k: i32,
        v: &[V],
        client: ClientId,
        now: u64,
        stat: &mut i32,
    ) -> Result<Option<V>> {
        let id = arg(v, 0, 0);
        let mode = arg(v, 1, 0);
        let f = |i, d| match v.get(i) {
            None | Some(V::Omitted) => d,
            Some(x) => x.float() as f32,
        };
        let xyz = |i| Vec3::new(f(i, 0.), f(i + 1, 0.), f(i + 2, 0.));
        match k {
            0x7d => {
                *stat = if let Some(n) = self.nodes.get_mut(&id) {
                    n.bind(f(1, 1.), f(2, 0.5), arg(v, 3, 0))?
                } else {
                    -1
                };
                if *stat == 0 {
                    self.last_step.get_or_insert(now);
                }
                if let Some(w) = &mut self.solver {
                    w.remove(body_key(id))?;
                }
            }
            0xf0 | 0xf2 => {
                let n = self.node(id)?;
                let b = n.physics.as_mut().context("unbound HGIMG4 body")?;
                if k == 0xf0 {
                    *stat = b.param(mode, xyz(2))?;
                } else {
                    ensure!(
                        (0..=5).contains(&mode) && b.pending.len() < 4096,
                        "bad HGIMG4 physics action"
                    );
                    b.pending
                        .push((mode, xyz(2), Vec3::from_slice(&n.channels[6])));
                }
            }
            0x156 => {
                let Some(n) = self.nodes.get(&id).filter(|n| n.physics.is_some()) else {
                    return Ok(Some(V::I(-1)));
                };
                let mut hits = vec![];
                if let Some(world) = &self.solver {
                    for pair in world.touching() {
                        let (a, b) = pair.tags;
                        let other = if a == id as u32 {
                            b
                        } else if b == id as u32 {
                            a
                        } else {
                            continue;
                        } as i32;
                        if self
                            .nodes
                            .get(&other)
                            .is_none_or(|o| o.prm[6] & n.prm[7] == 0)
                        {
                            continue;
                        }
                        for p in world.contact_points(&pair) {
                            ensure!(hits.len() < 16384, "contact budget");
                            hits.push((other, p.point.extend(p.normal_impulse).to_array()));
                        }
                    }
                }
                let count = hits.len() as i32;
                self.node(id)?.physics.as_mut().unwrap().contacts = hits;
                return Ok(Some(V::I(count)));
            }
            0x158 | 0x15f => {
                let n = self.get(id)?;
                let filter = if k == 0x158 {
                    arg(v, 2, 0)
                } else if arg(v, 4, 1) != 0 {
                    n.prm[7]
                } else {
                    0
                };
                let mut world = PhysicsWorld::new(client.0, WorldConfig::default())?;
                for (&i, obj) in &self.nodes {
                    if filter == 0 || filter & obj.prm[6] != 0 {
                        obj.sync(i, &mut world)?;
                    }
                }
                let hit = if k == 0x158 {
                    world.raycast(
                        n.position(),
                        Vec3::from_slice(&n.read(12)?),
                        f(1, 100.),
                        Default::default(),
                    )?
                } else {
                    let Some(b) = &n.physics else {
                        return Ok(Some(V::I(-1)));
                    };
                    let delta = xyz(1) - n.position();
                    if delta.length_squared() <= 1e-12 {
                        return Ok(Some(V::I(0)));
                    }
                    let opt = QueryOptions {
                        ignore: world.handle(body_key(id)),
                        ..Default::default()
                    };
                    world.cast_shape(
                        &Shape::Cuboid {
                            half_extents: b.half,
                        },
                        n.pose(),
                        delta,
                        delta.length(),
                        opt,
                    )?
                };
                if let Some(hit) = hit {
                    if hit.key.id > 0 {
                        let n = self.node(id)?;
                        n.channels[6] = hit.point.extend(1.).to_array();
                        n.channels[7] = hit.normal.extend(1.).to_array();
                    }
                    return Ok(Some(V::I(hit.key.id as i32)));
                }
                return Ok(Some(V::I(0)));
            }
            _ => bail!("invalid HGIMG4 physics command"),
        }
        Ok(None)
    }
}
impl Machine {
    pub(super) fn contact_info(
        &mut self,
        p: &Program,
        h: &mut Host,
        s: &mut &[Token],
    ) -> Result<()> {
        let (var, _) = self.operand(p, h, s)?;
        let (i, at) = self.operand(p, h, s)?;
        let args = self.tail_args(p, h, s)?;
        let hit = self
            .gp
            .nodes
            .get(&arg(&args, 0, 0))
            .and_then(|n| n.physics.as_ref())
            .and_then(|b| b.contacts.get(arg(&args, 1, 0) as usize))
            .copied();
        if let Some((other, data)) = hit {
            self.set(var, 0, data.map(|f| V::F(f.into())).to_vec())?;
            self.set(i, at, vec![V::I(other)])?;
            self.stat = 0;
        } else {
            self.stat = -1;
        }
        Ok(())
    }
}
