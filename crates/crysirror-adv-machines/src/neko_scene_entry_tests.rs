// SPDX-License-Identifier: MPL-2.0
use super::*;

fn run(s: &mut State, profile: i32, op: u32, args: &[i32], path: &str) -> Result<Output> {
    let mut record = crate::tests::node(7, 420, op, b"");
    for (field, value) in record[16..144].chunks_exact_mut(4).zip(args) {
        field.copy_from_slice(&value.to_le_bytes());
    }
    record.truncate(216);
    record.extend_from_slice(&(path.len() as u32).to_le_bytes());
    record.extend_from_slice(path.as_bytes());
    record.resize(record.len() + 31 * 4, 0);
    let mut p = Script::new([NEKO_HEADER, &1u32.to_le_bytes(), &record].concat())?;
    p.weather_base = Some(profile);
    p.fps = Script::fps_setting(b"FPS 30\n");
    s.pc = 7;
    s.neko.canvas = [1280, 720];
    let result = p.step(s)?;
    if let Output::Picture(id, ref name) = result {
        s.scene.pictures.insert(id, name.clone());
        let sp = s.scene.sprites.get_mut(&id).unwrap();
        sp.size = Some([128, 101]);
        s.neko.sized(id, sp)?;
    }
    Ok(result)
}

fn draw(s: &State) -> Layers {
    let mut layers = s.scene.layers(s.neko.canvas);
    s.neko.draw_media(&s.scene, &mut layers, s.neko.canvas);
    s.neko.decorate(&s.scene, &mut layers, s.neko.canvas);
    layers
}

#[test]
fn diff_fade_preserves_pose_brightness_and_outgoing_image() -> Result<()> {
    let mut s = State::default();
    run(&mut s, 111, 92, &[0, 42, 20, 5], "old.bmp")?;
    let shown = draw(&s);
    s.scene
        .sprites
        .get_mut(&5)
        .unwrap()
        .animate([42, 20, 1000, 1000, 0], 90)?;
    s.scene.animate(45);
    run(&mut s, 111, 23, &[0, 0, 0, 5, 0, 1, 100], "new.bmp")?;
    let mut old = shown.clone();
    s.neko
        .actions
        .apply_active(&s.scene, &mut old, s.neko.canvas);
    assert_eq!(old[&100007]["paint"]["asset"], "old.bmp");
    assert_eq!(draw(&s)[&100007]["paint"]["tint"][3], 0);
    s.neko.advance(&mut s.scene, 1);
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko)?)?;
    assert!(s.neko.scene_valid());
    assert_eq!(draw(&s)[&100007]["paint"]["tint"][3], 42);
    assert_eq!(draw(&s)[&100007]["rect"], json!([42, 20, 128, 101]));
    assert!(!s.neko.actions.waiting());
    s.neko.advance(&mut s.scene, 90);
    assert_eq!(draw(&s)[&100007]["paint"]["tint"][3], 85);
    s.neko.advance(&mut s.scene, 10);
    assert_eq!(draw(&s)[&100007]["paint"]["tint"][3], 128);
    run(&mut s, 111, 23, &[0, 0, 0, 5, 1, 99, -1], "instant.bmp")?;
    s.neko
        .actions
        .apply_active(&s.scene, &mut old, s.neko.canvas);
    assert_eq!(old[&100007]["paint"]["asset"], "instant.bmp");
    assert_eq!(old[&100007]["paint"]["tint"][3], 128);
    Ok(())
}

