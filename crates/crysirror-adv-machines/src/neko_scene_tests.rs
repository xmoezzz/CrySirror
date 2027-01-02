// SPDX-License-Identifier: MPL-2.0
use super::*;
use serde_json::json;

fn run(s: &mut State, op: u32, args: &[i32], data: &[u8]) -> Result<Output> {
    run_profile(s, op, args, data, 111)
}

fn run_profile(s: &mut State, op: u32, args: &[i32], data: &[u8], profile: i32) -> Result<Output> {
    let mut record = crate::tests::node(7, 420, op, b"");
    for (arg, field) in args.iter().zip(record[16..144].chunks_exact_mut(4)) {
        field.copy_from_slice(&arg.to_le_bytes());
    }
    for (i, field) in record[148..212].chunks_exact_mut(4).enumerate() {
        field.copy_from_slice(&(7000 + i as u32 * 3).to_le_bytes());
    }
    record.truncate(216);
    record.extend_from_slice(&(data.len() as u32).to_le_bytes());
    record.extend_from_slice(data);
    record.resize(record.len() + 31 * 4, 0);
    let mut script = Script::new([NEKO_HEADER, &1u32.to_le_bytes(), &record].concat())?;
    script.weather_base = Some(profile);
    script.macros = flow::Macros::parse(b"#p Senario\nFirst 5002\nLast 9999\n##\n")?;
    s.pc = 7;
    script.step(s)
}

#[test]
fn transition_selector_retains_the_axis_and_duration_in_both_profiles() -> Result<()> {
    for profile in [101, 111] {
        let mut s = State::default();
        assert!(matches!(
            run_profile(&mut s, 9, &[2, 123], b"split.bmp", profile)?,
            Output::Wipe(path, 123) if path == "split.bmp"
        ));
        assert!(run_profile(&mut s, 9, &[2, -1], b"split.bmp", profile).is_err());
        assert!(matches!(
            run_profile(&mut s, 9, &[2, 0], b"", profile)?,
            Output::Continue
        ));
        for k in (3..=55).chain([1]) {
            assert!(
                matches!(run_profile(&mut s,9,&[k,123],b"",profile)?,Output::Transition(found,123) if found==k)
            );
            assert!(run_profile(&mut s, 9, &[k, -1], b"", profile).is_err());
        }
        assert!(run_profile(&mut s, 9, &[99, 123], b"", profile).is_err());
    }
    Ok(())
}

#[test]
fn background_is_an_addressable_sprite_and_clear_preserves_the_numbered_slot() -> Result<()> {
    for profile in [101, 111] {
        let mut s = State::default();
        s.neko.canvas = [800, 600];
        assert!(matches!(
            run_profile(&mut s, 10, &[], b"bg.bmp", profile)?,
            Output::Picture(100, _)
        ));
        s.scene.pictures.insert(100, "bg.bmp".into());
        s.scene.sprites.get_mut(&100).unwrap().size = Some([600, 400]);
        let mut params = [0; 20];
        params[..4].copy_from_slice(&[2, 15, -10, 100]);
        params[16] = 1;
        run_profile(&mut s, 18, &params, b"", profile)?;
        let expected = if profile == 101 {
            [-55, 190, 600, 400]
        } else {
            [15, -10, 600, 400]
        };
        assert_eq!(s.scene.layers([800, 600])[&100102]["rect"], json!(expected));
        image(&mut s, 15, &[0, 0, 0, 101], [80, 80]);
        run_profile(&mut s, 12, &[266, 42, -1], b"", profile)?;
        assert_eq!(s.scene.pictures.contains_key(&101), profile == 101);
        assert!(!s.scene.pictures.contains_key(&100));
        params[0] = 0;
        run_profile(&mut s, 18, &params, b"", profile)?;
        let mut s: State = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        assert!(s.scene.valid());
        let layers = s.scene.layers([800, 600]);
        assert_eq!(
            layers[&100102]["paint"],
            json!({"kind":"solid","color":[10,42,255,255]})
        );
        assert_eq!(layers[&100102]["rect"], json!([15, -10, 800, 600]));
        s.scene.transition(1, 100, &layers);
        assert!(s.scene.valid());
        let id = match run_profile(&mut s, 11, &[], b"cg.bmp", profile)? {
            Output::Picture(100, name) if profile == 101 && name == "cg.bmp" => 100,
            Output::NekoCg(name, Some(retry))
                if profile == 111 && name == "cg.bmp" && retry == "cg2.bmp" =>
            {
                102
            }
            _ => panic!("wrong CG lookup"),
        };
        assert!(s.scene.sprites[&id].solid.is_none());
    }
    Ok(())
}

