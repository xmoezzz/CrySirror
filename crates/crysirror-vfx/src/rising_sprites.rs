//! Externally ticked screen-space sprites with delayed launches, a sinusoidal
//! horizontal displacement and a bounded first-free pool. Units are pixels
//! and presentation ticks, independent of the elapsed time between frames.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RisingSprite {
    pub position: [f32; 2],
    pub velocity: [f32; 2],
    pub amplitude: f64,
    pub phase: f64,
    pub delay: u32,
    age: u32,
}

impl RisingSprite {
    pub fn new(
        position: [f32; 2],
        velocity: [f32; 2],
        amplitude: f64,
        phase: f64,
        delay: u32,
    ) -> Self {
        Self {
            position,
            velocity,
            amplitude,
            phase,
            delay,
            age: 0,
        }
    }

    pub fn age(&self) -> u32 {
        self.age
    }

    fn advance(&mut self) {
        if self.delay > 0 {
            self.delay -= 1;
            return;
        }
        self.age = self.age.saturating_add(1);
        self.position[0] += self.velocity[0];
        self.position[1] += self.velocity[1];
    }

    /// Integer blit position and byte opacity. Wobble changes only the drawn
    /// position, never the position used by the next simulation step.
    pub fn sample(&self, radians_per_pixel: f64, fade_ticks: u32, max_alpha: u8) -> ([i32; 2], u8) {
        let [x, y] = self.position;
        if self.age == 0 {
            return ([x as i32, y as i32], 0);
        }
        let wave = ((f64::from(y) + self.phase) * radians_per_pixel).sin() * self.amplitude;
        let alpha = if fade_ticks == 0 {
            max_alpha
        } else {
            (u64::from(self.age.min(fade_ticks)) * u64::from(max_alpha) / u64::from(fade_ticks))
                as u8
        };
        ([(x + wave as f32) as i32, y as i32], alpha)
    }

    fn finite(&self) -> bool {
        self.position
            .into_iter()
            .chain(self.velocity)
            .all(f32::is_finite)
            && self.amplitude.is_finite()
            && self.phase.is_finite()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RisingSpritePool {
    slots: Vec<Option<RisingSprite>>,
    until_burst: u32,
}

impl RisingSpritePool {
    pub fn new(capacity: usize) -> anyhow::Result<Self> {
        anyhow::ensure!(
            (1..=4096).contains(&capacity),
            "invalid sprite pool capacity"
        );
        Ok(Self {
            slots: vec![None; capacity],
            until_burst: 1,
        })
    }

    pub fn validate(&self, capacity: usize) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.slots.len() == capacity
                && self.until_burst > 0
                && self.slots.iter().flatten().all(RisingSprite::finite),
            "invalid sprite pool state"
        );
        Ok(())
    }

    pub fn sprites(&self) -> impl Iterator<Item = (usize, &RisingSprite)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(slot, sprite)| Some((slot, sprite.as_ref()?)))
    }

    pub fn ticks_to_burst(&self) -> u32 {
        self.until_burst
    }

    pub fn burst_size(&self, limit: usize) -> usize {
        if self.until_burst != 1 {
            return 0;
        }
        self.slots
            .iter()
            .filter(|slot| slot.is_none())
            .take(limit)
            .count()
    }

    /// Allocate in slot order, advance every occupied slot (including new
    /// births), then retire. A slot retired this tick is reusable next tick.
    pub fn tick(
        &mut self,
        limit: usize,
        top: f32,
        right: f32,
        mut birth: impl FnMut(usize) -> RisingSprite,
        interval: impl FnOnce(usize) -> u32,
    ) {
        self.until_burst -= 1;
        if self.until_burst == 0 {
            let mut live = self.slots.iter().flatten().count();
            for slot in self
                .slots
                .iter_mut()
                .filter(|slot| slot.is_none())
                .take(limit)
            {
                *slot = Some(birth(live));
                live += 1;
            }
            self.until_burst = interval(live).max(1);
        }
        for slot in &mut self.slots {
            if let Some(sprite) = slot {
                sprite.advance();
                if sprite.position[1] < top || sprite.position[0] > right {
                    *slot = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn birth_frame_age_delay_boundary_and_reuse() {
        let mut pool = RisingSpritePool::new(2).unwrap();
        let birth = |live| RisingSprite::new([1.0, 1.0], [0.0, -1.0], 0.0, 0.0, live as u32);
        pool.tick(4, 0.0, 4.0, birth, |_| 1);
        assert_eq!(pool.burst_size(4), 0);
        assert_eq!(
            pool.sprites()
                .map(|(_, s)| s.sample(1.0, 4, 128))
                .collect::<Vec<_>>(),
            vec![([1, 0], 32), ([1, 1], 0)]
        );
        pool.tick(4, 0.0, 4.0, birth, |_| 1);
        assert_eq!(pool.sprites().map(|(i, _)| i).collect::<Vec<_>>(), [1]);
        assert_eq!(pool.burst_size(4), 1);
        pool.tick(4, 0.0, 4.0, birth, |_| 3);
        assert_eq!(pool.sprites().map(|(i, _)| i).collect::<Vec<_>>(), [0]);
        assert_eq!(pool.burst_size(4), 0);
    }

    #[test]
    fn projection_does_not_change_motion_and_checkpoint_resumes() {
        let mut pool = RisingSpritePool::new(1).unwrap();
        let birth = |_| RisingSprite::new([10.25, 0.0], [0.5, 0.0], 3.0, 90.0, 0);
        pool.tick(1, -1.0, 100.0, birth, |_| 8);
        assert_eq!(
            pool.sprites()
                .next()
                .unwrap()
                .1
                .sample(std::f64::consts::PI / 180.0, 2, 128),
            ([13, 0], 64)
        );
        let mut restored: RisingSpritePool =
            serde_json::from_slice(&serde_json::to_vec(&pool).unwrap()).unwrap();
        restored.validate(1).unwrap();
        for p in [&mut pool, &mut restored] {
            p.tick(1, -1.0, 100.0, birth, |_| 8);
        }
        assert_eq!(pool, restored);
        assert_eq!(restored.sprites().next().unwrap().1.position, [11.25, 0.0]);
    }
}
