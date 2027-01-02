// SPDX-License-Identifier: MPL-2.0
//! GamePlay 1.5 bundles use absolute reference offsets and little-endian
//! vertex streams. Bind indexed triangle streams to the local node graph.
use super::*;
use glam::Mat4;

#[derive(Clone, Serialize, Deserialize, Default)]
pub(crate) struct Bundle {
    #[serde(default)]
    pub(super) tree: Vec<Branch>,
    #[serde(default)]
    pub(super) skins: BTreeMap<usize, Skin>,
    #[serde(default)]
    pub(super) material_names: Vec<String>,
    pub(super) parts: Vec<(String, Model)>,
    #[serde(default)]
    selected: Option<[f32; 16]>,
    #[serde(default)]
    pub(super) tracks: Vec<clips::Track>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Branch {
    pub name: String,
    pub parent: Option<usize>,
    pub rest: [f32; 16],
    joint: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Skin {
    joints: Vec<(String, [f32; 16])>,
    weights: Vec<([u16; 4], [f32; 4])>,
}
impl Skin {
    pub(super) fn project(
        &self,
        points: &[[f32; 8]],
        pose: &BTreeMap<&str, Mat4>,
    ) -> Result<Vec<[f32; 8]>> {
        let palette = self
            .joints
            .iter()
            .map(|(name, bind)| {
                Ok(*pose.get(name.as_str()).context("missing joint transform")?
                    * Mat4::from_cols_array(bind))
            })
            .collect::<Result<Vec<_>>>()?;
        crysirror_scene::projected_mesh::instances::skin_points(points, &self.weights, &palette)
    }
}
impl Bundle {
    pub(super) fn pose(&self, playback: &clips::Playback) -> Result<BTreeMap<&str, Mat4>> {
        let mut world = BTreeMap::new();
        for (i, b) in self.tree.iter().enumerate() {
            let mut local = playback.transform(&b.name) * Mat4::from_cols_array(&b.rest);
            if let Some(j) = b.parent {
                let parent = self.tree[..i].get(j).context("invalid GPB parent")?;
                local = world[parent.name.as_str()] * local;
            }
            ensure!(local.is_finite(), "invalid GPB world transform");
            world.insert(b.name.as_str(), local);
        }
        Ok(world)
    }
    pub(super) fn skin_root(&self, part: usize) -> Option<usize> {
        let name = &self.skins.get(&part)?.joints.first()?.0;
        let mut i = self.tree.iter().position(|b| &b.name == name)?;
        while let Some(j) = self.tree[i].parent {
            if j >= i {
                return None;
            }
            i = j;
        }
        Some(i)
    }
}

struct MeshRecord<'a> {
    name: &'a str,
    mesh: &'a str,
    materials: Vec<&'a str>,
    skin: Option<Skin>,
}
struct Graph<'a> {
    size: usize,
    names: BTreeMap<usize, &'a str>,
    tree: Vec<Branch>,
    meshes: Vec<MeshRecord<'a>>,
}
impl<'a> Graph<'a> {
    fn read(&mut self, r: &mut Cursor<'a>, parent: Option<usize>, depth: usize) -> Result<()> {
        ensure!(depth <= 96 && self.tree.len() < 1024, "GPB hierarchy limit");
        let name = *self
            .names
            .get(&(self.size - r.0.len()))
            .context("unindexed GPB node")?;
        let kind = r.u32()?;
        ensure!(matches!(kind, 1 | 2), "invalid GPB node");
        let t = Mat4::from_cols_array(&r.floats()?);
        ensure!(
            t.row(3) == glam::Vec4::W && t.inverse().is_finite(),
            "invalid GPB node transform"
        );
        ensure!(
            r.name()? == parent.map_or("", |i| self.tree[i].name.as_str()),
            "inconsistent GPB parent"
        );
        let index = self.tree.len();
        self.tree.push(Branch {
            name: name.into(),
            parent,
            rest: t.to_cols_array(),
            joint: kind == 2,
        });
        for _ in 0..r.u32()? {
            self.read(r, Some(index), depth + 1)?;
        }
        ensure!(r.take(2)? == [0, 0], "GPB camera or light is not a mesh");
        let mesh = r.name()?;
        if mesh.is_empty() {
            return Ok(());
        }
        let mesh = mesh.strip_prefix('#').context("external GPB mesh")?;
        let skin = match r.take(1)?[0] {
            0 => None,
            1 => {
                let shape = Mat4::from_cols_array(&r.floats()?);
                let count = r.u32()?;
                ensure!((1..=256).contains(&count), "GPB joint limit");
                let mut joints = Vec::new();
                for _ in 0..count {
                    joints.push((
                        r.name()?
                            .strip_prefix('#')
                            .context("external GPB joint")?
                            .to_owned(),
                        Mat4::IDENTITY.to_cols_array(),
                    ));
                }
                let size = r.u32()?;
                ensure!(
                    size == 0 || size == count * 16,
                    "invalid GPB inverse bind count"
                );
                for (_, bind) in &mut joints {
                    let inverse = if size == 0 {
                        Mat4::IDENTITY
                    } else {
                        Mat4::from_cols_array(&r.floats()?)
                    };
                    *bind = (inverse * shape).to_cols_array();
                }
                Some(Skin {
                    joints,
                    weights: Vec::new(),
                })
            }
            _ => bail!("invalid GPB skin marker"),
        };
        let count = r.u32()?;
        ensure!((1..=64).contains(&count), "GPB material count");
        let materials = (0..count).map(|_| r.name()).collect::<Result<Vec<_>>>()?;
        self.meshes.push(MeshRecord {
            name,
            mesh,
            materials,
            skin,
        });
        Ok(())
    }
}