#[test]
fn cg_retry_counts_cp932_bytes_and_does_not_affect_regular_sprites() -> Result<()> {
    let mut s = State::default();
    let path = b"\x82\xa0/test.bmp";
    assert!(
        matches!(run(&mut s,11,&[],path)?, Output::NekoCg(name,Some(alt))
        if name=="あ/test.bmp" && alt=="あ2/test.bmp")
    );
    assert!(matches!(run(&mut s, 11, &[], b"")?, Output::Continue));
    assert!(!s.scene.sprites.contains_key(&102));
    assert!(
        matches!(run(&mut s,15,&[0,0,0,102],path)?, Output::Picture(102,name) if name=="あ/test.bmp")
    );
    Ok(())
}

#[test]
fn balloon_boundary_and_replay_edge_do_not_add_dialogue() {
    let mut s = State::default();
    s.scene.speaker = "keep".into();
    assert!(matches!(run(&mut s, 6, &[], b""), Ok(Output::Frame)));
    assert_eq!(s.pc, 420);
    assert_eq!(s.lines, 0);
    assert_eq!(s.scene.speaker, "keep");
    run(&mut s, 60, &[], b"").unwrap();
    assert_eq!(s.pc, 420);
    s.neko.play_view = true;
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    run(&mut s, 60, &[], b"").unwrap();
    assert_eq!(s.pc, 7000);
}

#[test]
fn root_junction_indexes_all_sixteen_edges_from_the_raw_scenario_bank() {
    let mut s = State::default();
    for (index, raw) in [(0, 0), (1, 4997)] {
        for i in -1..=16 {
            s.neko.flow = true;
            run(&mut s, 6, &[1, -1, index, 0, 2, i], b"").unwrap();
            s.neko.flow = false;
            let step = run(&mut s, 61, &[raw], b"");
            if (0..16).contains(&i) {
                step.unwrap();
                assert_eq!(s.pc, 7000 + i as u32 * 3);
            } else {
                assert!(step.is_err());
            }
        }
    }
    for invalid in [-1, 4998, i32::MAX] {
        assert!(run(&mut s, 61, &[invalid], b"").is_err());
    }
}

fn image(s: &mut State, op: u32, args: &[i32], size: [i32; 2]) -> i32 {
    let Output::Picture(slot, name) = run(s, op, args, b"sample.bmp").unwrap() else {
        panic!("image expected")
    };
    s.scene.pictures.insert(slot, name);
    let sprite = s.scene.sprites.get_mut(&slot).unwrap();
    sprite.size = Some(size);
    s.neko.sized(slot, sprite).unwrap();
    slot
}

#[test]
fn load_sprite2_uses_bottom_alignment_and_change_sprite_moves_live_state() {
    let mut s = State::default();
    for (mode, x, y) in [(0, 10, -8), (1, 610, 562), (2, 354, 562), (3, 866, 562)] {
        image(&mut s, 92, &[mode, 10, -8, 22, 0], [80, 150]);
        assert_eq!(
            s.scene.layers([1280, 720])[&100024]["rect"],
            json!([x, y, 80, 150])
        );
    }
    image(&mut s, 92, &[0, 1, 2, 33, 0], [30, 40]);
    s.scene
        .sprites
        .get_mut(&22)
        .unwrap()
        .animate([900, 560, 1000, 1000, 100], 200)
        .unwrap();
    run(&mut s, 120, &[22, 33], b"").unwrap();
    s.scene.animate(100);
    assert_eq!(s.scene.sprites[&33].pose, [883, 561, 1000, 1000, 178]);
    assert!(!s.scene.pictures.contains_key(&22));
    run(&mut s, 120, &[33, 33], b"").unwrap();
    assert!(s.scene.pictures.is_empty() && s.scene.sprites.is_empty());
    assert!(run(&mut s, 92, &[4, 0, 0, 2], b"x").is_err());
}