#[test]
fn interpolated_sheet_seeds_one_tick_then_blends_with_versioned_weights() -> Result<()> {
    for (profile, under) in [(101, 170), (111, 255)] {
        let mut s = State::default();
        run(
            &mut s,
            profile,
            16,
            &[0, 10, 20, 7, 1, 0, 0, 3, -3, 1],
            "sheet.bmp",
        )?;
        let key = 100009;
        let uv = |i: i32| json!([i as f32 * 42. / 128., 0., (i + 1) as f32 * 42. / 128., 1.]);
        assert_eq!(draw(&s)[&key]["uv"], uv(2));
        s.neko.advance(&mut s.scene, 17);
        assert_eq!(draw(&s)[&key]["uv"], uv(0));
        s.neko.advance(&mut s.scene, 17);
        let layer = draw(&s).remove(&key).unwrap();
        assert!(layer.get("uv").is_none());
        assert_eq!(layer["paint"]["size"], json!([42, 101]));
        let frames = &layer["paint"]["layers"];
        assert_eq!(frames[0]["paint"]["kind"], "group");
        assert_eq!(frames[1]["parent"], 0);
        assert_eq!(frames[2]["parent"], 0);
        assert_eq!(frames[1]["uv"], uv(0));
        assert_eq!(frames[2]["uv"], uv(1));
        assert_eq!(frames[1]["paint"]["tint"][3], under);
        assert_eq!(frames[2]["paint"]["tint"][3], 85);
        let mut outgoing = Layers::new();
        s.neko
            .actions
            .apply_active(&s.scene, &mut outgoing, s.neko.canvas);
        assert_eq!(outgoing[&key], layer);
        s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko)?)?;
        assert!(s.neko.scene_valid());
        assert_eq!(draw(&s)[&key], layer);
        s.neko.advance(&mut s.scene, 17);
        assert_eq!(
            draw(&s)[&key]["paint"]["layers"][2]["paint"]["tint"][3],
            170
        );
        s.neko.advance(&mut s.scene, 17);
        assert_eq!(draw(&s)[&key]["uv"], uv(1));
        assert_eq!(outgoing[&key], layer);
    }
    Ok(())
}

#[test]
fn signed_sheet_hold_zero_and_fast_step() -> Result<()> {
    for profile in [101, 111] {
        for (stride, blend, expected) in [
            (-3, 0, [0, 1, 1, 1, 2]),
            (0, 1, [2, 0, 1, 2, 0]),
            (1, 1, [2, 0, 1, 2, 0]),
            (2, 1, [0, 2, 1, 0, 2]),
        ] {
            let mut s = State::default();
            run(
                &mut s,
                profile,
                16,
                &[0, 0, 0, 5, 0, 0, 0, 3, stride, blend],
                "sheet.bmp",
            )?;
            for i in expected {
                assert_eq!(draw(&s)[&100007]["uv"][0], json!(i as f32 * 42. / 128.));
                s.neko.advance(&mut s.scene, 16);
            }
        }
    }
    Ok(())
}

#[test]
fn active_sheet_uses_scene_ticks_for_both_profiles() -> Result<()> {
    for profile in [101, 111] {
        let mut s = State::default();
        run(
            &mut s,
            profile,
            16,
            &[0, 10, 20, 7, 1, 1, 200, 2, 1],
            "sheet.bmp",
        )?;
        let key = 100009;
        let mut old = Layers::new();
        s.neko
            .actions
            .apply_active(&s.scene, &mut old, s.neko.canvas);
        assert_eq!(old[&key]["paint"]["tint"][3], 0);
        s.neko.release_active();
        assert!(!s.neko.actions.has_active());
        for _ in 0..3 {
            s.neko.advance(&mut s.scene, 17);
        }
        assert_eq!(s.scene.sprites[&7].crop, Some([64, 0, 64, 101]));
        assert_eq!(draw(&s)[&key]["paint"]["tint"][3], 127);
        run(
            &mut s,
            profile,
            16,
            &[0, 0, 0, 7, 1, 1, 1, 2, 1],
            "short.bmp",
        )?;
        assert_eq!(draw(&s)[&key]["paint"]["tint"][3], 0);
        s.neko.advance(&mut s.scene, 1);
        assert_eq!(draw(&s)[&key]["paint"]["tint"][3], 255);
    }
    Ok(())
}

