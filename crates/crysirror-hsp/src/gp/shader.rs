// SPDX-License-Identifier: MPL-2.0
//! Resolve the guest shader declarations on the resource worker. Vertex
//! projection stays with the shared mesh service. Only pass-through UV,
//! color and affine UV offsets can be moved to the fragment stage.
use super::*;
use crysirror_scene::projected_mesh::{MeshImage, MeshProgram};
use crysirror_shaders::glsl_filter::{Scalar, translate_mesh};
use pp_rs::{pp::Preprocessor, token::TokenValue};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Shader {
    source: String,
    varyings: Vec<String>,
    slots: BTreeMap<String, (usize, usize)>,
    words: Vec<u32>,
}
fn preprocess(
    src: &str,
    defines: &str,
    include: &dyn Fn(&str) -> Result<String>,
) -> Result<String> {
    let mut input = String::new();
    for d in defines.split(';').map(str::trim).filter(|v| !v.is_empty()) {
        ensure!(
            d.len() < 256
                && d.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_ .-".contains(&c)),
            "bad shader define"
        );
        input.push_str(&format!("#define {d}\n"));
    }
    let mut paths = Vec::new();
    for line in src.lines() {
        if let Some(p) = line.trim().strip_prefix("#include") {
            let p = p
                .trim()
                .strip_prefix('"')
                .and_then(|p| p.strip_suffix('"'))
                .context("invalid shader include")?;
            ensure!(
                paths.len() < 16 && !p.contains(['/', '\\', ':']) && !p.contains(".."),
                "invalid shader include path"
            );
            input.push_str(&format!("crsInclude{}\n", paths.len()));
            paths.push(p);
        } else {
            input.push_str(line);
            input.push('\n');
        }
    }
    ensure!(input.len() <= 65536, "shader size limit");
    let mut out = String::new();
    for item in Preprocessor::new(&input) {
        let t = item.map_err(|e| anyhow::anyhow!("shader preprocessing: {e:?}"))?;
        match t.value {
            TokenValue::Ident(name) if name.starts_with("crsInclude") => {
                let index = name["crsInclude".len()..].parse::<usize>()?;
                let path = paths.get(index).context("unknown include")?;
                let nested = include(path)?;
                ensure!(
                    !nested.contains("#include"),
                    "nested shader includes unavailable"
                );
                out.push_str(&preprocess(&nested, defines, include)?);
            }
            TokenValue::Ident(name) => out.push_str(&name),
            TokenValue::Integer(n) => out.push_str(&n.value.to_string()),
            TokenValue::Float(n) => out.push_str(&format!("{:?}", n.value)),
            TokenValue::Punct(_) => out.push_str(
                input
                    .get(t.location.start as usize..t.location.end as usize)
                    .context("shader token range")?,
            ),
            TokenValue::Version(_) => continue,
            _ => bail!("unsupported shader directive"),
        }
        out.push(' ');
        ensure!(out.len() <= 65536, "shader expansion limit");
    }
    Ok(out)
}

