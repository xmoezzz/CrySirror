// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_core::Result as Io;
use crysirror_core::service::{AudioPreparation, AudioPreparePhase, AudioRequest};
use crysirror_core::service::{ClientStorage, FileSystem, MediaInfo, MediaPhase, MediaRequest};
use std::sync::Mutex;

#[derive(Default)]
struct Files {
    items: Mutex<BTreeMap<VfsPath, Vec<u8>>>,
}
impl ClientStorage for Files {
    fn open_read(&self, p: &VfsPath) -> Io<Arc<dyn AssetReader>> {
        Ok(Arc::new(crysirror_core::service::MemoryAssetReader(
            self.read(p)?.into(),
        )))
    }
    fn read(&self, p: &VfsPath) -> Io<Vec<u8>> {
        self.items
            .lock()
            .unwrap()
            .get(p)
            .cloned()
            .ok_or(Error::NotFound)
    }
    fn write_atomic(&self, p: &VfsPath, b: &[u8]) -> Io<()> {
        assert_eq!(p.mount(), Mount::Save);
        self.items.lock().unwrap().insert(p.clone(), b.to_vec());
        Ok(())
    }
    fn list(&self, m: Mount, dir: &str) -> Io<Vec<String>> {
        if m == Mount::Save && dir.is_empty() {
            return Ok(self
                .items
                .lock()
                .unwrap()
                .keys()
                .filter(|p| p.mount() == Mount::Save)
                .map(|p| p.relative().to_string())
                .collect());
        }
        if dir == "ikura-extra" {
            return Ok(vec!["X.GGD".into()]);
        }
        assert_eq!((m, dir), (Mount::Asset, ""));
        Ok(vec!["opening.mpg".into()])
    }
    fn remove(&self, _: &VfsPath) -> Io<()> {
        Err(Error::ReadOnly)
    }
}
#[derive(Default)]
struct Host {
    fs: Arc<Files>,
    layers: Vec<Value>,
    requests: Vec<MediaRequest>,
    now: u64,
    audio: Vec<AudioRequest>,
    cursors: BTreeMap<u32, u64>,
    gains: Vec<(u32, f32)>,
    warp: Option<[i32; 2]>,
    backdrop: Option<([u32; 2], Arc<[u8]>)>,
    frames: Vec<[u8; 4]>,
    released: bool,
    patches: Vec<Vec<u8>>,
    retired: bool,
    name: String,
    ime: bool,
    menu_selection: Option<u32>,
}
impl FileSystem for Host {
    fn read(&mut self, _: ClientId, p: &VfsPath) -> Io<Vec<u8>> {
        self.fs.read(p)
    }
    fn write_atomic(&mut self, _: ClientId, p: &VfsPath, b: &[u8]) -> Io<()> {
        self.fs.write_atomic(p, b)
    }
}
use crysirror_core::image_processing::{ImageJob, ImageProcess, ImageProcessState, RgbaImage};
use crysirror_core::service::{
    TextInputFontOutcome, TextInputSessionHandle, TextInputSessionInfo, TextInputSessionSpec,
};
struct Shot(Arc<RgbaImage>);
impl ImageProcess for Shot {
    fn poll(&mut self) -> Io<ImageProcessState> {
        Ok(ImageProcessState::Ready(self.0.clone()))
    }
}
impl HostServices for Host {
    fn query_engine(
        &mut self,
        client: ClientId,
        query: crysirror_core::service::EngineQuery,
    ) -> Io<Vec<u8>> {
        use crysirror_core::service::EngineQuery;
        let result = match query {
            EngineQuery::ContextMenuOpen(_) => json!(self.menu_selection.is_none()),
            EngineQuery::MenuEvents => {
                let id = self.menu_selection.take().unwrap();
                let bar = self
                    .layers
                    .iter()
                    .rev()
                    .find_map(|v| v["ui"][1]["id"].as_u64())
                    .unwrap();
                json!([{"kind":"menu_activate","widget":{"owner":client.0,"id":id},"menu_bar":bar}])
            }
            _ => return Err(Error::Unsupported("unexpected test query")),
        };
        Ok(serde_json::to_vec(&result).unwrap())
    }
    fn upload_rgba(&mut self, _: ClientId, _: u32, w: u32, h: u32, b: &[u8]) -> Io<VfsPath> {
        assert_eq!([w, h], [1, 1]);
        self.patches.push(b.to_vec());
        VfsPath::new(Mount::Asset, "__crysirror/patch.png")
    }
    fn release_image_resource(&mut self, _: ClientId, path: &str) -> Io<()> {
        assert_eq!(path, "__crysirror/patch.png");
        self.retired = true;
        Ok(())
    }
    fn open_text_input_session(
        &mut self,
        client: ClientId,
        spec: TextInputSessionSpec,
    ) -> Io<TextInputSessionHandle> {
        spec.validate()?;
        assert!(!self.ime && spec.capture && spec.ime_allowed);
        self.ime = true;
        Ok(TextInputSessionHandle {
            owner: 1,
            client,
            serial: 2,
        })
    }
    fn text_input_session_info(
        &self,
        _: ClientId,
        handle: TextInputSessionHandle,
    ) -> Io<TextInputSessionInfo> {
        Ok(TextInputSessionInfo {
            handle,
            spec: Default::default(),
            revision: 1,
            presented_revision: 1,
            committed: Arc::new(self.name.clone()),
            preedit: Default::default(),
            preedit_cursor: None,
            focused: true,
            platform_ime_enabled: None,
            font_outcome: TextInputFontOutcome::NotRequested,
        })
    }
    fn take_text_input_committed(
        &mut self,
        _: ClientId,
        _: TextInputSessionHandle,
    ) -> Io<Arc<String>> {
        Ok(Arc::new(std::mem::take(&mut self.name)))
    }
    fn release_text_input_session(&mut self, _: ClientId, _: TextInputSessionHandle) -> Io<()> {
        assert!(self.ime);
        self.ime = false;
        Ok(())
    }
    fn begin_detached_layers_image(
        &mut self,
        id: ClientId,
        size: [u32; 2],
        _: [i32; 2],
        bytes: &[u8],
    ) -> Io<ImageJob> {
        assert_eq!(size, [2, 1]);
        assert!(serde_json::from_slice::<Value>(bytes).unwrap().is_array());
        Ok(Box::new(Shot(Arc::new(RgbaImage::new(
            id,
            size,
            Arc::from([1, 2, 3, 255, 0, 0, 0, 255]),
        )?))))
    }
    fn set_presentation_background(
        &mut self,
        _: ClientId,
        image: Option<([u32; 2], Arc<[u8]>)>,
    ) -> Io<()> {
        self.backdrop = image;
        Ok(())
    }
    fn present_surface(&mut self, _: ClientId, _: u32, w: u32, h: u32, rgba: &[u8]) -> Io<VfsPath> {
        assert_eq!((w, h), (640, 480));
        self.frames.push(rgba[..4].try_into().unwrap());
        VfsPath::new(Mount::Asset, "__surface/2")
    }
    fn release_surface(&mut self, _: ClientId, _: u32) -> Io<()> {
        self.released = true;
        Ok(())
    }