#[test]
fn move_activates_target_only_and_invalid_effect_does_not_destroy_it() -> Result<()> {
    let mut s = State::default();
    run(&mut s, 111, 92, &[0, 1, 2, 1], "one.bmp")?;
    run(&mut s, 111, 92, &[0, 3, 4, 2], "two.bmp")?;
    let mut shown = draw(&s);
    assert!(run(&mut s, 111, 120, &[1, 2, 0, 0, 1, 44, 90], "").is_err());
    assert_eq!(draw(&s), shown);
    run(&mut s, 111, 120, &[1, 2, 0, 0, 2], "")?;
    assert_eq!(draw(&s), shown);
    run(&mut s, 111, 120, &[1, 2, 0, 0, 1, 1, 200], "")?;
    for _ in 0..3 {
        s.neko.advance(&mut s.scene, 17);
    }
    s.neko
        .actions
        .apply_active(&s.scene, &mut shown, s.neko.canvas);
    assert!(!shown.contains_key(&100003));
    assert_eq!(shown[&100004]["paint"]["asset"], "one.bmp");
    assert_eq!(shown[&100004]["paint"]["tint"][3], 127);
    run(&mut s, 111, 120, &[7, 2, 0, 0, 1, 1, 200], "")?;
    assert!(s.scene.pictures.is_empty());
    s.neko
        .actions
        .apply_active(&s.scene, &mut shown, s.neko.canvas);
    assert!(shown.is_empty());
    Ok(())
}

#[test]
fn sprite2_color_modes_are_independent_of_queue_selection() -> Result<()> {
    for (mode, blend) in [(1, "add"), (2, "subtract")] {
        let mut s = State::default();
        run(&mut s, 111, 92, &[0, 1, 2, 4, mode], "color.bmp")?;
        assert!(!s.neko.actions.has_active());
        run(&mut s, 111, 120, &[4, 1], "")?;
        let layer = draw(&s).remove(&100003).unwrap();
        assert_eq!(layer["blend"], blend);
        assert_eq!(layer["filter"]["program"]["glsl"], SQUARE);
        run(&mut s, 111, 92, &[0, 1, 2, 1], "plain.bmp")?;
        assert!(draw(&s)[&100003]["filter"].is_null());
    }
    Ok(())
}

#[test]
fn portrait_focus_is_half_size_rgba_and_survives_staging() -> Result<()> {
    let mut s = State::default();
    let key = 165542;
    run(&mut s, 111, 130, &[30, -100, 4, 1], "a.bmp")?;
    assert_eq!(draw(&s)[&key]["paint"]["asset"], "a.bmp");
    let mut change = [0; 21];
    change[2] = 4;
    change[19] = 16;
    change[20] = 1;
    run(&mut s, 111, 133, &change, "")?;
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko)?)?;
    assert!(s.neko.scene_valid());
    let layer = draw(&s).remove(&key).unwrap();
    assert_eq!(layer["rect"], json!([0, 340, 128, 101]));
    let spec: crysirror_scene::LayerSpec = serde_json::from_value(layer.clone())?;
    spec.paint.validate()?;
    let y = &layer["paint"]["layers"][0];
    let x = &y["paint"]["layers"][0];
    assert_eq!(layer["paint"]["size"], json!([64, 50]));
    assert_eq!(x["paint"]["layers"][0]["paint"]["asset"], "a.bmp");
    for (pass, params) in [(x, [1. / 64., 0., 3., 9.]), (y, [0., 1. / 50., 3., 9.])] {
        assert_eq!(
            pass["filter"]["program"]["params"],
            json!(params.map(f32::to_bits))
        );
    }
    run(&mut s, 111, 130, &[30, -90, 4, 0, 1, 200], "b.bmp")?;
    assert_eq!(draw(&s)[&key], layer);
    run(&mut s, 111, 132, &[0], "")?;
    assert_eq!(draw(&s)[&key]["paint"]["tint"][3], 0);
    for _ in 0..3 {
        s.neko.advance(&mut s.scene, 16);
    }
    assert_eq!(draw(&s)[&key]["paint"]["tint"][3], 127);
    change[19] = 300;
    run(&mut s, 111, 133, &change, "")?;
    assert_eq!(
        draw(&s)[&key]["paint"]["layers"][0]["filter"]["program"]["params"][3],
        143f32.to_bits()
    );
    change[19] = -1;
    run(&mut s, 111, 133, &change, "")?;
    assert_eq!(draw(&s)[&key]["paint"]["asset"], "b.bmp");
    Ok(())
}

#[test]
fn renaming_a_staged_only_sprite_does_not_promote_it_to_outgoing() -> Result<()> {
    let mut s = State::default();
    run(&mut s, 111, 92, &[0, 1, 2, 7], "staged.bmp")?;
    run(&mut s, 111, 120, &[7, 8], "")?;
    run(&mut s, 111, 120, &[8, 9], "")?;
    let mut outgoing = Layers::new();
    s.neko
        .actions
        .apply_active(&s.scene, &mut outgoing, s.neko.canvas);
    assert!(outgoing.is_empty());
    assert_eq!(draw(&s)[&100011]["paint"]["asset"], "staged.bmp");
    Ok(())
}

