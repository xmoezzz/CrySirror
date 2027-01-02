// SPDX-License-Identifier: MPL-2.0
//! Indexed position/normal/UV streams shared by multiple retained draws.
use super::*;
use glam::{Mat3, Mat4, Vec3};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    /// XYZ, normal XYZ, UV. Indices address whole vertices.
    pub points: Vec<[f32; 8]>,
    pub indices: Vec<u32>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    pub source: usize,
    pub model: [f32; 16],
    pub uv_scale: [f32; 2],
    pub uv_offset: [f32; 2],
    pub cull_clockwise: bool,
    pub blend: Option<Blend>,
    pub depth_test: bool,
    pub depth_write: bool,
    /// Three varyings in order, world position, world normal and transformed UV.
    pub program: MeshProgram,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instances {
    pub clip_from_world: [f32; 16],
    pub surfaces: Vec<Surface>,
    pub draws: Vec<Instance>,
}
impl Instances {
    pub(crate) fn project(&self, size: [f32; 2]) -> Result<MeshFrame> {
        let clip = Mat4::from_cols_array(&self.clip_from_world);
        ensure!(
            clip.is_finite() && self.draws.len() <= 4096 && self.surfaces.len() <= 4096,
            "mesh instance budget"
        );
        let mut frame = MeshFrame {
            size,
            parts: vec![],
        };
        let mut vertices = 0;
        let mut indices = 0;
        let mut projected = 0;
        for draw in &self.draws {
            let stream = self
                .surfaces
                .get(draw.source)
                .ok_or_else(|| anyhow::anyhow!("unknown mesh instance source"))?;
            vertices += stream.points.len();
            indices += stream.indices.len();
            ensure!(
                vertices <= 1_000_000 && indices <= 3_000_000,
                "instanced geometry budget"
            );
            let model = Mat4::from_cols_array(&draw.model);
            ensure!(
                model.is_finite() && model.row(3) == glam::Vec4::W && model.determinant() != 0.,
                "invalid model transform"
            );
            let normals = Mat3::from_mat4(model).inverse().transpose();
            let vertices = stream
                .points
                .iter()
                .map(|&[x, y, z, nx, ny, nz, u, v]| {
                    let normal = normals * Vec3::new(nx, ny, nz);
                    let pos = model.transform_point3(Vec3::new(x, y, z));
                    Vertex {
                        position: [x, y, z, 1.],
                        uv: [u, v],
                        color: [1.; 4],
                        varyings: vec![
                            pos.extend(1.).to_array(),
                            normal.extend(0.).to_array(),
                            [
                                u * draw.uv_scale[0] + draw.uv_offset[0],
                                v * draw.uv_scale[1] + draw.uv_offset[1],
                                0.,
                                0.,
                            ],
                        ],
                    }
                })
                .collect();
            let mesh = MeshFrame {
                size,
                parts: vec![Part {
                    vertices,
                    indices: stream.indices.clone(),
                    texture: None,
                    linear: true,
                    program: Some(draw.program.clone()),
                    add: [0.; 3],
                    blend: draw.blend,
                    depth_test: draw.depth_test,
                    depth_write: draw.depth_write,
                }],
            };
            let part = mesh.project_homogeneous(clip * model, draw.cull_clockwise)?;
            projected += part.parts.iter().map(|p| p.vertices.len()).sum::<usize>();
            ensure!(projected <= 1_000_000, "projected instance budget");
            frame.parts.extend(part.parts);
        }
        frame.validate()?;
        Ok(frame)
    }
}

/// Apply a column-major affine joint palette to an indexed stream in bind pose.
/// Four weights per point, without translation on the normal. The source stays
/// immutable so distinct instances can animate independently.
pub fn skin_points(
    points: &[[f32; 8]],
    bindings: &[([u16; 4], [f32; 4])],
    palette: &[Mat4],
) -> Result<Vec<[f32; 8]>> {
    ensure!(
        bindings.len() == points.len() && palette.iter().all(|m| m.is_finite()),
        "invalid skin palette or binding count"
    );
    points
        .iter()
        .zip(bindings)
        .map(|(point, (indices, weights))| {
            ensure!(
                weights.iter().all(|w| *w >= 0.)
                    && (weights.iter().sum::<f32>() - 1.).abs() < 0.001,
                "invalid skin weights"
            );
            let mut p = Vec3::ZERO;
            let mut n = Vec3::ZERO;
            for (&i, &w) in indices.iter().zip(weights) {
                if w == 0. {
                    continue;
                }
                let m = palette
                    .get(i as usize)
                    .ok_or_else(|| anyhow::anyhow!("joint outside skin palette"))?;
                p += m.transform_point3(Vec3::from_slice(point)) * w;
                n += m.transform_vector3(Vec3::from_slice(&point[3..])) * w;
            }
            ensure!(
                p.is_finite() && n.is_finite(),
                "invalid skinned coordinates"
            );
            let n = n.normalize_or_zero();
            Ok([p.x, p.y, p.z, n.x, n.y, n.z, point[6], point[7]])
        })
        .collect()
}

#[test]
fn skinning_preserves_uv_and_distinguishes_directions_from_positions() -> Result<()> {
    let v = [[1., 0., 0., 0., 1., 0., 0.3, 0.4]];
    let joints = [Mat4::IDENTITY, Mat4::from_translation(Vec3::X * 4.)];
    let out = skin_points(&v, &[([0, 1, 0, 0], [0.25, 0.75, 0., 0.])], &joints)?;
    assert_eq!(out[0], [4., 0., 0., 0., 1., 0., 0.3, 0.4]);
    assert!(skin_points(&v, &[([2; 4], [0.25; 4])], &joints).is_err());
    assert!(skin_points(&v, &[([0; 4], [0.; 4])], &joints).is_err());
    Ok(())
}