#[test]
fn frame_rekeys_a_running_sprite_once_and_preserves_the_animation_clock() -> Result<()> {
    let mut s = State::default();
    image(&mut s, 92, &[0, 10, 12, 4], [80, 150]);
    image(&mut s, 92, &[0, 100, 8, 7], [21, 17]);
    s.scene.pictures.insert(7, "overwritten.bmp".into());
    run(&mut s, 19, &[7], b"change_sprite,9,1,none,none")?;
    run(
        &mut s,
        19,
        &[4],
        b"relative_pos_x,12,0,3,linear\nchange_sprite,7,1,none,none",
    )?;
    s.neko.advance(&mut s.scene, 16);
    assert_eq!(s.scene.sprites[&4].pose[0], 10);
    assert_eq!(s.scene.pictures[&7], "overwritten.bmp");
    s.neko.advance(&mut s.scene, 16);
    assert!(!s.scene.sprites.contains_key(&4));
    assert!(!s.scene.sprites.contains_key(&9));
    assert_eq!(s.scene.sprites[&7].pose[0], 14);
    assert_eq!(s.scene.pictures[&7], "sample.bmp");
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko)?)?;
    for x in [18, 22] {
        s.neko.advance(&mut s.scene, 16);
        let layers = s.scene.layers([1280, 720]);
        assert_eq!(layers[&100009]["rect"], json!([x, 12, 80, 150]));
    }
    assert!(run_profile(&mut s, 19, &[7], b"change_sprite,8,0,none,none", 101).is_err());
    Ok(())
}

#[test]
fn bust_generated_change_sprite_obeys_its_start_and_stays_in_its_bank() -> Result<()> {
    let mut s = State::default();
    s.neko.canvas = [1280, 720];
    let id = image(&mut s, 130, &[50, -200, 4], [64, 100]);
    image(&mut s, 92, &[0, 2, 3, 5], [82, 92]);
    let mut a = [0; 32];
    a[2] = 4;
    a[20] = 1;
    a[21] = 5;
    a[24] = 1;
    a[28] = 1;
    run(&mut s, 136, &a, b"")?;
    s.neko.advance(&mut s.scene, 16);
    assert!(s.scene.sprites.contains_key(&id));
    s.neko.advance(&mut s.scene, 16);
    assert!(!s.scene.sprites.contains_key(&id));
    assert_eq!(s.scene.sprites[&(id + 1)].size, Some([64, 100]));
    assert_eq!(s.scene.sprites[&5].size, Some([82, 92]));
    Ok(())
}

#[test]
fn frame_random_rows_use_two_inclusive_ticks_and_resume_the_crt_sequence() -> Result<()> {
    let mut s = State::default();
    image(&mut s, 92, &[0, 10, 81, 4], [80, 150]);
    run(&mut s, 19, &[4], b"random_x,1,40,50\nrelative_random_y,1,5")?;
    s.neko.advance(&mut s.scene, 16);
    assert_eq!(&s.scene.sprites[&4].pose[..2], &[10, 81]);
    // CRT outputs 41, 18467, 6334 and 26500. Both relative handlers
    // use the parser's X endpoint, even when applying to Y.
    s.neko.advance(&mut s.scene, 16);
    assert_eq!(&s.scene.sprites[&4].pose[..2], &[41, 12]);
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko)?)?;
    for _ in 0..2 {
        s.neko.advance(&mut s.scene, 16);
        assert_eq!(&s.scene.sprites[&4].pose[..2], &[44, 5]);
    }
    assert!(run(&mut s, 19, &[4], b"random_y,0,2,2").is_err());
    assert!(run_profile(&mut s, 19, &[4], b"random_x,0,2,3", 101).is_err());
    run(&mut s, 19, &[4], b"relative_random_x,0,1\nrandom_y,0,61,62")?;
    s.neko.advance(&mut s.scene, 16);
    assert_eq!(&s.scene.sprites[&4].pose[..2], &[44, 61]);
    Ok(())
}