    fn warp_pointer(&mut self, _: ClientId, x: i32, y: i32) -> Io<()> {
        self.warp = Some([x, y]);
        Ok(())
    }
    fn set_playback_gains(
        &mut self,
        _: ClientId,
        audio: &[(u32, f32)],
        _: &[(u32, f32)],
    ) -> Io<()> {
        self.gains.extend_from_slice(audio);
        Ok(())
    }
    fn audio_playing(&self, _: ClientId, _: u32) -> Io<bool> {
        Ok(false)
    }
    fn audio_info(
        &self,
        _: ClientId,
        channel: u32,
    ) -> Io<Option<crysirror_core::service::AudioPlaybackInfo>> {
        Ok(self.cursors.get(&channel).map(|&position_frames| {
            crysirror_core::service::AudioPlaybackInfo {
                source_peak: 0.,
                source_taps: [0.; 4],
                balance: Default::default(),
                source_playing: true,
                first_pass_complete: false,
                paused: false,
                retain_on_finish: false,
                transport_active: true,
                looping: false,
                loop_passes: None,
                swap_channels: false,
                age_frames: 0,
                transport_frames: 0,
                stopping: false,
                pausing: false,
                position_frames,
                source_rate: 44100,
                source_frames: None,
                output_rate: 48000,
                fade_out_frames: 0,
                resume_delay_frames: 0,
                gain: 1.,
                gain_target: 1.,
                gain_fade_frames: 0,
                gain_stop_after_fade: false,
            }
        }))
    }
    fn submit_audio(&mut self, _: ClientId, request: AudioRequest) -> Io<()> {
        self.audio.push(request);
        Ok(())
    }
    fn begin_audio(&mut self, _: ClientId, request: AudioRequest) -> Io<u64> {
        let AudioRequest::PlayAsset { channel, .. } = &request else {
            panic!()
        };
        let ticket = u64::from(*channel) + 1;
        self.audio.push(request);
        Ok(ticket)
    }
    fn audio_preparation(&mut self, _: ClientId, ticket: u64) -> Io<AudioPreparation> {
        Ok(AudioPreparation {
            channel: (ticket - 1) as u32,
            phase: AudioPreparePhase::Ready,
            error: None,
        })
    }
    fn release_audio(&mut self, _: ClientId, _: u64) -> Io<()> {
        Ok(())
    }

    fn storage(&mut self, _: ClientId) -> Io<Arc<dyn ClientStorage>> {
        Ok(self.fs.clone())
    }
    fn now_ms(&self) -> u64 {
        self.now
    }
    fn submit(&mut self, _: ClientId, _: &[crysirror_core::state::Command]) -> Io<()> {
        panic!()
    }
    fn submit_engine(&mut self, id: ClientId, schema: u32, bytes: &[u8]) -> Io<()> {
        assert_eq!((id, schema), (ClientId(7), 1));
        self.layers.push(serde_json::from_slice(bytes).unwrap());
        Ok(())
    }
    fn media_request(&mut self, _: ClientId, r: MediaRequest) -> Io<VfsPath> {
        self.requests.push(r);
        VfsPath::new(Mount::Asset, "__surface/1")
    }
    fn media_info(&self, _: ClientId, _: u32) -> Io<MediaInfo> {
        Ok(MediaInfo {
            phase: MediaPhase::Playing,
            position_ms: self.now,
            published_frames: self.now,
            paused: false,
            frame_ms: 33,
            size: Some([640, 480]),
            duration_ms: None,
        })
    }
}
fn player(script: Script) -> Player {
    Player {
        id: ClientId(7),
        entry: "A.ISF".into(),
        program: Some(("ikura-isf/A.ISF".into(), script)),
        loading: None,
        pool: TaskPool::new("ikura-test", 1, 2).unwrap(),
        audio: PreparedAudioChannels::new(ClientId(7)),
        state: State {
            vm: Machine::new("A.ISF".into()),
            services: Default::default(),
            down: 0,
            halted: false,
            until: 0,
            click: false,
            ui: Default::default(),
        },
    }
}
fn fixture(records: &[(u8, &[u8])]) -> Player {
    let mut b = vec![8, 0, 0, 0, 0x95, 0x97, 0, 0];
    for &(op, args) in records {
        b.extend([op, (args.len() + 2) as u8]);
        b.extend_from_slice(args);
    }
    player(Script::parse(b).unwrap())
}
#[test]
fn presentation_deadline_and_confirmation() {
    let mut p = fixture(&[
        (0x53, &[0, 0, 0, 0, 1, 2, 3]),
        (0xf1, &[40, 0, 0, 0]),
        (0xf2, &[]),
        (0x27, &[0, 20, 0, 0, 0]),
        (0x2b, b"\0\x03\xff\x15\x16\x17\0\x02\0"),
        (0, &[]),
    ]);
    let mut h = Host::default();
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 128).unwrap(),
        VmYield::WaitUntil(40)
    );
    assert_eq!(
        h.layers[0]["layers"][1]["layer"]["paint"]["color"],
        json!([1, 2, 3, 255])
    );
    h.now = 40;
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 128).unwrap(),
        VmYield::WaitForInput
    );
    assert_eq!(
        h.layers.last().unwrap()["layers"][0]["layer"]["paint"]["text"],
        "あいう"
    );
    let snap = p.snapshot().unwrap();
    p.restore(&snap).unwrap();
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 128).unwrap(),
        VmYield::WaitForInput
    );
}
#[test]
fn movie_waits_for_a_published_frame_and_releases_after_skip() {
    let mut p = fixture(&[
        (0xf3, b"\0\0\0\0\0\0\0\0\x80\x02\0\0\xe0\x01\0\0opening\0"),
        (0, &[]),
    ]);
    let mut h = Host::default();
    for _ in 0..2 {
        p.tick(&mut h, InputFrame::default(), 10).unwrap();
    }
    assert!(h.layers.is_empty());
    h.now = 1;
    p.tick(&mut h, InputFrame::default(), 10).unwrap();
    assert_eq!(
        h.layers[0]["layers"][0]["layer"]["paint"]["asset"],
        "__surface/1"
    );
    assert_eq!(
        p.tick(
            &mut h,
            InputFrame {
                buttons_pressed: buttons::ENTER,
                ..Default::default()
            },
            10
        )
        .unwrap(),
        VmYield::Halted
    );
    assert!(matches!(
        h.requests.last(),
        Some(MediaRequest::Remove { id: 1 })
    ));
    assert_eq!(h.layers[1]["layers"][0]["op"], "remove");
}
#[test]
fn unknown_command_reports_module_and_byte_offset() {
    let mut p = fixture(&[(0xfe, &[])]);
    let err = p
        .step(&mut Host::default(), InputFrame::default(), 1)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("A.ISF") && err.contains("0xfe") && err.contains("0x0"),
        "{err}"
    );
}
#[test]
fn cd_audio_and_effect_slot_modes() {
    let mut p = fixture(&[
        (0x90, &[2, 0, 0, 0, 30, 0, 0, 0]),
        (0x91, &[2, 0, 0, 0, 1, 0, 0, 0, 0]),
        (0x74, b"se001\0\x02\0\0\0"),
        (0x75, &[66, 0, 0, 0, 0, 0, 0, 0]),
        (0, &[]),
    ]);
    let mut h = Host::default();
    h.fs.items.lock().unwrap().insert(
        VfsPath::new(Mount::Asset, "CDDA/Track02.wav").unwrap(),
        vec![],
    );
    p.tick(&mut h, InputFrame::default(), 4).unwrap();
    for (i, channel, path) in [(0, 0, "CDDA/Track02.wav"), (1, 4, "ikura-se/SE001.WAV")] {
        let AudioRequest::PlayAsset {
            channel: ch,
            source,
            parameters,
            ..
        } = &h.audio[i]
        else {
            panic!()
        };
        assert_eq!(*ch, channel);
        assert_eq!(source.path.relative(), path);
        assert!(parameters.looping);
    }
}

