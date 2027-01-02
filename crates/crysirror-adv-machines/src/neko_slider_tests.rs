// SPDX-License-Identifier: MPL-2.0
use super::*;

fn run(s: &mut State, op: u32, args: &[i32]) -> Result<Output> {
    let mut record = crate::tests::node(7, 420, op, b"");
    for (arg, field) in args.iter().zip(record[16..144].chunks_exact_mut(4)) {
        field.copy_from_slice(&arg.to_le_bytes());
    }
    let script = Script::new([NEKO_HEADER, &1u32.to_le_bytes(), &record].concat())?;
    s.pc = 7;
    script.step(s)
}

fn load(s: &mut State, op: u32, args: &[i32], size: [i32; 2]) {
    let Output::Picture(id, name) = run(s, op, args).unwrap() else {
        panic!("picture expected")
    };
    assert_eq!(name, "N");
    assert_eq!(id, args[if op == 15 { 3 } else { 8 }]);
    s.scene.pictures.insert(id, name);
    let sp = s.scene.sprites.get_mut(&id).unwrap();
    sp.size = Some(size);
    s.neko.sized(id, sp).unwrap();
}
fn draw(s: &State, id: u32, canvas: [u32; 2]) -> Value {
    let mut layers = s.scene.layers(canvas);
    s.neko.decorate(&s.scene, &mut layers, canvas);
    layers.remove(&(100002 + id)).unwrap()
}
fn tick(s: &mut State, n: usize) {
    for _ in 0..n {
        s.neko.advance(&mut s.scene, 16);
    }
}

#[test]
fn slider_renders_shuffled_quads_then_one_displaced_image() {
    let mut s = State::default();
    let canvas = [1280, 720];
    load(&mut s, 103, &[10, 20, 2, 2, 2, 64, 4, 2, 800], [101, 51]);
    tick(&mut s, 3);
    // A Y command cannot start an X slider, even on the same slot.
    run(&mut s, 106, &[800]).unwrap();
    assert_eq!(draw(&s, 800, canvas)["rect"], json!([10, 20, 101, 51]));
    run(&mut s, 105, &[800]).unwrap();
    tick(&mut s, 1);
    let layer = draw(&s, 800, canvas);
    assert_eq!(layer["paint"]["kind"], "mesh");
    let mesh = &layer["paint"]["frame"];
    assert_eq!(mesh["textures"], json!(["N"]));
    let part = &mesh["parts"][0];
    assert_eq!(part["indices"].as_array().unwrap().len(), 24);
    assert_eq!(part["uvs"][4], json!([0.5, 0.0]));
    assert_eq!(part["uvs"][15], json!([1.0, 1.0]));
    // Seed 1, four full-range swaps -> rank order [1,3,0,2].
    // The first tile moves 64 * (1/4)^2. Width 101 is not rounded.
    assert_eq!(part["positions"][4], json!([64.5, 20.0]));
    assert_eq!(part["positions"][0], json!([10.0, 20.0]));
    assert_eq!(part["positions"][12], json!([60.5, 45.5]));
    tick(&mut s, 2);
    let layer = draw(&s, 800, canvas);
    let pos = &layer["paint"]["frame"]["parts"][0]["positions"];
    assert_eq!(pos[4], json!([96.5, 20.0]));
    assert_eq!(pos[0], json!([14.0, 20.0]));
    assert_eq!(pos[12], json!([64.5, 45.5]));
    assert_eq!(pos[8], json!([10.0, 45.5]));
    tick(&mut s, 4);
    assert_eq!(draw(&s, 800, canvas)["paint"]["kind"], "mesh");
    tick(&mut s, 1);
    run(&mut s, 107, &[800]).unwrap();
    let done = draw(&s, 800, canvas);
    assert_eq!(done["paint"]["kind"], "image");
    assert_eq!(done["rect"], json!([74, 20, 101, 51]));
}

