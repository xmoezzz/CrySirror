// SPDX-License-Identifier: MPL-2.0
use crysirror_core::state::ClientId;
use crysirror_runtime::Runtime;
use crysirror_scene::ServiceBatch;
use crysirror_wgpu::{Gpu, Renderer};
use serde_json::{Value, json};
use std::sync::Arc;

#[test]
#[ignore = "requires a real wgpu adapter"]
fn discrete_raster_operations_sample_the_correct_scene_and_logical_pixel() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    let path = dir.path().join("project.json");
    std::fs::write(&path,json!({"schema":2,"name":"raster","content_revision":"1","canvas":[800,600],"assets":"assets",
        "clients":[{"name":"app","adapter":"crysirror-script-v1","game":"fixture"}]}).to_string()).unwrap();
    let mut rt = Runtime::load(&path, &dir.path().join("state")).unwrap();
    let gpu = Arc::new(pollster::block_on(Gpu::request(&wgpu::Instance::default(), None)).unwrap());
    let mut renderer = Renderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let old = [255, 0, 0, 255];
    let fresh = [0, 0, 255, 255];
    let yellow = [255, 255, 0, 255];
    let cyan = [0, 255, 255, 255];
    let mask = rt
        .assets
        .put_surface(
            ClientId(1),
            42,
            2,
            1,
            vec![0, 0, 0, 255, 255, 255, 255, 255],
        )
        .unwrap();
    let mut run = |pattern: Value, step: u64| {
        let mut output = None;
        for (color, stripe, x, command) in [
            (old, yellow, 400, json!({"op":"end_transition"})),
            (
                fresh,
                cyan,
                368,
                json!({"op":"transition","transition":{"effect":{"kind":"raster_sequence","pattern":pattern,"steps":256},"duration_ms":2560}}),
            ),
        ] {
            let batch:ServiceBatch=serde_json::from_value(json!({"layers":[
                {"op":"put","layer":{"id":1,"order":[1,1],"rect":[0,0,800,600],"paint":{"kind":"solid","color":color}}},
                {"op":"put","layer":{"id":2,"order":[2,2],"rect":[x,0,16,600],"paint":{"kind":"solid","color":stripe}}},
                command]})).unwrap();
            rt.host.engine.submit(ClientId(1), &batch).unwrap();
            rt.host.engine.layers.tick(step * 10);
            renderer
                .set_engine_frame(rt.host.engine.frame([800, 600]).unwrap())
                .unwrap();
            renderer
                .set_transition(rt.render_transition().unwrap())
                .unwrap();
            output = Some(
                renderer
                    .capture(&rt.host.scene, &mut rt.assets, [800, 600], [0, 0, 0, 255])
                    .unwrap(),
            );
        }
        output.unwrap()
    };
    let check = |image: &image::RgbaImage, x, y, color: [u8; 4]| {
        let pixel = image.get_pixel(x, y).0;
        assert!(
            pixel.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 1),
            "at ({x},{y}) got {pixel:?} expected {color:?}"
        );
    };
    let img = run(
        json!({"kind":"blinds","columns":true,"width":16,"stagger":true}),
        2,
    );
    check(&img, 32, 0, fresh);
    check(&img, 33, 0, old);
    check(&img, 2, 450, fresh);
    let img = run(json!({"kind":"iris","start":5,"stride":10}), 10);
    check(&img, 490, 300, fresh);
    check(&img, 490, 390, old);
    check(&img, 505, 300, fresh);
    check(&img, 506, 300, old);
    let img = run(json!({"kind":"comb","columns":false,"pairs":5}), 0);
    for y in [0, 2, 8, 591, 599] {
        check(&img, 0, y, fresh);
    }
    for y in [1, 9, 10, 590, 598] {
        check(&img, 0, y, old);
    }
    let img = run(json!({"kind":"squares","half":32,"delay":1}), 1);
    check(&img, 31, 32, fresh);
    check(&img, 30, 32, old);
    check(&img, 95, 32, old);
    let img = run(json!({"kind":"diagonal","width":20,"batch":2}), 1);
    check(&img, 20, 2, fresh);
    check(&img, 17, 6, old);
    let img = run(json!({"kind":"fields","levels":2}), 1);
    check(&img, 0, 0, [127, 0, 127, 255]);
    check(&img, 1, 1, [127, 0, 127, 255]);
    check(&img, 1, 0, old);
    check(&img, 0, 1, old);
    let img = run(json!({"kind":"split_slide","stride":32}), 0);
    check(&img, 0, 0, cyan);
    check(&img, 31, 0, fresh);
    check(&img, 32, 0, old);
    check(&img, 767, 0, old);
    check(&img, 768, 0, fresh);
    let img = run(json!({"kind":"push","stride":20}), 2);
    check(&img, 39, 0, fresh);
    check(&img, 40, 0, old);
    check(&img, 440, 0, yellow);
    check(&run(json!({"kind":"mosaic"}), 9), 434, 2, yellow);
    check(&run(json!({"kind":"mosaic"}), 10), 370, 2, fresh);
    check(&run(json!({"kind":"mosaic"}), 19), 370, 2, cyan);
    let img = run(json!({"kind":"channel_sweep","stride":8,"increment":16}), 8);
    check(&img, 0, 0, [111, 0, 144, 255]);
    check(&img, 0, 68, old);
    let img = run(json!({"kind":"sweep","stride":8}), 45);
    check(&img, 10, 10, fresh);
    check(&img, 450, 10, old);
    check(&img, 240, 10, [127, 0, 126, 255]);
    let img = run(json!({"kind":"blend","start":48,"stride":16}), 5);
    check(&img, 0, 0, [127, 0, 127, 255]);
    let img = run(json!({"kind":"zoom_blend","stride":8}), 15);
    check(&img, 420, 2, [127, 127, 127, 255]);
    let img = run(json!({"kind":"drift_blend","stride":8,"offset":-256}), 15);
    check(&img, 0, 0, [127, 0, 0, 255]);
    check(&img, 272, 0, [127, 127, 127, 255]);
    check(&img, 720, 0, [0, 0, 127, 255]);
    let img = run(json!({"kind":"drift_blend","stride":8,"offset":245}), 15);
    check(&img, 251, 0, [127, 127, 127, 255]);
    check(&img, 528, 0, [127, 127, 127, 255]);
    let img = run(json!({"kind":"star","stride":5,"growth":3}), 35);
    check(&img, 570, 300, [164, 0, 89, 255]);
    check(&img, 230, 300, old);
    let img = run(
        json!({"kind":"shuffled_tiles","divisions":10,"window":16}),
        50,
    );
    let tiles: Vec<_> = (0..100)
        .map(|i| img.get_pixel(i % 10 * 80 + 24, i / 10 * 60).0)
        .collect();
    assert_eq!(tiles.iter().filter(|&&v| v == fresh).count(), 35);
    assert_eq!(tiles.iter().filter(|&&v| v == old).count(), 50);
    let rule = json!({"kind":"rule","asset":mask,"stride":8});
    let img = run(rule.clone(), 15);
    check(&img, 20, 100, [254, 0, 0, 255]);
    check(&img, 700, 100, [127, 0, 126, 255]);
    let img = run(rule, 47);
    check(&img, 20, 100, [126, 0, 127, 255]);
    check(&img, 700, 100, [0, 0, 254, 255]);
    let img = run(
        json!({"kind":"split_rows","batch":24,"split_start":20,"order_tail":0}),
        24,
    );
    let count = (0..600)
        .flat_map(|y| [img.get_pixel(0, y), img.get_pixel(799, y)])
        .filter(|p| p.0 == fresh)
        .count();
    assert_eq!(count, 600);
}
