// SPDX-License-Identifier: MPL-2.0
use super::*;
use glam::{Affine2, Vec2};

/// The first three viewcalc commands stage columns even before activation.
/// The 2D projection scales the translation along with the rotated point.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub(super) struct View {
    columns: [[f32; 4]; 4],
    mode: i32,
}
impl View {
    pub(super) fn set(&mut self, args: &[V], size: [i32; 2]) -> Result<()> {
        let data = std::array::from_fn(|n| args.get(n + 1).map_or(0., V::float) as f32);
        ensure!(
            data.iter().all(|f| f.is_finite()),
            "nonfinite view parameter"
        );
        let mut next = *self;
        match arg(args, 0, 0) {
            0 => next = Self::default(),
            n @ 1..=4 => {
                next.columns[n as usize - 1] = data;
                if n == 4 {
                    next.mode = 4;
                }
            }
            5 => {
                next.mode = 5;
                next.columns[1] = [0., 0., data[2], 0.];
                next.columns[2] = [data[0], data[1], 1., 1.];
            }
            n => bail!("unsupported HSP projection {n}"),
        }
        if next.mode == 4 {
            let [a, b, _, t] = next.columns;
            ensure!(
                a[3] == 0. && b[3] == 0. && t[3] == 1.,
                "projective HSP view requires perspective division"
            );
        }
        let m = next.matrix(size);
        ensure!(
            m.is_finite() && m.inverse().is_finite(),
            "singular HSP viewport"
        );
        *self = next;
        Ok(())
    }
    fn matrix(self, size: [i32; 2]) -> Affine2 {
        let [a, b, c, d] = self.columns;
        match self.mode {
            4 => {
                let [x, y] = size.map(|n| n as f32 * 0.5);
                Affine2::from_cols_array(&[
                    x * a[0],
                    -y * a[1],
                    x * b[0],
                    -y * b[1],
                    x * (1. + d[0]),
                    y * (1. - d[1]),
                ])
            }
            5 => {
                Affine2::from_scale(Vec2::new(c[0], c[1]))
                    * Affine2::from_translation(Vec2::new(a[0], a[1]))
                    * Affine2::from_angle(-b[2])
            }
            _ => Affine2::IDENTITY,
        }
    }
    pub(super) fn mouse(self, size: [i32; 2], point: [i32; 2]) -> [i32; 2] {
        if self.mode == 0 {
            return point;
        }
        self.matrix(size)
            .inverse()
            .transform_point2(Vec2::from_array(point.map(|i| i as f32)))
            .to_array()
            .map(|n| n as i32)
    }
    pub(super) fn copy(self, size: [i32; 2], local: [f64; 6]) -> [f64; 6] {
        if self.mode == 0 {
            return local;
        }
        (self.matrix(size) * Affine2::from_cols_array(&local.map(|n| n as f32)))
            .to_cols_array()
            .map(f64::from)
    }
    pub(super) fn layer(self, size: [i32; 2], layer: &mut Value) {
        if self.mode == 0 {
            return;
        }
        let n = |v: &Value| v.as_f64().unwrap_or_default() as f32;
        let t = &layer["transform"];
        let anchor = Vec2::new(
            n(&layer["rect"][0]) + n(&t["pivot_x"]),
            n(&layer["rect"][1]) + n(&t["pivot_y"]),
        );
        let m = self.matrix(size);
        let [a, b, c, d, _, _] = m.to_cols_array();
        let [x, y] = (m.transform_point2(anchor) - anchor).to_array();
        layer["transform"]["local_matrix"] =
            json!([a, b, 0, 0, c, d, 0, 0, 0, 0, 1, 0, x, y, 0, 1]);
    }
}
#[test]
fn projection_and_input_roundtrip() -> Result<()> {
    let mut v = View::default();
    let size = [320, 200];
    v.set(&[V::I(1), V::I(12), V::I(8)], size)?;
    assert_eq!(v.matrix(size), Affine2::IDENTITY);
    v.set(&[V::I(5), V::I(2), V::I(4), V::F(0.4)], size)?;
    let expected = [1.842122, -1.557673, 0.778837, 3.684244, 24., 32.];
    for (a, b) in v.matrix(size).to_cols_array().into_iter().zip(expected) {
        assert!((a - b).abs() < 0.00001);
    }
    assert!(v.set(&[V::I(5)], size).is_err());
    v.set(&[V::I(2)], size)?;
    assert_eq!(v.mouse(size, [44, 72]), [10, 10]);
    v.set(&[], size)?;
    assert_eq!(v.mouse(size, [44, 72]), [44, 72]);
    Ok(())
}
