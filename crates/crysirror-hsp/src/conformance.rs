// SPDX-License-Identifier: MPL-2.0
//! Optional compiler-backed checks. The fixture sources are the only guest
//! programs executed by the external tools. No game data is used here.
use super::*;
use std::{cell::RefCell, collections::BTreeSet, path::PathBuf, process::Command};
thread_local! {
 static OPS:RefCell<BTreeSet<(u16,u16)>>=const{RefCell::new(BTreeSet::new())};
 static MESSAGES:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};
}
pub fn observe(t: Token) {
    if matches!(t.kind,8..=11|13..=19) || t.kind == 5 && t.value as u16 == 65535 {
        OPS.with_borrow_mut(|v| v.insert((t.kind, t.value as u16)));
    }
}
pub fn message(s: String) {
    MESSAGES.with_borrow_mut(|v| v.push(s));
}
// A generated, unskinned GPB triangle and a single diffuse material.
fn bundle_fixture(game: &std::path::Path) -> Result<()> {
    fn word(b: &mut Vec<u8>, v: u32) {
        b.extend(v.to_le_bytes());
    }
    fn name(b: &mut Vec<u8>, s: &str) {
        word(b, s.len() as u32);
        b.extend(s.as_bytes());
    }
    let mut b = b"\xabGPB\xbb\r\n\x1a\n\x01\x05".to_vec();
    word(&mut b, 4);
    let mut offsets = vec![];
    for (key, kind) in [
        ("__SCENE__", 1),
        ("piece", 2),
        ("surface", 34),
        ("__Animations__", 3),
    ] {
        name(&mut b, key);
        word(&mut b, kind);
        offsets.push(b.len());
        word(&mut b, 0);
    }
    let scene = b.len();
    word(&mut b, 1);
    word(&mut b, 1);
    for v in glam::Mat4::from_translation(glam::Vec3::X).to_cols_array() {
        b.extend(v.to_le_bytes());
    }
    b.extend([0; 10]);
    name(&mut b, "#surface");
    b.push(0);
    word(&mut b, 1);
    name(&mut b, "paint");
    b.extend([0; 16]);
    let mesh = b.len();
    for v in [3, 1, 3, 2, 3, 8, 2, 96] {
        word(&mut b, v);
    }
    for [x, y] in [[-4f32, -4.], [4., -4.], [0., 4.]] {
        for f in [x, y, 0., 0., 0., 1., 0., 0.] {
            b.extend(f.to_le_bytes())
        }
    }
    b.extend([0; 40]);
    for v in [1, 4, 0x1403, 6] {
        word(&mut b, v);
    }
    b.extend([0, 0, 1, 0, 2, 0]);
    let animation = b.len();
    word(&mut b, 1);
    name(&mut b, "animations");
    word(&mut b, 1);
    name(&mut b, "piece");
    for v in [9, 2, 10, 110, 6] {
        word(&mut b, v);
    }
    for v in [1f32, 0., 0., 6., 0., 0.] {
        b.extend(v.to_le_bytes());
    }
    for v in [0, 0, 1, 1] {
        word(&mut b, v);
    }
    for (pos, value) in offsets.into_iter().zip([scene, scene + 4, mesh, animation]) {
        b[pos..pos + 4].copy_from_slice(&(value as u32).to_le_bytes());
    }
    let mat = "material paint : colored\n{\nu_diffuseColor = 1,0,0,1\nu_ambientColor = 1,1,1\n}\n";
    std::fs::write(game.join("triangle.material"), mat)?;
    std::fs::write(game.join("triangle.gpb"), &b)?;
    b.pop();
    assert!(gp::bundle::Bundle::decode(&b, mat, "", "", &|| Ok(())).is_err());
    Ok(())
}
fn compile(tools: &std::path::Path, game: &std::path::Path, name: &str) -> Result<PathBuf> {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/programs")
        .join(format!(
            "{}.hsp",
            name.strip_prefix("win32_").unwrap_or(name)
        ));
    let source = if let Some(base) = name.strip_prefix("dll_") {
        let temp = game.join("obaq_test.hsp");
        let src = source.with_file_name(format!("{base}.hsp"));
        std::fs::write(
            &temp,
            std::fs::read_to_string(src)?.replace("hsp3dish.as", "obaq.as"),
        )?;
        temp
    } else if matches!(name, "web" | "sockets" | "socket_peer") {
        game.join(format!("{name}.hsp"))
    } else {
        source
    };
    if name == "programmable" {
        std::fs::write(
            game.join("quad.vert"),
            "attribute vec3 a_position; attribute vec2 a_texCoord; attribute vec4 a_color; uniform mat4 u_projectionMatrix; varying vec2 v_texCoord; varying vec4 v_color; void main(){ gl_Position=u_projectionMatrix*vec4(a_position,1);v_texCoord=a_texCoord;v_color=a_color;}",
        )?;
        std::fs::write(
            game.join("filter.frag"),
            r#"uniform sampler2D u_diffuseTexture;
varying vec2 v_texCoord;
varying vec4 v_color;
#ifdef TINT
uniform vec4 u_factor;
#endif
void main(){ gl_FragColor=texture2D(u_diffuseTexture,v_texCoord)*v_color*u_factor; }
"#,
        )?;
    }
    if name == "bundle" {
        bundle_fixture(game)?;
    }
    if name == "media" {
        let mut bytes=b"RIFF\x64\x1f\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data\x40\x1f\0\0".to_vec();
        bytes.resize(8044, 0);
        std::fs::write(game.join("test clip.wav"), bytes)?;
    }
    if name == "mesh" {
        let img = crysirror_image::ImageSurface {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 255, 0, 255],
        };
        std::fs::write(game.join("tiles.png"), crysirror_image::encode_png(&img)?)?;
    }
    let file = game.join("start.ax");
    let mut compiler = Command::new(tools.join("hspcmp"));
    if name.starts_with("win32_") {
        compiler.arg("-x");
    }
    if name == "branch" {
        compiler.arg("-d");
    }
    let build = compiler
        .current_dir(tools)
        .args(["-i", "-u"])
        .arg(format!("-o{}", file.display()))
        .arg(source)
        .output()?;
    ensure!(
        build.status.success() && file.is_file(),
        "compiler {}",
        String::from_utf8_lossy(&build.stdout)
    );
    Ok(file)
}
// Feed both runtimes identical data from a local, short-lived peer. Verify
// the transmitted bytes separately from the guest's printed results.
fn echo_peer(listener: &std::net::TcpListener) -> Result<std::thread::JoinHandle<Result<()>>> {
    let socket = listener.try_clone()?;
    Ok(std::thread::spawn(move || {
        use std::io::{Read, Write};
        use std::time::{Duration, Instant};
        let start = Instant::now();
        loop {
            match socket.accept() {
                Ok((mut connection, _)) => {
                    connection.set_nonblocking(false)?;
                    connection.set_read_timeout(Some(Duration::from_secs(4)))?;
                    connection.set_write_timeout(Some(Duration::from_secs(4)))?;
                    connection.write_all(b"ABCX\0Y\0")?;
                    let mut bytes = [0; 6];
                    connection.read_exact(&mut bytes)?;
                    ensure!(&bytes == b"ZX\0YOK", "unexpected socket bytes {bytes:?}");
                    return Ok(());
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(4) =>
                {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }))
}
fn execute(name: &str, expected: Option<&str>) -> Result<()> {
    let tools = PathBuf::from(std::env::var("HSP_TOOLS")?).canonicalize()?;
    let game = tempfile::tempdir()?;
    let state = tempfile::tempdir()?;
    let listener = if name == "web" {
        let server = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        server.set_nonblocking(true)?;
        std::fs::write(
            game.path().join("web.hsp"),
            include_str!("../tests/programs/web.hsp")
                .replace("PORT", &server.local_addr()?.port().to_string()),
        )?;
        Some(server)
    } else {
        None
    };
    let peer = if name == "socket_peer" {
        let server = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        server.set_nonblocking(true)?;
        std::fs::write(
            game.path().join("socket_peer.hsp"),
            include_str!("../tests/programs/socket_peer.hsp")
                .replace("PORT", &server.local_addr()?.port().to_string()),
        )?;
        Some(server)
    } else {
        None
    };
    let socket_port = if name == "sockets" {
        let port = std::net::TcpListener::bind(("127.0.0.1", 0))?
            .local_addr()?
            .port();
        std::fs::write(
            game.path().join("sockets.hsp"),
            include_str!("../tests/programs/sockets.hsp")
                .replace("PORT", &port.to_string())
                .replace("DENIED", &(port ^ 1).to_string()),
        )?;
        Some(port)
    } else {
        None
    };
    let file = compile(&tools, game.path(), name)?;
    if matches!(name, "lang" | "mixed") {
        std::fs::write(
            game.path().join("strings.strmap"),
            b"&&&&dsmap:6,0,3501\r\nPear\r\n&&&&dsmap:3,6,12\r\nUnknown\r\n",
        )?;
    }
    if name == "pack" {
        for (name, bytes) in [("one.dpm", "north"), ("two.dpm", "west")] {
            let mut b = vec![0u8; 80];
            b[..4].copy_from_slice(b"DPM2");
            b[4] = 1;
            b[8] = 64;
            b[12] = 80;
            b[36] = 1;
            b[40] = bytes.len() as u8;
            b[65..73].copy_from_slice(if name == "one.dpm" {
                b"data.txt"
            } else {
                b"else.txt"
            });
            b.extend_from_slice(bytes.as_bytes());
            std::fs::write(game.path().join(name), b)?;
        }
        std::fs::write(game.path().join("loose.txt"), b"next")?;
    }
    if name == "chain" {
        let child = tempfile::tempdir()?;
        let file = compile(&tools, child.path(), "child")?;
        std::fs::copy(file, game.path().join("child.ax"))?;
    }
    let want = if let Some(s) = expected {
        s.to_string()
    } else {
        let reference = tempfile::tempdir()?;
        std::fs::copy(&file, reference.path().join("start.ax"))?;
        if matches!(name, "lang" | "mixed") {
            std::fs::copy(
                game.path().join("strings.strmap"),
                reference.path().join("strings.strmap"),
            )?;
        }
        if name == "pack" {
            for item in ["one.dpm", "two.dpm", "loose.txt"] {
                std::fs::copy(game.path().join(item), reference.path().join(item))?;
            }
        }
        let native_peer = peer.as_ref().map(echo_peer).transpose()?;
        let run = Command::new(tools.join("hsp3cl"))
            .current_dir(reference.path())
            .arg("start.ax")
            .output()?;
        ensure!(
            run.status.success(),
            "console {}",
            String::from_utf8_lossy(&run.stdout)
        );
        if let Some(job) = native_peer {
            job.join()
                .map_err(|_| anyhow::anyhow!("native TCP peer failed"))??;
        }
        String::from_utf8(run.stdout)?
    };
    let canvas = Program::parse(&std::fs::read(file)?)?.canvas(&[]);
    let mut registry = AdapterRegistry::default();
    register(&mut registry)?;
    let project = json!({"schema":2,"name":"Fixture","content_revision":"1","assets":"game","canvas":canvas,
 "clients":[{"name":"game","game":"local-installed","adapter":"hsp","config":{"entry":"start.ax","canvas":canvas}}]});
    let mut rt = crysirror_runtime::Runtime::with_asset_root(
        serde_json::from_value(project)?,
        game.path(),
        state.path(),
        registry,
    )?;
    if name == "launch_url" {
        rt.host.desktop_provider = Some(Arc::new(VerifyUrl));
    }
    if let Some(server) = &listener {
        let client = rt.client_id("game")?;
        rt.host
            .grant_http_origin(client, &format!("http://{}", server.local_addr()?))?;
    }
    let runtime_peer = if let Some(server) = &peer {
        let client = rt.client_id("game")?;
        rt.host.set_local_tcp_grant(
            client,
            server.local_addr()?.port(),
            crysirror_core::service::TcpRole::Connect,
            true,
        )?;
        Some(echo_peer(server)?)
    } else {
        None
    };
    if let Some(port) = socket_port {
        use crysirror_core::service::TcpRole;
        let client = rt.client_id("game")?;
        ensure!(
            rt.host
                .begin_local_tcp(client, port, TcpRole::Connect)
                .is_err(),
            "ambient TCP grant"
        );
        rt.host
            .set_local_tcp_grant(client, port, TcpRole::Listen, true)?;
        ensure!(
            rt.host
                .begin_local_tcp(client, port, TcpRole::Connect)
                .is_err(),
            "listen grants outgoing TCP"
        );
        rt.host
            .set_local_tcp_grant(client, port, TcpRole::Listen, false)?;
        ensure!(
            rt.host
                .begin_local_tcp(client, port, TcpRole::Listen)
                .is_err(),
            "revoked TCP grant"
        );
        rt.host
            .set_local_tcp_grant(client, port, TcpRole::Listen, true)?;
        rt.host
            .set_local_tcp_grant(client, port, TcpRole::Connect, true)?;
    }
    MESSAGES.with_borrow_mut(Vec::clear);
    if name == "editor" {
        rt.host.text_input.set_presenter_available(true);
        rt.host.text_input.focus(true);
    }
    let mut restored = false;
    for i in 0..500 {
        let mut f = InputFrame::default();
        if name == "keys" {
            use crysirror_core::service::{InputSourcesFrame, extended_keys};
            f.buttons_down = buttons::KEY_H | buttons::KEY_L | buttons::KEY_Z | buttons::KEY_D;
            rt.host.publish_input_sources(InputSourcesFrame {
                keyboard_pointer: f,
                extended_keys: extended_keys::KEY_X,
                ..Default::default()
            })?;
        }
        if name == "messages" {
            if i == 55 {
                f.buttons_pressed = buttons::MOUSE_RIGHT;
                f.buttons_down = buttons::MOUSE_RIGHT;
                f.pointer_x = 11;
                f.pointer_y = 22;
            }
            if i == 68 {
                ensure!(rt.request_close(), "close interrupt not registered");
            }
        }
        if name == "dialogs" && matches!(i, 55 | 65 | 70) {
            f.buttons_pressed = if i == 65 {
                buttons::RIGHT
            } else {
                buttons::ENTER
            };
            f.buttons_down = f.buttons_pressed;
        }
        if name == "editor" {
            match i {
                55 | 63 | 70 | 78 => {
                    f.buttons_pressed = buttons::MOUSE_LEFT;
                    f.pointer_x = 20;
                    f.pointer_y = match i {
                        55 => 15,
                        63 => 45,
                        70 => 85,
                        _ => 155,
                    };
                }
                58 => ensure!(rt.host.text_input.commit("あBCX")?, "no edit focus"),
                59 => f.buttons_pressed = buttons::BACKSPACE,
                66 => ensure!(rt.host.text_input.commit("42")?, "no numeric focus"),
                72 => ensure!(rt.host.text_input.commit("line")?, "no multiline focus"),
                73 => f.buttons_pressed = buttons::ENTER,
                74 => ensure!(rt.host.text_input.commit("two")?, "multiline focus lost"),
                _ => {}
            }
        }
        if name == "scroll" && matches!(i, 55 | 65) {
            f.buttons_pressed = if i == 55 {
                buttons::WHEEL_UP
            } else {
                buttons::WHEEL_DOWN
            };
        }
        if name == "irq" {
            f.buttons_pressed = match i {
                60 => buttons::ENTER,
                80 => buttons::MOUSE_LEFT,
                _ => 0,
            };
            f.buttons_down = f.buttons_pressed;
        }
        if name == "control_event" && (55..=56).contains(&i) {
            f.pointer_x = 16;
            f.pointer_y = 8;
            if i == 55 {
                f.buttons_down = buttons::MOUSE_LEFT;
                f.buttons_pressed = f.buttons_down;
            }
        }
        if name == "widgets" && matches!(i, 55 | 65 | 75) {
            f.buttons_pressed = buttons::MOUSE_LEFT;
            f.pointer_x = 16;
            f.pointer_y = match i {
                55 => 16,
                65 => 73,
                _ => 162,
            };
        }
        rt.tick(16, f)?;
        if let Some(server) = &listener
            && let Ok((mut stream, _)) = server.accept()
        {
            use std::io::{Read, Write};
            stream.set_nonblocking(false)?;
            stream.set_read_timeout(Some(std::time::Duration::from_secs(2)))?;
            let mut buf = Vec::new();
            while !buf.ends_with(b"\r\n\r\na=b") {
                let mut chunk = [0; 1024];
                let n = stream.read(&mut chunk)?;
                ensure!(n > 0 && buf.len() < 8192, "invalid fixture POST");
                buf.extend_from_slice(&chunk[..n]);
            }
            ensure!(
                buf.starts_with(b"POST /test ")
                    && String::from_utf8_lossy(&buf)
                        .to_ascii_lowercase()
                        .contains("application/x-www-form-urlencoded"),
                "unexpected form request"
            );
            stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nA\0B",
            )?;
        }
        if rt.all_halted() {
            break;
        }
        if i >= 40 && !restored && expected.is_some() {
            // File jobs can outlive a fixed tick even on a local disk.
            // HTTP progresses through guest polling rather than the
            // preparation API. Wait for its final observation too.
            let waiting_web = matches!(name, "web" | "sockets")
                && MESSAGES.with_borrow(|v| v.len()) < want.lines().count();
            if !waiting_web && !rt.poll_vm_preparations()? {
                let snap = rt.snapshot()?;
                rt.restore(&snap)?;
                restored = true;
            }
        }
        if i >= 90 && restored {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    ensure!(
        rt.all_halted() || (restored && name != "chain"),
        "did not halt"
    );
    if let Some(job) = runtime_peer {
        job.join()
            .map_err(|_| anyhow::anyhow!("runtime TCP peer failed"))??;
    }
    let got = MESSAGES.with_borrow(|v| v.join("\n"));
    ensure!(
        got.replace("\r\n", "\n") == want.replace("\r\n", "\n").trim_end_matches('\n'),
        "got {got:?}, want {want:?}"
    );
    Ok(())
}
#[test]
#[ignore = "set HSP_TOOLS to the directory containing hspcmp, hsp3cl and common"]
fn compiler_conformance() -> Result<()> {
    let mut errors = vec![];
    let cases = [
        "guestptr", "mod", "aliases", "class", "obj", "memory", "records", "math", "loops", "sort",
        "receiver", "wide", "finish", "cleanup", "refer", "io", "paths", "errors", "branch", "vp",
        "vptype", "profile", "lang", "fixed", "mixed", "pack", "flex",
    ];
    for name in cases {
        if let Err(e) = execute(name, None) {
            errors.push(format!("{name} {e:#}"))
        }
    }
    ensure!(errors.is_empty(), "{errors:#?}");
    OPS.with_borrow(|v| eprintln!("console {v:?}"));
    execute("socket_peer", None).context("loopback TCP differential")?;
    for (case, want) in [
        (
            "media",
            "1\n0\n0\n1\n0\nstopped\nplaying\npaused\nplaying\nstopped\n-1",
        ),
        (
            "automation",
            "0\n6\n1\n0\n1\n42\n-1\n0\n0\n1\n73\n0\n7\n8195\n3\n20\n12\n20\nABCD\n0",
        ),
        ("control_event", "0\nPress\n-605\n1\n12\n4\n6\n-607\n-600"),
        ("keys", "1\n1\n1\n71680\n0\n4096"),
        (
            "win32_guestptr",
            "16\n4\n3\n77\n123\n77\n99\n99\n6513249\naZc",
        ),
        (
            "win32_guestwindows",
            "1\n1\n1\n1\n5\n1\n7\n101\n0\n7\n1\n0\n1",
        ),
        ("launch_url", "opened\n14"),
        ("indirect", "7\ngame:/.\n8"),
        ("devicefile", "0\nOK\n101\n-1"),
        ("guestwindows", "1\n1\n1\n1\n5\n1\n7\n101\n0\n7\n1\n0\n1"),
        ("appconfig", "game:/.\\Test\\prefs.cfg\n1\n27"),
        (
            "vector_slots",
            "3\n0\n4\n0\n5\n0\n9\n5\n0\n5\n0\n7\n0\n9\n0\n9\n77\n10\n0\n24\n77\n88",
        ),
        (
            "sockets",
            "-4\n-3\n-2\n0\n-1\n0\n0\n11\n0\n0\nABC\n65\n66\n67\n-3\n-3\n65\n0\n67\n-1\n-1\n67\n68\n0\n90\n0\n0",
        ),
        ("dll_wire", ""),
        ("compound", "1\n1\n-1\n1\n-2\n2\n-2"),
        ("devicebank", "-1\n-1\n1\n0\n0\n0\n0\n1\n1"),
        ("web", "1\n0\n-1\n1\n0\n-1\n5\n3\n65\n0\n66\n0\n1"),
        (
            "bundle",
            "-1\n2\nobjRoot\npiece\n1\n0\n-1\npiece\n1\n-1\n_idle\n100\n0\n-1\n-2\nrun\n20\n80\n60\n50\n50\n1\n0\n1\n1\n0",
        ),
        ("rigid", "17\n0\n2\n1\n1\n2\n1\n1\n0\n2\n1\n1"),
        (
            "mesh",
            "2097152\n1\n3\n0\nquad\n0\n0\n0\n0\n-2\n-1\n0\n1\n-1\n0",
        ),
        (
            "camera",
            "160\n120\n130\n45\n750\n250\n103\n-97\n1000\n1\n0\n1\n256\n0\n50\n25",
        ),
        (
            "contacts",
            "70341\n-205\n0\n17757\n656\n-1\n30\n0\n26242\n656\n-1\n30\n-1\n0\n0\n0\n0\n18628\n21846\n-84\n2\n354\n-9\n94\n2\n804\n94\n0\n2\n444\n0\n94\n2\n277\n-912\n6\n-1\n0\n0\n0",
        ),
        ("device", "0\n1\n0\n0\n-1\nkept\n-1\n4\n0\n-1\n123"),
        (
            "collision",
            "-1\n1\n1\n1\n-1\n0\n8\n256\n0\n8\n1536\n1\n6\n1\n0\n0\n16\n0\n15",
        ),
        (
            "nodes",
            "4\n5\n-1\nroot\n4.500000\n18\n1\n0\n18\n6\n6\n9\n3\n3\n7\n8\n5\n3\n8\n10\n5\n0\n1\n4\n6\n3\n305\n199\n400\n310\n32\n7\n5\n1\n4\n-1\n32\n235\n5\n-9\n0\n-1\n5",
        ),
        ("events", "0\n0\n3\n4\n5\n6\n27\n10\n-1\n0\n5\n4\n4\n4\n8"),
        (
            "rocks",
            "9\n4\n23\n29\n5\n6\n1\n-4\n33\n1\n2\n29.980019\n22.049902\n1.992012\n0.019950\n37.928165\n22.179403\n131\n0.500000\n1.000000\n64\n112\n1\n12\n1\n-1\n6\n13\n103\n24\n7\n2\n1.250000\n12\n1\n0.000000\n0.000000\n1.000000\n1.000000\n0.015000",
        ),
        ("chain", "first\n0\ncarrot"),
        ("palette", "65\n18\n52\n86"),
        (
            "stock",
            "AB\nC\nXY\nZ\nAAAAA\n0\n120\n215\n16\n16\n14\n18\n9",
        ),
        ("bitmap", "0\n0"),
        ("convert", "6\n65\n12354\nAあ\n4\n130\n160\nAあ\n-6\nA"),
        ("scroll", "80\n0\n80\n160\n120\n0\n-120"),
        ("dynamics", "1\n88\n2\n106\n73\n-20\n10\n98304\n959\n71\n2"),
        (
            "map",
            "2\n80\n3\n4\n16\n1\n24\n0\n24\n3\n1572864\n1\n2\n5\n0\n20\n256",
        ),
        ("effects", "0\n6\n100\n65536\n65536\n1\n1\n0\n1\n1"),
        ("editor", "2\n3\n2\n0\nAあB\n42\nline\ntwo"),
        (
            "vectors",
            "2.000000,2.000000,2.000000\n577\n3\n1570\n1183\n2274\n2724\n1.250000",
        ),
        (
            "layers",
            "1\n23\n-1\n3\n77\n4\ntext\n5\n1\n6\n0\n6\n1\n2\n2\n0",
        ),
        ("messages", "516\n2\n11\n22\n0\n0\n0\n0"),
        ("dialogs", "1\n7"),
        ("motion", "7\n154\n60\n61\n1280\n90\n1024\n1024"),
        ("widgets", "0\n1\n2\n1"),
        ("dish", "1\n2\n0\n0\n-2"),
        ("sprites", "0\n0\n26\n1\n1\n8\n8\n-1"),
        ("display", "1\n0\n320\n0\n0\n0\n1"),
        ("windows", "window"),
        ("irq", "13\n1"),
    ] {
        execute(case, Some(want)).with_context(|| case)?;
        if matches!(case, "rocks" | "contacts" | "compound") {
            execute(&format!("dll_{case}"), Some(want))
                .with_context(|| format!("obaq.as {case}"))?;
        }
    }
    OPS.with_borrow(|v| eprintln!("combined {v:?}"));
    Ok(())
}

// The runtime-only tests cannot capture canvas pixels. Exercise actual
// presentation, then use its BMP output as input for a separate AX launch.
#[test]
#[ignore = "set HSP_TOOLS and CRYSIRROR_BIN to use a desktop capture presenter"]
fn presenter_conformance() -> Result<()> {
    use std::fs;
    let tools = PathBuf::from(std::env::var("HSP_TOOLS")?).canonicalize()?;
    let player = PathBuf::from(std::env::var("CRYSIRROR_BIN")?).canonicalize()?;
    let mut shapes = None;
    for name in [
        "frame_boundary",
        "wire",
        "dll_wire",
        "programmable",
        "bundle",
        "feedback",
        "pixels",
        "assets",
        "layers",
        "scroll",
        "palette",
        "bitmap",
        "bitmap_read",
        "stock",
        "editor",
        "dynamics",
        "map",
        "filter",
        "rigid",
        "mesh",
        "camera",
        "rocks",
        "contacts",
        "collision",
        "events",
        "nodes",
        "effects",
        "widgets",
        "display",
        "sprites",
        "motion",
        "dish",
        "windows",
    ] {
        let game = tempfile::tempdir()?;
        let data = tempfile::tempdir()?;
        compile(&tools, game.path(), name)?;
        if name == "assets" {
            fs::write(
                game.path().join("shapes.bmp"),
                shapes.take().context("missing BMP")?,
            )?;
            // PCM16, 16 kHz, one silent quarter second.
            let mut bytes=b"RIFF\x64\x1f\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x02\0\x10\0data\x40\x1f\0\0".to_vec();
            assert_eq!(bytes.len(), 44);
            bytes.resize(8044, 0);
            fs::write(game.path().join("silence.wav"), bytes)?;
        }
        let run = Command::new(&player)
            .arg("play")
            .arg(game.path())
            .args(["--headless", "--frames", "1800", "--data-dir"])
            .arg(data.path())
            .output()?;
        ensure!(
            run.status.success(),
            "{name} {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let png = crysirror_image::decode_standard(&fs::read(data.path().join("last-frame.png"))?)?;
        let pixel = |x: usize, y: usize| {
            let n = (y * png.width as usize + x) * 4;
            [png.rgba[n], png.rgba[n + 1], png.rgba[n + 2]]
        };
        assert_eq!(png.width, 320, "{name}");
        match name {
            "wire" | "dll_wire" => {
                let red = |x| (106..111).any(|y| pixel(x, y)[0] > 120);
                assert!(
                    red(140) && red(180) && !red(160),
                    "incorrect area edges {name}"
                );
            }
            "programmable" => {
                assert_eq!(pixel(15, 15), [0, 255, 0]);
                assert_eq!(pixel(63, 15), [0, 0, 0]);
                assert_eq!(pixel(111, 15), [0, 0, 255]);
                assert!(
                    png.rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|c| c[0] > 120 && c[1] < 70 && c[2] < 90),
                    "missing text outline"
                );
            }
            "scroll" => {
                assert_eq!(pixel(35, 30), [240, 10, 20]);
                assert_eq!(pixel(120, 30), [5, 20, 200]);
                assert_eq!(pixel(225, 30), [10, 180, 40]);
            }
            "frame_boundary" => assert_eq!(pixel(20, 20), [0, 0, 255]),
            "pixels" => {
                let bytes = fs::read(
                    data.path()
                        .join("hsp/local-installed/save/hsp-files/shapes.bmp"),
                )?;
                ensure!(
                    bytes.starts_with(b"BM") && bytes.len() == 172854,
                    "invalid BMP"
                );
                let bmp = crysirror_image::decode_standard(&bytes)?;
                assert_eq!((bmp.width, bmp.height), (320, 180));
                let n = (42 * 320 + 42) * 4;
                assert_eq!(&bmp.rgba[n..n + 3], &[255, 0, 0]);
                assert_eq!(pixel(42, 42), [255, 0, 0]);
                assert_eq!(pixel(175, 125), [180, 55, 85]);
                assert!(pixel(110, 45)[2] > pixel(280, 45)[2]);
                shapes = Some(bytes);
            }
            "feedback" => {
                assert_eq!(pixel(9, 9), [210, 70, 35]);
                assert_eq!(pixel(23, 23), [35, 80, 215]);
            }
            "bundle" => {
                let c = pixel(268, 120);
                assert_eq!(pixel(160, 120), [0; 3]);
                assert!(c[0] > 210 && c[1] < 20 && c[2] < 20, "GPB color {c:?}");
            }
            "mesh" => {
                assert_eq!(pixel(80, 48), [187, 119, 17]);
                assert!(pixel(64, 198)[1] > 175, "custom WVP matrix");
                let uv = pixel(241, 48);
                assert!(uv[1] > 185 && uv[0] < 70, "offset {uv:?}");
                let floor = pixel(160, 192);
                assert!(
                    floor[1] > 190 && floor[2] > 190 && floor[0] < 60,
                    "floor {floor:?}"
                );
                for (x, y, channel) in [(80, 120, 0), (160, 120, 1), (240, 120, 2), (160, 48, 2)] {
                    let c = pixel(x, y);
                    assert!(
                        c[channel] > 180
                            && c[(channel + 1) % 3] < 100
                            && c[(channel + 2) % 3] < 100,
                        "mesh {x},{y} {c:?}"
                    );
                }
            }
            "camera" => {
                assert_eq!(pixel(212, 120), [200, 50, 25]);
                assert_eq!(pixel(250, 120), [30, 70, 200]);
                assert_ne!(pixel(280, 120), [30, 70, 200]);
            }
            "filter" => {
                assert_eq!(pixel(210, 30), [20, 90, 210]);
                assert_eq!(pixel(210, 60), [128, 0, 0]);
                assert_ne!(pixel(95, 10), [20, 90, 210]);
                assert_eq!(pixel(36, 20), [255, 0, 0]);
                let mix = pixel(136, 20);
                assert!(mix[0] > 30 && mix[2] > 30, "filter {mix:?}");
                let sum = pixel(22, 120);
                assert!(sum[0] > 100 && sum[1] > 100, "add {sum:?}");
                assert_eq!(pixel(220, 120), [128, 0, 0]);
            }
            "nodes" | "events" | "collision" | "contacts" | "rigid" | "rocks" => assert!(
                png.rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|px| px[0] != px[1] || px[0] != png.rgba[0])
            ),
            "assets" => {
                assert_eq!(pixel(268, 125), [255, 0, 0]);
                assert_eq!(pixel(42, 42), [255, 0, 0]);
            }
            "widgets" => {
                assert_eq!(pixel(300, 10), [255; 3]);
                assert_eq!(pixel(120, 15), [220, 240, 255]);
            }
            "display" => {
                assert_eq!(pixel(310, 12), [255; 3]);
                assert_eq!(pixel(200, 52), [90, 110, 210]);
            }
            "sprites" => {
                assert_eq!(pixel(141, 66), [240, 80, 20]);
                assert_eq!(pixel(220, 68), [30, 120, 240]);
            }
            "dynamics" => {
                assert_eq!(pixel(112, 82), [50, 180, 215]);
                assert_eq!(pixel(134, 83), [50, 180, 215]);
            }
            "map" => {
                assert_eq!(pixel(120, 106), [20, 150, 235]);
                assert_eq!(pixel(134, 106), [210, 80, 35]);
            }
            "effects" => {
                assert_eq!(pixel(155, 142), [35, 140, 250]);
                assert_eq!(pixel(184, 48), [35, 140, 250]);
            }
            "palette" => assert_eq!(pixel(46, 14), [18, 52, 86]),
            "bitmap" => {
                assert_eq!(pixel(11, 11), [32, 64, 128]);
                assert_eq!(pixel(51, 11), [128, 64, 32]);
                assert_eq!(pixel(91, 11), [0, 64, 32]);
            }
            "stock" => {
                assert_eq!(pixel(12, 12), [0, 120, 215]);
                assert_eq!(pixel(62, 12), [16, 16, 14]);
                assert_eq!(pixel(112, 12), [18, 9, 0]);
                assert_eq!(pixel(162, 12), [0, 0, 0]);
                let bands = (45..76)
                    .filter(|&y| (10..60).filter(|&x| pixel(x, y)[0] < 210).count() >= 42)
                    .count();
                assert!(
                    bands >= 2,
                    "expected underline and strikeout, found {bands} scanlines"
                );
            }
            "bitmap_read" => {
                assert_eq!(pixel(135, 15), [80, 30, 40]);
                assert_eq!(pixel(165, 15), [20, 60, 90]);
                assert_eq!(pixel(195, 15), [33, 2, 255]);
                assert_eq!(pixel(15, 50), [80, 120, 200]);
                assert_eq!(pixel(45, 50), [40, 60, 100]);
                assert_eq!(pixel(75, 50), [80, 120, 200]);
            }
            "editor" => assert_eq!(pixel(55, 158), [30, 150, 80]),
            "layers" => assert_eq!(pixel(220, 55), [110, 80, 20]),
            "motion" => assert_eq!(pixel(170, 77), [0, 160, 230]),
            "dish" => {
                assert_eq!(pixel(75, 86), [222, 24, 44]);
                assert_eq!(pixel(125, 96), [36, 51, 64]);
            }
            "windows" => {
                assert_eq!(pixel(15, 12), [200, 50, 30]);
                assert_eq!(pixel(190, 25), [200, 50, 30]);
                assert_eq!(pixel(230, 25), [0, 125, 222]);
            }
            _ => unreachable!(),
        }
    }
    Ok(())
}

struct VerifyUrl;
struct OpenTicket(bool);
impl crysirror_core::service::DesktopProvider for VerifyUrl {
    fn begin(
        &self,
        _: ClientId,
        request: crysirror_core::service::DesktopRequest,
    ) -> crysirror_core::Result<Box<dyn crysirror_core::service::DesktopRequestJob>> {
        assert!(
            matches!(request,crysirror_core::service::DesktopRequest::OpenUrl{url} if url=="https://example.invalid/game")
        );
        Ok(Box::new(OpenTicket(false)))
    }
}
impl crysirror_core::service::DesktopRequestJob for OpenTicket {
    fn poll(&mut self) -> crysirror_core::Result<crysirror_core::service::DesktopRequestState> {
        use crysirror_core::service::{DesktopRequestState, DesktopResponse};
        Ok(if std::mem::replace(&mut self.0, true) {
            DesktopRequestState::Ready(DesktopResponse::Opened)
        } else {
            DesktopRequestState::Pending
        })
    }
}
