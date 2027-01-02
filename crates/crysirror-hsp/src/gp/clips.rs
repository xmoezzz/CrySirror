// SPDX-License-Identifier: MPL-2.0
//! AnimationClip registers, fixed-time updates and GPB node channel binding.
//! Multiple clips blend in scheduling order against the current local pose.
use super::*;
use glam::Mat4;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Track {
    pub name: String,
    #[serde(default = "full_transform")]
    pub attribute: usize,
    pub rest: [f32; 16],
    pub times: Vec<u32>,
    pub values: Vec<[f32; 10]>,
}
fn full_transform() -> usize {
    17
}
impl Track {
    fn duration(&self) -> u32 {
        self.times.last().copied().unwrap_or(0)
    }
    pub fn valid(&self) -> bool {
        matches!(self.attribute,0..=4|8..=12|16..=19)
            && self.times.len() >= 2
            && self.times.len() <= 65536
            && self.times.len() == self.values.len()
            && self.times[0] == 0
            && self.times.windows(2).all(|w| w[1] > w[0])
            && self
                .values
                .iter()
                .all(|v| v.iter().all(|n| n.is_finite()) && rotation(v).is_normalized())
            && Mat4::from_cols_array(&self.rest).inverse().is_finite()
    }
    fn sample(&self, t: f32) -> (Vec3, Quat, Vec3) {
        let j = self
            .times
            .partition_point(|&k| (k as f32) < t)
            .clamp(1, self.times.len() - 1);
        let i = j - 1;
        let f = ((t - self.times[i] as f32) / (self.times[j] - self.times[i]) as f32).clamp(0., 1.);
        let (a, b) = (&self.values[i], &self.values[j]);
        (
            Vec3::from_slice(a).lerp(Vec3::from_slice(b), f),
            rotation(a).slerp(rotation(b), f),
            Vec3::from_slice(&a[7..]).lerp(Vec3::from_slice(&b[7..]), f),
        )
    }
}
fn rotation(x: &[f32; 10]) -> Quat {
    Quat::from_xyzw(x[3], x[4], x[5], x[6])
}
#[derive(Clone, Serialize, Deserialize)]
struct Clip {
    name: String,
    start: u32,
    end: u32,
    active: Option<u32>,
    elapsed: f32,
    speed: f32,
    weight: f32,
    paused: bool,
    stop: bool,
}
impl Clip {
    fn new(name: String, start: u32, end: u32) -> Self {
        Self {
            name,
            start,
            end,
            active: None,
            elapsed: 0.,
            speed: 1.,
            weight: 1.,
            paused: false,
            stop: false,
        }
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Playback {
    clips: Vec<Clip>,
    order: Vec<usize>,
    pose: BTreeMap<String, [f32; 16]>,
}
impl Playback {
    pub fn create(&mut self, channels: &[Track]) {
        if let Some(end) = channels.iter().map(Track::duration).max() {
            self.clips.push(Clip::new("_idle".into(), 0, end));
        }
    }
    pub fn valid(&self) -> bool {
        self.clips.len() <= 1024
            && self.clips.iter().all(|c| {
                c.start <= c.end
                    && c.weight.is_finite()
                    && c.speed.is_finite()
                    && c.elapsed.is_finite()
            })
            && self.order.len() <= self.clips.len()
            && self.order.iter().all(|&i| i < self.clips.len())
            && self.pose.values().flatten().all(|v| v.is_finite())
    }
    pub(super) fn set_local(&mut self, name: &str, local: Mat4, rest: Mat4) -> Result<()> {
        let delta = local * rest.inverse();
        ensure!(delta.is_finite(), "invalid GPB pose");
        self.pose.insert(name.into(), delta.to_cols_array());
        Ok(())
    }
    pub fn transform(&self, name: &str) -> Mat4 {
        self.pose
            .get(name)
            .map_or(Mat4::IDENTITY, Mat4::from_cols_array)
    }
    pub fn advance(&mut self, tracks: &[Track], ms: u64) -> Result<()> {
        let duration = self.clips.first().map_or(1, |c| c.end.max(1));
        for &i in &self.order {
            let c = &mut self.clips[i];
            if c.paused || c.stop {
                continue;
            }
            let length = (c.end - c.start) as f32;
            c.elapsed += ms as f32 * c.speed;
            ensure!(c.elapsed.is_finite(), "animation clock overflow");
            if c.elapsed < 0. && c.active.is_none() {
                c.elapsed += length;
            }
            let phase = if c.active.is_some_and(|lim| {
                if c.speed < 0. {
                    c.elapsed <= 0.
                } else {
                    c.elapsed >= lim as f32
                }
            }) {
                c.stop = true;
                if c.speed < 0. { 0. } else { length }
            } else if length > 0. {
                c.elapsed.rem_euclid(length)
            } else {
                0.
            };
            for track in tracks {
                let rest = Mat4::from_cols_array(&track.rest);
                let before = self
                    .pose
                    .get(&track.name)
                    .map_or(rest, |m| Mat4::from_cols_array(m) * rest);
                ensure!(before.determinant() != 0., "singular animated transform");
                let (s, r, t) = before.to_scale_rotation_translation();
                let at = (c.start as f32 + phase) * track.duration() as f32 / duration as f32;
                let (ds, dr, dt) = track.sample(at);
                // Repeated channels blend against the preceding result. A
                // component track cannot reset another axis to its bind value.
                let a = track.attribute;
                let mut scale = s;
                let mut translation = t;
                if a == 0 {
                    scale = Vec3::splat(s.x + (ds.x - s.x) * c.weight);
                }
                if matches!(a, 1 | 17..=19) {
                    scale = s.lerp(ds, c.weight);
                }
                if (2..=4).contains(&a) {
                    scale[a - 2] = s.lerp(ds, c.weight)[a - 2];
                }
                if matches!(a, 9 | 16..=18) {
                    translation = t.lerp(dt, c.weight);
                }
                if (10..=12).contains(&a) {
                    translation[a - 10] = t.lerp(dt, c.weight)[a - 10];
                }
                let rotation = if matches!(a, 8 | 16 | 17 | 19) {
                    r.slerp(dr, c.weight)
                } else {
                    r
                };
                let pose = Mat4::from_scale_rotation_translation(scale, rotation, translation)
                    * rest.inverse();
                ensure!(pose.is_finite(), "invalid animated transform");
                self.pose.insert(track.name.clone(), pose.to_cols_array());
            }
        }
        self.order.retain(|&i| !self.clips[i].stop);
        Ok(())
    }
    fn action(&mut self, i: usize, action: i32) -> i32 {
        let Some(c) = self.clips.get_mut(i) else {
            return -1;
        };
        match action {
            0 => {
                c.stop = true;
                c.paused = false;
            }
            1 => {
                if !c.paused {
                    c.elapsed = if c.speed < 0. {
                        (c.end - c.start) as f32
                    } else {
                        0.
                    };
                }
                c.stop = false;
                c.paused = false;
                if !self.order.contains(&i) {
                    self.order.push(i);
                }
            }
            2 if self.order.contains(&i) => c.paused = true,
            _ => return -1,
        }
        0
    }
    pub fn command(&mut self, k: i32, args: &[V]) -> Result<(i32, Option<V>)> {
        let i = arg(args, 1, 0) as usize;
        let opt = arg(args, 2, 0);
        let fail = (-1, (k == 0xf8).then_some(V::I(0)));
        let Some(duration) = self.clips.first().map(|c| c.end) else {
            return Ok(fail);
        };
        match k {
            0xf7 => {
                let name = string(args, 1)?;
                if name.is_empty() || self.clips.iter().any(|c| c.name == name) {
                    return Ok(fail);
                }
                ensure!(
                    name.len() < 256 && self.clips.len() < 1024,
                    "clip table limit"
                );
                let start = opt as u32;
                let end = u32::try_from(arg(args, 3, -1)).unwrap_or(duration);
                if start > end {
                    return Ok((-2, None));
                }
                ensure!(end <= duration, "clip beyond animation");
                self.clips.push(Clip::new(name, start, end));
            }
            0xfa => {
                let name = args.get(1).map(V::text).unwrap_or_default();
                let name = if name.is_empty() { "_idle" } else { &name };
                let Some(i) = self.clips.iter().position(|c| c.name == name) else {
                    return Ok(fail);
                };
                return Ok((self.action(i, arg(args, 2, 1)), None));
            }
            0xf8 => {
                let Some(c) = self.clips.get(i) else {
                    return Ok(fail);
                };
                let out = match opt {
                    0 => V::I(c.start as i32),
                    1 => V::I(c.end as i32),
                    2 => V::I((c.end - c.start) as i32),
                    3 => V::I(c.elapsed as i32),
                    4 => V::I((c.weight * 100.) as i32),
                    5 => V::I(i32::from(!c.paused && self.order.contains(&i))),
                    6 => V::I((c.speed * 100.) as i32),
                    16 => V::S(c.name.clone()),
                    35 => V::F(c.elapsed.into()),
                    36 => V::F(c.weight.into()),
                    38 => V::F(c.speed.into()),
                    _ => return Ok(fail),
                };
                return Ok((0, Some(out)));
            }
            0xf9 => {
                let Some(c) = self.clips.get_mut(i) else {
                    return Ok(fail);
                };
                let value = arg(args, 3, 0);
                let f = if opt & 32 != 0 {
                    args.get(3).map_or(0., V::float) as f32
                } else {
                    value as f32 * 0.01
                };
                ensure!(f.is_finite(), "animation parameter overflow");
                match opt {
                    2 => c.active = (value != 0).then_some(value as u32),
                    4 | 36 => c.weight = f,
                    5 => return Ok((self.action(i, value), None)),
                    6 | 38 => c.speed = f,
                    _ => return Ok(fail),
                }
            }
            _ => bail!("invalid clip command"),
        }
        Ok((0, None))
    }
}

#[test]
fn channels_apply_in_file_order_and_preserve_unrelated_axes() -> Result<()> {
    let tracks =
        [(10, 7, 5.), (11, 8, 8.), (10, 7, 3.), (4, 2, 2.)].map(|(attribute, index, v)| {
            let mut value = [1., 1., 1., 0., 0., 0., 1., 0., 0., 0.];
            value[index] = v;
            Track {
                name: "joint".into(),
                rest: Mat4::IDENTITY.to_cols_array(),
                attribute,
                times: vec![0, 100],
                values: vec![value; 2],
            }
        });
    let mut p = Playback::default();
    p.create(&tracks);
    assert_eq!(p.action(0, 1), 0);
    p.advance(&tracks, 25)?;
    let (s, _, t) = p.transform("joint").to_scale_rotation_translation();
    assert_eq!(s, Vec3::new(1., 1., 2.));
    assert_eq!(t, Vec3::new(3., 8., 0.));
    Ok(())
}