impl Shader {
    pub fn compile(
        vertex: &str,
        fragment: &str,
        defines: &str,
        screen: bool,
        include: &dyn Fn(&str) -> Result<String>,
    ) -> Result<Self> {
        let vert = preprocess(vertex, defines, include)?;
        let mut source = preprocess(fragment, defines, include)?;
        let (_, body) = vert
            .split_once("void main ( ) {")
            .context("missing shader main")?;
        let body = body
            .trim()
            .strip_suffix('}')
            .context("invalid vertex stage")?;
        let mut offsets = String::new();
        let mut projected = false;
        let mut uv = false;
        for stmt in body.split(';').map(str::trim) {
            match stmt {
                "" => (),
                "gl_Position = u_projectionMatrix * vec4 ( a_position , 1 )" if screen => {
                    projected = true
                }
                "v_color = a_color" if screen => (),
                "vec4 position = getPosition ( )"
                    if !screen && vert.contains("vec4 getPosition ( ) { return a_position ; }") => {
                }
                "gl_Position = u_worldViewProjectionMatrix * position"
                | "gl_Position = u_worldViewProjectionMatrix * a_position"
                    if !screen =>
                {
                    projected = true
                }
                "v_texCoord = a_texCoord" => uv = true,
                _ if screen && stmt.starts_with("v_blurCoord [ ") => {
                    let (dst, expr) = stmt
                        .split_once(" = ")
                        .context("invalid varying assignment")?;
                    ensure!(
                        expr.starts_with("a_texCoord . xy")
                            && expr.split_whitespace().all(|x| matches!(
                                x,
                                "a_texCoord"
                                    | "."
                                    | "xy"
                                    | "+"
                                    | "-"
                                    | "*"
                                    | "vec2"
                                    | "("
                                    | ")"
                                    | ","
                                    | "u_length"
                                    | "u_length2"
                            ) || x.parse::<f32>().is_ok()),
                        "non-affine UV varying"
                    );
                    source = source.replace(
                        dst,
                        &format!("( {} )", expr.replace("a_texCoord", "v_texCoord")),
                    );
                    offsets.push_str(dst);
                }
                _ => bail!("unsupported HGIMG4 vertex statement {stmt}"),
            }
        }
        ensure!(
            projected && uv,
            "missing HGIMG4 vertex projection or UV binding"
        );
        if !offsets.is_empty() {
            source = source.replace("varying vec2 v_blurCoord [ 5 ] ;", "");
        }
        let varyings = if screen {
            vec!["v_color".into(), "v_texCoord".into()]
        } else {
            vec!["posWorld".into(), "normalWorld".into(), "v_texCoord".into()]
        };
        let program = translate_mesh(&source, &varyings, false)?;
        ensure!(
            program.samplers == ["u_diffuseTexture"],
            "expected one HGIMG4 diffuse sampler"
        );
        let mut slots = BTreeMap::new();
        for u in &program.uniforms {
            ensure!(
                u.ty == Scalar::Float && u.count == 1 && u.columns == 0,
                "unsupported HGIMG4 uniform type"
            );
            slots.insert(
                u.name.clone(),
                ((u.offset / 4) as usize, u.components as usize),
            );
        }
        let mut shader = Self {
            source,
            varyings,
            slots,
            words: vec![0; (program.block_size / 4) as usize],
        };
        shader.set("u_modulateAlpha", &[1.])?;
        Ok(shader)
    }
    pub fn set(&mut self, name: &str, values: &[f32]) -> Result<bool> {
        let Some(&(start, n)) = self.slots.get(name) else {
            return Ok(false);
        };
        ensure!(
            values.len() == n && values.iter().all(|v| v.is_finite()),
            "invalid HGIMG4 uniform {name}"
        );
        let buf = self
            .words
            .get_mut(start..)
            .and_then(|x| x.get_mut(..n))
            .context("corrupt shader uniform")?;
        for (word, x) in buf.iter_mut().zip(values) {
            *word = x.to_bits();
        }
        Ok(true)
    }
    pub fn parameter(&mut self, k: i32, name: &str, args: &[V]) -> Result<i32> {
        let n = match k {
            0xf4 => 1,
            0x15a => 2,
            0x68 => 3,
            0xf5 => 4,
            _ => bail!("unsupported shader parameter"),
        };
        let vals: [f32; 4] = std::array::from_fn(|i| args.get(i + 2).map_or(0., V::float) as f32);
        Ok(if self.set(name, &vals[..n])? { 0 } else { -1 })
    }
    pub fn program(&self, image: MeshImage) -> MeshProgram {
        MeshProgram {
            glsl: self.source.clone(),
            varyings: self.varyings.clone(),
            params: self.words.clone(),
            images: vec![image],
        }
    }
}

pub(crate) struct Binding {
    pub slot: Option<memory::Slot>,
    pub paths: [String; 3],
    pub color: i32,
    pub flags: i32,
}
impl Scene {
    pub(crate) fn unbind_buffer(&mut self, id: i32) {
        self.materials.remove(&id);
    }
    pub(crate) fn bind_buffer(&mut self, src: i32) -> Result<(i32, Shader)> {
        let shader = self
            .user_shader
            .clone()
            .context("missing HGIMG4 user shader")?;
        let id = self.free_material().context("HGIMG4 material pool full")?;
        let mut mat = Material::new(-1, 0)?;
        mat.target = Some(src);
        mat.sampler = self.next_sampler()?;
        self.materials.insert(id, mat);
        Ok((id, shader))
    }
    pub(crate) fn install_shader(
        &mut self,
        request: Binding,
        shader: Shader,
    ) -> Result<Option<(memory::Slot, i32)>> {
        if let Some(slot) = request.slot {
            let Some(id) = self.free_material() else {
                return Ok(Some((slot, -1)));
            };
            let mut mat = Material::new(request.color, request.flags)?;
            mat.shader = Some(shader);
            self.materials.insert(id, mat);
            Ok(Some((slot, id)))
        } else {
            self.user_files = request.paths;
            self.user_shader = Some(shader);
            Ok(None)
        }
    }
}