#[test]
fn modern_line_and_voice_selection() {
    let mut p = fixture(&[
        (0xa5, &[64, 0, 0, 0]),
        (0xa7, &[2, 0, 17, 0, 0, 0]),
        (0x8d, &[1, 17, 0, 0, 0]),
        (0xa7, &[3, 0, 17, 0, 0, 0]),
        (0x78, b"voice1\0"),
        (0x77, &[1]),
        (0x7a, &[]),
        (0, &[]),
    ]);
    p.program.as_mut().unwrap().1.modern = true;
    let mut h = Host::default();
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 16).unwrap(),
        VmYield::WaitForInput
    );
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 16).unwrap(),
        VmYield::WaitForInput
    );
    assert!(h.audio.is_empty());
    assert_eq!(p.state.vm.get(3), 0);
    p.tick(
        &mut h,
        InputFrame {
            buttons_pressed: buttons::MOUSE_LEFT,
            ..Default::default()
        },
        16,
    )
    .unwrap();
    assert_eq!((p.state.vm.get(2), p.state.vm.get(3)), (0, 1));
    let AudioRequest::PlayAsset {
        channel, source, ..
    } = &h.audio[0]
    else {
        panic!()
    };
    assert_eq!(
        (*channel, source.path.relative()),
        (1, "ikura-voice/VOICE1.WAV")
    );
    assert!(p.state.services.wait_voice);
}

#[test]
fn palette_hit_and_clear() {
    let mut hit = vec![0; 23];
    hit[0] = 3;
    hit[18] = 5;
    let mut p = fixture(&[
        (0x31, &[5, 0, 1]),
        (0x84, &hit),
        (0x8a, b"map\0\x0a\0\0\0\x14\0\0\0"),
        (0x85, &[0, 0, 1, 0, 4, 1]),
        (0x8b, &[]),
        (0, &[]),
    ]);
    let mut h = Host::default();
    let mut image = vec![0xcd, 0xca, 0xc9, 0xb8, 40, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0];
    image.resize(24, 0);
    image.extend(4u32.to_le_bytes());
    image.resize(44 + 1028, 0);
    image.extend([255, 3, 1, 2, 0]);
    h.fs.items.lock().unwrap().insert(
        VfsPath::new(Mount::Asset, "ikura-ggd/MAP.GGD").unwrap(),
        image,
    );
    let click = InputFrame {
        pointer_x: 10,
        pointer_y: 20,
        buttons_pressed: buttons::MOUSE_LEFT,
        ..Default::default()
    };
    p.tick(&mut h, click, 16).unwrap();
    assert!(p.preparation_pending());
    for _ in 0..1000 {
        p.tick(&mut h, click, 16).unwrap();
        if !p.preparation_pending() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!((p.state.vm.get(0), p.state.vm.get(1)), (3, 2));
    assert_eq!(
        p.state.services.regions.sample(p.id, click).unwrap(),
        Some(3)
    );
    p.tick(&mut h, click, 16).unwrap();
    assert_eq!(p.state.services.regions.sample(p.id, click).unwrap(), None);
}

#[test]
fn scroll_and_rule_transition_release_layers() {
    let words = |items: &[i32]| {
        items
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    let page = words(&[1, 1280, 480]);
    let mut pan = vec![1];
    pan.extend(words(&[
        1, 0, 0, 1280, 480, 0, 0, 640, 480, 0, 0, 1280, 480, 200,
    ]));
    let mut wipe = words(&[0, 1, 300, 0, 4]);
    wipe.extend(b"rule.bin\0");
    let mut p = fixture(&[
        (0x50, &page),
        (0x53, &[1, 0, 0, 0, 5, 6, 7]),
        (0x62, &pan),
        (0x60, &wipe),
        (0, &[]),
    ]);
    let mut h = Host::default();
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 8).unwrap(),
        VmYield::WaitUntil(200)
    );
    assert_eq!(h.layers[0]["layers"][2]["track"]["to"], -640);
    h.now = 200;
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 8).unwrap(),
        VmYield::WaitUntil(500)
    );
    assert_eq!(
        h.layers[2]["layers"][2]["rule"]["asset"],
        "ikura-data/RULE.BIN"
    );
    h.now = 500;
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 8).unwrap(),
        VmYield::Halted
    );
    assert_eq!(h.layers[3]["layers"][0]["op"], "end_crossfade");
}

#[test]
fn save_flag_interval_and_restore_at_different_offset() {
    let mut p = fixture(&[
        (0x31, &[9, 0, 1]),
        (0x31, &[17, 0, 1]),
        (0x38, &[9, 0, 17, 0]),
        (0x32, &[0, 0, 24, 0, 0]),
        (0x39, &[1, 0, 10, 0]),
        (0, &[]),
    ]);
    let mut h = Host::default();
    p.tick(&mut h, InputFrame::default(), 16).unwrap();
    let set = (0..25).filter(|&i| p.state.vm.flag(i)).collect::<Vec<_>>();
    assert_eq!(set, vec![1, 9]);
    assert_eq!(
        h.fs.read(&VfsPath::new(Mount::Save, "ikura-flags.bin").unwrap())
            .unwrap(),
        [9, 0, 0, 0, 1, 1]
    );
}

#[test]
fn page_fill_and_glyph_controls() {
    let mut p = fixture(&[
        (
            0x58,
            &[
                0, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64, 0, 0, 0, 48, 0, 0, 0,
            ],
        ),
        (0x59, &[20, 0, 0, 0]),
        (0x5a, &[3]),
        (
            0x5b,
            &[
                0, 0, 0, 0, 4, 0, 0, 0, 3, 0, 0, 0, 1, 21, 22, 23, 255, 21, 22, 0, 0,
            ],
        ),
        (0, &[]),
    ]);
    let mut h = Host::default();
    p.tick(&mut h, InputFrame::default(), 16).unwrap();
    let layers = &h.layers[1]["layers"];
    assert_eq!(layers[1]["layer"]["rect"], json!([0, 0, 64, 48]));
    let glyph = &layers[2]["layer"]["paint"]["glyphs"][1];
    assert_eq!(glyph["character"], "い");
    assert_eq!(glyph["baseline"], json!([20, 20]));
    assert_eq!(glyph["style"]["italic"], true);
    assert_eq!(glyph["color"], json!([21, 22, 23, 255]));
}

