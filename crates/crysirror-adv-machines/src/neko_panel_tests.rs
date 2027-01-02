// SPDX-License-Identifier: MPL-2.0
use super::*;

const PARAMETERS: [i32; 15] = [2, 2, 4, -2, 4, 30, 5, 30, 4, 0, 3, 1, 1, 0, 1000];

fn step(s: &mut State, op: u32, a: [i32; 15]) -> Result<Output> {
    let mut record = crate::tests::node(7, 12, op, b"sub.bmp\0");
    for (v, dst) in a.iter().zip(record[16..144].chunks_exact_mut(4)) {
        dst.copy_from_slice(&v.to_le_bytes());
    }
    let script = Script::new([NEKO_HEADER, &1u32.to_le_bytes(), &record].concat())?;
    s.pc = 7;
    script.step(s)
}
fn load(a: [i32; 15], cell: &str) -> Result<State> {
    let mut s = State::default();
    assert!(matches!(step(&mut s,160,a)?,Output::NekoPanel(names) if names==["N","sub.bmp",""]));
    s.neko.panel.bind(
        ["main.bmp".into(), "sub.bmp".into(), cell.into()],
        [[100, 100], [100, 100], [256, 128]],
    )?;
    assert!(s.neko.panel.valid());
    Ok(s)
}
fn draw(s: &State) -> Layers {
    let mut layers = Layers::new();
    s.neko.panel.draw(&mut layers, [1280, 720]);
    layers
}
fn command(s: &mut State, op: u32, pc: u32) -> Result<()> {
    assert!(matches!(step(s, op, PARAMETERS)?, Output::Frame));
    assert_eq!(s.pc, pc);
    Ok(())
}
#[test]
fn panel_quadratic_strips_wait_for_open_then_release_only_after_exit() -> Result<()> {
    let mut s = load(PARAMETERS, "film.bmp")?;
    assert!(draw(&s).is_empty());
    command(&mut s, 162, 12)?;
    command(&mut s, 161, 7)?;
    for _ in 0..2 {
        s.neko.panel.advance();
    }
    let layers = draw(&s);
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[&870006]["paint"]["asset"], "sub.bmp");
    assert_eq!(layers[&870007]["paint"]["asset"], "main.bmp");
    assert_eq!(layers[&870006]["uv"], json!([0., 0.5, 0.25, 0.75]));
    command(&mut s, 162, 12)?;
    for _ in 2..32 {
        s.neko.panel.advance();
    }
    command(&mut s, 161, 7)?;
    s.neko.panel.advance();
    command(&mut s, 161, 12)?;
    command(&mut s, 163, 7)?;
    let open = draw(&s);
    assert_eq!(open.len(), 9);
    assert_eq!(open[&870006]["paint"]["asset"], "main.bmp");
    assert_eq!(open[&871024]["uv"], json!([0.5, 0., 1., 0.5]));
    assert_eq!(open[&871024]["rect"], json!([561., 328., 128., 64.]));
    s.neko.panel = serde_json::from_slice(&serde_json::to_vec(&s.neko.panel)?)?;
    assert_eq!(draw(&s), open);
    for _ in 0..5 {
        s.neko.panel.advance();
    }
    command(&mut s, 161, 7)?;
    let exit = draw(&s);
    assert_eq!(exit[&871024]["rect"][0], 591.);
    for _ in 0..31 {
        s.neko.panel.advance();
    }
    let retreat = draw(&s);
    assert!(!retreat.contains_key(&871024));
    assert_eq!(retreat[&870000]["uv"], json!([0.25, 0., 1., 0.25]));
    for _ in 31..67 {
        s.neko.panel.advance();
    }
    command(&mut s, 163, 7)?;
    s.neko.panel.advance();
    command(&mut s, 163, 12)?;
    assert!(s.neko.panel.0.is_none());
    assert!(draw(&s).is_empty());
    Ok(())
}

#[test]
fn panel_partitions_and_optional_cell_replacement() -> Result<()> {
    let mut s = State::default();
    for op in [162, 161, 163] {
        command(&mut s, op, 12)?;
    }
    for (layout, bands) in [(0, 10), (1, 10), (2, 7), (3, 22)] {
        let mut a = PARAMETERS;
        a[8] = 10;
        a[11] = layout;
        a[12] = 0;
        a[9] = 30;
        a[14] = 500;
        let mut session = load(a, "")?;
        command(&mut session, 162, 12)?;
        let p = session.neko.panel.0.as_ref().unwrap();
        assert_eq!(p.cuts.len(), bands + 1);
        assert_eq!(p.ticks(4), 2);
        assert!(p.delays.iter().all(|d| [0, 10, 20, 30].contains(d)));
        for _ in 0..20 {
            session.neko.panel.advance();
        }
        let layers = draw(&session);
        assert!(!layers.is_empty());
        assert!(!layers.contains_key(&871024));
        assert_eq!(
            layers.values().next().unwrap()["transform"]["rotate"],
            json!(30f32.to_radians())
        );
        session.scene.set_sprite(9000, 10, 20);
        session.scene.set_sprite(8999, 20, 30);
        step(&mut session, 160, a)?;
        assert!(!session.scene.sprites.contains_key(&9000));
        assert!(session.scene.sprites.contains_key(&8999));
        assert!(draw(&session).is_empty());
        command(&mut session, 161, 12)?;
        assert!(session.neko.panel.0.is_none());
    }
    Ok(())
}
#[test]
fn panel_rejects_invalid_geometry_and_unknown_timing() -> Result<()> {
    let mut s = State::default();
    for (i, value) in [(8, 0), (8, i32::MAX), (12, 3)] {
        let mut a = PARAMETERS;
        a[i] = value;
        assert!(step(&mut s, 160, a).is_err());
    }
    let mut a = PARAMETERS;
    a[0] = 0;
    assert!(load(a, "film.bmp").is_err());
    Ok(())
}

#[test]
fn panel_dual_pass_uses_separate_edges_and_alpha() -> Result<()> {
    let mut a = PARAMETERS;
    a[12] = 2;
    a[4] = 10;
    let mut s = load(a, "")?;
    command(&mut s, 162, 12)?;
    for _ in 0..8 {
        s.neko.panel.advance();
    }
    let layers = draw(&s);
    // First bank, second band: 6-frame primary delay and 3-frame
    // trailing delay. Widths truncate to integer source pixels.
    assert_eq!(layers[&870001]["uv"][2], json!(0.14f32));
    assert_eq!(layers[&870257]["uv"][2], json!(0.36f32));
    assert_eq!(layers[&870257]["paint"]["tint"][3], 30);
    assert_eq!(layers[&870128]["paint"]["asset"], "sub.bmp");
    for _ in 8..26 {
        s.neko.panel.advance();
    }
    command(&mut s, 161, 12)?;
    for _ in 26..96 {
        s.neko.panel.advance();
    }
    command(&mut s, 163, 12)?;
    Ok(())
}

#[test]
fn skipping_either_wait_releases_both_strip_banks_and_the_cell() -> Result<()> {
    for wait in [161, 163] {
        let mut s = load(PARAMETERS, "film.bmp")?;
        command(&mut s, 162, 12)?;
        for _ in 0..32 {
            s.neko.panel.advance();
        }
        assert!(!draw(&s).is_empty());
        s.neko.anime_skip = true;
        command(&mut s, wait, 12)?;
        assert!(draw(&s).is_empty() && !s.neko.panel.advance());
        assert!(s.scene.dirty && !s.scene.blocked());
        s.neko.anime_skip = false;
        command(&mut s, 163, 12)?;
    }
    Ok(())
}
