// SPDX-License-Identifier: MPL-2.0
use super::*;
fn ax(cs: &[u16], ds: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 112];
    b[..4].copy_from_slice(b"HSP3");
    let n = cs.len() * 2;
    let end = 112 + n + ds.len();
    for (offset, word) in [
        (4, 0x360),
        (8, 1),
        (12, end),
        (16, 112),
        (20, n),
        (24, 112 + n),
        (28, ds.len()),
        (32, end),
    ] {
        b[offset..offset + 4].copy_from_slice(&(word as u32).to_le_bytes());
    }
    b.extend(cs.iter().flat_map(|w| w.to_le_bytes()));
    b.extend_from_slice(ds);
    b
}
fn machine() -> Machine {
    let mut m = Machine::new(&Config {
        entry: "start.ax".into(),
        canvas: [640, 480],
    });
    m.vars.push(Array::default());
    m.cells = 1;
    m
}
#[test]
fn cp932_and_nested_postfix() -> Result<()> {
    // mes "あ"+str(abs(-9)+1)
    let bytes = ax(
        &[
            0x2009, 15, 2, 0, 13, 256, 0, 40, 13, 16, 0, 40, 0x8004, 0xfff7, 0xffff, 0, 41, 4, 1,
            0, 0, 0, 41, 0, 0, 0x200f, 16,
        ],
        &[0x82, 0xa0, 0],
    );
    let p = Program::parse(&bytes)?;
    assert_eq!(
        machine().args(&p, None, &mut &p.lines[0].args[..], false, 0)?,
        [V::S("あ10".into())]
    );
    Ok(())
}
#[test]
fn missing_args_and_binary_comparisons() -> Result<()> {
    let p = Program::parse(&ax(
        &[
            0x2009, 17, 0x5004, 45, 0x2009, 20, 2, 0, 0x4000, 63, 0x5004, 1,
        ],
        b"Arial\0",
    ))?;
    let mut m = machine();
    assert_eq!(
        m.args(&p, None, &mut &p.lines[0].args[..], false, 0)?,
        [V::Omitted, V::I(45)]
    );
    assert_eq!(
        m.args(&p, None, &mut &p.lines[1].args[..], false, 0)?,
        [V::S("Arial".into()), V::Omitted, V::I(1)]
    );
    for (op, want) in [10, 4, 21, 2, 1, 3, 7, 4, 0, 1, 1, 0, 1, 0, 0, 56]
        .into_iter()
        .enumerate()
    {
        assert_eq!(V::I(7).calc(op as i32, V::I(3))?, V::I(want));
    }
    assert!(V::I(7).calc(3, V::I(0)).is_err());
    Ok(())
}
#[test]
fn bounds_and_branch_alignment() {
    for words in [
        &[0x200f][..],
        &[0x200f, 7, 0x8004, 1],
        &[0x200b, 0, 1, 0x200f, 16],
        &[0x2009, 15, 1, 2],
        &[0x200f, 0, 7, 0],
        &[0x2009, 15, 3, 1],
    ] {
        assert!(Program::parse(&ax(words, &[])).is_err());
    }
    let mut m = machine();
    assert!(m.set(0, 0, vec![V::I(0); 65537]).is_err());
    assert!(m.set(0, 0, vec![V::S("a".repeat(1 << 20)); 9]).is_err());
    assert!(asset("hsp-pack/", "../other/file").is_err());
}
#[test]
fn byte_strings_use_original_encoding() -> Result<()> {
    let text = V::S("東京".to_owned());
    let mut seed = 0;
    assert_eq!(
        value::function(2, std::slice::from_ref(&text), false, &mut seed)?,
        V::I(4)
    );
    assert_eq!(
        value::function(2, std::slice::from_ref(&text), true, &mut seed)?,
        V::I(6)
    );
    assert_eq!(
        value::function(0x101, &[text, V::I(-1), V::I(2)], false, &mut seed)?,
        V::S("京".into())
    );
    Ok(())
}

#[test]
fn runtime64_strings_and_formatting() -> Result<()> {
    let mut bytes = ax(&[0x2009, 15, 2, 0, 0x200f, 16], "☆\0".as_bytes());
    bytes[88..92].copy_from_slice(&0x40000u32.to_le_bytes());
    let program = Program::parse(&bytes)?;
    assert_eq!(program.string(0)?, "☆");
    let text = value::function(
        0x103,
        &[
            V::S("%05d %05x %.3f".to_owned()),
            V::I(123),
            V::I(123),
            V::F(2.0f64.sqrt()),
        ],
        true,
        &mut 0,
    )?;
    assert_eq!(text, V::S("00123 0007b 1.414".into()));
    Ok(())
}

#[test]
fn note_selection_tracks_cell_and_split_destinations() -> Result<()> {
    let mut m = machine();
    m.vars.resize_with(3, Array::default);
    m.cells = 3;
    m.set(0, 0, vec![V::S("first\r\nsecond".into())])?;
    let mut data = ax(
        &[
            0x2008, 0x22, 1, 0, 0x2008, 0x23, 2, 0, 0x4004, 1, 0x2008, 0x29, 1, 1, 0x4004, 1,
            0x2008, 0x24, 4, 0, 0x2008, 0x2a, 1, 0, 0x4002, 6, 0x4001, 2, 0x2008, 0x2b, 1, 0,
            0x4002, 6, 0x4002, 9,
        ],
        b"extra\0\r\n\0-\0",
    );
    data[8] = 3;
    let p = Program::parse(&data)?;
    for l in &p.lines {
        m.note(&p, None, l.op.value, &mut &l.args[..])?;
    }
    assert_eq!(m.vars[1].cells, [V::S("extra".into())]);
    assert_eq!(
        m.vars[2].cells,
        [V::S("extra".into()), V::S("second".into())]
    );
    assert_eq!(m.vars[0].cells, [V::S("extra-second".into())]);
    assert_eq!(m.stat, 1);
    assert_eq!(m.query_note(14, &[V::I(0)], false)?, V::I(1));
    assert_eq!(
        m.query_note(19, &[V::S("second".into()), V::I(2)], false)?,
        V::I(0)
    );
    Ok(())
}