#[test]
fn mixer_updates_current_and_future_voice_gains() {
    let mut p = fixture(&[(0x9f, &[0, 25, 0, 0, 0]), (0x77, b"name\0\x01"), (0, &[])]);
    let mut h = Host::default();
    p.tick(&mut h, InputFrame::default(), 2).unwrap();
    assert_eq!(h.gains, vec![(1, 0.25)]);
    let AudioRequest::PlayAsset { parameters, .. } = &h.audio[0] else {
        panic!()
    };
    assert_eq!(parameters.gain, 0.25);
}
#[test]
fn read_tracking_pointer_clip_and_indicator() {
    let mut p = fixture(&[
        (0xa5, &[64, 0, 0, 0]),
        (0xa3, &[10, 0, 0, 0]),
        (0xa4, &[]),
        (0xa3, &[10, 0, 0, 0]),
        (0xa7, &[4, 0, 10, 0, 0, 0]),
        (0x82, &[2, 0, 0, 0, 3, 0, 0, 0, 8, 0, 0, 0, 9, 0, 0, 0]),
        (0x83, &[12, 0, 0, 0, 0, 0, 0, 0]),
        (0x22, b"\0indicator\0"),
        (0x23, &[0, 10, 0, 0, 0, 30, 0, 0, 0, 2]),
        (0x29, &[0]),
        (0, &[]),
    ]);
    let mut h = Host::default();
    h.fs.items.lock().unwrap().insert(
        VfsPath::new(Mount::Asset, "ikura-ggd/INDICATOR.GGD").unwrap(),
        b"GGA00000\x40\0\x10\0".to_vec(),
    );
    p.tick(&mut h, InputFrame::default(), 10).unwrap();
    assert_eq!(p.state.vm.get(4), 2);
    assert_eq!(h.warp, Some([7, 3]));
    assert_eq!(
        h.layers[0]["layers"][0]["layer"]["source_crop"],
        json!([0, 0, 16, 16])
    );
}

fn values(xs: &[u32]) -> Vec<u8> {
    xs.iter().flat_map(|x| x.to_le_bytes()).collect()
}
fn press(keys: u64) -> InputFrame {
    InputFrame {
        buttons_pressed: keys,
        ..Default::default()
    }
}
fn settle(p: &mut Player, h: &mut Host) {
    for _ in 0..1000 {
        if !p.preparation_pending() {
            return;
        }
        p.tick(h, InputFrame::default(), 0).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("worker failed to settle")
}
#[test]
fn modal_registers_and_name_slots() {
    let mut p = fixture(&[
        (0x24, &[0, 3]),
        (0x24, &[1, 1]),
        (0xb0, &[0, 3]),
        (0xb1, &[0, 3, 1, 2]),
        (0xb3, b"\x07\0\0\0question\0\x03"),
        (0, &[]),
    ]);
    let mut h = Host {
        name: "山田".into(),
        ..Default::default()
    };
    p.tick(&mut h, InputFrame::default(), 8).unwrap();
    p.tick(&mut h, press(buttons::ENTER), 8).unwrap();
    assert!(!h.ime);
    let json = serde_json::to_value(&p.state.services.dialogs).unwrap();
    assert_eq!(json["banks"]["1"]["slots"]["2"], "山");
    p.tick(&mut h, press(buttons::RIGHT), 8).unwrap();
    p.tick(&mut h, press(buttons::ENTER), 8).unwrap();
    assert_eq!(p.state.vm.get(7), 3);
}
#[test]
fn legacy_window_atlas_volume_and_choice() {
    let mut p = fixture(&[
        (0xf0, b"\x01extra\0"),
        (0x10, &[&[0][..], &values(&[3, 4, 64, 32]), &[6]].concat()),
        (0x11, b"\0\0BG\0"),
        (0x12, b"\0\x10icons\0"),
        (0x14, &[&[0, 1][..], &values(&[0, 0, 0])].concat()),
        (
            0x15,
            &[&[0, 1][..], &values(&[16, 0, 32, 16]), b"two\0"].concat(),
        ),
        (0x16, &[0, 2, 0, 0, 0, 0]),
        (0xa2, &[1, 2, 3, 4, 5, 6, 20, 0, 1, 8, 0, 9, 0]),
        (0x18, &[0, 9, 0, 0]),
        (0x17, &[0]),
        (0, &[]),
    ]);
    let mut h = Host::default();
    for file in ["BG", "ICONS"] {
        h.fs.items.lock().unwrap().insert(
            VfsPath::new(Mount::Asset, &format!("ikura-extra/{file}.GGD")).unwrap(),
            b"GGA00000\x40\0\x20\0".to_vec(),
        );
    }
    p.tick(&mut h, InputFrame::default(), 16).unwrap();
    assert_eq!(
        h.layers[0]["layers"][2]["layer"]["source_crop"],
        json!([32, 0, 16, 16])
    );
    p.tick(
        &mut h,
        InputFrame {
            pointer_x: 20,
            pointer_y: 6,
            ..press(buttons::MOUSE_LEFT)
        },
        16,
    )
    .unwrap();
    assert_eq!(p.state.vm.get(9), 1);
    assert_eq!(p.state.vm.member(), "ikura-isf/A.ISF");
    assert!(p.state.halted);
}
#[test]
fn stretch_fade_and_park() {
    let mut p = fixture(&[
        (0x53, &[1, 0, 0, 0, 10, 20, 30]),
        (
            0x61,
            &[&[0][..], &values(&[1, 0, 0, 640, 480, 0, 3, 4, 320, 240])].concat(),
        ),
        (0x54, &[&values(&[9, 1])[..], &[0, 0, 0]].concat()),
        (0xff, &[]),
        (0, &[]),
    ]);
    let mut h = Host::default();
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 8).unwrap(),
        VmYield::WaitUntil(9)
    );
    assert_eq!(
        h.layers[0]["layers"][1]["layer"]["rect"],
        json!([3, 4, 320, 240])
    );
    h.now = 10;
    for _ in 0..2 {
        assert_eq!(
            p.tick(&mut h, press(buttons::ENTER), 8).unwrap(),
            VmYield::WaitForInput
        );
    }
    assert!(!p.state.halted)
}
#[test]
fn mask_and_scoped_bmp_commands() {
    let mut p = fixture(&[
        (0x50, &values(&[2, 2, 1])),
        (0x53, &[2, 0, 0, 0, 1, 2, 3]),
        (0x8c, &values(&[2, 0, 0, 2, 1, 0, 0, 11, 0])),
        (0xfd, b"\x02\0\0\0test\0\x02\0one\0two\0"),
        (0xb2, b"bg.bmp\0"),
        (0, &[]),
    ]);
    let mut h = Host::default();
    p.tick(&mut h, InputFrame::default(), 10).unwrap();
    settle(&mut p, &mut h);
    assert_eq!(
        p.state
            .services
            .regions
            .sample(p.id, InputFrame::default())
            .unwrap(),
        Some(11)
    );
    assert_eq!(
        p.state
            .services
            .regions
            .sample(
                p.id,
                InputFrame {
                    pointer_x: 1,
                    ..Default::default()
                }
            )
            .unwrap(),
        Some(0)
    );
    p.tick(&mut h, InputFrame::default(), 1).unwrap();
    p.tick(&mut h, press(buttons::ENTER), 0).unwrap();
    settle(&mut p, &mut h);
    let bytes =
        h.fs.read(&VfsPath::new(Mount::Save, "BMP/test00.bmp").unwrap())
            .unwrap();
    assert!(bytes.starts_with(b"BM"));
    h.fs.items
        .lock()
        .unwrap()
        .insert(VfsPath::new(Mount::Asset, "WALL/bg.bmp").unwrap(), bytes);
    p.tick(&mut h, InputFrame::default(), 1).unwrap();
    settle(&mut p, &mut h);
    let (size, bytes) = h.backdrop.unwrap();
    assert_eq!(size, [2, 1]);
    assert_eq!(&bytes[..3], &[1, 2, 3]);
}
#[test]
fn gan_branches_double_buffers_and_release() {
    let mut script = vec![0; 0x2020];
    let program = values(&[1, 1, 6, 5, 5, 4, 2, 1, 3, 0]);
    script[24..24 + program.len()].copy_from_slice(&program);
    script[0x2018..0x201c].copy_from_slice(&0x2020u32.to_le_bytes());
    script.extend([3, 2, 1, 3, 2, 1, 255, 255]);
    script.extend(307200u32.to_le_bytes());
    let mut h = Host::default();
    h.fs.items.lock().unwrap().insert(
        VfsPath::new(Mount::Asset, "ikura-ggd/ANIM.GAN").unwrap(),
        script,
    );
    let mut p = fixture(&[
        (0x65, b"\0\0\0\0anim\0"),
        (0x5c, &[0; 9]),
        (0x5d, &[0; 9]),
        (0x69, &[0; 4]),
        (0, &[]),
    ]);
    p.tick(&mut h, InputFrame::default(), 1).unwrap();
    settle(&mut p, &mut h);
    p.tick(&mut h, InputFrame::default(), 1).unwrap();
    p.tick(&mut h, InputFrame::default(), 1).unwrap();
    assert_eq!(h.frames, vec![[1, 2, 3, 255]]);
    p.tick(&mut h, InputFrame::default(), 1).unwrap();
    assert!(h.released);
}
#[test]
fn rejects_ambient_executables_and_malformed_wall_members() {
    for (op, name) in [
        (0x09, &b"viewer\0"[..]),
        (0xb2, &b"../bg.bmp\0"[..]),
        (0xf0, &b"\x03../x\0"[..]),
    ] {
        let mut p = fixture(&[(op, name)]);
        assert!(
            p.tick(&mut Host::default(), InputFrame::default(), 1)
                .is_err()
        );
    }
}

