// SPDX-License-Identifier: MPL-2.0
use super::*;

const TABLE:&[u8]=b"#anime_text\r\n#init atlas.bmp,2,2\r\n#frame 0,0,0,2,-5,255,1\n#frame 0,1,1,10,3,80,2 // hold\n";

fn run(speed: i32, looping: i32, anchor: i32) -> State {
    let mut record = crate::tests::node(9, 10, 97, b"");
    for (arg, field) in [anchor, 3, 2, 4, 0, 0, 0, 0, speed, 0, 0, looping]
        .iter()
        .zip(record[16..144].chunks_exact_mut(4))
    {
        field.copy_from_slice(&arg.to_le_bytes());
    }
    let mut script = Script::new([NEKO_HEADER, &1u32.to_le_bytes(), &record].concat()).unwrap();
    script.anime2.0.insert(
        script.nodes[&9].branches_at,
        Ok(Definition::parse(TABLE).unwrap()),
    );
    let mut s = State::default();
    s.pc = 9;
    s.neko.canvas = [1280, 720];
    assert!(matches!(script.step(&mut s),Ok(Output::Picture(4,n)) if n=="atlas.bmp"));
    s.scene.pictures.insert(4, "atlas.bmp".into());
    let sp = s.scene.sprites.get_mut(&4).unwrap();
    sp.size = Some([100, 60]);
    s.neko.sized(4, sp).unwrap();
    s
}

fn draw(s: &State) -> serde_json::Value {
    let mut layers = s.scene.layers([1280, 720]);
    s.neko.decorate(&s.scene, &mut layers, [1280, 720]);
    layers.remove(&100006).unwrap()
}

#[test]
fn anime2_full_atlas_anchor_cell_uv_alpha_and_end_release() {
    let mut s = run(500, 0, 2);
    let first = draw(&s);
    // (1280-100)/2 +3-256 +2, 720-60+2-5
    assert_eq!(first["rect"], json!([339, 657, 50, 30]));
    assert_eq!(first["uv"], json!([0., 0., 0.5, 0.5]));
    s.neko.actions.advance(&mut s.scene);
    assert_eq!(draw(&s), first);
    s.neko.actions.advance(&mut s.scene);
    let second = draw(&s);
    assert_eq!(second["rect"], json!([347, 665, 50, 30]));
    assert_eq!(second["uv"], json!([0.5, 0.5, 1., 1.]));
    assert_eq!(second["paint"]["tint"][3], 80);
    for _ in 0..3 {
        s.neko.actions.advance(&mut s.scene);
    }
    assert_eq!(draw(&s), second);
    s.neko.actions.advance(&mut s.scene);
    assert!(!s.scene.pictures.contains_key(&4));
    assert!(!s.neko.actions.anime2.contains_key(&4));
}

#[test]
fn anime2_carries_fractional_time_across_save_and_multiple_wraps() {
    let mut s = run(3500, 1, 0);
    s.neko.actions.advance(&mut s.scene);
    assert_eq!(draw(&s)["rect"], json!([5, -3, 50, 30]));
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    assert!(s.neko.scene_valid());
    s.neko.actions.advance(&mut s.scene);
    assert_eq!(draw(&s)["rect"], json!([13, 5, 50, 30]));
}

#[test]
fn anime2_rejects_nonprogressing_and_unknown_sheet_records() {
    for row in ["0,1,1,0,0,255,0", "1,1,1,0,0,255,1", "0,1"] {
        assert!(
            Definition::parse(format!("#anime_text\n#init atlas.bmp 1 1\n#frame {row}").as_bytes())
                .is_err()
        );
    }
}

struct Files;
impl ClientStorage for Files {
    fn list(&self, mount: Mount, path: &str) -> crysirror_core::Result<Vec<String>> {
        assert_eq!(mount, Mount::Asset);
        let names: &[&str] = match path {
            "" => &["Pack"],
            "Pack" => &["Graph", "N"],
            "Pack/Graph" => &["A.BMP", "B.BMP"],
            _ => return Err(crysirror_core::Error::NotFound),
        };
        Ok(names.iter().map(|v| v.to_string()).collect())
    }
    fn read(&self, path: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
        let (w,h)=match path.relative(){
            "Pack/N"=>return Ok(b"#anime_text\n#init a.bmp 2 2\n#init b.bmp 4 2\n#frame 0,0,1,0,0,25,1\n#frame 1,99,-3,5,7,240,1".to_vec()),
            "Pack/Graph/A.BMP"=>(100u32,60u32),
            "Pack/Graph/B.BMP"=>(163,80),
            _=>return Err(crysirror_core::Error::NotFound),
        };
        let mut header = vec![0; 26];
        header[..2].copy_from_slice(b"BM");
        header[18..22].copy_from_slice(&w.to_le_bytes());
        header[22..26].copy_from_slice(&h.to_le_bytes());
        Ok(header)
    }
    fn remove(&self, _: &VfsPath) -> crysirror_core::Result<()> {
        panic!()
    }
    fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> crysirror_core::Result<()> {
        panic!()
    }
}