#[test]
fn scroll_color_blend_follows_every_tile_after_save_and_rekey() {
    for (op, selector, blend) in [(90, 1, "add"), (91, 2, "subtract")] {
        let mut s = State::default();
        image(&mut s, op, &[2, 88, 6, 3000, selector], [8, 12]);
        run(&mut s, 120, &[2, 6], b"").unwrap();
        s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
        s.neko.advance(&mut s.scene, 16);
        let mut layers = s.scene.layers([1280, 720]);
        s.neko.decorate(&s.scene, &mut layers, [1280, 720]);
        assert_eq!(layers.len(), 4);
        for tile in layers.values() {
            assert_eq!(tile["blend"], blend);
            assert_eq!(tile["paint"]["tint"][3], 255);
            assert!(
                tile["filter"]["program"]["glsl"]
                    .as_str()
                    .unwrap()
                    .contains("c*c")
            );
        }
        image(&mut s, op, &[6, 0, 0, 0], [8, 12]);
        let mut layers = s.scene.layers([1280, 720]);
        s.neko.decorate(&s.scene, &mut layers, [1280, 720]);
        assert!(layers.values().all(|tile| tile.get("filter").is_none()));
    }
}

#[test]
fn scroll_tiles_advance_once_per_tick_wrap_and_follow_layer_rekey() {
    let mut s = State::default();
    image(&mut s, 90, &[2, 88, 6, 3000], [8, 12]);
    image(&mut s, 91, &[3, 4, 99, -1500], [8, 12]);
    for (dt, x, y) in [(1, 3, 11), (200, 6, 9), (1, 1, 8)] {
        s.neko.advance(&mut s.scene, dt);
        let mut layers = s.scene.layers([1280, 720]);
        s.neko.decorate(&s.scene, &mut layers, [1280, 720]);
        assert_eq!(layers[&100004]["rect"], json!([x, 6, 8, 12]));
        assert_eq!(layers[&100005]["rect"], json!([4, y, 8, 12]));
        assert_eq!(layers[&1400008]["rect"][0], x + 8);
        assert_eq!(
            layers[&1400015]["rect"][1],
            (y as f32 - 24. - if dt == 1 { 0.5 } else { 0. }).round() as i32
        );
        s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    }
    run(&mut s, 120, &[2, 6], b"").unwrap();
    run(&mut s, 17, &[3], b"").unwrap();
    let mut layers = s.scene.layers([1280, 720]);
    s.neko.decorate(&s.scene, &mut layers, [1280, 720]);
    assert_eq!(layers.len(), 4);
    assert_eq!(layers[&100008]["rect"], json!([1, 6, 8, 12]));
    assert!(run(&mut s, 90, &[3, 4, 5, 100, 99], b"test").is_err());
}

#[test]
fn bust_up_and_scene_layers_with_the_same_id_are_independent() {
    let mut s = State::default();
    s.neko.canvas = [1280, 720];
    image(&mut s, 92, &[0, 5, 8, 4], [64, 100]);
    let id = image(&mut s, 130, &[125, -212, 4], [64, 100]);
    assert!(s.scene.valid());
    assert_eq!(s.scene.sprites[&id].pose[..2], [95, 228]);
    run(
        &mut s,
        133,
        &[
            75, -120, 4, 500, 1000, 10, 0, 0, 1, 0, 0, 0, 0, 0, 120, 1, 1, 0, 1,
        ],
        b"",
    )
    .unwrap();
    let layers = s.scene.layers([1280, 720]);
    assert_eq!(
        layers[&(100002 + id as u32)]["rect"],
        json!([50, 320, 32, 100])
    );
    assert_eq!(layers[&(100002 + id as u32)]["paint"]["tint"][3], 120);
    assert_eq!(layers[&100006]["rect"], json!([5, 8, 64, 100]));
    run(&mut s, 22, &[], b"").unwrap();
    assert_eq!(
        s.scene.pictures.keys().copied().collect::<Vec<_>>(),
        vec![id]
    );
    run(&mut s, 131, &[4, 0], b"").unwrap();
    assert!(s.scene.pictures.is_empty());
    image(&mut s, 130, &[125, -212, 4], [64, 100]);
    image(&mut s, 130, &[140, -110, 8], [64, 100]);
    image(&mut s, 92, &[0, 5, 8, 4], [64, 100]);
    run(&mut s, 138, &[], b"").unwrap();
    assert_eq!(
        s.scene.pictures.keys().copied().collect::<Vec<_>>(),
        vec![4]
    );
    assert!(!s.scene.sprites.contains_key(&id));
    assert!(run(&mut s, 130, &[0, 0, -1], b"x").is_err());
}