#[test]
fn classic_ef_resumes_at_record_boundary_without_voice_operands() {
    let mut p = fixture(&[
        (0xef, &[0xff, 0xf2, 0]),
        (0xf1, &[40, 0, 0, 0]),
        (0xf2, &[]),
        (0, &[]),
    ]);
    let mut h = Host::default();
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 8).unwrap(),
        VmYield::WaitUntil(40)
    );
    h.now = 40;
    assert_eq!(
        p.tick(&mut h, InputFrame::default(), 8).unwrap(),
        VmYield::Halted
    );
}

#[test]
fn later_service_rejects_missing_speaker_configuration() {
    let mut p = fixture(&[(0xef, &[7, 5, 0, 0, 0, 2, 0, 0, 0])]);
    p.program.as_mut().unwrap().1.modern = true;
    let e = p
        .step(&mut Host::default(), InputFrame::default(), 1)
        .unwrap_err();
    assert!(
        e.to_string()
            .contains("YUKI EF selector 0x07 with fields 0x5, 0x2")
    );
}

#[test]
fn drs_entry_and_mounted_script_use_one_member_reader() {
    use crysirror_core::service::MemoryAssetReader;
    for modern in [false, true] {
        let mut bytes = if modern { b"YUKI".to_vec() } else { vec![] };
        bytes.extend([8, 0, 0, 0, 0x95, 0x97, 0, 0, 0, 8]);
        if modern {
            bytes.extend([0; 2]);
        }
        let raw = Arc::new(MemoryAssetReader(bytes.into()));
        validate_entry(raw.as_ref()).unwrap();
        let path = "ikura-isf/START.ISF";
        let script = open_script(path, raw.clone(), &|| Ok(())).unwrap();
        assert_eq!(script.modern, modern);
        let stop = script.fetch(0).unwrap();
        assert_eq!((stop.code, stop.next), (0, 2));
        assert!(open_script(path, raw, &|| anyhow::bail!("stopped")).is_err());
    }
}

#[test]
fn cursor_queries_scale_to_source_milliseconds_and_test_zero() {
    let mut h = Host::default();
    h.cursors.extend([(0, 66150), (1, 44), (5, 13231)]);
    let mut p = fixture(&[
        (0x7c, &[1, 1, 0]),
        (0x7d, &[3, 0, 0, 0, 1, 2, 0]),
        (0x7d, &[33, 0, 0, 0, 1, 3, 0]),
        (0x7d, &[4, 0, 0, 0, 1, 4, 0]),
        (0x7e, &[0, 7, 0]),
        (0x7c, &[0, 8, 0]),
        (0, &[]),
    ]);
    p.tick(&mut h, InputFrame::default(), 16).unwrap();
    assert_eq!(
        [1, 2, 3, 4].map(|k| p.state.vm.get(k)),
        [1500, 300, 1500, 0]
    );
    assert!(!p.state.vm.flag(7));
    assert!(p.state.vm.flag(8));
}

#[test]
fn voice_type_registration_limits_alias_slots() {
    let mut h = Host::default();
    let mut p = fixture(&[
        (0xda, &[1, 0, 0, 0]),
        (0xd7, b"\0\0\0\0\x01\0voice\0"),
        (0xd7, b"\x01\0\0\0\x01\0voice\0"),
    ]);
    p.tick(&mut h, InputFrame::default(), 2).unwrap();
    let err = p.tick(&mut h, InputFrame::default(), 1).unwrap_err();
    assert!(format!("{err:#}").contains("invalid voice mapping"));
}

fn voice_fixture(fields: &[u8]) -> Player {
    let groups = (0u8..7)
        .map(|i| {
            let n = if i < 5 { 1 } else { 7 };
            let mut row = vec![i, 0, 0, 0, n, 0];
            for j in 0..n {
                row.extend([b'v', b'0' + i, b'0' + j, 0]);
            }
            row
        })
        .collect::<Vec<_>>();
    let mut body = groups
        .iter()
        .map(|row| (0xd7, row.as_slice()))
        .collect::<Vec<_>>();
    body.extend([
        (0xef, fields),
        (0xa5, &[32, 0, 0, 0]),
        (0x25, b"\x00\x02Speaker\0"),
        (0xe6, &[]),
        (
            0x2b,
            b"\x00\x03\x01\x00\x80\xff\x00\x11\x02\0\0\0\x13v550002\0\x08\x09\0\0\0\xff\x15\0\0",
        ),
        (0x8d, &[1, 9, 0, 0, 0]),
        (
            0x2b,
            b"\x00\x03\x11\x02\0\0\0\x13v000003\0\x08\x0a\0\0\0\xff\x16\0\0",
        ),
        (0, &[]),
    ]);
    let mut p = fixture(&body);
    p.program.as_mut().unwrap().1.modern = true;
    p
}

