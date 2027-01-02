//! Native argument precedence before the first script; self-authored data only.
use crysirror_core::service::InputFrame;
use crysirror_runtime::{AdapterRegistry, Runtime};
use serde_json::json;

#[test]
fn player_arguments_override_embedded_defaults_before_startup() {
    let temp = tempfile::tempdir().unwrap();
    let assets = temp.path().join("game");
    std::fs::create_dir(&assets).unwrap();
    let mut exe = b"MZ fixture XOPT_EMBED_AREA_".to_vec();
    exe.extend(128u32.to_le_bytes());
    exe.extend(b"debugwin=\"yes\"\nremain=\"embedded\"\0\0");
    std::fs::write(assets.join("game.exe"), exe).unwrap();
    std::fs::write(
        assets.join("startup.tjs"),
        r#"
        if (System.getArgument("-debugwin") !== "no") throw "wrong player override";
        if (System.getArgument("-remain") !== "embedded") throw "lost executable default";
        if (System.getArgument("-label") !== "with spaces") throw "lost argument text";
        if (System.getArgument("-absent") !== void) throw "invented absent argument";
        System.setArgument("-debugwin", "yes");
        if (System.getArgument("-debugwin") !== "yes") throw "native mutation failed";
        Plugins.link("win32dialog.dll");
        var answer = (new WIN32Dialog()).open();
        if (answer !== 0) throw "unmapped dialog answered " + answer;
        Debug.message("native startup arguments passed");
    "#,
    )
    .unwrap();
    let project = serde_json::from_value(json!({"schema":2,"name":"arguments",
        "content_revision":"1","assets":"game","canvas":[640,480],
        "clients":[{"name":"game","game":"authored","adapter":"krkr","config":{
            "canvas":[640,480],"executable":"game.exe",
            "arguments":{"-debugwin":"no","-label":"with spaces"}}}]}))
    .unwrap();
    let mut registry = AdapterRegistry::default();
    crysirror_krkr::register(&mut registry).unwrap();
    let mut rt =
        Runtime::with_asset_root(project, &assets, &temp.path().join("state"), registry).unwrap();
    rt.tick(0, InputFrame::default()).unwrap();
    let info = rt.inspect();
    let log = info["sessions"][0]["native"]["log_tail"].to_string();
    assert!(log.contains("native startup arguments passed"), "{log}");
    assert!(
        log.contains("WIN32Dialog.open: no installed template"),
        "{log}"
    );
}

#[test]
fn malformed_and_oversized_native_arguments_are_rejected() {
    for arguments in [
        json!({"debugwin":"no"}),
        json!({"-bad name":"value"}),
        json!({"-bad":"has\0nul"}),
        json!({"-large":"x".repeat(4097)}),
    ] {
        let cfg: crysirror_krkr::Config = serde_json::from_value(json!({
            "canvas":[640,480],"arguments":arguments}))
        .unwrap();
        assert!(cfg.validate().is_err());
    }
    let arguments: serde_json::Map<String, serde_json::Value> =
        (0..65).map(|i| (format!("-a{i}"), json!("v"))).collect();
    let cfg: crysirror_krkr::Config = serde_json::from_value(json!({
        "canvas":[640,480],"arguments":arguments}))
    .unwrap();
    assert!(cfg.validate().is_err());
}

/// krkrz option stock: command line > `<datapath>/<exe>.cfu` > `<exe>.cf` >
/// embedded area. The `.cfu` is written by the game itself (KAGEX
/// changeUserConf) in one session and read before the next one's startup.
#[test]
fn configuration_files_layer_between_embedded_and_player_arguments() {
    let temp = tempfile::tempdir().unwrap();
    let assets = temp.path().join("game");
    std::fs::create_dir(&assets).unwrap();
    let mut exe = b"MZ fixture XOPT_EMBED_AREA_".to_vec();
    exe.extend(128u32.to_le_bytes());
    exe.extend(b"a=\"embedded\"\nb=\"embedded\"\nc=\"embedded\"\nd=\"embedded\"\0\0");
    std::fs::write(assets.join("game.exe"), exe).unwrap();
    std::fs::write(assets.join("game.cf"), b"; comment\r\nb=\"cf\"\r\nc=cf\r\nd=cf\r\n").unwrap();
    std::fs::write(
        assets.join("startup.tjs"),
        r#"
        if (System.getArgument("-a") !== "embedded") throw "embedded lost";
        if (System.getArgument("-b") !== "cf") throw "cf ignored";
        if (System.getArgument("-d") !== "player") throw "player not first";
        if (Storages.isExistentStorage(System.dataPath + "game.cfu")) {
            if (System.getArgument("-c") !== "user") throw "cfu ignored";
            Debug.message("second session");
        } else {
            if (System.getArgument("-c") !== "cf") throw "cf value";
            Plugins.link("savestruct.dll");
            ["c=\"user\"", "d=\"user\""].save2(System.dataPath + "game.cfu");
            Debug.message("first session");
        }
    "#,
    )
    .unwrap();
    for marker in ["first session", "second session"] {
        let project = serde_json::from_value(json!({"schema":2,"name":"config files",
            "content_revision":"1","assets":"game","canvas":[640,480],
            "clients":[{"name":"game","game":"authored","adapter":"krkr","config":{
                "canvas":[640,480],"executable":"game.exe","arguments":{"-d":"player"}}}]}))
        .unwrap();
        let mut registry = AdapterRegistry::default();
        crysirror_krkr::register(&mut registry).unwrap();
        let mut rt =
            Runtime::with_asset_root(project, &assets, &temp.path().join("state"), registry).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            rt.tick(1, InputFrame::default()).unwrap();
            let log = rt.inspect()["sessions"][0]["native"]["log_tail"].to_string();
            if log.contains(marker) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "{}", rt.inspect());
            std::thread::yield_now();
        }
    }
}

