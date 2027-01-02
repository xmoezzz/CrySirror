// SPDX-License-Identifier: MPL-2.0
//! Native dispatch numbers, clock tables and parameters for scene transitions.
use super::*;
use crate::Profile::{self, Marble64, Marble65};
use serde_json::Value;

// Marble65 00425f77: blend stride, blend delay and general delay (milliseconds).
fn speed(value: i32) -> (u32, u32, u32) {
    match value {
        1 => (32, 4, 1),
        2 => (32, 8, 2),
        3 => (32, 12, 3),
        4 => (16, 8, 5),
        5 => (16, 12, 8),
        6 => (8, 8, 12),
        7 => (8, 12, 16),
        9 => (4, 10, 30),
        10 => (4, 12, 40),
        11 => (2, 8, 60),
        12 => (2, 12, 70),
        13 => (1, 8, 80),
        14 => (1, 12, 100),
        15 => (1, 16, 120),
        16 => (1, 20, 140),
        _ => (4, 8, 20),
    }
}

pub(super) fn effect(
    profile: Profile,
    code: u8,
    system: &[i32],
    mask: Option<&str>,
) -> Result<(Value, u64)> {
    let (stride, delay, tick) = speed(system[16]);
    let time = |fixed, scaled| if profile == Marble64 { fixed } else { scaled };
    let blend = |start: u32, stride: u32, ms| {
        (
            json!({"kind":"blend","start":start,"stride":stride}),
            (256 - start) / stride + 1,
            ms,
        )
    };
    // Marble64 00425702 and Marble65 00426236. Keep cuts out of this table:
    // they must never create a retained scene or suspend the script.
    let (pattern, steps, ms) = match (profile, code) {
        (Marble65, 1) => blend(0, 16, 10),
        (Marble65, 2) => blend(0, 8, 15),
        (Marble65, 3) => blend(0, stride, delay),
        (Marble65, 5) => {
            let asset = mask.context("Marble65 effect 5 requires a wipeset image")?;
            (
                json!({"kind":"rule","asset":asset,"stride":stride}),
                512 / stride - 1,
                delay,
            )
        }
        (Marble64, 1 | 2) => (
            json!({"kind":"blinds","columns":code==1,"width":16,"stagger":false}),
            16,
            if code == 1 { 15 } else { 20 },
        ),
        (Marble64, 3) | (Marble65, 6) => (
            json!({"kind":"blinds","columns":true,"width":16,"stagger":true}),
            70,
            time(20, tick),
        ),
        (Marble64, 4) | (Marble65, 7) => {
            // The copy rects are centred, but the loop bound includes S020/S021.
            let extra = system[20].abs_diff(400).max(system[21].abs_diff(300));
            let steps = (495 + extra).div_ceil(10);
            (
                json!({"kind":"iris","start":5,"stride":10}),
                steps,
                time(20, tick),
            )
        }
        (Marble64, 5) | (Marble65, 8) => (
            json!({"kind":"shuffled_tiles","divisions":10,"window":16}),
            116,
            time(20, tick),
        ),
        (Marble64, 6) => (json!({"kind":"blend","start":48,"stride":16}), 13, 10),
        (Marble64, 7) | (Marble65, 9) => (
            json!({"kind":"comb","columns":false,"pairs":5}),
            60,
            time(15, tick / 2),
        ),
        (Marble64, 8) | (Marble65, 10) => (
            json!({"kind":"comb","columns":true,"pairs":5}),
            80,
            time(10, tick / 3),
        ),
        (Marble64, 9) => blend(0, 12, 40),
        (Marble64, 10) | (Marble65, 11) => (
            json!({"kind":"squares","half":32,"delay":1}),
            57,
            time(30, tick),
        ),
        (Marble64, 11) => (json!({"kind":"squares","half":16,"delay":0}), 59, 30),
        (Marble64, 12) | (Marble65, 13) => {
            (json!({"kind":"sweep","stride":8}), 135, time(20, tick))
        }
        (Marble64, 13) => blend(0, 2, 50),
        // Both native split tables begin 960 integers into a 1200-entry
        // shuffled segment list (00549b14/0054aa14, 0054b13c/0054c03c).
        (_, 14) => (
            json!({"kind":"split_rows","batch":24,"split_start":20,"order_tail":240}),
            50,
            time(20, tick),
        ),
        // 0042742b pumps messages without a timer. Use one nominal display
        // frame per pass on the older build. 00427d6f has a timed wait.
        (_, 15) => (
            json!({"kind":"channel_sweep","stride":8,"increment":16}),
            99,
            time(16, tick),
        ),
        (_, 16) => (
            json!({"kind":"diagonal","width":20,"batch":2}),
            47,
            time(30, tick),
        ),
        (_, 17) => {
            let levels = match system[16] {
                n @ 1..=128 => n as u32,
                _ => 16,
            };
            (
                json!({"kind":"fields","levels":levels}),
                4 * levels,
                time(50, tick * 2),
            )
        }
        (_, 18) => (
            json!({"kind":"split_slide","stride":32}),
            12,
            time(40, tick * 2),
        ),
        (_, 19) => (json!({"kind":"push","stride":20}), 40, time(15, tick)),
        (Marble64, 20) | (Marble65, 12) => (json!({"kind":"mosaic"}), 20, time(80, tick * 3)),
        (Marble64, 21) | (Marble65, 20) => {
            (json!({"kind":"zoom_blend","stride":8}), 31, time(15, tick))
        }
        (Marble64, 22) | (Marble65, 21) => (
            json!({"kind":"drift_blend","stride":8,"offset":-256}),
            31,
            time(15, tick),
        ),
        // Both builds use 245 for this incoming offset (004283b3 / 00428b99).
        (Marble64, 23) | (Marble65, 22) => (
            json!({"kind":"drift_blend","stride":8,"offset":245}),
            31,
            time(15, tick),
        ),
        (Marble64, 24) => (json!({"kind":"star","stride":5,"growth":3}), 131, 40),
        _ => bail!("invalid Marble transition {profile:?}/{code}"),
    };
    let duration = u64::from(steps) * u64::from(ms);
    ensure!(
        steps <= 16384 && duration <= 600_000,
        "Marble transition duration out of range"
    );
    Ok((
        json!({"kind":"raster_sequence","steps":steps,"pattern":pattern}),
        duration,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_scene::layer::{RASTER_SEQUENCE_TRANSITION_CODE, TransitionSpec};

    #[test]
    fn both_tables_submit_valid_timed_raster_operations() {
        let mut sys = [0; 22];
        sys[16] = 8;
        sys[20] = 400;
        sys[21] = 300;
        for (profile, patterns, times) in [
            (
                Marble64,
                "blinds blinds blinds iris shuffled_tiles blend comb comb blend squares squares sweep blend split_rows channel_sweep diagonal fields split_slide push mosaic zoom_blend drift_blend drift_blend star",
                vec![
                    240, 320, 1400, 1000, 2320, 130, 900, 800, 880, 1710, 1770, 2700, 6450, 1000,
                    1584, 1410, 1600, 480, 600, 1600, 465, 465, 465, 5240,
                ],
            ),
            (
                Marble65,
                "blend blend blend cut rule blinds iris shuffled_tiles comb comb squares mosaic sweep split_rows channel_sweep diagonal fields split_slide push zoom_blend drift_blend drift_blend",
                vec![
                    170, 495, 520, 0, 1016, 1400, 1000, 2320, 600, 480, 1140, 1200, 2700, 1000,
                    1980, 940, 1280, 480, 800, 620, 620, 620,
                ],
            ),
        ] {
            assert_eq!(patterns.split_whitespace().count(), times.len());
            for (idx, (name, ms)) in patterns.split_whitespace().zip(times).enumerate() {
                let code = (idx + 1) as u8;
                let decoded = transition(profile, &code.to_string()).unwrap();
                if name == "cut" {
                    assert!(decoded.is_none());
                    continue;
                }
                assert_eq!(decoded, Some(code));
                let (fx, duration) = effect(profile, code, &sys, Some("gra/rule")).unwrap();
                assert_eq!(fx["pattern"]["kind"], name, "{profile:?} {code}");
                assert_eq!(duration, ms, "{profile:?} {code}");
                let spec: TransitionSpec =
                    serde_json::from_value(json!({"effect":fx,"duration_ms":duration})).unwrap();
                spec.validate().unwrap();
                let (id, _, mask) = spec.resolve();
                assert_eq!(id, RASTER_SEQUENCE_TRANSITION_CODE);
                assert_eq!(mask.as_deref(), (name == "rule").then_some("gra/rule"));
            }
        }
    }

    #[test]
    fn variable_rates_and_field_count_limits() {
        let mut sys = [0; 22];
        for (value, fade, rule, columns, levels) in [
            (1, 36, 60, 0, 1),
            (6, 264, 504, 320, 6),
            (16, 5140, 10220, 3680, 16),
            (0, 520, 1016, 480, 16),
            (128, 520, 1016, 480, 128),
            (129, 520, 1016, 480, 16),
        ] {
            sys[16] = value;
            let run = |code| effect(Marble65, code, &sys, Some("gra/rule")).unwrap();
            assert_eq!(run(3).1, fade);
            assert_eq!(run(5).1, rule);
            assert_eq!(run(10).1, columns);
            assert_eq!(run(17).0["pattern"]["levels"], levels);
        }
        assert!(effect(Marble65, 5, &sys, None).is_err());
        assert!(effect(Marble65, 4, &sys, None).is_err());
    }
}