#[test]
fn modern_dialogue_group_mute_and_click_wait_survive_snapshot() {
    let mut p = voice_fixture(&[7, 5, 0, 0, 0, 2, 0, 0, 0]);
    let mut h = Host::default();
    let tick = |p: &mut Player, h: &mut Host, input: InputFrame| p.tick(h, input, 32).unwrap();
    let click = |row: i32| InputFrame {
        buttons_pressed: buttons::MOUSE_LEFT,
        pointer_x: 100,
        pointer_y: 80 + row * 35,
        ..Default::default()
    };
    tick(&mut p, &mut h, InputFrame::default());
    tick(&mut p, &mut h, InputFrame::default());
    assert_eq!(h.layers[0]["layers"].as_array().unwrap().len(), 20);
    tick(&mut p, &mut h, click(5));
    tick(&mut p, &mut h, click(7));
    tick(&mut p, &mut h, InputFrame::default());
    assert!(matches!(
        &h.audio[..],
        [AudioRequest::Stop { channel: 1, .. }]
    ));
    let paint = &h.layers.last().unwrap()["layers"][0]["layer"]["paint"];
    assert_eq!(paint["text"], "Speaker\nあ");
    assert_eq!(paint["color"], json!([128, 255, 0, 255]));
    assert_eq!(
        tick(&mut p, &mut h, InputFrame::default()),
        VmYield::WaitForInput
    );
    let state = p.snapshot().unwrap();
    let script = p.program.take();
    p.restore(&state).unwrap();
    p.program = script;
    assert_eq!(
        tick(&mut p, &mut h, InputFrame::default()),
        VmYield::WaitForInput
    );
    tick(
        &mut p,
        &mut h,
        InputFrame {
            buttons_pressed: buttons::ENTER,
            ..Default::default()
        },
    );
    assert!(
        matches!(&h.audio[1],AudioRequest::PlayAsset{channel:1,source,..} if source.path.relative()=="ikura-voice/V000003.WAV")
    );
}

#[test]
fn modern_voice_groups_require_exact_layout() {
    for fields in [[7, 4, 0, 0, 0, 3, 0, 0, 0], [8, 5, 0, 0, 0, 2, 0, 0, 0]] {
        let e = voice_fixture(&fields)
            .tick(&mut Host::default(), InputFrame::default(), 16)
            .unwrap_err();
        assert!(format!("{e:#}").contains("unsupported YUKI EF"));
    }
}

