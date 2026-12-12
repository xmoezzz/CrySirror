// SPDX-License-Identifier: MPL-2.0
use std::ops::Range;
use std::time::{Duration, Instant};

const SIMULATION_STEP_LIMIT: Duration = Duration::from_millis(250);

pub(super) struct FrameClock {
    last_sample: Instant,
    simulation_remainder: Duration,
    active_time: Duration,
}

impl FrameClock {
    pub(super) fn new(now: Instant, logical_ms: u64) -> Self {
        Self {
            last_sample: now,
            simulation_remainder: Duration::ZERO,
            active_time: Duration::from_millis(logical_ms),
        }
    }

    fn active_elapsed(&self, now: Instant, opening: Option<Range<Instant>>) -> Duration {
        let elapsed = now.saturating_duration_since(self.last_sample);
        let excluded = opening.map_or(Duration::ZERO, |interval| {
            now.min(interval.end)
                .saturating_duration_since(self.last_sample.max(interval.start))
        });
        elapsed.saturating_sub(excluded)
    }

    pub(super) fn until_next_tick(
        &self, now: Instant, remaining_ms: u64, opening: Option<Range<Instant>>,
    ) -> Duration {
        let elapsed = self.active_elapsed(now, opening).min(SIMULATION_STEP_LIMIT);
        // The logical clock advances only when the host admits a step. A
        // deadline beyond one capped step still needs intermediate ticks.
        Duration::from_millis(remaining_ms)
            .min(SIMULATION_STEP_LIMIT)
            .saturating_sub(elapsed + self.simulation_remainder)
    }

    pub(super) fn finish_active_interval(&mut self, now: Instant, opening: Option<Range<Instant>>) {
        self.active_time = self
            .active_time
            .saturating_add(self.active_elapsed(now, opening));
        self.reanchor(now);
    }

    pub(super) fn reanchor(&mut self, now: Instant) {
        self.last_sample = now;
        self.simulation_remainder = Duration::ZERO;
    }

    pub(super) fn sample(
        &mut self,
        now: Instant,
        fixed: bool,
        opening: Option<Range<Instant>>,
    ) -> (u64, Option<u64>) {
        let elapsed = self.active_elapsed(now, opening);
        self.last_sample = now;
        if fixed {
            self.simulation_remainder = Duration::ZERO;
            return (16, None);
        }

        let simulated = elapsed.min(SIMULATION_STEP_LIMIT) + self.simulation_remainder;
        let step_ms = simulated.as_millis() as u64;
        self.simulation_remainder = simulated - Duration::from_millis(step_ms);
        self.active_time = self.active_time.saturating_add(elapsed);
        (
            step_ms,
            Some(u64::try_from(self.active_time.as_millis()).unwrap_or(u64::MAX)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_deadline_uses_the_same_active_fraction_as_the_simulation() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        let mut clock = FrameClock::new(start, 0);
        let sample = start + Duration::from_micros(6500);
        assert_eq!(clock.sample(sample, false, None).0, 6);
        let due = start + ms(16);
        assert_eq!(clock.until_next_tick(sample, 10, None), due - sample);
        assert!(clock.until_next_tick(due, 10, None).is_zero());
        let open = Some(start + ms(7)..start + ms(57));
        assert_eq!(clock.until_next_tick(start + ms(60), 10, open), ms(6));
        clock.reanchor(start + ms(1000));
        assert_eq!(clock.until_next_tick(start + ms(1003), 10, None), ms(7));
    }

    #[test]
    fn live_presentation_consumes_the_full_active_interval_and_fraction() {
        let start = Instant::now();
        let mut clock = FrameClock::new(start, 1000);
        let sample = start + Duration::from_micros(16_500);
        assert_eq!(clock.sample(sample, false, None), (16, Some(1016)));
        let resume = sample + Duration::from_micros(825_750);
        assert_eq!(clock.sample(resume, false, None), (250, Some(1842)));
        assert_eq!(
            clock.sample(resume + Duration::from_micros(500), false, None),
            (1, Some(1842))
        );
    }

    #[test]
    fn an_uninterrupted_host_keeps_elapsed_time_beyond_one_minute() {
        let start = Instant::now();
        let mut clock = FrameClock::new(start, 900);
        let wake = start + Duration::from_secs(65);
        assert_eq!(clock.sample(wake, false, None), (250, Some(65_900)));
        assert_eq!(
            clock.sample(wake + Duration::from_millis(17), false, None),
            (17, Some(65_917))
        );
    }

    #[test]
    fn reanchor_excludes_the_pause_and_fixed_frames_use_logical_time() {
        let start = Instant::now();
        let mut clock = FrameClock::new(start, 100);
        assert_eq!(
            clock.sample(start + Duration::from_millis(20), false, None),
            (20, Some(120))
        );
        // Resizing an active window closes the current simulation sample but
        // retains the time before the pause for the next visual publication.
        clock.finish_active_interval(start + Duration::from_millis(28), None);
        let resume = start + Duration::from_secs(3600);
        clock.reanchor(resume);
        assert_eq!(
            clock.sample(resume + Duration::from_millis(16), false, None),
            (16, Some(144))
        );
        let mut fixed = FrameClock::new(start, 100);
        assert_eq!(fixed.sample(resume, true, None), (16, None));
    }

    #[test]
    fn setup_between_redraws_excludes_only_the_worker_interval() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let setup = at(7)..at(167);
        let mut clock = FrameClock::new(start, 0);
        assert_eq!(
            clock.sample(at(177), false, Some(setup.clone())),
            (17, Some(17))
        );
        assert_eq!(clock.sample(at(477), false, Some(setup)), (250, Some(317)));
    }

    #[test]
    fn setup_spanning_resize_and_resume_does_not_double_count() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut clock = FrameClock::new(start, 100);
        clock.finish_active_interval(at(30), Some(at(8)..at(30)));
        clock.reanchor(at(75));
        let setup = at(8)..at(168);
        assert_eq!(
            clock.sample(at(179), false, Some(setup.clone())),
            (11, Some(119))
        );
        assert_eq!(clock.sample(at(195), true, Some(setup)), (16, None));
    }

    #[test]
    fn distant_tasks_admit_capped_steps_until_the_deadline() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut clock = FrameClock::new(start, 0);
        let opening = Some(at(10)..at(70));
        assert_eq!(
            clock.until_next_tick(at(309), 600, opening.clone()),
            Duration::from_millis(1)
        );
        assert!(clock.until_next_tick(at(310), 600, opening.clone()).is_zero());
        assert_eq!(clock.sample(at(310), false, opening), (250, Some(250)));
        assert!(clock.until_next_tick(at(560), 350, None).is_zero());
        assert_eq!(clock.sample(at(560), false, None), (250, Some(500)));
        assert_eq!(clock.until_next_tick(at(659), 100, None), Duration::from_millis(1));
        assert!(clock.until_next_tick(at(660), 100, None).is_zero());
        assert_eq!(clock.sample(at(660), false, None), (100, Some(600)));
    }
}