#[test]
fn slider_stop_resume_and_change_preserve_the_axis_and_running_switch() {
    let mut s = State::default();
    let canvas = [640, 360];
    load(&mut s, 104, &[8, 40, 1, 1, 1, -32, -4, 1, 801, 1], [48, 64]);
    run(&mut s, 106, &[801]).unwrap();
    tick(&mut s, 1);
    let first = draw(&s, 801, canvas);
    // First reverse-eased step moves -14 design pixels.
    assert_eq!(
        first["paint"]["frame"]["parts"][0]["positions"][0],
        json!([4.0, 13.0])
    );
    run(&mut s, 107, &[801]).unwrap();
    assert_eq!(draw(&s, 801, canvas), first);
    run(&mut s, 108, &[801]).unwrap();
    tick(&mut s, 9);
    assert_eq!(draw(&s, 801, canvas)["rect"], json!([4, 20, 24, 32]));
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    assert!(s.neko.scene_valid());
    run(&mut s, 106, &[801]).unwrap();
    assert_eq!(draw(&s, 801, canvas), first);
    tick(&mut s, 1);
    assert_eq!(
        draw(&s, 801, canvas)["paint"]["frame"]["parts"][0]["positions"][0],
        json!([4.0, 8.0])
    );
    run(&mut s, 109, &[2, 12, 1, 2, 1, 12, 0, 1, 801]).unwrap();
    let changed = draw(&s, 801, canvas);
    assert_eq!(
        changed["paint"]["frame"]["parts"][0]["positions"][4],
        json!([1.0, 22.0])
    );
    tick(&mut s, 2);
    assert_eq!(draw(&s, 801, canvas)["rect"], json!([1, 12, 24, 32]));
}

#[test]
fn slider_change_is_restricted_to_named_slots_and_rekey_transfers_timers() {
    let mut s = State::default();
    let canvas = [1280, 720];
    load(&mut s, 103, &[0, 0, 1, 1, 1, 8, 2, 1, 24], [40, 40]);
    run(&mut s, 105, &[24]).unwrap();
    tick(&mut s, 1);
    run(&mut s, 109, &[3, 3, 2, 1, 1, 100, 1, 1, 24]).unwrap();
    run(&mut s, 120, &[24, 800]).unwrap();
    assert!(!s.neko.actions.uses_custom_draw(24));
    assert!(s.neko.actions.uses_custom_draw(800));
    tick(&mut s, 1);
    assert_eq!(draw(&s, 800, canvas)["rect"], json!([8, 0, 40, 40]));
    run(&mut s, 109, &[5, 6, 1, 1, 1, -7, 1, 1, 800]).unwrap();
    tick(&mut s, 1);
    assert_eq!(draw(&s, 800, canvas)["rect"], json!([-2, 6, 40, 40]));
    // LoadSprite 4DEC64/4DEDDB reads anchor, x, y, slot, unlike
    // ChangeSlideInfo above whose operands start directly with x, y.
    load(&mut s, 15, &[0, 5, 6, 800], [8, 8]);
    assert!(!s.neko.actions.uses_custom_draw(800));
    tick(&mut s, 1);
    assert_eq!(draw(&s, 800, canvas)["rect"], json!([5, 6, 8, 8]));
}

#[test]
fn slider_rejects_invalid_grid_group_and_corrupt_permutation() {
    let mut s = State::default();
    let good = [0, 0, 2, 2, 1, 9, 2, 1, 800];
    load(&mut s, 103, &good, [20, 20]);
    for (idx, value) in [(2, 0), (3, -1), (3, i32::MAX), (6, i32::MIN), (7, 0)] {
        let mut bad = good;
        bad[idx] = value;
        assert!(run(&mut s, 109, &bad).is_err());
        assert!(run(&mut s, 103, &bad).is_err());
        assert!(s.neko.scene_valid());
    }
    let cells = &mut s.neko.actions.sliders.0.get_mut(&800).unwrap().cells;
    let first = cells[0].index;
    cells[1].index = first;
    assert!(!s.neko.scene_valid());
    run(&mut s, 22, &[]).unwrap();
    assert!(s.neko.actions.sliders.0.is_empty());
}

#[test]
fn fade_reuses_the_outgoing_mesh_and_animates_the_incoming_slider() {
    let mut s = State::default();
    let canvas = [1280, 720];
    load(&mut s, 103, &[10, 20, 2, 2, 2, 64, 4, 2, 800], [101, 51]);
    run(&mut s, 105, &[800]).unwrap();
    tick(&mut s, 1);
    let mut shown = s.scene.layers(canvas);
    s.neko.decorate(&s.scene, &mut shown, canvas);
    let old = &shown[&100802]["paint"];
    assert_eq!(old["kind"], "mesh");
    s.neko.media_transition(&mut s.scene, 1, 500, &shown);
    tick(&mut s, 2);
    s.scene.animate(50);
    let mut layers = s.scene.layers(canvas);
    s.neko.decorate(&s.scene, &mut layers, canvas);
    assert_eq!(&layers[&100802]["paint"], old);
    let next = &layers[&400802]["paint"];
    assert_eq!(next["frame"]["textures"], json!(["N"]));
    assert_ne!(next["frame"]["parts"], old["frame"]["parts"]);
    let restored: Scene = serde_json::from_value(serde_json::to_value(&s.scene).unwrap()).unwrap();
    assert!(restored.valid());
}