#[test]
fn xor_clips_restarts_restores_and_retires() -> Result<()> {
    let mut args = vec![130, 0, 0, 0, 255, 15, 0, 2];
    args.extend(values(&[0x3fffffff, 0, 2, 1]));
    let mut p = fixture(&[
        (0x50, &values(&[2, 2, 1])),
        (0x58, &args),
        (0x53, &[2, 0, 0, 0, 0, 0, 0]),
        (0, &[]),
    ]);
    let mut h = Host::default();
    p.tick(&mut h, InputFrame::default(), 16)?;
    let snap = p.snapshot()?;
    let script = p.program.take();
    p.restore(&snap)?;
    p.program = script;
    for _ in 0..100 {
        p.tick(&mut h, InputFrame::default(), 0)?;
        if !h.patches.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(h.patches, vec![vec![254, 13, 3, 255]]);
    let snap = p.snapshot()?;
    let script = p.program.take();
    p.restore(&snap)?;
    p.program = script;
    p.restore_resources(&mut h)?;
    assert_eq!(h.patches[0], h.patches[1]);
    p.tick(&mut h, InputFrame::default(), 1)?;
    p.tick(&mut h, InputFrame::default(), 1)?;
    assert!(h.retired);
    Ok(())
}

#[test]
fn voice_settings_cancel_immediately_after_restore_retires_the_panel() -> Result<()> {
    let mut p = voice_fixture(&[7, 5, 0, 0, 0, 2, 0, 0, 0]);
    let mut h = Host::default();
    for _ in 0..2 {
        p.tick(&mut h, InputFrame::default(), 32)?;
    }
    p.tick(
        &mut h,
        InputFrame {
            buttons_pressed: buttons::ENTER,
            ..Default::default()
        },
        32,
    )?;
    let snapshot = p.snapshot()?;
    let mut damaged: Value = serde_json::from_slice(&snapshot)?;
    damaged[1]["services"]["sound"]["groups"]["editor"] = json!([250, 1]);
    assert!(p.restore(&serde_json::to_vec(&damaged)?).is_err());
    let mut damaged: Value = serde_json::from_slice(&snapshot)?;
    damaged[1]["services"]["sound"]["speakers"]["0"] = json!(["v10"]);
    assert!(p.restore(&serde_json::to_vec(&damaged)?).is_err());
    let program = p.program.take();
    p.restore(&snapshot)?;
    p.program = program;
    p.tick(
        &mut h,
        InputFrame {
            buttons_pressed: buttons::ESCAPE,
            ..Default::default()
        },
        32,
    )?;
    let ops = h.layers.last().unwrap()["layers"].as_array().unwrap();
    assert_eq!(ops.len(), 20);
    assert!(ops.iter().all(|v| v["op"] == "remove"));
    let state: Value = serde_json::from_slice(&p.snapshot()?)?;
    assert_eq!(state[1]["services"]["sound"]["groups"]["muted"], 0);
    Ok(())
}

#[test]
fn menu_wait_repolls_from_the_record_start_for_both_header_sizes() {
    for header in [&[8u8][..], &[0x80, 9][..]] {
        let mut bytes = vec![8, 0, 0, 0, 0x95, 0x97, 0, 0, 0x85];
        bytes.extend_from_slice(header);
        bytes.extend([0, 0, 1, 0, 1, 3, 0, 2]);
        let mut p = player(Script::parse(bytes).unwrap());
        let mut h = Host::default();
        for _ in 0..2 {
            assert_eq!(
                p.tick(&mut h, InputFrame::default(), 16).unwrap(),
                VmYield::BudgetExhausted
            );
            assert_eq!(p.state.vm.pc, 0);
        }
        p.tick(
            &mut h,
            InputFrame {
                buttons_pressed: buttons::MOUSE_RIGHT,
                ..Default::default()
            },
            16,
        )
        .unwrap();
        assert_eq!(p.state.vm.get(1), -1);
        assert_eq!(p.state.vm.pc, 7 + header.len() as u32);
        assert_eq!(
            p.tick(&mut h, InputFrame::default(), 16).unwrap(),
            VmYield::Halted
        );
    }
}

mod message_controls {
    use super::*;

    fn click(x: i32, y: i32) -> InputFrame {
        InputFrame {
            pointer_x: x,
            pointer_y: y,
            buttons_pressed: buttons::MOUSE_LEFT,
            ..Default::default()
        }
    }
    fn key(buttons_pressed: u64) -> InputFrame {
        InputFrame {
            buttons_pressed,
            ..Default::default()
        }
    }
    fn settle(p: &mut Player, h: &mut Host) -> Result<()> {
        let start = std::time::Instant::now();
        while p.preparation_pending() {
            ensure!(start.elapsed().as_secs() < 4, "message job timed out");
            p.tick(h, InputFrame::default(), 64)?;
            std::thread::sleep(std::time::Duration::from_micros(100));
        }
        Ok(())
    }
    fn start() -> Result<(Player, Host)> {
        let mut host = Host::default();
        let mut data = b"YUKI\x08\0\0\0\x95\x97\0\0".to_vec();
        let mut rect = vec![0];
        for x in [0i32, 368, 640, 112] {
            rect.extend(x.to_le_bytes())
        }
        rect.push(5);
        let records: &[(u8, &[u8])] = &[
            (0x53, &[0, 0, 0, 0, 10, 20, 30]),
            (0xf4, &[1]),
            (0xf5, &[1]),
            (0x20, &rect),
            (0x21, b"\0\0W.GG3\0M.GG3\0CMD_S.GGD\0P.GG3\0A.GG3\0S.GG3\0"),
            (0xa5, &4000u32.to_le_bytes()),
            (0x27, &[0, 20, 0, 0, 0]),
            (0x2b, b"\0\x03\xff\x15\0\0"),
            (0x8d, &[]),
            (0x2b, b"\0\x03\xff\x16\0\0"),
            (0x8d, &[]),
            (0, &[]),
        ];
        for &(code, args) in records {
            data.extend([code, (args.len() + 2) as u8]);
            data.extend_from_slice(args)
        }
        let mut p = player(Script::parse(data)?);
        // Synthetic indexed map with deliberately shifted click bounds.
        let mut image = vec![0xcd, 0xca, 0xc9, 0xb8, 40, 0, 0, 0];
        image.extend(640u32.to_le_bytes());
        image.extend(480u32.to_le_bytes());
        image.resize(24, 0);
        image.extend((640u32 * 480).to_le_bytes());
        image.resize(44 + 1028, 0);
        let mut labels = vec![255; 640 * 480];
        for i in 0..7 {
            let (x, y, w, height) = match i {
                0..=3 => (500, 200 + i * 40, 120, 40),
                4 => (500, 360, 120, 32),
                _ => (372 + (i - 5) * 64, 360, 64, 32),
            };
            for row in y..y + height {
                labels[row * 640 + x..row * 640 + x + w].fill(i as u8)
            }
        }
        for group in labels.chunks_exact(8) {
            image.push(255);
            image.extend(group)
        }
        host.fs
            .items
            .lock()
            .unwrap()
            .insert(VfsPath::new(Mount::Asset, "ikura-ggd/CMD_S.GGD")?, image);
        p.tick(&mut host, InputFrame::default(), 64)?;
        p.tick(&mut host, InputFrame::default(), 64)?;
        settle(&mut p, &mut host)?;
        assert!(p.state.click && p.state.ui.active);
        Ok((p, host))
    }
    #[test]
    fn mask_drives_buttons_and_modal_clicks_do_not_advance() -> Result<()> {
        let (mut p, mut h) = start()?;
        let pc = p.state.vm.pc;
        assert_eq!(
            h.layers.last().unwrap()["layers"].as_array().unwrap().len(),
            3
        );
        p.tick(&mut h, click(510, 363), 64)?;
        let commands = &h.layers.last().unwrap()["layers"];
        assert_eq!(commands[0]["layer"]["paint"]["asset"], "ikura-ggd/CMD.GG3");
        assert_eq!(
            commands[3]["layer"]["source_crop"],
            json!([120, 120, 120, 40])
        );
        p.tick(&mut h, click(510, 342), 64)?;
        assert!(h.layers.last().unwrap().to_string().contains("LOG"));
        p.tick(&mut h, key(buttons::ESCAPE), 64)?;
        p.tick(&mut h, key(buttons::SPACE), 64)?;
        assert!(
            h.layers.last().unwrap()["layers"]
                .as_array()
                .unwrap()
                .iter()
                .all(|op| op["op"] == "remove")
        );
        p.tick(&mut h, key(buttons::MOUSE_RIGHT), 64)?;
        assert_eq!(p.state.vm.pc, pc);
        p.tick(&mut h, click(510, 363), 64)?;
        p.tick(&mut h, click(510, 306), 64)?;
        assert!(h.layers.last().unwrap().to_string().contains("OPTIONS"));
        p.tick(&mut h, click(200, 172), 64)?;
        p.tick(&mut h, key(buttons::ESCAPE), 64)?;
        p.tick(&mut h, click(456, 366), 64)?;
        h.now = 2999;
        p.tick(&mut h, InputFrame::default(), 64)?;
        assert_eq!(p.state.vm.pc, pc);
        h.now = 3000;
        p.tick(&mut h, InputFrame::default(), 64)?;
        assert!(p.state.vm.pc > pc);
        Ok(())
    }
    #[test]
    fn skip_can_be_cancelled_between_text_and_wait() -> Result<()> {
        let (mut p, mut h) = start()?;
        p.tick(&mut h, click(380, 377), 64)?;
        p.tick(&mut h, InputFrame::default(), 64)?;
        assert!(!p.state.click);
        p.tick(&mut h, click(380, 377), 64)?;
        for _ in 0..5 {
            p.tick(&mut h, InputFrame::default(), 64)?;
        }
        assert!(p.state.click && !p.state.halted);
        Ok(())
    }
    #[test]
    fn quick_slots_rotate_and_invalid_data_leaves_the_current_line_intact() -> Result<()> {
        let (mut p, mut h) = start()?;
        let pc = p.state.vm.pc;
        for i in 0..11 {
            p.state.vm.set(17, i);
            p.tick(&mut h, key(buttons::F5), 64)?;
            settle(&mut p, &mut h)?;
        }
        let files = h.fs.list(Mount::Save, "")?;
        assert_eq!(
            files
                .iter()
                .filter(|n| n.starts_with("ikura-slot-"))
                .count(),
            10
        );
        assert_eq!(
            h.fs.read(&VfsPath::new(Mount::Save, "ikura-quick.idx")?)?,
            [50]
        );
        p.state.vm.set(17, -1);
        p.tick(&mut h, key(buttons::F7), 64)?;
        settle(&mut p, &mut h)?;
        assert_eq!(p.state.vm.get(17), 10);
        h.fs.write_atomic(
            &VfsPath::new(Mount::Save, "ikura-slot-50.json")?,
            b"invalid",
        )?;
        p.tick(&mut h, key(buttons::F7), 64)?;
        settle(&mut p, &mut h)?;
        assert_eq!(p.state.vm.pc, pc);
        assert!(
            p.state.click
                && h.layers
                    .last()
                    .unwrap()
                    .to_string()
                    .contains("Invalid save")
        );
        Ok(())
    }

    #[test]
    fn slots_resume_the_saved_wait_and_allow_advancing_again() -> Result<()> {
        for quick in [false, true] {
            let (mut p, mut h) = start()?;
            let pc = p.state.vm.pc;
            for saving in [true, false] {
                if quick {
                    p.tick(
                        &mut h,
                        key(if saving { buttons::F5 } else { buttons::F7 }),
                        64,
                    )?;
                } else {
                    p.tick(&mut h, click(510, 363), 64)?;
                    p.tick(&mut h, click(510, if saving { 215 } else { 255 }), 64)?;
                    settle(&mut p, &mut h)?;
                    p.tick(&mut h, click(120, 105), 64)?;
                }
                settle(&mut p, &mut h)?;
                assert_eq!(p.state.vm.pc, pc);
                assert!(p.state.click);
                p.tick(&mut h, key(buttons::ENTER), 64)?;
                p.tick(&mut h, InputFrame::default(), 64)?;
                assert!(p.state.vm.pc > pc);
            }
        }
        Ok(())
    }

    fn classic_start() -> Result<(Player, Host)> {
        let mut rect = vec![0];
        for x in [44i32, 320, 552, 152] {
            rect.extend(x.to_le_bytes())
        }
        rect.push(5);
        let mut p = fixture(&[
            (0x53, &[0, 0, 0, 0, 10, 20, 30]),
            (0xf4, &[1]),
            (0xf5, &[1]),
            (0x20, &rect),
            (0xa5, &4000u32.to_le_bytes()),
            (0x27, &[0, 20, 0, 0, 0]),
            (0x2b, b"\0\x03\xff\x15\0\x02\0"),
            (0x2b, b"\0\x03\xff\x16\0\x02\0"),
            (0, &[]),
        ]);
        let mut h = Host::default();
        assert_eq!(
            p.tick(&mut h, InputFrame::default(), 32)?,
            VmYield::WaitForInput
        );
        Ok((p, h))
    }

    fn popup(p: &mut Player, h: &mut Host, choice: u32) -> Result<()> {
        p.tick(h, key(buttons::MOUSE_RIGHT), 32)?;
        assert!(p.state.ui.paused());
        h.menu_selection = Some(choice);
        p.tick(h, InputFrame::default(), 32)?;
        settle(p, h)
    }

    #[test]
    fn classic_popup_honors_script_gates_and_freezes_timers() -> Result<()> {
        let (mut p, mut h) = classic_start()?;
        let pc = p.state.vm.pc;
        p.state.services.text_focus = false;
        p.tick(&mut h, key(buttons::MOUSE_RIGHT), 32)?;
        assert!(!p.state.ui.paused());
        p.state.services.text_focus = true;
        p.state.services.menu_focus = false;
        h.now = 80;
        p.state.vm.counter = Some((50, 7));
        p.state.vm.deadline = 180;
        p.tick(
            &mut h,
            InputFrame {
                pointer_x: 639,
                pointer_y: 479,
                ..key(buttons::MOUSE_RIGHT)
            },
            32,
        )?;
        let commands = &h.layers.last().unwrap()["ui"];
        assert_eq!(commands[1]["position"], json!([420, 192]));
        let items = &commands[0]["menu"]["items"];
        assert_eq!(items[4]["label"], "SAVE");
        assert_eq!(items[4]["enabled"], false);
        assert_eq!(items[3]["enabled"], true);
        h.now = 900;
        p.tick(&mut h, InputFrame::default(), 32)?;
        assert!(p.state.ui.paused());
        p.tick(&mut h, key(buttons::MOUSE_RIGHT), 32)?;
        assert!(!p.state.ui.paused());
        assert_eq!(p.state.vm.pc, pc);
        assert_eq!(p.state.vm.counter, Some((900, 37)));
        assert_eq!(p.state.vm.deadline, 1000);
        Ok(())
    }

    #[test]
    fn classic_save_load_and_history_consume_input() -> Result<()> {
        let (mut p, mut h) = classic_start()?;
        let saved = p.state.vm.pc;
        popup(&mut p, &mut h, 5)?;
        p.tick(&mut h, click(95, 105), 32)?;
        settle(&mut p, &mut h)?;
        assert!(h.fs.exists(&VfsPath::new(Mount::Save, "ikura-classic-slot-00.json")?));
        assert!(!p.state.ui.paused());
        p.tick(&mut h, key(buttons::ENTER), 32)?;
        assert_ne!(p.state.vm.pc, saved);
        popup(&mut p, &mut h, 9)?;
        assert!(h.layers.last().unwrap().to_string().contains("LOG"));
        p.tick(&mut h, key(buttons::ESCAPE), 32)?;
        popup(&mut p, &mut h, 4)?;
        p.tick(&mut h, click(95, 105), 32)?;
        settle(&mut p, &mut h)?;
        assert_eq!(p.state.vm.pc, saved);
        assert!(!p.state.ui.paused());
        p.tick(&mut h, key(buttons::ENTER), 32)?;
        assert_ne!(p.state.vm.pc, saved);
        Ok(())
    }

    #[test]
    fn classic_skip_releases_and_read_skip_stops_at_new_record() -> Result<()> {
        let (mut p, mut h) = classic_start()?;
        popup(&mut p, &mut h, 6)?;
        assert!(p.state.ui.classic_advance(1));
        assert!(!p.state.ui.classic_advance(2));
        assert!(p.state.ui.classic_advance(3));
        p.state.ui.classic_line(&p.state.vm, 700, 4);
        p.state.ui.classic_line(&p.state.vm, 700, 5);
        popup(&mut p, &mut h, 7)?;
        assert!(p.state.ui.classic_advance(6));
        p.state.ui.classic_line(&p.state.vm, 701, 7);
        assert!(!p.state.ui.classic_advance(8));
        assert!(!p.state.ui.classic_advance(9));
        Ok(())
    }

    #[test]
    fn classic_auto_options_hide_and_exit() -> Result<()> {
        let (mut p, mut h) = classic_start()?;
        let pc = p.state.vm.pc;
        popup(&mut p, &mut h, 2)?;
        p.tick(&mut h, key(buttons::SPACE), 32)?;
        popup(&mut p, &mut h, 3)?;
        p.tick(&mut h, click(190, 169), 32)?;
        p.tick(&mut h, click(190, 233), 32)?;
        assert_eq!(h.gains.last(), Some(&(0, 0.)));
        p.tick(&mut h, key(buttons::ESCAPE), 32)?;
        popup(&mut p, &mut h, 8)?;
        h.now = 2999;
        p.tick(&mut h, InputFrame::default(), 32)?;
        assert_eq!(p.state.vm.pc, pc);
        h.now = 3000;
        p.tick(&mut h, InputFrame::default(), 32)?;
        assert_ne!(p.state.vm.pc, pc);
        popup(&mut p, &mut h, 12)?;
        p.tick(&mut h, key(buttons::ESCAPE), 32)?;
        assert!(!p.state.halted);
        popup(&mut p, &mut h, 12)?;
        assert_eq!(p.tick(&mut h, click(200, 280), 32)?, VmYield::Halted);
        Ok(())
    }
}