fn mapped(layer: &serde_json::Value, at: [f32; 2]) -> Result<[f32; 2]> {
    let spec: crysirror_scene::LayerSpec = serde_json::from_value(layer.clone())?;
    spec.transform.validate()?;
    Ok(crysirror_scene::layer::local_to_parent(&spec, at))
}

fn close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 0.002, "{actual} vs {expected}");
}

fn sheet_entry(profile: i32, selector: i32, tick: u32) -> Result<serde_json::Value> {
    let mut s = State::default();
    run(
        &mut s,
        profile,
        16,
        &[0, 0, 0, 7, 1, selector, 400, 2, 1],
        "atlas.bmp",
    )?;
    for _ in 0..tick {
        s.neko.advance(&mut s.scene, 17);
    }
    let layer = draw(&s).remove(&100009).unwrap();
    // Reconstruct the native ID/profile, cell dimensions, and phase.
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko)?)?;
    assert!(s.neko.scene_valid());
    assert_eq!(draw(&s)[&100009], layer);
    let expected = if selector & 1 != 0 {
        255 * (256 * tick / 12) / 256
    } else {
        255
    };
    assert_eq!(layer["paint"]["tint"][3], expected);
    for _ in tick..12 {
        s.neko.advance(&mut s.scene, 17);
    }
    let end = draw(&s).remove(&100009).unwrap();
    assert!(end["transform"].is_null());
    assert_eq!(end["paint"]["tint"][3], 255);
    Ok(layer)
}

#[test]
fn centered_zoom_and_opposite_axis_pulses_restore_in_both_factories() -> Result<()> {
    for profile in [101, 111] {
        for (base, tick, x, y) in [
            (2, 6, 0.5, 0.5),
            (4, 6, 1.5, 1.5),
            (6, 0, 1.7, 1.7),
            (8, 0, 0.3, 0.3),
            (10, 3, 1.6, 0.4),
            (12, 3, 0.4, 1.6),
            (14, 6, 1.70710, 0.29290),
            (16, 6, 0.29290, 1.70710),
        ] {
            for selector in [base, base + 1] {
                let layer = sheet_entry(profile, selector, tick)?;
                let first = mapped(&layer, [0., 0.])?;
                close(first[0], 32. * (1. - x));
                close(first[1], 50.5 * (1. - y));
                let center = mapped(&layer, [32., 50.5])?;
                close(center[0], 32.);
                close(center[1], 50.5);
            }
        }
        let zero = sheet_entry(profile, 2, 0)?;
        let spec: crysirror_scene::LayerSpec = serde_json::from_value(zero)?;
        assert!(spec.transform.collapsed());
        spec.transform.validate()?;
    }
    Ok(())
}

#[test]
fn edge_zoom_anchors_and_horizontal_insertion_are_versioned() -> Result<()> {
    for (mode, anchor) in [
        (18, [32., 0.]),
        (20, [32., 101.]),
        (22, [0., 50.5]),
        (24, [64., 50.5]),
    ] {
        for profile in [101, 111] {
            if profile == 101 && mode >= 22 {
                continue;
            }
            for selector in [mode, mode + 1] {
                let layer = sheet_entry(profile, selector, 6)?;
                let edge = mapped(&layer, anchor)?;
                close(edge[0], anchor[0]);
                close(edge[1], anchor[1]);
                let lo = mapped(&layer, [0., 0.])?;
                let hi = mapped(&layer, [64., 101.])?;
                close(hi[0] - lo[0], if mode >= 22 { 64. * 0.70710 } else { 64. });
                close(
                    hi[1] - lo[1],
                    if mode >= 22 { 101. } else { 101. * 0.70710 },
                );
            }
        }
    }
    Ok(())
}