#[test]
fn frame_program_interpolates_relative_tracks_and_stops_looping_after_this_cycle() {
    let mut s = State::default();
    image(&mut s, 92, &[0, 12, 15, 7], [80, 150]);
    let source=b"relative_pos_x,8,0,4,linear\r\npos_y,31,0,4,quadratic\nbright,0,0,-4,quadratic\nscale_x,1.5,center,0,4,linear\n";
    run(&mut s, 19, &[7, 1], source).unwrap();
    for (x, y, alpha) in [
        (12, 15, 256),
        (14, 16, 144),
        (16, 19, 64),
        (18, 24, 16),
        (20, 31, 0),
        (12, 15, 256),
    ] {
        s.neko.advance(&mut s.scene, 32);
        let sp = &s.scene.sprites[&7];
        assert_eq!([sp.pose[0], sp.pose[1], sp.pose[4]], [x, y, alpha.min(255)]);
        assert_eq!(sp.scale_anchor, [None, Some(0)]);
        s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    }
    run(&mut s, 20, &[7], b"").unwrap();
    for _ in 0..7 {
        s.neko.advance(&mut s.scene, 16);
    }
    let layers = s.scene.layers([1280, 720]);
    assert_eq!(layers[&100009]["rect"], json!([0, 31, 120, 150]));
    assert_eq!(layers[&100009]["paint"]["tint"][3], 0);
    assert!(run(&mut s, 19, &[7], b"unknown,1,0,1").is_err());
    assert!(run(&mut s, 19, &[7], b"pos_x,1,0,4,bezier").is_err());
}

#[test]
fn frame_program_defaults_to_linear_unless_the_player_selects_a_special_curve() {
    for suffix in ["", ",liner", ",linear", ",other"] {
        let mut s = State::default();
        image(&mut s, 92, &[0, 12, 15, 7], [80, 150]);
        let cmd = format!("relative_pos_x,-8,0,4{suffix}");
        run(&mut s, 19, &[7], cmd.as_bytes()).unwrap();
        for x in [12, 10, 8, 6, 4] {
            s.neko.advance(&mut s.scene, 16);
            assert_eq!(s.scene.sprites[&7].pose[0], x, "{suffix}");
        }
    }
}

#[test]
fn bust_program_and_extended_staging_survive_save_and_stop_independently() {
    let mut s = State::default();
    s.neko.canvas = [1280, 720];
    let id = image(&mut s, 130, &[50, -200, 4], [64, 100]);
    run(&mut s, 134, &[4, 1], b"relative_pos_x,10,0,2,linear").unwrap();
    s.neko.advance(&mut s.scene, 16);
    run(&mut s, 135, &[4], b"").unwrap();
    for _ in 0..4 {
        s.neko.advance(&mut s.scene, 16);
    }
    assert_eq!(s.scene.sprites[&id].pose[0], 30);
    let mut a = [0; 32];
    a[2] = 4;
    a[27] = 1;
    a[15] = 1;
    a[1] = -8;
    a[25] = 4;
    run(&mut s, 136, &a, b"").unwrap();
    s.neko.advance(&mut s.scene, 50);
    assert_eq!(s.scene.sprites[&id].pose[1], 240);
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    a[27] = 0;
    a[15] = 0;
    a[14] = 128;
    a[18] = 1;
    a[28] = 1;
    run(&mut s, 136, &a, b"").unwrap();
    for _ in 0..3 {
        s.neko.advance(&mut s.scene, 16);
    }
    assert_eq!(s.scene.sprites[&id].pose, [30, 236, 1000, 1000, 192]);
    run(&mut s, 137, &[4], b"").unwrap();
    for _ in 0..3 {
        s.neko.advance(&mut s.scene, 16);
    }
    assert_eq!(s.scene.sprites[&id].pose, [30, 236, 1000, 1000, 192]);
}

