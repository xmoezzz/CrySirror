//! Mixer-owned, output-clock stepped attenuation. Values are integer dB100;
//! -10000 is the explicit legacy silence sentinel, 0 is unity amplitude.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioGainEnvelopeSpec {
    pub interval_ms: u32,
    pub steps: u32,
    pub start_db100: i32,
    pub end_db100: i32,
    /// Absolute integer increment per tick, with a shorter final increment.
    /// Omit to interpolate across the authored number of ticks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub increment_db100: Option<u32>,
    /// Resume a partially completed envelope without reconstructing its PCM.
    #[serde(default)]
    pub elapsed_steps: u32,
    /// Millisecond remainder already accumulated toward the next step.
    #[serde(default)]
    pub phase_ms: u32,
    /// Apply the initial indexed level immediately, or retain the source's
    /// present amplitude until its first scheduled update.
    #[serde(default = "apply_initial")]
    pub apply_initial: bool,
    #[serde(default)]
    pub stop_at_end: bool,
}
fn apply_initial() -> bool {
    true
}
impl AudioGainEnvelopeSpec {
    pub fn validate(self) -> crate::Result<()> {
        if self.interval_ms == 0
            || self.interval_ms > 60_000
            || self.steps == 0
            || self.steps > 1_000_000
            || self.elapsed_steps > self.steps
            || self.phase_ms >= self.interval_ms
            || !(-10000..=0).contains(&self.start_db100)
            || !(-10000..=0).contains(&self.end_db100)
            || self.increment_db100.is_some_and(|inc| inc == 0
                || self.start_db100.abs_diff(self.end_db100).div_ceil(inc) != self.steps)
        {
            return Err(crate::Error::Invalid("stepped audio gain envelope"));
        }
        Ok(())
    }
    /// Weighted nonnegative attenuation levels are floored before restoring
    /// their -10000 origin. Decreasing ramps therefore match the increasing
    /// ramp's exact complementary weights rather than signed-division bias.
    pub fn db100_at(self, step: u32) -> i32 {
        let count = u64::from(step.min(self.steps));
        if let Some(increment) = self.increment_db100 {
            let distance = self.start_db100.abs_diff(self.end_db100);
            let offset = (count * u64::from(increment)).min(u64::from(distance)) as i64;
            let start = i64::from(self.start_db100);
            return (start + (i64::from(self.end_db100) - start).signum() * offset) as i32;
        }
        let total = u64::from(self.steps.max(1));
        let start = i128::from(self.start_db100) + 10000;
        let end = i128::from(self.end_db100) + 10000;
        ((start * i128::from(total - count) + end * i128::from(count)) / i128::from(total) - 10000)
            as i32
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AudioGainEnvelopeInfo {
    pub spec: AudioGainEnvelopeSpec,
    pub elapsed_steps: u32,
    pub phase_ms: u32,
    pub current_db100: i32,
    pub active: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_increments_clamp_at_the_endpoint_and_interpolation_remains_the_default() {
        let mut ramp = AudioGainEnvelopeSpec {
            interval_ms: 15, steps: 65, start_db100: -5000, end_db100: -1775,
            increment_db100: Some(50), elapsed_steps: 0, phase_ms: 0,
            apply_initial: true, stop_at_end: false,
        };
        // A non-divisible delta distinguishes quantized increments from interpolation.
        assert!(ramp.validate().is_ok());
        assert_eq!([0, 1, 32, 64, 65, 100].map(|i| ramp.db100_at(i)),
            [-5000, -4950, -3400, -1800, -1775, -1775]);
        std::mem::swap(&mut ramp.start_db100, &mut ramp.end_db100);
        assert_eq!([1, 64, 65].map(|i| ramp.db100_at(i)), [-1825, -4975, -5000]);
        ramp.steps = 64;
        assert!(ramp.validate().is_err());
        ramp.increment_db100 = Some(0);
        assert!(ramp.validate().is_err());
        ramp.increment_db100 = None;
        assert!(ramp.validate().is_ok());
        assert_eq!(ramp.db100_at(32), -3388);
    }
}
