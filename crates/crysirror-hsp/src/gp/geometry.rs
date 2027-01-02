// SPDX-License-Identifier: MPL-2.0
//! HGIMG4 guest vertices and material slots. Clipping, projection, rasterization
//! and depth belong to the shared projected mesh and retained layer services.
use super::*;
use crysirror_scene::projected_mesh::{
    MeshImage, MeshProgram,
    instances::{Instance, Instances, Surface},
};
use glam::Mat4;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Geometry {
    pub(super) points: Vec<[f32; 8]>,
    pub(super) indices: Vec<u32>,
}
impl Geometry {
    pub(super) fn add(&mut self, v: [f32; 8]) -> Result<i32> {
        ensure!(v.iter().all(|f| f.is_finite()), "invalid HGIMG4 vertex");
        if let Some(i) = self.points.iter().position(|p| *p == v) {
            return Ok(i as i32);
        }
        ensure!(self.points.len() < 65536, "HGIMG4 vertex limit");
        self.points.push(v);
        Ok(self.points.len() as i32 - 1)
    }
    pub(super) fn polygon(&mut self, [a, b, c, d]: [i32; 4]) -> Result<i32> {
        let offset = self.indices.len();
        ensure!(offset + 6 <= 393216, "HGIMG4 polygon limit");
        self.indices.extend([a, b, c].map(|i| i as u16 as u32));
        if d >= 0 {
            self.indices.extend([c, b, d].map(|i| i as u16 as u32));
        }
        Ok(offset as i32)
    }
    fn face(&mut self, center: Vec3, right: Vec3, up: Vec3, normal: Vec3) -> Result<()> {
        let offset = self.points.len() as i32;
        for (u, v) in [(0., 1.), (0., 0.), (1., 1.), (1., 0.)] {
            let p = center + right * (u * 2. - 1.) + up * (v * 2. - 1.);
            self.points
                .push([p.x, p.y, p.z, normal.x, normal.y, normal.z, u, v]);
        }
        self.polygon([offset, offset + 1, offset + 2, offset + 3])?;
        Ok(())
    }
    pub(super) fn shape(kind: i32, x: f32, y: f32) -> Result<Self> {
        let mut g = Self::default();
        let r = x * 0.5;
        match kind {
            0x76 => g.face(Vec3::ZERO, Vec3::X * r, Vec3::Y * y * 0.5, Vec3::Z)?,
            0x77 => g.face(Vec3::ZERO, Vec3::X * r, Vec3::NEG_Z * y * 0.5, Vec3::Y)?,
            _ => {
                for (normal, right) in [
                    (Vec3::X, Vec3::NEG_Z),
                    (Vec3::Y, Vec3::X),
                    (Vec3::Z, Vec3::X),
                ] {
                    for sign in [1., -1.] {
                        g.face(
                            normal * sign * r,
                            right * sign * r,
                            normal.cross(right) * r,
                            normal * sign,
                        )?;
                    }
                }
            }
        }
        Ok(g)
    }
    pub(super) fn valid(&self) -> bool {
        self.points.len() <= 65536
            && self.indices.len() <= 393216
            && self.indices.len().is_multiple_of(3)
            && self.points.iter().flatten().all(|x| x.is_finite())
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Material {
    #[serde(default)]
    pub wvp: Option<[f32; 16]>,
    #[serde(default)]
    pub shader: Option<shader::Shader>,
    pub texture: Option<String>,
    #[serde(default)]
    pub target: Option<i32>,
    #[serde(default)]
    pub sampler: u64,
    #[serde(default)]
    nearest: bool,
    #[serde(default)]
    clamp: bool,
    pub scale: [f32; 2],
    pub offset: [f32; 2],
    pub ambient: Option<[f32; 3]>,
    pub exponent: f32,
    pub opacity: f32,
    pub color: [f32; 3],
    pub flags: i32,
}
impl Material {
    pub(super) fn new(color: i32, flags: i32) -> Result<Self> {
        ensure!(
            flags & !(127 | 4096 | 8192) == 0,
            "unsupported HGIMG4 material flags"
        );
        Ok(Self {
            wvp: None,
            shader: None,
            texture: None,
            target: None,
            sampler: 0,
            nearest: false,
            clamp: false,
            scale: [1.; 2],
            offset: [0.; 2],
            ambient: None,
            exponent: 1.,
            opacity: 1.,
            color: [16, 8, 0].map(|n| ((color >> n) & 255) as f32 / 255.),
            flags,
        })
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Model {
    pub geometry: Geometry,
    pub material: Material,
    pub lights: Vec<i32>,
    pub custom: bool,
    pub parts: i32,
}
impl Scene {
    pub(crate) fn samples(&self, src: i32) -> bool {
        self.materials.values().any(|m| m.target == Some(src))
            || self.nodes.values().any(|n| {
                n.model
                    .as_ref()
                    .is_some_and(|m| m.material.target == Some(src))
            })
    }
    pub(super) fn next_sampler(&mut self) -> Result<u64> {
        self.sampler = self
            .sampler
            .checked_add(1)
            .context("HGIMG4 sampler overflow")?;
        Ok(self.sampler)
    }
    pub(super) fn texture_parameter(
        &mut self,
        k: i32,
        id: i32,
        args: &[V],
        root: &str,
    ) -> Result<i32> {
        let uniform = args
            .get(if k == 0x15e { 3 } else { 1 })
            .map(V::text)
            .unwrap_or_default();
        ensure!(
            matches!(uniform.as_str(), "" | "u_diffuseTexture"),
            "unsupported HGIMG4 sampler {uniform}"
        );
        let binding = match k {
            0xfc => {
                ensure!(arg(args, 3, 0) & !2 == 0, "unsupported texture options");
                Some((
                    Some(asset(root, &string(args, 2)?)?),
                    None,
                    self.next_sampler()?,
                    false,
                    false,
                ))
            }
            0x15b if arg(args, 2, 0) & 0x400000 != 0 => Some((
                None,
                Some(arg(args, 2, 0) & 0xfffff),
                self.next_sampler()?,
                false,
                false,
            )),
            0x15b => {
                let source = self
                    .material_mut(arg(args, 2, 0))?
                    .context("expected HGIMG4 texture material")?;
                ensure!(
                    source.texture.is_some() || source.target.is_some(),
                    "no source texture"
                );
                Some((
                    source.texture.clone(),
                    source.target,
                    source.sampler,
                    source.nearest,
                    source.clamp,
                ))
            }
            _ => None,
        };
        let Some(mat) = self.material_mut(id)? else {
            return Ok(-1);
        };
        if let Some((path, target, sampler, nearest, clamp)) = binding {
            mat.texture = path;
            mat.target = target;
            mat.sampler = sampler;
            mat.nearest = nearest;
            mat.clamp = clamp;
            return Ok(0);
        }
        if mat.texture.is_none() && mat.target.is_none() {
            return Ok(-1);
        }
        let sampler = mat.sampler;
        let key = args
            .get(1)
            .map(V::text)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let value = args
            .get(2)
            .map(V::text)
            .unwrap_or_default()
            .to_ascii_lowercase();
        // Texture parameters can reference the same sampler across material clones.
        for m in self
            .materials
            .values_mut()
            .chain(
                self.nodes
                    .values_mut()
                    .filter_map(|n| n.model.as_mut().map(|m| &mut m.material)),
            )
            .filter(|m| m.sampler == sampler)
        {
            match (key.as_str(), value.as_str()) {
                ("filter", "linear" | "nearest") => m.nearest = value == "nearest",
                ("wrap", "repeat" | "clamp") => m.clamp = value == "clamp",
                ("filter" | "wrap", _) => return Ok(-2),
                _ => return Ok(-1),
            }
        }
        Ok(0)
    }
    pub(super) fn create_model(&mut self, kind: i32, v: &[V]) -> Result<i32> {
        let f = |n| match v.get(n) {
            None | Some(V::Omitted) => 1.,
            Some(x) => x.float() as f32,
        };
        let (geometry, off) = if kind == 0x155 {
            (self.geometry.clone(), 0)
        } else {
            (
                Geometry::shape(kind, f(0), f(1))?,
                if kind == 0x78 { 1 } else { 2 },
            )
        };
        ensure!(
            geometry.valid()
                && !geometry.indices.is_empty()
                && geometry
                    .indices
                    .iter()
                    .all(|i| (*i as usize) < geometry.points.len()),
            "invalid HGIMG4 mesh indices"
        );
        let mat = arg(v, off + 1, -1);
        let material = if mat < 0 {
            Material::new(arg(v, off, -1), 0)?
        } else {
            self.material_mut(mat)?
                .context("unknown HGIMG4 material")?
                .clone()
        };
        let Some(id) = self.allocate() else {
            return Ok(-1);
        };
        let lights = self.lights.iter().flatten().copied().collect();
        let n = self.node(id)?;
        n.prm[8] = if kind == 0x77 { 2 } else { 1 };
        n.prm[9] = mat;
        n.model = Some(Model {
            geometry,
            material,
            lights,
            custom: kind == 0x155,
            parts: i32::from(matches!(kind, 0x78 | 0x155)),
        });
        Ok(id)
    }
    pub(super) fn render_models(&self, gfx: &mut Screen, flags: i32) -> Result<()> {
        if flags & 10 == 0 {
            return Ok(());
        }
        let size = gfx.current().size;
        let [x, y, w, h] = self.viewport.unwrap_or([0, 0, size[0], size[1]]);
        let camera = self.clip_matrix(size)?.to_cols_array();
        let mut batch = Instances {
            clip_from_world: camera,
            draws: vec![],
            surfaces: vec![],
        };
        let mut streams = BTreeMap::new();
        let mut total = 0;
        for (bit, late) in [(2, false), (8, true)] {
            if flags & bit == 0 {
                continue;
            }
            for n in self.nodes.values() {
                let pose = n.bundle.pose(&n.playback)?;
                for (part, (part_name, m)) in n
                    .model
                    .iter()
                    .map(|m| ("", m))
                    .chain(n.bundle.parts.iter().map(|(name, m)| (name.as_str(), m)))
                    .enumerate()
                {
                    let alpha = n.prm[12];
                    let group = self.get(self.camera)?.render[0];
                    if (group != 0 && n.render[0] & group == 0)
                        || n.prm[2] == 0
                        || n.prm[3] & 1 != 0
                        || alpha <= 0
                        || late != (alpha < 255 || n.prm[3] & 0x4000 != 0)
                    {
                        continue;
                    }
                    ensure!(w > 0 && h > 0, "invalid HGIMG4 viewport");
                    let mat = &m.material;
                    let model = Mat4::from_scale_rotation_translation(
                        Vec3::from_slice(&n.channels[2]),
                        Quat::from_array(n.channels[1]),
                        n.position(),
                    ) * pose
                        .get(part_name)
                        .copied()
                        .unwrap_or_else(|| n.playback.transform(part_name));
                    if model.determinant() == 0. {
                        continue;
                    }
                    let clip = if let Some(wvp) = mat.wvp {
                        // A WVP uniform replaces all three transforms in clip space,
                        // while material lighting still uses the true world position.
                        let remap = Mat4::from_translation(Vec3::Z * 0.5)
                            * Mat4::from_scale(Vec3::new(1., 1., 0.5));
                        (remap * Mat4::from_cols_array(&wvp) * model.inverse()).to_cols_array()
                    } else {
                        camera
                    };
                    if batch.clip_from_world != clip {
                        if !batch.draws.is_empty() {
                            gfx.current().layer(
                                [x, y, w, h],
                                json!({"kind":"draw_instances","mesh":batch}),
                            )?;
                            batch.draws.clear();
                            batch.surfaces.clear();
                            streams.clear();
                        }
                        batch.clip_from_world = clip;
                    }
                    // Bundle clones share one immutable stream per part in this batch.
                    let source = if let Some(skin) = n.bundle.skins.get(&part) {
                        batch.surfaces.push(Surface {
                            points: skin.project(&m.geometry.points, &pose)?,
                            indices: m.geometry.indices.clone(),
                        });
                        batch.surfaces.len() - 1
                    } else {
                        *streams
                            .entry(std::ptr::from_ref(&m.geometry))
                            .or_insert_with(|| {
                                batch.surfaces.push(Surface {
                                    points: m.geometry.points.clone(),
                                    indices: m.geometry.indices.clone(),
                                });
                                batch.surfaces.len() - 1
                            })
                    };
                    total += m.geometry.indices.len();
                    ensure!(
                        total <= 3_000_000 && batch.draws.len() < 4096,
                        "HGIMG4 draw budget"
                    );
                    let mut program = self.shade(m, alpha)?;
                    if let Some(src) = mat.target {
                        program.images[0].asset = Some(gfx.target_image(src)?);
                    }
                    batch.draws.push(Instance {
                        source,
                        model: model.to_cols_array(),
                        // GP texture images are loaded bottom row first.
                        uv_scale: [mat.scale[0], -mat.scale[1]],
                        uv_offset: [mat.offset[0], 1. - mat.offset[1]],
                        program,
                        cull_clockwise: mat.flags & 4 == 0,
                        blend: (mat.flags & 32 != 0).then_some(crysirror_scene::layer::Blend::Add),
                        depth_test: mat.flags & 8 == 0,
                        depth_write: mat.flags & 24 == 0,
                    });
                }
            }
        }
        if !batch.draws.is_empty() {
            gfx.current()
                .layer([x, y, w, h], json!({"kind":"draw_instances","mesh":batch}))?;
        }
        Ok(())
    }
}

impl Scene {
    pub(crate) fn scoped(&self, root: &str) -> bool {
        self.materials
            .values()
            .chain(
                self.nodes
                    .values()
                    .flat_map(|n| n.model.iter().chain(n.bundle.parts.iter().map(|(_, m)| m)))
                    .map(|m| &m.material),
            )
            .all(|m| {
                m.target.is_none_or(|n| (1..=255).contains(&n))
                    && m.texture.as_deref().is_none_or(|s| {
                        asset("", s).as_deref().ok() == Some(s)
                            && (root.is_empty()
                                || s.strip_prefix(root).is_some_and(|p| p.starts_with('/')))
                    })
            })
    }
}

impl Scene {
    // Guest parameters are supplied through the uniform block.
    fn shade(&self, model: &Model, alpha: i32) -> Result<MeshProgram> {
        let mat = &model.material;
        if let Some(shader) = &mat.shader {
            let mut shader = shader.clone();
            shader.set("u_modulateAlpha", &[alpha.min(255) as f32 / 255.])?;
            return Ok(shader.program(MeshImage {
                asset: mat.texture.clone(),
                linear: !mat.nearest,
                repeat: !mat.clamp,
            }));
        }
        let mut params = vec![];
        let mut push = |v: glam::Vec4| params.extend(v.to_array().map(f32::to_bits));
        let mut glsl = String::from(
            "uniform sampler2D sourceTex; varying vec4 posWorld; varying vec4 normalWorld; varying vec4 coords; uniform vec4 diffuse; uniform vec4 ambient; uniform vec4 viewer;",
        );
        push(Vec3::from_array(mat.color).extend(mat.opacity * alpha.min(255) as f32 / 255.));
        let lit = mat.flags & 1 == 0;
        let ambient = if lit {
            let id = *model.lights.first().context("missing scene light")?;
            mat.ambient.map_or(
                Vec3::from_slice(&self.get(id)?.channels[3]),
                Vec3::from_array,
            )
        } else {
            Vec3::ONE
        };
        push(ambient.extend(0.));
        push(self.get(self.camera)?.position().extend(mat.exponent));
        let mut code = String::from(
            "void main(){vec4 base=texture2D(sourceTex,coords.xy)*diffuse;vec3 result=base.rgb*ambient.rgb;vec3 n=normalize(normalWorld.xyz);",
        );
        if lit {
            for (i, &id) in model.lights.iter().enumerate() {
                let node = self.get(id)?;
                let light = node.light.context("light node removed")?;
                glsl.push_str(&format!(
                    "uniform vec4 axis{i};uniform vec4 origin{i};uniform vec4 energy{i};"
                ));
                push((Quat::from_array(node.channels[1]) * Vec3::Z).extend(light.outer.cos()));
                push(node.position().extend(if light.kind == 0 {
                    0.
                } else {
                    1. / light.range
                }));
                push(Vec3::from_slice(&node.channels[5]).extend(light.inner.cos()));
                code.push_str(&format!("{{vec3 d=axis{i}.xyz;float strength=1.0;"));
                if light.kind > 0 {
                    code.push_str(&format!("vec3 dist=origin{i}.xyz-posWorld.xyz;d=normalize(dist);vec3 span=dist*origin{i}.w;strength=clamp(1.0-dot(span,span),0.0,1.0);"));
                    if light.kind == 2 {
                        code.push_str(&format!(
                            "strength*=smoothstep(axis{i}.w,energy{i}.w,dot(d,axis{i}.xyz));"
                        ));
                    }
                }
                code.push_str(&format!(
                    "result+=base.rgb*energy{i}.rgb*strength*max(dot(n,d),0.0);"
                ));
                if mat.flags & 64 != 0 {
                    code.push_str("vec3 h=normalize(d+normalize(viewer.xyz-posWorld.xyz));result+=vec3(strength*pow(clamp(dot(n,h),0.0,1.0),viewer.w));");
                }
                code.push('}');
            }
        }
        glsl.push_str(&code);
        glsl.push_str("gl_FragColor=vec4(result,base.a);}");
        Ok(MeshProgram {
            glsl,
            varyings: vec!["posWorld".into(), "normalWorld".into(), "coords".into()],
            params,
            images: vec![MeshImage {
                asset: mat.texture.clone(),
                linear: !mat.nearest,
                repeat: !mat.clamp,
            }],
        })
    }
}