#[test]
fn sprite_diff_retains_motion_tick_pose_and_anchor_and_requires_a_live_layer() {
    let mut s = State::default();
    let args = [0, 99, 88, 5, 1];
    assert!(matches!(
        run(&mut s, 23, &args, b"new.bmp").unwrap(),
        Output::Continue
    ));
    image(&mut s, 92, &[0, 20, 30, 5], [120, 150]);
    run(&mut s, 19, &[5], b"relative_pos_x,20,0,4,linear").unwrap();
    s.neko.advance(&mut s.scene, 17);
    s.neko.advance(&mut s.scene, 17);
    assert_eq!(s.scene.sprites[&5].pose[0], 25);
    let Output::Picture(id, path) = run(&mut s, 23, &args, b"new.bmp").unwrap() else {
        panic!("diff image expected")
    };
    s.scene.pictures.insert(id, path);
    let sp = s.scene.sprites.get_mut(&id).unwrap();
    sp.size = Some([124, 160]);
    s.neko.sized(id, sp).unwrap();
    s.neko.advance(&mut s.scene, 17);
    let layers = s.scene.layers([1280, 720]);
    assert_eq!(layers[&100007]["rect"], json!([30, 30, 124, 160]));
    assert_eq!(layers[&100007]["paint"]["asset"], "new.bmp");
    assert!(run(&mut s, 23, &[0, 0, 0, 5, 0, 1, 200], b"new.bmp").is_err());
}

#[test]
fn flush_command_uses_rgb_bytes_two_frame_tracks_and_selected_wait() {
    let mut s = State::default();
    let args = [50, 0x123, -1, 42, 0, 34, 0, 34, 1, 0, 108];
    let id = image(&mut s, 50, &args, [1280, 720]);
    assert_eq!(id, 108);
    assert_eq!(s.scene.pictures[&id], "bg/bg_w.bmp");
    for (i, alpha) in [0, 128, 255, 255, 255, 255, 128, 0].into_iter().enumerate() {
        s.neko.advance(&mut s.scene, 16);
        let mut layers = s.scene.layers([1280, 720]);
        s.neko.decorate(&s.scene, &mut layers, [1280, 720]);
        assert_eq!(
            layers[&100110]["paint"]["tint"],
            json!([35, 255, 42, alpha])
        );
        if i == 0 {
            assert!(matches!(run(&mut s, 17, &[8], b"").unwrap(), Output::Frame));
            assert_eq!(s.pc, 7);
        } else if i == 1 {
            run(&mut s, 17, &[8], b"").unwrap();
            assert_eq!(s.pc, 420);
        }
        assert!(s.neko.scene_valid());
        s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    }
    run(&mut s, 17, &[108], b"").unwrap();
    image(&mut s, 92, &[0, 0, 0, 108], [1280, 720]);
    let mut layers = s.scene.layers([1280, 720]);
    s.neko.decorate(&s.scene, &mut layers, [1280, 720]);
    assert_eq!(
        layers[&100110]["paint"]["tint"],
        json!([255, 255, 255, 255])
    );
}

#[test]
fn bust_update_publishes_only_the_independent_bank_and_preserves_background() {
    let mut s = State::default();
    s.neko.canvas = [1280, 720];
    image(&mut s, 92, &[0, 0, 0, 4], [1280, 720]);
    let id = image(&mut s, 130, &[50, -200, 4], [120, 150]);
    let key = 100002 + id as u32;
    let render = |s: &State| {
        let mut layers = s.scene.layers([1280, 720]);
        s.neko.decorate(&s.scene, &mut layers, [1280, 720]);
        layers
    };
    assert!(!render(&s).contains_key(&key));
    assert!(matches!(
        run(&mut s, 132, &[0, 0], b"").unwrap(),
        Output::Frame
    ));
    assert_eq!(render(&s)[&key]["rect"], json!([20, 240, 120, 150]));
    image(&mut s, 130, &[80, -200, 4], [120, 150]);
    assert_eq!(render(&s)[&key]["rect"][0], 20);
    run(&mut s, 132, &[1, 100], b"").unwrap();
    for _ in 0..3 {
        s.neko.advance(&mut s.scene, 16);
    }
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    assert!(s.neko.scene_valid());
    let mid = render(&s);
    assert_eq!(mid[&key]["opacity"], 128);
    assert_eq!(mid[&(300000 + key)]["rect"][0], 20);
    assert!(mid[&100006]["opacity"].is_null());
    for _ in 0..3 {
        s.neko.advance(&mut s.scene, 40);
    }
    assert_eq!(render(&s)[&key]["rect"][0], 50);
    assert_eq!(render(&s).len(), 2);
    assert!(run(&mut s, 132, &[2, 90], b"mask.bmp").is_err());
}

