// SPDX-License-Identifier: MPL-2.0
//! HGIMG4 vector commands use four HSP doubles as backing storage. Their
//! math runs at single precision except for bounds and text formatting.
use super::*;

type Xyz = [f32; 3];
fn dot(a: Xyz, b: Xyz) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: Xyz) -> Xyz {
    let d = dot(v, v).sqrt();
    if d < 0.00001 {
        [1., 0., 0.]
    } else {
        v.map(|n| n * d.recip())
    }
}
fn rotate(angles: Xyz, target: Xyz, mode: usize) -> Xyz {
    let mut rows = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for axis in [[2, 1, 0], [0, 1, 2], [1, 0, 2]][mode] {
        let (s, c) = f64::from(angles[axis]).sin_cos();
        let (j, k) = ((axis + 1) % 3, (axis + 2) % 3);
        for i in 0..3 {
            let (a, b) = (rows[j][i], rows[k][i]);
            rows[j][i] = a * c as f32 - b * s as f32;
            rows[k][i] = a * s as f32 + b * c as f32;
        }
    }
    std::array::from_fn(|i| dot(target, [rows[0][i], rows[1][i], rows[2][i]]))
}
impl Machine {
    pub fn vector(
        &mut self,
        p: &Program,
        h: &mut command::Host,
        k: i32,
        t: &mut &[Token],
    ) -> Result<()> {
        let (id, at) = self.operand(p, h, t)?;
        if k == 0xed {
            let a = self.tail_args(p, h, t)?;
            return self.set(
                id,
                at,
                vec![V::S(format!("{:.6}", a.first().map_or(0., V::float)))],
            );
        }
        if !matches!(self.vars[id].cells[0], V::F(_)) {
            self.set(id, 0, vec![V::F(0.); 4])?;
        } else if self.vars[id].dim[0] < 4 {
            let n = self.vars[id].dim[0];
            self.set(id, n, vec![V::F(0.); 4 - n])?;
        }
        let args = self.tail_args(p, h, t)?;
        let cells = self.vars[id].cells.get(..4).context("short vector")?;
        let old: [f64; 4] = std::array::from_fn(|i| cells[i].float());
        let rhs: [f64; 3] = std::array::from_fn(|i| args.get(i).map_or(0., V::float));
        let a: Xyz = std::array::from_fn(|i| old[i] as f32);
        let b = rhs.map(|n| n as f32);
        let mut w = 1.;
        let result: Xyz = match k {
            0xe0 => b,
            0xe1 => {
                w = 2.;
                std::array::from_fn(|i| a[i] + b[i])
            }
            0xe2 => {
                w = 0.;
                std::array::from_fn(|i| a[i] - b[i])
            }
            0xe3 => std::array::from_fn(|i| a[i] * b[i]),
            0xe4 => std::array::from_fn(|i| a[i] / b[i]),
            0xe5 => {
                self.stat = 0;
                match arg(&args, 3, 0) {
                    mode @ 0..=2 => rotate(a, b, mode as usize),
                    4 => {
                        w = 2.;
                        unit(std::array::from_fn(|i| a[i] + b[i]))
                    }
                    mode @ 5..=6 => {
                        let scale = dot(a, b) * if mode == 5 { -2. } else { 2. };
                        b.map(|n| n * scale)
                    }
                    _ => {
                        self.stat = -1;
                        a
                    }
                }
            }
            0xe6 | 0xe7 => {
                return self.set(
                    id,
                    0,
                    (0..3)
                        .map(|i| {
                            V::F(if k == 0xe6 {
                                old[i].max(rhs[i])
                            } else {
                                old[i].min(rhs[i])
                            })
                        })
                        .collect(),
                );
            }
            0xe8 => unit(a),
            0xe9 => {
                w = old[3];
                std::array::from_fn(|i| {
                    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                    a[j] * b[k] - a[k] * b[j]
                })
            }
            0xea => return self.set(id, 0, vec![V::F(f64::from(dot(a, b)))]),
            0xeb => {
                let (x, y, z) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
                w = 0.;
                [-y.atan2((x * x + z * z).sqrt()), -x.atan2(z), 0.]
            }
            0xec => {
                self.refstr = format!("{:.6},{:.6},{:.6}", old[0], old[1], old[2]);
                return Ok(());
            }
            0xee => {
                let mut v = [0.; 3];
                let text = string(&args, 0)?;
                let mut fields = text.split(',');
                for n in &mut v {
                    *n = fields
                        .next()
                        .context("short vector string")?
                        .trim()
                        .parse()?;
                }
                w = old[3];
                v
            }
            _ => unreachable!(),
        };
        ensure!(
            result.iter().all(|v| v.is_finite()),
            "non-finite HGIMG4 vector"
        );
        self.set(
            id,
            0,
            result
                .into_iter()
                .map(|v| V::F(f64::from(v)))
                .chain([V::F(w)])
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn left_handed_rotation_orders() {
        for (mode, expected) in [
            [1.183185, 2.274971, 2.724808],
            [0.737414, 2.092937, 3.012613],
            [0.840375, 2.019754, 3.035517],
        ]
        .into_iter()
        .enumerate()
        {
            let actual = rotate([0.2, 0.3, 0.4], [1., 2., 3.], mode);
            for i in 0..3 {
                assert!((actual[i] - expected[i]).abs() < 0.000001);
            }
        }
    }
}