#[test]
fn guest_memory_retains_binary_tail_after_snapshot() -> Result<()> {
    let mut m = machine();
    m.set(0, 0, vec![V::S("abc".into())])?;
    let mut bytes = m.block((0, 0), true)?;
    bytes[7] = 255;
    m.commit_block((0, 0), bytes.clone(), true)?;
    assert_eq!(m.vars[0].cells[0].text(), "abc");
    let restored: Machine = serde_json::from_slice(&serde_json::to_vec(&m)?)?;
    assert_eq!(restored.block((0, 0), true)?, bytes);
    assert!(memory::span(-1, 1, 64).is_err());
    assert!(memory::span(60, 5, 64).is_err());
    assert!(memory::span(1, usize::MAX, 64).is_err());
    Ok(())
}
#[test]
fn guest_paths_stay_inside_their_namespace() -> Result<()> {
    assert_eq!(files::resolve("save/slot", "../a.dat")?, "save/a.dat");
    for bad in ["../x", "/tmp/x", "C:/x", "..\\x", "//server/share"] {
        assert!(files::resolve("", bad).is_err());
    }
    assert!(files::save_path("../x").is_err());
    assert_eq!(files::resolve("a/b", "game:/save/slot")?, "save/slot");
    for bad in ["game:/../x", "game://tmp/x", "game:/C:/x"] {
        assert!(files::resolve("a/b", bad).is_err());
    }
    Ok(())
}
#[test]
fn wide_arithmetic_preserves_high_bits() -> Result<()> {
    let a = V::Wide(1 << 35);
    assert_eq!(a.clone().calc(2, V::I(3))?, V::Wide(3 << 35));
    assert_eq!(a.calc(14, V::I(33))?, V::Wide(4));
    assert_eq!(V::Wide(i64::MAX).calc(0, V::I(1))?, V::Wide(i64::MIN));
    Ok(())
}
#[test]
fn disabled_and_removed_objects_cannot_dispatch() -> Result<()> {
    let mut m = machine();
    let w = m.gfx.current();
    w.add_control(screen::Kind::Button(7, true), "Go".into(), 0, 0)?;
    let click = InputFrame {
        buttons_pressed: buttons::MOUSE_LEFT,
        ..Default::default()
    };
    assert!(matches!(
        m.gfx.input(click),
        Some(screen::Event::Jump(0, 7, true))
    ));
    m.gfx
        .current()
        .controls
        .edit(0x3b, &[V::I(0), V::I(0)], &mut m.stat)?;
    assert!(m.gfx.input(click).is_none());
    m.gfx.current().controls.edit(0x30, &[], &mut m.stat)?;
    assert!(m.gfx.input(click).is_none());
    assert_eq!(
        m.gfx
            .current()
            .add_control(screen::Kind::Button(8, false), "Next".into(), 0, 0)?,
        0
    );
    Ok(())
}

#[test]
fn addresses_are_bounded_and_survive_restore() -> Result<()> {
    let mut m = machine();
    m.vars.resize_with(3, Array::default);
    m.cells = 3;
    m.set(0, 0, vec![V::I(5), V::I(7), V::I(9)])?;
    let addr = m.pointer((0, 1), false, false)?.wide();
    assert_eq!(m.internal.strsize, 8);
    assert!(m.clone_pointer(1, addr, 12, 4).is_err());
    assert!(m.clone_pointer(1, -1, 4, 4).is_err());
    assert!(m.clone_pointer(1, 1, 4, 4).is_err());
    m.clone_pointer(1, addr, 4, 4)?;
    m.clone_pointer(2, addr, 8, 4)?;
    assert!(m.set(1, 1, vec![V::I(12)]).is_err());
    let bytes = serde_json::to_vec(&m)?;
    let mut m: Machine = serde_json::from_slice(&bytes)?;
    assert!(m.internal.addresses.valid(&m.vars));
    m.set(1, 0, vec![V::I(42)])?;
    assert_eq!(m.vars[0].cells[1], V::I(42));
    assert_eq!(m.vars[2].cells[0], V::I(42));
    m.set(0, 0, vec![V::S("changed".into())])?;
    assert!(m.pointer((1, 0), false, false).is_err());
    assert!(m.write_address(addr, b"X").is_err());
    Ok(())
}

#[test]
fn guest_window_handles_expire_on_recreation() -> Result<()> {
    let mut m = machine();
    m.gfx.initialize(false)?;
    let parent = m.gfx.handle(3);
    let instance = m.gfx.handle(4);
    let id = m.gfx.current().winobj(&[
        V::S("BUTTON".into()),
        V::S("first".into()),
        V::I(0),
        V::I(0x50000003),
    ])?;
    let child = m.gfx.child_handle(id)?;
    assert_ne!(parent, child);
    assert!(m.gfx.message(child.into(), 0xf5, 0, &V::I(0)).is_ok());
    assert_eq!(m.gfx.message(child.into(), 0xf0, 0, &V::I(0))?.0, 1);
    m.gfx.draw(42, &[V::I(0), V::I(480), V::I(300)], "")?;
    assert_eq!(m.gfx.handle(4), instance);
    assert_ne!(m.gfx.handle(3), parent);
    assert!(m.gfx.message(parent.into(), 14, 0, &V::I(0)).is_err());
    assert!(m.gfx.message(child.into(), 14, 0, &V::I(0)).is_err());
    Ok(())
}