#[test]
fn sheet_uses_single_cell_for_anchor_and_wraps_stride_after_rekey() {
    let mut s = State::default();
    image(&mut s, 16, &[2, 2, 3, 9, 0, 0, 0, 3, 2, 0], [302, 120]);
    let layers = s.scene.layers([1280, 720]);
    assert_eq!(layers[&100011]["rect"], json!([336, 603, 100, 120]));
    assert_eq!(s.scene.sprites[&9].crop, Some([0, 0, 100, 120]));
    s.neko.advance(&mut s.scene, 16);
    assert_eq!(s.scene.sprites[&9].crop, Some([200, 0, 100, 120]));
    run(&mut s, 120, &[9, 10], b"").unwrap();
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    assert!(s.neko.scene_valid());
    s.neko.advance(&mut s.scene, 16);
    assert_eq!(s.scene.sprites[&10].crop, Some([100, 0, 100, 120]));
    s.neko.advance(&mut s.scene, 16);
    assert_eq!(s.scene.sprites[&10].crop, Some([0, 0, 100, 120]));
    assert!(
        run(
            &mut s,
            16,
            &[0, 0, 0, 10, 0, 0, 0, 3, i32::MIN, 1],
            b"bad.bmp"
        )
        .is_err()
    );
    image(&mut s, 15, &[0, 0, 0, 10], [302, 120]);
    s.neko.advance(&mut s.scene, 16);
    assert_eq!(s.scene.sprites[&10].crop, None);
}

#[test]
fn multi_voice_normalizes_paths_preserves_order_levels_and_replaces_queue() {
    let mut s = State::default();
    let output = run(
        &mut s,
        48,
        &[3, 72, -8],
        b"one\r\nvoice\\.ogg\r\nvoice\\two.ogg\nthree.ogg\n",
    )
    .unwrap();
    assert!(matches!(output, Output::Sound(1, ref name,false,72,-8,0) if name=="voice/one.ogg"));
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    assert!(s.neko.scene_valid());
    assert!(
        matches!(s.neko.next_voice(),Some(Output::Sound(1,ref name,false,72,-8,0)) if name=="voice/two.ogg")
    );
    let output = run(&mut s, 48, &[0, 88, 12], b"new\n").unwrap();
    assert!(matches!(output, Output::Sound(1,ref name,false,88,12,0) if name=="voice/new.ogg"));
    assert!(s.neko.next_voice().is_none());
    assert!(run(&mut s, 48, &[0, 110, 0], b"a\n").is_err());
    assert!(run(&mut s, 48, &[0, 100, 0], &b"a\n".repeat(21)).is_err());
}

#[test]
fn end_movie_removes_only_its_target_even_if_replaced_by_a_picture() {
    let mut s = State::default();
    image(&mut s, 15, &[0, 0, 0, 3], [4, 4]);
    image(&mut s, 15, &[0, 0, 0, 4], [4, 4]);
    assert!(run(&mut s, 101, &[-1, 1], b"").is_err());
    assert!(s.scene.pictures.contains_key(&3));
    run(&mut s, 101, &[3, 0], b"").unwrap();
    assert_eq!(s.neko.movie_slot, Some(3));
    assert!(!s.scene.pictures.contains_key(&3));
    assert!(!s.scene.sprites.contains_key(&3));
    assert!(s.scene.pictures.contains_key(&4));
}