/// Scripts tell KiriKiri 2 from KiriKiri Z by `kirikiriz` and by the classes
/// that only one of them has.
#[test]
fn a_kirikiri2_program_gets_the_kirikiri2_classes() {
    let run = |core: &str, script: &str| {
        let temp = tempfile::tempdir().unwrap();
        let assets = temp.path().join("game");
        std::fs::create_dir(&assets).unwrap();
        let mut exe = b"MZ fixture ".to_vec();
        exe.extend(core.encode_utf16().flat_map(u16::to_le_bytes));
        std::fs::write(assets.join("game.exe"), exe).unwrap();
        std::fs::write(assets.join("startup.tjs"), script).unwrap();
        let project = serde_json::from_value(json!({"schema":2,"name":"core",
            "content_revision":"1","assets":"game","canvas":[640,480],
            "clients":[{"name":"game","game":"authored","adapter":"krkr","config":{
                "canvas":[640,480],"executable":"game.exe"}}]}))
        .unwrap();
        let mut registry = AdapterRegistry::default();
        crysirror_krkr::register(&mut registry).unwrap();
        let mut rt =
            Runtime::with_asset_root(project, &assets, &temp.path().join("state"), registry)
                .unwrap();
        rt.tick(0, InputFrame::default()).unwrap();
        let log = rt.inspect()["sessions"][0]["native"]["log_tail"].to_string();
        assert!(log.contains("core checked"), "{log}");
    };
    run(
        "吉里吉里[きりきり] 2 実行コア version %1 ( TJS version %2 )",
        r#"
        @if(kirikiriz)
        throw "KiriKiri Z branch";
        @endif
        if (Debug.controller.visible) throw "controller window";
        var w = new Window();
        var d = w.drawDevice;
        if (!(d instanceof "PassThroughDrawDevice")) throw "first device";
        if (d.preferredDrawer != Window.PassThroughDrawDevice.dtNone) throw "preferred type";
        d.preferredDrawer = d.dtDBDD;
        d.recreate();
        if (d.preferredDrawer != 3 || d.drawer == d.dtNone) throw "drawer type";
        w.drawDevice = new Window.PassThroughDrawDevice();
        if (w.drawDevice == d) throw "second device";
        Debug.message("core checked");
        "#,
    );
    for (names, expected) in [
        ("startup.tjs BasicDrawDevice", "undefined"),
        ("startup.tjs BasicDrawDevice OGLDrawDevice", "Object"),
    ] {
        let script = format!(
            r#"if (typeof Window.OGLDrawDevice != "{expected}") throw "GPU device";
            Debug.message("core checked");"#
        );
        run(&format!("吉里吉里Z 実行コア/%1 {names}"), &script);
    }
    run(
        "吉里吉里Z 実行コア/%1",
        r#"
        var z = false;
        @if(kirikiriz)
        z = true;
        @endif
        if (!z) throw "KiriKiri 2 branch";
        if (typeof Debug.controller != "undefined") throw "controller";
        if (typeof Window.PassThroughDrawDevice != "undefined") throw "device class";
        if (!((new Window()).drawDevice instanceof "BasicDrawDevice")) throw "first device";
        // The compatibility scripts of both engines do this.
        Window.PassThroughDrawDevice = %[dtNone:0, dtDrawDib:1];
        if (!((new Window()).drawDevice instanceof "BasicDrawDevice")) throw "device after the dictionary";
        Debug.message("core checked");
        "#,
    );
}