fn script(blend: i32) -> Script {
    let mut record = crate::tests::node(9, 10, 97, b"");
    for (arg, field) in [1, 0, 0, 4, 0, 0, 0, 0, 1000, 0, blend, 1]
        .iter()
        .zip(record[16..144].chunks_exact_mut(4))
    {
        field.copy_from_slice(&arg.to_le_bytes());
    }
    Script::new([NEKO_HEADER, &1u32.to_le_bytes(), &record].concat()).unwrap()
}
fn multi(blend: i32) -> State {
    let mut p = script(blend);
    p.load_anime2(&Files, &["Pack".into()]);
    let mut s = State::default();
    s.pc = 9;
    s.neko.canvas = [1280, 720];
    let Output::Picture(4, path) = p.step(&mut s).unwrap() else {
        panic!()
    };
    assert_eq!(path, "Pack/Graph/A.BMP");
    s.scene.pictures.insert(4, path);
    let sp = s.scene.sprites.get_mut(&4).unwrap();
    sp.size = Some([100, 60]);
    s.neko.sized(4, sp).unwrap();
    s
}

#[test]
fn anime2_mount_lookup_and_cross_sheet_change_keep_first_anchor() {
    let mut s = multi(0);
    let before = draw(&s);
    assert_eq!(before["paint"]["asset"], "Pack/Graph/A.BMP");
    assert_eq!(before["rect"], json!([590, 660, 50, 30]));
    assert_eq!(before["paint"]["tint"][3], 25);
    s.neko.actions.advance(&mut s.scene);
    s.neko = serde_json::from_slice(&serde_json::to_vec(&s.neko).unwrap()).unwrap();
    assert!(s.neko.scene_valid());
    let next = draw(&s);
    assert_eq!(next["paint"]["asset"], "Pack/Graph/B.BMP");
    assert_eq!(next["rect"], json!([595, 667, 40, 40]));
    assert_eq!(next["uv"], json!([0.75, 0., 1., 0.5]));
    assert_eq!(next["paint"]["tint"][3], 240);
    s.neko.actions.advance(&mut s.scene);
    assert_eq!(draw(&s), before);
}

#[test]
fn anime2_skip_removes_only_target_before_resource_lookup() {
    let mut s = multi(0);
    s.scene.pictures.insert(12, "keep.bmp".into());
    s.neko.anime_skip = true;
    s.pc = 9;
    let p = script(0);
    assert!(matches!(p.step(&mut s), Ok(Output::Continue)));
    assert_eq!(s.pc, 10);
    assert!(!s.scene.sprites.contains_key(&4));
    assert!(!s.scene.pictures.contains_key(&4));
    assert!(!s.neko.actions.anime2.contains_key(&4));
    assert!(s.scene.pictures.contains_key(&12));
    s.pc = 9;
    s.neko.anime_skip = false;
    assert!(p.step(&mut s).is_err());
}

#[test]
fn anime2_nonstandard_modes_use_source_color_factors() {
    for (mode, op) in [(1, "add"), (2, "subtract")] {
        let mut s = multi(mode);
        for _ in 0..2 {
            let layer = draw(&s);
            assert_eq!(layer["blend"], op);
            assert_eq!(layer["paint"]["tint"][3], 255);
            assert_eq!(layer["filter"]["program"]["glsl"], SQUARE);
            s.neko.actions.advance(&mut s.scene);
        }
    }
}

#[test]
fn fade_applies_sheet_offsets_once_and_advances_only_the_incoming_cell() {
    let mut s = run(1000, 1, 2);
    let canvas = [1280, 720];
    let mut shown = s.scene.layers(canvas);
    s.neko.decorate(&s.scene, &mut shown, canvas);
    s.neko.media_transition(&mut s.scene, 1, 500, &shown);
    s.neko.actions.advance(&mut s.scene);
    s.scene.animate(50);
    let mut layers = s.scene.layers(canvas);
    s.neko.decorate(&s.scene, &mut layers, canvas);
    assert_eq!(layers[&100006], shown[&100006]);
    assert_eq!(layers[&400006]["rect"], json!([347, 665, 50, 30]));
    assert_eq!(layers[&400006]["uv"], json!([0.5, 0.5, 1., 1.]));
    assert_eq!(layers[&400006]["paint"]["tint"][3], 80);
}