#[test]
fn end_movie_flag_one_also_unlinks_the_outgoing_surface() -> Result<()> {
    for flag in [0, 1, 2] {
        let mut s = State::default();
        for slot in [3, 4] {
            image(&mut s, 15, &[0, 0, 0, slot], [4, 4]);
        }
        let shown = s.scene.layers([800, 600]);
        run(&mut s, 101, &[3, flag], b"")?;
        assert_eq!(s.neko.movie_slot, Some(3));
        assert!(!s.scene.pictures.contains_key(&3));
        s.scene.neko_transition(1, 100, &shown);
        let out = s.scene.layers([800, 600]);
        assert_eq!(out.contains_key(&100005), flag != 1);
        assert!(out.contains_key(&100006));
        assert!(s.scene.neko_removed_before_capture.is_empty());
        // A replacement in this slot belongs to the next capture.
        s.scene.neko_transition(1, 100, &shown);
        assert!(s.scene.layers([800, 600]).contains_key(&100005));
    }
    Ok(())
}

#[test]
fn old_flash_clears_the_screen_then_waits_for_the_trailing_interval() -> Result<()> {
    let mut record = crate::tests::node(1, 2, 50, b"");
    for (x, buf) in [100i32, 0x110, -1, 29]
        .iter()
        .zip(record[16..].chunks_exact_mut(4))
    {
        buf.copy_from_slice(&x.to_le_bytes());
    }
    let mut p = Script::new([NEKO_HEADER, &1u32.to_le_bytes(), &record].concat())?;
    p.weather_base = Some(101);
    p.fps = Script::fps_setting(b"// FPS 1\nFPS\t30\t// \x82\xa0\n");
    let mut s = State {
        pc: 1,
        ..Default::default()
    };
    assert!(matches!(p.step(&mut s)?, Output::Frame));
    for i in 0..6 {
        let mut layers = s.scene.layers([800, 600]);
        s.neko.decorate(&s.scene, &mut layers, [800, 600]);
        let overlay = layers.get(&1_720_050);
        if i < 3 {
            assert_eq!(
                overlay.unwrap()["paint"]["color"],
                json!([16, 255, 29, 255])
            );
        } else {
            assert!(overlay.is_none());
        }
        assert!(matches!(p.step(&mut s)?, Output::Frame));
        assert_eq!(s.pc, 2);
        s.neko.advance(&mut s.scene, 33);
    }
    p.step(&mut s)?;
    assert!(s.halted);
    Ok(())
}

#[test]
fn skip_commits_the_staged_scene_without_opening_a_wipe_or_leaving_exclusions() -> Result<()> {
    for profile in [101, 111] {
        for mode in 0..=55 {
            let mut s = State::default();
            s.neko.anime_skip = true;
            s.scene.neko_removed_before_capture.insert(100005);
            let output = run_profile(&mut s, 9, &[mode, 2000], b"missing.bmp", profile)?;
            assert!(matches!(
                (profile, output),
                (101, Output::Frame) | (111, Output::Continue)
            ));
            assert!(s.scene.neko_removed_before_capture.is_empty());
            assert!(s.scene.dirty && !s.scene.blocked());
            assert!(s.scene.neko_screen_phase().is_none());
            assert_eq!(s.pc, 420);
        }
    }
    Ok(())
}

#[test]
fn frame_clock_masks_round_to_script_ticks_and_survive_restore() -> Result<()> {
    let mut s = State::default();
    assert_eq!(s.scene.neko_duration(16, Some(60))?, 0);
    let duration = s.scene.neko_duration(123, Some(60))?;
    assert_eq!(duration, 117);
    s.scene
        .neko_transition(2, duration, &crate::scene::Layers::new());
    s.scene.animate(16);
    assert_eq!(s.scene.neko_screen_phase(), Some((2, 0)));
    s.scene.animate(1);
    assert_eq!(s.scene.neko_screen_phase(), Some((2, 1024 / 7)));
    let mut scene: crate::scene::Scene = serde_json::from_slice(&serde_json::to_vec(&s.scene)?)?;
    scene.animate(99);
    assert_eq!(scene.neko_screen_phase(), Some((2, 6 * 1024 / 7)));
    scene.animate(1);
    assert!(scene.neko_screen_phase().is_none());
    assert_eq!(scene.neko_duration(123, None)?, 123);
    assert!(scene.neko_duration(u32::MAX, Some(60)).is_err());
    Ok(())
}