struct Cursor<'a>(&'a [u8]);
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (chunk, tail) = self.0.split_at_checked(n).context("truncated GPB record")?;
        self.0 = tail;
        Ok(chunk)
    }
    fn u32(&mut self) -> Result<usize> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into()?) as usize)
    }
    fn name(&mut self) -> Result<&'a str> {
        let n = self.u32()?;
        ensure!(n <= 4096, "GPB identifier limit");
        Ok(std::str::from_utf8(self.take(n)?)?)
    }
    fn floats<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut out = [0.; N];
        for v in &mut out {
            *v = f32::from_le_bytes(self.take(4)?.try_into()?);
        }
        ensure!(out.iter().all(|n| n.is_finite()), "invalid GPB float");
        Ok(out)
    }
}
fn material(text: &str, id: &str, root: &str, joints: usize) -> Result<Material> {
    let mut lines = text.lines().map(str::trim);
    let header = lines
        .find(|s| {
            let mut w = s.split_whitespace();
            w.next() == Some("material") && w.next() == Some(id)
        })
        .context("missing GPB material")?;
    let base = header.split_once(':').map(|(_, s)| s.trim()).unwrap_or(id);
    ensure!(
        matches!(base, "colored" | "textured"),
        "unsupported GPB material profile {base}"
    );
    let mut m = Material::new(-1, 0)?;
    let mut depth = 0usize;
    for line in lines {
        match line {
            "{" => {
                depth += 1;
                continue;
            }
            "}" => {
                depth = depth.checked_sub(1).context("unexpected material brace")?;
                if depth == 0 {
                    break;
                }
                continue;
            }
            _ => (),
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        let numbers = || -> Result<Vec<f32>> {
            let values = value
                .split(',')
                .map(|x| x.trim().parse::<f32>())
                .collect::<std::result::Result<Vec<_>, _>>()?;
            ensure!(
                values.iter().all(|n| n.is_finite()),
                "invalid material value"
            );
            Ok(values)
        };
        match name.trim() {
            "u_ambientColor" => m.ambient = Some(numbers()?.as_slice().try_into()?),
            "u_diffuseColor" => {
                let [r, g, b, a]: [f32; 4] = numbers()?.as_slice().try_into()?;
                m.color = [r, g, b];
                m.opacity = a;
            }
            "u_specularExponent" => {
                m.exponent = numbers()?[0];
                ensure!(m.exponent >= 0., "negative exponent");
            }
            "defines" => {
                for flag in value.split(';').map(str::trim) {
                    match flag {
                        "SPECULAR" => m.flags |= 64,
                        "DIRECTIONAL_LIGHT_COUNT 1" | "VERTEX_COLOR" => (),
                        "SKINNING" if joints > 0 => (),
                        count
                            if joints > 0
                                && count
                                    .strip_prefix("SKINNING_JOINT_COUNT ")
                                    .and_then(|v| v.parse::<usize>().ok())
                                    == Some(joints) => {}
                        _ => bail!("unsupported GPB define {flag}"),
                    }
                }
            }
            "path" => m.texture = Some(asset(root, value)?),
            "u_matrixPalette" if value == "MATRIX_PALETTE" && joints > 0 => (),
            "u_cameraPosition" | "u_inverseTransposeWorldViewMatrix" => (),
            "wrapS" | "wrapT" if value == "REPEAT" => (),
            key => bail!("unsupported GPB parameter {key}"),
        }
    }
    ensure!(
        depth == 0 && (base != "textured" || m.texture.is_some()),
        "incomplete GPB material"
    );
    Ok(m)
}
impl Bundle {
    pub(crate) fn decode(
        data: &[u8],
        text: &str,
        root: &str,
        selection: &str,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<Self> {
        let mut r = Cursor(data);
        ensure!(
            r.take(11)? == b"\xabGPB\xbb\r\n\x1a\n\x01\x05",
            "unsupported GPB header"
        );
        let count = r.u32()?;
        ensure!(count <= 4096, "GPB reference limit");
        let mut names = BTreeMap::new();
        let mut refs = BTreeMap::new();
        for _ in 0..count {
            let name = r.name()?;
            let kind = r.u32()?;
            let offset = r.u32()?;
            ensure!(
                offset < data.len() && refs.insert(name, (kind, offset)).is_none(),
                "invalid GPB reference"
            );
            if kind == 2 {
                names.insert(offset, name);
            }
        }
        let &(1, start) = refs.get("__SCENE__").context("missing GPB scene")? else {
            bail!("invalid GPB scene")
        };
        let mut r = Cursor(&data[start..]);
        let n = r.u32()?;
        ensure!(n <= 128, "GPB root count");
        let mut out = Bundle::default();
        let mut graph = Graph {
            names,
            size: data.len(),
            tree: vec![],
            meshes: vec![],
        };
        for _ in 0..n {
            check()?;
            graph.read(&mut r, None, 0)?;
        }
        out.tree = graph.tree;
        let rest = out
            .tree
            .iter()
            .map(|b| (b.name.as_str(), Mat4::from_cols_array(&b.rest)))
            .collect::<BTreeMap<_, _>>();
        let mut total = 0;
        for MeshRecord {
            name,
            mesh,
            materials,
            skin,
        } in graph.meshes
        {
            check()?;
            if !selection.is_empty() && name != selection {
                continue;
            }
            let part_count = materials.len();
            if !selection.is_empty() {
                ensure!(
                    part_count == 1 && skin.is_none(),
                    "selected multipart or skinned GPB node"
                );
                out.selected = Some(rest[name].to_cols_array());
            }
            let joints = skin.as_ref().map_or(0, |s| s.joints.len());
            if let Some(s) = &skin {
                ensure!(
                    s.joints
                        .iter()
                        .all(|(name, _)| out.tree.iter().any(|b| b.joint && &b.name == name)),
                    "missing GPB joint"
                );
            }
            let &(34, offset) = refs.get(mesh).context("missing GPB mesh")? else {
                bail!("invalid GPB mesh")
            };
            let mut stream = Cursor(&data[offset..]);
            let attributes = stream.u32()?;
            ensure!(
                (2..=6).contains(&attributes),
                "unsupported GPB vertex layout"
            );
            let mut fields = Vec::new();
            let mut stride = 0;
            for _ in 0..attributes {
                let (key, width) = (stream.u32()?, stream.u32()?);
                ensure!(
                    matches!((key, width), (1 | 2, 3) | (3 | 6 | 7, 4) | (8, 2))
                        && !fields.contains(&key),
                    "invalid GPB vertex field"
                );
                fields.push(key);
                stride += width * 4;
            }
            ensure!(
                fields.contains(&1)
                    && fields.contains(&2)
                    && fields.contains(&6) == skin.is_some()
                    && fields.contains(&7) == skin.is_some(),
                "incomplete GPB vertex layout"
            );
            let bytes = stream.u32()?;
            ensure!(
                bytes.is_multiple_of(stride) && bytes / stride <= 65536,
                "invalid GPB vertex byte count"
            );
            let mut vertices = Vec::new();
            let mut bindings = Vec::new();
            for i in 0..bytes / stride {
                if i % 1024 == 0 {
                    check()?;
                }
                let mut point = [0.; 8];
                let mut weights = [0.; 4];
                let mut indices = [0; 4];
                for &key in &fields {
                    match key {
                        1 => point[..3].copy_from_slice(&stream.floats::<3>()?),
                        2 => point[3..6].copy_from_slice(&stream.floats::<3>()?),
                        8 => point[6..].copy_from_slice(&stream.floats::<2>()?),
                        3 => ensure!(
                            stream.floats::<4>()? == [1.; 4],
                            "unsupported GPB vertex tint"
                        ),
                        6 => weights = stream.floats()?,
                        7 => {
                            let ids = stream.floats::<4>()?;
                            ensure!(
                                ids.iter()
                                    .all(|&id| id >= 0. && id.fract() == 0. && id < joints as f32),
                                "invalid GPB joint index"
                            );
                            indices = ids.map(|x| x as u16);
                        }
                        _ => unreachable!(),
                    }
                }
                vertices.push(point);
                if skin.is_some() {
                    bindings.push((indices, weights));
                }
            }
            stream.take(40)?;
            ensure!(stream.u32()? == part_count, "GPB part count mismatch");
            for key in materials {
                check()?;
                ensure!(
                    stream.u32()? == 4 && stream.u32()? == 0x1403,
                    "unsupported GPB primitive or index type"
                );
                let len = stream.u32()?;
                total += len / 2;
                ensure!(
                    len > 0 && len.is_multiple_of(6) && total <= 393216 && out.parts.len() < 128,
                    "GPB index budget"
                );
                let mut geo = Geometry::default();
                let mut part_skin = skin.clone();
                let mut map = vec![None; vertices.len()];
                for &index in stream.take(len)?.as_chunks::<2>().0 {
                    let i = u16::from_le_bytes(index) as usize;
                    let dst = map
                        .get_mut(i)
                        .context("invalid GPB vertex index")?
                        .get_or_insert_with(|| {
                            geo.points.push(vertices[i]);
                            if let Some(s) = &mut part_skin {
                                s.weights.push(bindings[i]);
                            }
                            (geo.points.len() - 1) as u32
                        });
                    geo.indices.push(*dst);
                }
                ensure!(geo.valid(), "invalid GPB mesh");
                let mat = material(text, key, root, joints)?;
                if let Some(s) = part_skin {
                    out.skins.insert(out.parts.len(), s);
                }
                out.material_names.push(key.into());
                out.parts.push((
                    name.into(),
                    Model {
                        geometry: geo,
                        material: mat,
                        lights: vec![],
                        parts: part_count as i32,
                        custom: false,
                    },
                ));
            }
        }
        if selection.is_empty()
            && let Some(&(3, offset)) = refs.get("__Animations__")
        {
            let mut stream = Cursor(&data[offset..]);
            let count = stream.u32()?;
            ensure!(count <= 128, "GPB animation count");
            for _ in 0..count {
                let id = stream.name()?;
                let tracks = stream.u32()?;
                ensure!(tracks <= 512, "GPB channel count");
                for _ in 0..tracks {
                    check()?;
                    let target = stream.name()?;
                    let attribute = stream.u32()?;
                    let mut arrays = [&[][..]; 5];
                    for array in &mut arrays {
                        let size = stream
                            .u32()?
                            .checked_mul(4)
                            .context("GPB channel overflow")?;
                        *array = stream.take(size)?;
                    }
                    // Only the animation named "animations" is bound to a GP object.
                    if id != "animations" {
                        continue;
                    }
                    let Some(matrix) = rest.get(target) else {
                        continue;
                    };
                    let mut times: Vec<u32> = arrays[0]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .copied()
                        .map(u32::from_le_bytes)
                        .collect();
                    ensure!((2..=65536).contains(&times.len()), "GPB key count");
                    let start = times[0];
                    for t in &mut times {
                        *t = t.checked_sub(start).context("invalid GPB key time")?;
                    }
                    let (scale, q, pos) = matrix.to_scale_rotation_translation();
                    let mut cursor = Cursor(arrays[1]);
                    let mut values = Vec::with_capacity(times.len());
                    for _ in &times {
                        let mut v = [
                            scale.x, scale.y, scale.z, q.x, q.y, q.z, q.w, pos.x, pos.y, pos.z,
                        ];
                        match attribute {
                            0 => v[..3].fill(cursor.floats::<1>()?[0]),
                            2..=4 => v[attribute - 2] = cursor.floats::<1>()?[0],
                            10..=12 => v[attribute - 3] = cursor.floats::<1>()?[0],
                            18 => {
                                v[..3].copy_from_slice(&cursor.floats::<3>()?);
                                v[7..].copy_from_slice(&cursor.floats::<3>()?);
                            }
                            19 => v[..7].copy_from_slice(&cursor.floats::<7>()?),
                            1 => v[..3].copy_from_slice(&cursor.floats::<3>()?),
                            8 => v[3..7].copy_from_slice(&cursor.floats::<4>()?),
                            9 => v[7..].copy_from_slice(&cursor.floats::<3>()?),
                            16 => v[3..].copy_from_slice(&cursor.floats::<7>()?),
                            17 => v = cursor.floats()?,
                            _ => bail!("unsupported GPB transform attribute {attribute}"),
                        }
                        values.push(v);
                    }
                    let track = clips::Track {
                        attribute,
                        name: target.to_owned(),
                        rest: matrix.to_cols_array(),
                        times,
                        values,
                    };
                    ensure!(
                        cursor.0.is_empty() && track.valid() && out.tracks.len() < 512,
                        "invalid GPB channel"
                    );
                    out.tracks.push(track);
                }
            }
        }
        Ok(out)
    }
}
impl Scene {
    pub(crate) fn install_bundle(&mut self, mut bundle: Bundle) -> Result<i32> {
        if bundle.parts.is_empty() {
            return Ok(-1);
        }
        let Some(id) = self.allocate() else {
            return Ok(-1);
        };
        for (_, m) in &mut bundle.parts {
            m.lights = self.lights.iter().flatten().copied().collect();
            if m.material.texture.is_some() {
                m.material.sampler = self.next_sampler()?;
            }
        }
        let node = self.node(id)?;
        node.prm[8] = 0;
        if let Some(matrix) = bundle.selected {
            let (scale, q, pos) = Mat4::from_cols_array(&matrix).to_scale_rotation_translation();
            ensure!(
                scale.is_finite() && q.is_finite() && pos.is_finite(),
                "invalid GPB decomposition"
            );
            node.channels[0] = pos.extend(1.).to_array();
            node.channels[1] = q.to_array();
            node.channels[2] = scale.extend(1.).to_array();
            let (name, model) = bundle.parts.pop().context("missing GPB selection")?;
            node.name = name;
            node.model = Some(model);
        } else {
            node.name = "objRoot".into();
            node.playback.create(&bundle.tracks);
            node.bundle = Arc::new(bundle);
        }
        Ok(id)
    }
}

const TOUCH: i32 = 0x100004;
impl Scene {
    pub(super) fn drop_node(&mut self, id: i32) {
        self.nodes.remove(&id);
        self.proxies.retain(|_, (owner, _)| *owner != id);
        if self.touch.is_some_and(|(owner, _)| owner == id) {
            self.touch = None;
        }
    }
    pub(super) fn free_material(&self) -> Option<i32> {
        (0x200000..0x200100)
            .find(|i| !self.materials.contains_key(i) && !self.proxies.contains_key(i))
    }
    pub(super) fn material_mut(&mut self, id: i32) -> Result<Option<&mut Material>> {
        if let Some(m) = self.materials.get_mut(&id) {
            return Ok(Some(m));
        }
        let (owner, part) = self.proxies.get(&id).copied().unwrap_or((id, None));
        let node = self
            .nodes
            .get_mut(&owner)
            .context("missing HGIMG4 material owner")?;
        let model = if let Some(i) = part {
            Some(
                &mut Arc::make_mut(&mut node.bundle)
                    .parts
                    .get_mut(i)
                    .context("missing material part")?
                    .1,
            )
        } else {
            node.model.as_mut()
        };
        Ok(model.map(|m| &mut m.material))
    }
    pub(super) fn node_info(
        &mut self,
        id: i32,
        option: i32,
        name: &str,
    ) -> Result<(i32, Option<V>)> {
        let missing = || {
            Ok((
                -1,
                Some(if option >= 256 {
                    V::S(String::new())
                } else {
                    V::I(-1)
                }),
            ))
        };
        let Some(n) = self.nodes.get(&id).filter(|n| n.sprite.is_none()) else {
            return missing();
        };
        let b = &n.bundle;
        let index = if name.is_empty() || n.name == name {
            None
        } else if let Some(i) = b.tree.iter().position(|x| x.name == name) {
            Some(i)
        } else {
            return missing();
        };
        let mut parts = b
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| index.is_some() && p.0 == name)
            .map(|(i, _)| i);
        let part = parts.clone().next();
        let model = if index.is_none() {
            n.model.as_ref()
        } else {
            part.map(|i| &b.parts[i].1)
        };
        let label = |i: Option<usize>| {
            i.and_then(|i| b.tree.get(i))
                .map(|x| x.name.clone())
                .unwrap_or_default()
        };
        let value = match option {
            1 if model.is_none() => V::I(-1),
            0 | 1 => {
                self.touch = Some((id, index));
                V::I(TOUCH)
            }
            2 => V::I(model.map_or(-1, |m| m.parts)),
            0x80..=0xff => {
                let slot = (option & 127) as usize;
                let target = parts.nth(slot);
                if (target.is_some() || (index.is_none() && slot == 0 && model.is_some()))
                    && let Some(i) = self.free_material()
                {
                    self.proxies.insert(i, (id, target));
                    V::I(i)
                } else {
                    V::I(-1)
                }
            }
            0x100 => V::S(index.map_or_else(|| n.name.clone(), |i| label(Some(i)))),
            0x101 | 0x102 => {
                let sibling = option == 0x102;
                let parent = if sibling {
                    index.and_then(|i| b.tree[i].parent)
                } else {
                    index
                };
                let detached = |i| b.skins.keys().any(|k| b.skin_root(*k) == Some(i));
                let next = b.tree.iter().enumerate().find(|(i, x)| {
                    x.parent == parent
                        && (!sibling
                            || index.is_some_and(|j| j < *i && (parent.is_some() || !detached(j))))
                        && (parent.is_some() || !detached(*i))
                });
                V::S(next.map(|(_, x)| x.name.clone()).unwrap_or_default())
            }
            0x103 => V::S(label(part.and_then(|i| b.skin_root(i)))),
            0x10000..=0x1ffff => V::S(
                parts
                    .nth((option & 65535) as usize)
                    .and_then(|i| b.material_names.get(i))
                    .cloned()
                    .unwrap_or_default(),
            ),
            _ => bail!("unsupported HGIMG4 node query {option}"),
        };
        Ok((0, Some(value)))
    }
    fn local_node(&self, owner: i32, i: usize) -> Result<Node> {
        let n = self.get(owner)?;
        let branch = n.bundle.tree.get(i).context("stale GPB node reference")?;
        let t = n.playback.transform(&branch.name) * Mat4::from_cols_array(&branch.rest);
        ensure!(
            t.is_finite() && t.determinant() != 0.,
            "invalid GPB node transform"
        );
        let (s, q, p) = t.to_scale_rotation_translation();
        let mut local = Node::new(TOUCH);
        local.channels[0] = p.extend(1.).to_array();
        local.channels[1] = q.to_array();
        local.channels[2] = s.extend(1.).to_array();
        Ok(local)
    }
    pub(super) fn read_vector(&self, id: i32, m: i32) -> Result<[f32; 4]> {
        if id != TOUCH {
            return self.get(id)?.read(m);
        }
        let (owner, branch) = self.touch.context("unbound GPB touch node")?;
        if let Some(i) = branch {
            self.local_node(owner, i)?.read(m)
        } else {
            self.get(owner)?.read(m)
        }
    }
    pub(super) fn write_vector(&mut self, id: i32, m: i32, v: [f32; 4], add: bool) -> Result<()> {
        if id != TOUCH {
            return self.node(id)?.write(m, v, add);
        }
        let (owner, branch) = self.touch.context("unbound GPB touch node")?;
        let Some(i) = branch else {
            return self.node(owner)?.write(m, v, add);
        };
        ensure!(matches!(m,0..=2|9..=11), "unsupported GPB local channel");
        let mut temp = self.local_node(owner, i)?;
        temp.write(m, v, add)?;
        let t = Mat4::from_scale_rotation_translation(
            Vec3::from_slice(&temp.channels[2]),
            Quat::from_array(temp.channels[1]),
            temp.position(),
        );
        let n = self.node(owner)?;
        let b = &n.bundle.tree[i];
        n.playback
            .set_local(&b.name, t, Mat4::from_cols_array(&b.rest))
    }
}

#[test]
fn branch_pose_and_proxy_survive_snapshot_and_do_not_modify_clones() -> Result<()> {
    let mut scene = Scene::default();
    let mut b = Bundle::default();
    for (name, parent, joint, translation) in [
        ("base", None, true, Vec3::X),
        ("arm", Some(0), true, Vec3::Y),
        ("part", None, false, Vec3::ZERO),
    ] {
        b.tree.push(Branch {
            name: name.into(),
            parent,
            joint,
            rest: Mat4::from_translation(translation).to_cols_array(),
        });
    }
    let skin = Skin {
        joints: vec![(
            "arm".into(),
            Mat4::from_translation(-Vec3::Y).to_cols_array(),
        )],
        weights: vec![([0; 4], [1., 0., 0., 0.])],
    };
    b.skins.insert(0, skin);
    b.material_names.push("ink".into());
    b.parts.push((
        "part".into(),
        Model {
            geometry: Geometry::default(),
            material: Material::new(-1, 0)?,
            lights: vec![],
            parts: 1,
            custom: false,
        },
    ));
    let id = scene.install_bundle(b)?;
    let other = scene.get(id)?.bundle.clone();
    assert_eq!(scene.node_info(id, 0x101, "")?.1, Some(V::S("part".into())));
    assert_eq!(
        scene.node_info(id, 0x103, "part")?.1,
        Some(V::S("base".into()))
    );
    assert_eq!(
        scene.node_info(id, 0x10000, "part")?.1,
        Some(V::S("ink".into()))
    );
    assert_eq!(scene.node_info(id, 0, "arm")?.1, Some(V::I(TOUCH)));
    scene.write_vector(TOUCH, 0, [0., 2., 0., 1.], false)?;
    let Some(V::I(mat)) = scene.node_info(id, 0x80, "part")?.1 else {
        panic!()
    };
    let mut scene: Scene = serde_json::from_slice(&serde_json::to_vec(&scene)?)?;
    scene.material_mut(mat)?.unwrap().opacity = 0.25;
    assert_eq!(other.parts[0].1.material.opacity, 1.);
    assert_eq!(scene.read_vector(TOUCH, 0)?[1], 2.);
    let n = scene.get(id)?;
    let pose = n.bundle.pose(&n.playback)?;
    let v = n.bundle.skins[&0].project(&[[0.; 8]], &pose)?;
    assert_eq!(&v[0][..3], &[1., 1., 0.]);
    scene.drop_node(id);
    assert!(scene.read_vector(TOUCH, 0).is_err());
    assert!(scene.material_mut(mat).is_err());
    Ok(())
}
