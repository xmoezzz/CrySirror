// SPDX-License-Identifier: MPL-2.0
use super::*;
use glam::Mat4;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Camera {
    pub planes: [f32; 4],
    pub orthographic: bool,
}
impl Scene {
    fn camera_world(&self) -> Result<Mat4> {
        let camera = self.get(self.camera)?;
        Ok(Mat4::from_scale_rotation_translation(
            Vec3::from_slice(&camera.channels[2]),
            Quat::from_array(camera.channels[1]),
            camera.position(),
        ))
    }
    pub(super) fn clip_matrix(&self, size: [i32; 2]) -> Result<Mat4> {
        let world = self.camera_world()?;
        ensure!(world.determinant() != 0., "singular camera");
        let remap =
            Mat4::from_translation(Vec3::Z * 0.5) * Mat4::from_scale(Vec3::new(1., 1., 0.5));
        Ok(remap * self.projection(size)? * world.inverse())
    }
    fn projection(&self, size: [i32; 2]) -> Result<Mat4> {
        let camera = self.get(self.camera)?;
        let config = camera.camera.context("no active camera")?;
        let [fov, aspect, near, far] = config.planes;
        let projection = if config.orthographic {
            let r = fov / 2.;
            Mat4::orthographic_rh_gl(-r, r, -r, r, near, far)
        } else {
            let aspect = if aspect == 0. {
                size[0] as f32 / size[1] as f32
            } else {
                aspect
            };
            Mat4::perspective_rh_gl(fov.to_radians(), aspect, near, far)
        };
        Ok(projection)
    }
    pub(super) fn project(&self, point: Vec3, mode: i32, size: [i32; 2]) -> Result<Vec3> {
        let world = self.camera_world()?;
        if mode == 2 {
            return Ok(world.transform_point3(point));
        }
        ensure!(world.determinant() != 0., "singular HGIMG4 camera");
        let view = world.inverse();
        if mode == 3 {
            return Ok(view.transform_point3(point));
        }
        ensure!(matches!(mode, 0 | 1), "unknown HGIMG4 projection");
        let projection = self.projection(size)?;
        let clip = projection * view * point.extend(1.);
        ensure!(
            clip.w != 0. && clip.is_finite(),
            "undefined HGIMG4 clip coordinates"
        );
        let ndc = clip.truncate() / clip.w;
        let [x, y, w, h] = if mode == 1 {
            [0., 0., 1., 1.]
        } else {
            self.viewport
                .unwrap_or([0, 0, size[0], size[1]])
                .map(|n| n as f32)
        };
        Ok(Vec3::new(
            x + (ndc.x + 1.) * 0.5 * w,
            y + (1. - (ndc.y + 1.) * 0.5) * h,
            (ndc.z + 1.) * 0.5,
        ))
    }
}
impl Machine {
    pub(super) fn gp_coordinates(
        &mut self,
        p: &Program,
        h: &mut Host,
        s: &mut &[Token],
    ) -> Result<()> {
        let fields = modules::args(s, false)?;
        ensure!(fields.len() >= 3, "gpcnvaxis needs three output variables");
        let mut outputs = vec![];
        let mut values = vec![];
        for (i, mut part) in fields.into_iter().enumerate() {
            if i < 3 {
                outputs.push(self.operand(p, h, &mut part)?);
                ensure!(part.is_empty(), "bad projection output");
            } else {
                let mut arg = self.tail_args(p, h, &mut part)?;
                values.push(arg.pop().unwrap_or(V::Omitted));
            }
        }
        let point = Vec3::from_array(std::array::from_fn(|i| {
            values.get(i).map_or(0., V::float) as f32
        }));
        let result = self
            .gp
            .project(point, arg(&values, 3, 0), self.gfx.primary_size())?;
        ensure!(result.is_finite(), "invalid HGIMG4 coordinate");
        for ((id, at), value) in outputs.into_iter().zip(result.to_array()) {
            self.set(id, at, vec![V::F(value.into())])?;
        }
        Ok(())
    }
}