#[test]
fn moving_images_use_signed_half_height_and_separate_opacity_clock() -> Result<()> {
    for (profile, base) in [(101, 22), (111, 26)] {
        for (i, tick, dy) in [
            (0, 6, -50.),
            (2, 6, 50.),
            (4, 3, -50.),
            (6, 3, 50.),
            (8, 6, 35.),
            (10, 6, -36.),
        ] {
            for selector in [base + i, base + i + 1] {
                let layer = sheet_entry(profile, selector, tick)?;
                assert_eq!(mapped(&layer, [0., 0.])?, [0., dy]);
                assert_eq!(mapped(&layer, [64., 101.])?, [64., 101. + dy]);
            }
        }
        let second_half = sheet_entry(profile, base + 4, 9)?;
        assert_eq!(mapped(&second_half, [0., 0.])?, [0., 50.]);
    }
    Ok(())
}

#[test]
fn rotate_fade_two_keeps_unit_size_only_in_later_edition() -> Result<()> {
    for (profile, base) in [(101, 34), (111, 38)] {
        for i in 0..4 {
            let layer = sheet_entry(profile, base + i, 6)?;
            let center = mapped(&layer, [32., 50.5])?;
            close(center[0], 32.);
            close(center[1], 50.5);
            let edge = mapped(&layer, [64., 50.5])?;
            let scale = if i < 2 {
                0.5
            } else if i == 3 && profile == 111 {
                1.
            } else {
                1.5
            };
            // Step 512 -> phase 64 -> turn 724 -> wrapped phase 212.
            close(edge[0] - 32., -0.85773 * 32. * scale);
            close(edge[1] - 50.5, 0.51410 * 32. * scale);
        }
    }
    assert!(sheet_entry(101, 38, 3).is_err());
    assert!(sheet_entry(111, 44, 3).is_err());
    Ok(())
}

#[test]
fn zoom_preserves_underlying_pose_through_diff_change_and_portrait_stage() -> Result<()> {
    let mut s = State::default();
    run(&mut s, 111, 92, &[0, 10, 12, 1], "a.bmp")?;
    run(&mut s, 111, 23, &[0, 0, 0, 1, 0, 2, 200], "b.bmp")?;
    for _ in 0..3 {
        s.neko.advance(&mut s.scene, 17);
    }
    assert_eq!(mapped(&draw(&s)[&100003], [0., 0.])?, [42., 37.25]);
    run(&mut s, 111, 120, &[1, 2, 0, 0, 1, 26, 200], "")?;
    for _ in 0..3 {
        s.neko.advance(&mut s.scene, 17);
    }
    assert_eq!(mapped(&draw(&s)[&100004], [0., 0.])?, [10., -38.]);
    assert_eq!(s.scene.sprites[&2].pose[..2], [10, 12]);
    run(&mut s, 111, 130, &[30, -440, 4, 0, 3, 200], "face.bmp")?;
    run(&mut s, 111, 132, &[0], "")?;
    for _ in 0..3 {
        s.neko.advance(&mut s.scene, 17);
    }
    let prior = draw(&s).remove(&165542).unwrap();
    assert_eq!(mapped(&prior, [0., 0.])?, [32., 25.25]);
    assert_eq!(prior["paint"]["tint"][3], 127);
    run(&mut s, 111, 130, &[30, -440, 4, 0], "next.bmp")?;
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko)?)?;
    assert_eq!(draw(&s)[&165542], prior);
    run(&mut s, 111, 132, &[0], "")?;
    assert!(draw(&s)[&165542]["transform"].is_null());
    Ok(())
}

#[path = "neko_scene_entry_noise_tests.rs"]
mod displacement;

#[test]
fn signed_durations_use_the_derived_image_timer_in_both_editions() -> Result<()> {
    for (profile, selector) in [(101, 1), (101, 23), (101, 37), (111, 27), (111, 41)] {
        let mut positive = State::default();
        let mut negative = State::default();
        for (state, ms) in [(&mut positive, 200), (&mut negative, -200)] {
            run(
                state,
                profile,
                16,
                &[0, 0, 0, 7, 1, selector, ms, 1, 1],
                "sprite.bmp",
            )?;
        }
        for frame in 0..=6 {
            let layer = draw(&negative).remove(&100009).unwrap();
            assert_eq!(layer, draw(&positive)[&100009]);
            assert_eq!(layer["paint"]["tint"][3], 255 * (frame * 256 / 6) / 256);
            positive.neko.advance(&mut positive.scene, 17);
            negative.neko.advance(&mut negative.scene, 17);
        }
    }
    Ok(())
}
