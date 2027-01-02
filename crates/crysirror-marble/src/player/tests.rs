// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::Profile;
use crysirror_core::{
    Result as CoreResult,
    service::{
        ClientStorage, FileSystem, MediaInfo, MediaPhase, MediaRequest, TextInputSessionHandle,
        TextInputSessionSpec,
    },
    state::Command,
};
use std::sync::Arc;

#[derive(Default)]
struct Assets(std::sync::Mutex<std::collections::BTreeMap<String, Vec<u8>>>);
impl ClientStorage for Assets {
    fn read(&self, path: &VfsPath) -> CoreResult<Vec<u8>> {
        Ok(match path.relative(){
            "anim/sample"=>{
                let mut bytes=[2u32,33,400,300,0,0].into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>();
                bytes.extend([0;12]);
                bytes.extend([52u32,55,3,3].into_iter().flat_map(u32::to_le_bytes));
                bytes.extend(b"abcdef");bytes
            }
            "SYS_FLASHBAK.S"=>b":A\nvisible,sub\n:END".to_vec(),
            "Main.S"=>b"@bg Sgaf\r\n!V002=2;V004=1\r\n@if(V002=2)@call sub:entry\r\n@mark 17\r\n@mark 17\r\n@stitle returning\r\n@cjmp V004\r\n{\r\n@movie unavailable\r\n{\r\n@obj_load 1,hero\r\n@obj_set 1,25,30\r\n}\r\nHello\x81\xa5\r\n@exitgame".to_vec(),
            "MAP.S"=>b":start\n2\nA,0,0,60,40\nB,350,70,100,20\n:title\n2\n*,10,20,100,50\n#,10,60,100,90,40,100,60,130,101,20\n:rgb\n2\n$1FA,0\n$aF1,2".to_vec(),
            "_SPRSET.S"=>b":actor\nwide\nhero,150,20\n:END\n*end".to_vec(),
            "ENDROLL.S"=>b"10\nhero,0\n*\ncredits\n*".to_vec(),
            "ROLL.S"=>b"@RESET\n@WIN 10,20,610,200\nCredits\n@PUT 0\n@WAIT 5\n@ERA 0".to_vec(),
            "VIEW.S"=>b":VIEW_1\n{\nSET:1\n}\n{\n1:hero,other\n}".to_vec(),
            "Dialog.S"=>b"@mark 41\n!E042=1\nOne\x81\xa5\nTwo\x81\xa5\nThree\x81\xa5\n@end".to_vec(),
            "Slots.S"=>b"@calc V002=7\n@save\n+\n@calc V002=9\n@load\n@exitgame".to_vec(),
            "Sub.S"=>b"@load\n:entry\n@calc V002=V002+1\n@sleep 91\n@end".to_vec(),
            "bgm/M01"|"voice/altX"|"voice/plain"=>b"OggS".to_vec(),
            "gra/wide"=>b"YB\x83\x03\0\0\0\0\0\0\0\0\x40\x03\x58\x02".to_vec(),
            "gra/Bunit"|"gra/hero"=>b"YB\x83\x03\0\0\0\0\0\0\0\0\x20\0\x40\0".to_vec(),
            _=>return Err(Error::NotFound),
        })
    }
    fn list(&self, _: Mount, _: &str) -> CoreResult<Vec<String>> {
        Ok(vec![
            "Main.S".into(),
            "Sub.S".into(),
            "Slots.S".into(),
            "Dialog.S".into(),
            "MAP.S".into(),
            "SYS_FLASHBAK.S".into(),
            "ROLL.S".into(),
            "ENDROLL.S".into(),
            "VIEW.S".into(),
        ])
    }
    fn remove(&self, path: &VfsPath) -> CoreResult<()> {
        assert_eq!(path.mount(), Mount::Save);
        self.0
            .lock()
            .unwrap()
            .remove(path.relative())
            .ok_or(Error::NotFound)?;
        Ok(())
    }
    fn exists(&self, path: &VfsPath) -> bool {
        (path.mount() == Mount::Asset
            && matches!(path.relative(), "gra/Munit" | "voice/altX" | "voice/plain"))
            || (path.mount() == Mount::Save && self.0.lock().unwrap().contains_key(path.relative()))
    }
    fn open_read(
        &self,
        path: &VfsPath,
    ) -> CoreResult<Arc<dyn crysirror_core::service::AssetReader>> {
        assert_eq!(path.mount(), Mount::Save);
        let bytes = self
            .0
            .lock()
            .unwrap()
            .get(path.relative())
            .cloned()
            .ok_or(Error::NotFound)?;
        Ok(Arc::new(crysirror_core::service::MemoryAssetReader(
            bytes.into(),
        )))
    }
    fn write_atomic(&self, path: &VfsPath, bytes: &[u8]) -> CoreResult<()> {
        assert_eq!(path.mount(), Mount::Save);
        self.0
            .lock()
            .unwrap()
            .insert(path.relative().to_owned(), bytes.into());
        Ok(())
    }
}
#[derive(Default)]
struct Host {
    scene: crysirror_scene::LayerSystem,
    reject: bool,
    files: Arc<Assets>,
    committed: String,
    input_open: bool,
    media: Option<MediaInfo>,
    voice: Option<String>,
    voice_gain: f32,
    music: Option<String>,
    time: u64,
    frame: serde_json::Value,
}
impl Host {
    fn layer(&self, id: u32) -> &serde_json::Value {
        assert!(self.scene.get(ClientId(3), id).is_some());
        &self.frame["layers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|cmd| cmd["layer"]["id"] == id)
            .unwrap()["layer"]
    }
}
impl FileSystem for Host {
    fn read(&mut self, _: ClientId, _: &VfsPath) -> CoreResult<Vec<u8>> {
        Err(Error::NotFound)
    }
    fn write_atomic(&mut self, _: ClientId, _: &VfsPath, _: &[u8]) -> CoreResult<()> {
        Err(Error::ReadOnly)
    }
}
impl HostServices for Host {
    fn publish_image_resource(
        &mut self,
        id: ClientId,
        n: u32,
        image: Arc<dyn crysirror_core::image_processing::ImageResource>,
    ) -> CoreResult<crysirror_core::service::UploadedImage> {
        assert_eq!(image.client(), id);
        Ok(crysirror_core::service::UploadedImage {
            path: VfsPath::new(Mount::Asset, &format!("objects/{n}"))?,
            size: image.size(),
            opaque: image.opaque(),
        })
    }
    fn release_image_resource(&mut self, _: ClientId, name: &str) -> CoreResult<()> {
        assert!(name.starts_with("objects/"));
        Ok(())
    }
    fn image_metadata(
        &mut self,
        _: ClientId,
    ) -> CoreResult<Arc<dyn crysirror_core::service::ImageMetadata>> {
        Ok(Arc::new(PaletteAssets))
    }
    fn begin_audio(&mut self, id: ClientId, request: AudioRequest) -> CoreResult<u64> {
        assert_eq!(id, ClientId(3));
        let AudioRequest::PlayAsset {
            source,
            channel,
            parameters,
            ..
        } = request
        else {
            return Err(Error::Unsupported("expected voice request"));
        };
        let asset = Some(source.path.relative().to_owned());
        match channel {
            0 => self.music = asset,
            1 => {
                self.voice = asset;
                self.voice_gain = parameters.gain;
            }
            _ => return Err(Error::Unsupported("unexpected test channel")),
        };
        Ok(7 + u64::from(channel))
    }
    fn submit_audio(&mut self, _: ClientId, request: AudioRequest) -> CoreResult<()> {
        match request {
            AudioRequest::Stop { channel: 0, .. } => self.music = None,
            AudioRequest::Stop { channel: 1, .. } => self.voice = None,
            _ => return Err(Error::Unsupported("unexpected test audio command")),
        }
        Ok(())
    }
    fn audio_playing(&self, id: ClientId, channel: u32) -> CoreResult<bool> {
        assert_eq!((id, channel), (ClientId(3), 1));
        Ok(self.voice.is_some())
    }
    fn audio_preparation(
        &mut self,
        id: ClientId,
        ticket: u64,
    ) -> CoreResult<crysirror_core::service::AudioPreparation> {
        assert_eq!(id, ClientId(3));
        assert!((7..=8).contains(&ticket));
        Ok(crysirror_core::service::AudioPreparation {
            channel: (ticket - 7) as u32,
            phase: crysirror_core::service::AudioPreparePhase::Ready,
            error: None,
        })
    }
    fn release_audio(&mut self, _: ClientId, _: u64) -> CoreResult<()> {
        Ok(())
    }
    fn mount_asset_provider(
        &mut self,
        id: ClientId,
        point: &str,
        provider: Arc<dyn crysirror_core::vfs::VfsProvider>,
    ) -> CoreResult<()> {
        assert_eq!(id, ClientId(3));
        assert_eq!(point, "marble-anim/sample");
        assert_eq!(provider.read("0.jpg")?, b"abc");
        assert_eq!(provider.read("1.jpg")?, b"def");
        Ok(())
    }
    fn open_text_input_session(
        &mut self,
        client: ClientId,
        spec: TextInputSessionSpec,
    ) -> CoreResult<TextInputSessionHandle> {
        assert!(spec.capture);
        self.input_open = true;
        Ok(TextInputSessionHandle {
            owner: 11,
            client,
            serial: 9,
        })
    }
    fn take_text_input_committed(
        &mut self,
        client: ClientId,
        handle: TextInputSessionHandle,
    ) -> CoreResult<Arc<String>> {
        assert_eq!(client, handle.client);
        Ok(Arc::new(std::mem::take(&mut self.committed)))
    }
    fn release_text_input_session(
        &mut self,
        client: ClientId,
        handle: TextInputSessionHandle,
    ) -> CoreResult<()> {
        assert_eq!(client, handle.client);
        self.input_open = false;
        Ok(())
    }
    fn media_request(&mut self, client: ClientId, request: MediaRequest) -> CoreResult<VfsPath> {
        assert_eq!(client, ClientId(3));
        match request {
            MediaRequest::Play { id: 1, asset, .. } if asset == "test.avi" => {
                self.media = Some(MediaInfo {
                    phase: MediaPhase::Loading,
                    position_ms: 0,
                    published_frames: 0,
                    paused: false,
                    frame_ms: 40,
                    size: Some([4, 4]),
                    duration_ms: None,
                });
            }
            MediaRequest::Remove { id: 1 } => {
                if self.media.unwrap().published_frames > 0 {
                    assert!(self.scene.get(ClientId(3), 500).is_none());
                }
                self.media = None;
            }
            _ => return Err(Error::Unsupported("unknown media request")),
        }
        VfsPath::new(Mount::Asset, "__surface/1")
    }
    fn media_info(&self, _: ClientId, _: u32) -> CoreResult<MediaInfo> {
        self.media.ok_or(Error::NotFound)
    }
    fn now_ms(&self) -> u64 {
        self.time
    }
    fn storage(&mut self, id: ClientId) -> CoreResult<Arc<dyn ClientStorage>> {
        assert_eq!(id, ClientId(3));
        Ok(self.files.clone())
    }
    fn submit(&mut self, _: ClientId, _: &[Command]) -> CoreResult<()> {
        Err(Error::Unsupported("unexpected commands"))
    }
    fn submit_engine(&mut self, id: ClientId, schema: u32, data: &[u8]) -> CoreResult<()> {
        assert_eq!(id, ClientId(3));
        assert_eq!(schema, 1);
        if self.reject {
            return Err(Error::Unsupported("rejected batch"));
        }
        self.frame = serde_json::from_slice(data).unwrap();
        let commands: Vec<crysirror_scene::layer::LayerCommand> =
            serde_json::from_value(self.frame["layers"].clone()).unwrap();
        self.scene.apply_batch(id, &commands).unwrap();
        Ok(())
    }
}
fn player() -> Player {
    Player::new(
        ClientId(3),
        Config {
            profile: Profile::Marble64,
            entry: "MAIN.S".to_string(),
        },
    )
    .unwrap()
}
fn run(vm: &mut Player, host: &mut Host) -> VmYield {
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        let status = vm.step(host, InputFrame::default(), 100).unwrap();
        if status != VmYield::BudgetExhausted {
            return status;
        }
        assert!(std::time::Instant::now() < limit);
        std::thread::yield_now();
    }
}
fn button(vm: &mut Player, h: &mut Host, key: u64) -> VmYield {
    vm.step(
        h,
        InputFrame {
            buttons_pressed: key,
            ..Default::default()
        },
        100,
    )
    .unwrap()
}
#[test]
fn completion_persists_outside_the_slot() {
    let mut h = Host::default();
    for count in 1..=2 {
        let mut vm = player();
        vm.script = Some(Script::parse(b"@gameclr\n@end").unwrap());
        assert_eq!(run(&mut vm, &mut h), VmYield::Halted);
        assert_eq!(vm.state.vars.eval("S100").unwrap(), count);
        assert_eq!(vm.state.vars.eval("E999").unwrap(), 1);
    }
    let mut vm = player();
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(90));
    assert_eq!(vm.state.vars.eval("S100").unwrap(), 2);
}
#[test]
fn portrait_gap_retain_and_erase() {
    let mut h = Host::default();
    let mut vm = player();
    vm.script = Some(
        Script::parse(b"@spr hero,,0\n+\n@spr -,hero,0\n+\n@clrb 0L\n+\n@clrb 0\n@end").unwrap(),
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(2)["rect"], json!([234, 0, 32, 64]));
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::BudgetExhausted
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(3)["rect"], json!([534, 0, 32, 64]));
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::WaitForInput
    );
    assert_eq!(h.layer(2)["rect"], json!([534, 0, 32, 64]));
    assert!(h.scene.get(ClientId(3), 3).is_none());
    assert_eq!(button(&mut vm, &mut h, buttons::ENTER), VmYield::Halted);
    assert!(vm.state.portraits.is_empty());
}
#[test]
fn part_sheet_crops_and_bounds() {
    let mut h = Host::default();
    let mut vm = player();
    vm.script =
        Some(Script::parse(b"@partsload hero,hero\n@ptset 8,0,24,32,S015+10,30\n+").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    let part = &h.layer(140);
    assert_eq!(part["rect"], json!([11, 30, 16, 32]));
    assert_eq!(part["uv"], json!([0.25, 0.0, 0.75, 0.5]));
    assert!(vm.execute(&mut h, "@ptset 8,0,33,32,0,0").is_err());
}
#[test]
fn specials_follow_native_timers_ranges_and_layers() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script=Some(Script::parse(b"@bg Sggg\n@special 0\n@special 1\n@special 2,10,580,8\n@special 3\n@special 4\n!E001=1;E038=1;E039=1;E101=1;E607=1;E608=1\n@special 6\n@special 7\n@special 8\n+").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(20));
    h.time = 280;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(330));
    assert_eq!(h.layer(1)["rect"][1], -20);
    h.time = 330;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(380));
    assert_eq!(h.layer(1)["rect"][1], 20);
    h.time = 780;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(800));
    h.time = 1300;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(1320));
    h.time = 1820;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(1)["filter"]["mono"], 1.0);
    assert_eq!(h.layer(192)["rect"], json!([0, 0, 800, 10]));
    assert_eq!(h.layer(194)["paint"]["text"], "1");
}
#[test]
fn scroll_moves_one_pixel_per_interval_and_skips_to_rest() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script = Some(Script::parse(b"@scroll wide,3,10,0\n+").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(10));
    assert_eq!(h.layer(1)["rect"], json!([-32, 0, 832, 600]));
    h.time = 47;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(50));
    assert_eq!(h.layer(1)["rect"], json!([-28, 0, 832, 600]));
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::WaitForInput
    );
    assert_eq!(h.layer(1)["rect"], json!([0, 0, 832, 600]));
}
#[test]
fn shake_and_late_frame() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script = Some(Script::parse(b"@bg S000\n@shake 1,8,10\n+").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(10));
    assert_eq!(h.layer(1)["rect"][0], -8);
    h.time = 32;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(40));
    assert_eq!(h.layer(1)["rect"][0], 2);
    h.time = 40;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(1)["rect"][0], 0);
}
#[test]
fn direct_overlay_and_distinct_wipe_buffer() {
    let mut vm = player();
    vm.config.profile = Profile::Marble65;
    let mut h = Host::default();
    vm.script = Some(
        Script::parse(
            b"@direct hero,100,10,20\n@ovr hero,0,30,40\n@wipeset hero\n+\n@ovr OFF\n@end",
        )
        .unwrap(),
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(100));
    assert_eq!(h.layer(140)["rect"], json!([10, 20, 32, 64]));
    h.time = 100;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(190)["rect"], json!([30, 40, 32, 64]));
    assert_eq!(vm.state.vars.eval("S035").unwrap(), 1);
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::BudgetExhausted
    );
    assert_eq!(vm.state.vars.eval("S035").unwrap(), 0);
    assert!(vm.state.wipe.is_some());
}
#[test]
fn gallery_only_shows_unlocked_entries() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script =
        Some(Script::parse(b"@gra hero\n@viewer VIEW_1\n@cgfull\n@viewer VIEW_1\n@end").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(
        button(&mut vm, &mut h, buttons::RIGHT),
        VmYield::WaitForInput
    );
    assert_eq!(h.layer(501)["paint"]["asset"], "gra/hero");
    assert_eq!(
        button(&mut vm, &mut h, buttons::ESCAPE),
        VmYield::BudgetExhausted
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(
        button(&mut vm, &mut h, buttons::RIGHT),
        VmYield::WaitForInput
    );
    assert_eq!(h.layer(501)["paint"]["asset"], "gra/other");
}
#[test]
fn movie_surface_only_while_published() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script = Some(Script::parse(b"@movie test.avi\n@end").unwrap());
    assert_eq!(button(&mut vm, &mut h, 0), VmYield::BudgetExhausted);
    assert_eq!(button(&mut vm, &mut h, 0), VmYield::BudgetExhausted);
    assert!(h.frame.is_null());
    assert!(vm.snapshot().is_err());
    let f = h.media.as_mut().unwrap();
    f.phase = MediaPhase::Playing;
    f.published_frames = 1;
    assert_eq!(button(&mut vm, &mut h, 0), VmYield::BudgetExhausted);
    assert_eq!(h.layer(500)["paint"]["asset"], "__surface/1");
    h.media.as_mut().unwrap().phase = MediaPhase::Ended;
    h.time = 1099;
    assert_eq!(button(&mut vm, &mut h, 0), VmYield::BudgetExhausted);
    h.time = 1100;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(1150));
    assert!(h.media.is_some() && h.scene.get(ClientId(3), 500).is_none());
    h.time = 1150;
    assert_eq!(run(&mut vm, &mut h), VmYield::Halted);
    assert!(h.media.is_none());
}
#[test]
fn movie_ignores_early_clicks_and_closes_without_blocking_the_host() {
    for profile in [Profile::Marble64, Profile::Marble65] {
        let mut vm = player();
        vm.config.profile = profile;
        let mut h = Host::default();
        vm.script = Some(Script::parse(b"@movie test.avi\n@end").unwrap());
        h.time = 500;
        button(&mut vm, &mut h, 0);
        let info = h.media.as_mut().unwrap();
        info.published_frames = 1;
        info.phase = MediaPhase::Playing;
        h.time = 1544;
        assert_eq!(
            button(&mut vm, &mut h, buttons::MOUSE_LEFT),
            VmYield::BudgetExhausted
        );
        assert!(h.scene.get(ClientId(3), 500).is_some());
        h.time = 1545;
        assert_eq!(
            button(&mut vm, &mut h, buttons::MOUSE_LEFT),
            VmYield::WaitUntil(1595)
        );
        assert!(h.scene.get(ClientId(3), 500).is_none());
        h.time = 1594;
        assert_eq!(
            button(&mut vm, &mut h, buttons::ENTER),
            VmYield::WaitUntil(1595)
        );
        assert!(h.media.is_some());
        h.time = 1595;
        assert_eq!(run(&mut vm, &mut h), VmYield::Halted);
        assert!(h.media.is_none());
    }
}
#[test]
fn name_fields_commit_and_cancel() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script = Some(Script::parse(b"@setname\n@setname\n@end").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    h.committed = "花".into();
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::WaitForInput
    );
    h.committed = "子".into();
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::BudgetExhausted
    );
    assert!(!h.input_open);
    assert_eq!(vm.state.vars.eval("S006").unwrap(), 1);
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    h.committed = "Other".into();
    assert_eq!(
        button(&mut vm, &mut h, buttons::ESCAPE),
        VmYield::BudgetExhausted
    );
    assert_eq!(vm.state.strings[..2], ["花", "子"]);
    assert!(!h.input_open);
}
#[test]
fn slot_save_restore_and_cancel() {
    let mut h = Host::default();
    let mut vm = player();
    vm.state.cursor.path = "Slots.S".into();
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(301)["paint"]["text"], "Save 01   (empty)");
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::BudgetExhausted
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert!(vm.state.click);
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::BudgetExhausted
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(vm.state.vars.eval("V002").unwrap(), 9);
    assert_eq!(h.layer(301)["paint"]["text"], "Load 01");
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::BudgetExhausted
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(vm.state.vars.eval("V002").unwrap(), 7);
    assert!(vm.state.click);
    assert_eq!(
        button(&mut vm, &mut h, buttons::ENTER),
        VmYield::BudgetExhausted
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(button(&mut vm, &mut h, buttons::ESCAPE), VmYield::Halted);
}
#[test]
fn switch_and_interactive_branches() {
    let mut h = Host::default();
    let mut vm = player();
    vm.script=Some(Script::parse(b"@switch\n{(V000=1)\n@movie missing\n{(V000=0)\n@string 0,Choice\n{\n@movie missing\n}\n>Speaker\nWhich?\n@select\n{(V000=1)Missing\n@movie missing\n{$0\n@movie missing\n{(V000=0)Last\n!V002=42\n}\n@exitgame").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(201)["paint"]["text"], "Speaker\nWhich?");
    assert_eq!(h.layer(301)["paint"]["text"], "Choice");
    assert_eq!(h.layer(303)["paint"]["text"], "Last");
    assert_eq!(
        button(&mut vm, &mut h, buttons::DOWN),
        VmYield::WaitForInput
    );
    assert_eq!(button(&mut vm, &mut h, buttons::ENTER), VmYield::Halted);
    assert_eq!(vm.state.vars.eval("V002").unwrap(), 42);
    assert!(h.scene.get(ClientId(3), 303).is_none());
}
#[test]
fn native_call_restore_render_and_wait() {
    let mut h = Host::default();
    let mut vm = player();
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(90));
    assert_eq!(vm.state.vars.eval("V002").unwrap(), 3);
    assert_eq!(vm.state.background, Some([255, 160, 240, 255]));
    assert_eq!(vm.state.calls.len(), 1);
    let snap = vm.snapshot().unwrap();
    let mut resumed = player();
    resumed.restore(&snap).unwrap();
    h.time = 89;
    assert_eq!(run(&mut resumed, &mut h), VmYield::WaitUntil(90));
    h.time = 90;
    assert_eq!(run(&mut resumed, &mut h), VmYield::WaitForInput);
    assert!(resumed.state.already_read);
    assert_eq!(resumed.state.title, "returning");
    assert!(resumed.state.calls.is_empty());
    assert_eq!(h.layer(10)["rect"], json!([25, 30, 32, 32]));
    assert_eq!(h.layer(201)["paint"]["text"], "Hello");
    let input = InputFrame {
        buttons_pressed: buttons::ENTER,
        ..Default::default()
    };
    let status = resumed.step(&mut h, input, 20).unwrap();
    assert!(resumed.state.halted);
    // The return consumed Enter. A pending progress write may defer Halted.
    if status == VmYield::BudgetExhausted {
        assert!(resumed.records.writer.is_some());
        assert_eq!(run(&mut resumed, &mut h), VmYield::Halted);
    } else {
        assert_eq!(status, VmYield::Halted);
    }
    assert!(resumed.records.writer.is_none());
}
#[test]
fn unsupported_forms_and_bank_reset() {
    let mut vm = player();
    let mut h = Host::default();
    for cmd in [
        "@obj_load 9,../escape",
        "@special 9",
        "@call ../other",
        "@gra a,invalid",
        "@movie ../intro",
        "@wipeset 2",
    ] {
        assert!(vm.execute(&mut h, cmd).is_err(), "{cmd}");
    }
    vm.execute(&mut h, "@calc V001=9;E002=1;F002=1;G1=7;T9000=1")
        .unwrap();
    vm.execute(&mut h, "@rec").unwrap();
    assert!(
        vm.state
            .vars
            .condition("V001=0&F002=0&E002=1&G1=7&T9000=1&S151=1")
            .unwrap()
    );
}

#[test]
fn game_init_keeps_persistent_banks() {
    let mut v = Variables::default();
    v.assign("E999=1;G3=4;V000=1;F001=1;T1234=1;S095=10")
        .unwrap();
    v.game_init();
    assert!(
        v.condition("E999=1&G3=4&V000=0&F001=0&T1234=0&S080=400&S089=700&S095=0")
            .unwrap()
    );
}

#[test]
fn load_before_any_layers() {
    let mut h = Host::default();
    let mut vm = player();
    vm.script = Some(Script::parse(b"@load\n@calc V002=1\n@sleep 9999\n@end").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(
        button(&mut vm, &mut h, buttons::ESCAPE),
        VmYield::WaitUntil(9990)
    );
    assert_eq!(vm.state.vars.eval("V002").unwrap(), 1);
    assert!(
        h.frame["layers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|cmd| cmd["op"] == "remove")
    );
}

#[test]
fn overlay_and_sparse_gallery_only_retire_committed_layers() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script = Some(Script::parse(b"@viewer VIEW_1\n@load\n@end").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert!(h.scene.get(vm.id, 501).is_none());
    assert!(h.scene.get(vm.id, 502).is_some());
    assert_eq!(
        button(&mut vm, &mut h, buttons::ESCAPE),
        VmYield::BudgetExhausted
    );
    assert!(vm.live_layers.is_empty());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    // Ten rows, cancel, panel, heading, page number and four buttons.
    assert_eq!(vm.live_layers.len(), 2 * 11 + 3 + 4 * 2);
    assert_eq!(button(&mut vm, &mut h, buttons::ESCAPE), VmYield::Halted);
    assert!(vm.live_layers.is_empty());
}
#[test]
fn rejected_batch_does_not_change_layer_ownership() {
    let mut vm = player();
    let mut h = Host::default();
    vm.state.text = "Hello".into();
    vm.dirty = true;
    h.reject = true;
    assert!(vm.present(&mut h).is_err());
    assert!(vm.live_layers.is_empty());
    h.reject = false;
    vm.present(&mut h).unwrap();
    assert_eq!(vm.live_layers, BTreeSet::from([200, 201]));
    vm.state.text.clear();
    vm.dirty = true;
    h.reject = true;
    assert!(vm.present(&mut h).is_err());
    assert_eq!(vm.live_layers, BTreeSet::from([200, 201]));
    h.reject = false;
    vm.present(&mut h).unwrap();
    assert!(vm.live_layers.is_empty());
    vm.dirty = true;
    vm.present(&mut h).unwrap();
}
#[test]
fn grouped_sprmv_tracks_native_registers_and_delays() {
    let mut vm = player();
    vm.script = Some(Script::parse(b"@chgprm\n@sprmv hero,300,10,2:hero,500,40,4\n+").unwrap());
    let mut h = Host::default();
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(30));
    assert_eq!(&vm.state.vars.system[81..83], &[250, 550]);
    h.time = 60;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(90));
    assert_eq!(&vm.state.vars.system[81..83], &[300, 525]);
    assert_eq!(&vm.state.vars.system[91..93], &[10, 20]);
    h.time = 120;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(&vm.state.vars.system[81..83], &[300, 500]);
    assert_eq!(&vm.state.vars.system[91..93], &[10, 40]);
    for cmd in [
        "@sprmv hero,4,4",
        "@manpu ../sheet,1",
        "@efxanim sheet,0",
        "@anim ../intro",
    ] {
        assert!(vm.execute(&mut h, cmd).is_err());
    }
}
#[test]
fn clickmap_guarded_rows_click_and_timeout() {
    for click in [false, true] {
        let mut vm = player();
        vm.script = Some(
            Script::parse(b"@clickmap start\n{(V001=1)\n!V002=1\n{\n!V002=2\n{@5\n!V002=3\n}\n+")
                .unwrap(),
        );
        let mut host = Host::default();
        assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(100));
        assert_eq!(host.layer(300)["rect"], json!([100, 20, 251, 51]));
        if click {
            let input = InputFrame {
                pointer_x: 100,
                pointer_y: 20,
                buttons_pressed: buttons::MOUSE_LEFT,
                ..Default::default()
            };
            vm.step(&mut host, input, 100).unwrap();
        } else {
            host.time = 100;
        }
        assert_eq!(run(&mut vm, &mut host), VmYield::WaitForInput);
        assert_eq!(
            vm.state.vars.eval("V002").unwrap(),
            if click { 2 } else { 3 }
        );
    }
}
#[test]
fn roll_window_wait_and_endroll_cues() {
    let mut vm = player();
    vm.script = Some(Script::parse(b"@roll roll\n@special 5\n+").unwrap());
    let mut host = Host::default();
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(500));
    assert_eq!(host.layer(502)["paint"]["text"], "Credits");
    assert_eq!(host.layer(502)["rect"], json!([10, 20, 600, 32]));
    host.time = 501;
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(511));
    assert_eq!(host.layer(501)["paint"]["asset"], "gra/hero");
    host.time = 2001;
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(2011));
    assert_eq!(host.layer(502)["paint"]["text"], "credits");
    host.time = 3700;
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitForInput);
}
#[test]
fn background_animation_runs_during_input_and_clamps_order() {
    let mut vm = player();
    let mut host = Host::default();
    vm.script = Some(Script::parse(b"@bg_anim 2,hero,wide,#10\n+\n@bg_anim END\n+").unwrap());
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(60));
    assert_eq!(host.layer(1)["paint"]["asset"], "gra/wide");
    host.time = 60;
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(120));
    assert_eq!(host.layer(1)["paint"]["asset"], "gra/hero");
    vm.step(
        &mut host,
        InputFrame {
            buttons_pressed: buttons::ENTER,
            ..Default::default()
        },
        100,
    )
    .unwrap();
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitForInput);
    assert_eq!(host.layer(1)["paint"]["asset"], "gra/hero");
    assert!(vm.execute(&mut host, "@bg_anim 1,hero,#2").is_err());
    assert!(vm.execute(&mut host, "@bg_anim OFS,2,20,0,42").is_ok());
}
#[test]
fn effect_sections_resolve_timing_and_filter() {
    let mut vm = player();
    let mut host = Host::default();
    vm.script = Some(Script::parse(b"+").unwrap());
    vm.state.background = Some([0, 0, 0, 255]);
    let data =
        Script::parse(b":shake\nS,10,15,30,0,0\nN,20,20\nFa0gc,40,F,10\n:other\ninvalid").unwrap();
    vm.apply_companion(sidecar::Action::Effect("shake".to_owned()), data, 0)
        .unwrap();
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(10));
    assert_eq!(host.layer(1)["rect"], json!([15, 30, 800, 600]));
    host.time = 20;
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(40));
    assert_eq!(host.layer(1)["filter"]["invert"], 1.0);
    host.time = 75;
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(100));
    assert_eq!(host.layer(196)["paint"]["color"], json!([160, 0, 255, 192]));
    host.time = 110;
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitForInput);
    assert!(host.scene.get(ClientId(3), 196).is_none());
}
#[test]
fn marble64_mapctrl_keeps_original_marker_index() {
    let mut vm = player();
    let mut h = Host::default();
    let data = Script::parse(b":POS\n1,10,20\n2,50,70,60,100\n:north\n2,1\n1,0,F001=1\n2,0\n:END")
        .unwrap();
    vm.apply_companion(sidecar::Action::Board(Some("north".into())), data, 0)
        .unwrap();
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(290)["paint"]["asset"], "gra/mapbase2");
    assert_eq!(h.layer(291)["rect"], json!([42, 62, 40, 40]));
    vm.choose_map(&mut h, 0).unwrap();
    assert_eq!(vm.state.vars.eval("V550").unwrap(), 2);
    assert_eq!(vm.state.deadline, 500);
}
#[test]
fn marble65_mapctrl_route_flags_and_call() {
    let mut vm = player();
    let data=Script::parse(b":PLACE\n0,1,2,3,4,0,0,start,icon,1(F001=0)\n2,100,200,200,300,0,0,sub,east\n:ROUTE\n1,0,2\n:END").unwrap();
    vm.apply_companion(sidecar::Action::Board(None), data, 0)
        .unwrap();
    vm.choose_map(&mut Host::default(), 0).unwrap();
    assert_eq!(vm.state.vars.eval("V900").unwrap(), 2);
    assert_eq!(vm.state.vars.eval("V022").unwrap(), 2);
    assert_eq!(vm.state.vars.eval("F801").unwrap(), 1);
    assert_eq!(vm.state.vars.eval("F902").unwrap(), 1);
    assert_eq!(vm.state.cursor.path, "sub.S");
    assert_eq!(vm.state.calls.len(), 1);
}
#[test]
fn tree_depth_and_replay_unlocks() {
    let mut vm = player();
    vm.state.vars.assign("T0002=1;T0003=1").unwrap();
    let data = Script::parse_rows(
        b"header\nclosed,1,hidden\n child,2,hidden\nopen,3,sub:entry\nEND\nALLEND",
        true,
    )
    .unwrap();
    vm.apply_companion(sidecar::Action::Catalogue(Some(0)), data, 0)
        .unwrap();
    vm.choose_catalogue(0).unwrap();
    assert_eq!(vm.state.cursor.path, "sub.S");
    assert_eq!(vm.state.cursor.label.as_deref(), Some("entry"));
    vm.state.unlock().unwrap();
    let data =
        Script::parse(b":SETTING\nA,B\n:A\n*title\nlocked,other\nvisible,sub\n:END").unwrap();
    vm.apply_companion(sidecar::Action::Catalogue(None), data, 0)
        .unwrap();
    vm.choose_catalogue(0).unwrap();
    assert_eq!(vm.state.cursor.path, "k_sub.S");
    let mut host = Host::default();
    vm.execute(&mut host, "@chain elsewhere").unwrap();
    vm.execute(&mut host, "@vend").unwrap();
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitForInput);
    assert_eq!(vm.state.cursor.path, "sub.S");
    assert_eq!(vm.state.calls.len(), 1);
}
#[test]
fn animq_mount_playback_skip_and_retirement() {
    let mut vm = player();
    vm.script = Some(Script::parse(b"@animq sample,12,24,1\n+").unwrap());
    let mut host = Host::default();
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(33));
    assert_eq!(host.layer(500)["rect"], json!([12, 24, 800, 600]));
    assert!(vm.snapshot().is_err());
    host.time = 33;
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(66));
    assert_eq!(
        host.layer(500)["paint"]["asset"],
        "marble-anim/sample/1.jpg"
    );
    vm.step(
        &mut host,
        InputFrame {
            buttons_pressed: buttons::ENTER,
            ..Default::default()
        },
        100,
    )
    .unwrap();
    assert_eq!(vm.state.vars.system[36], 1);
    assert!(host.scene.get(ClientId(3), 500).is_none());
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitForInput);
}
#[test]
fn title_artwork_tracks_pointer_and_removes_both_highlights() {
    let mut vm = player();
    let mut host = Host::default();
    vm.script = Some(
        Script::parse(b"@partsload wide\n@clickmap title\n{\n!V010=1\n{\n!V010=2\n}\n+").unwrap(),
    );
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitForInput);
    assert_eq!(host.layer(380)["rect"], json!([10, 20, 90, 30]));
    assert!(host.scene.get(ClientId(3), 300).is_none());
    let mut input = InputFrame {
        pointer_x: 45,
        pointer_y: 70,
        ..Default::default()
    };
    vm.step(&mut host, input, 100).unwrap();
    assert_eq!(host.layer(380)["rect"], json!([10, 60, 90, 30]));
    assert_eq!(host.layer(381)["rect"], json!([101, 20, 20, 30]));
    vm.step(
        &mut host,
        InputFrame {
            pointer_x: 799,
            pointer_y: 599,
            ..Default::default()
        },
        100,
    )
    .unwrap();
    assert!(host.scene.get(ClientId(3), 380).is_none());
    assert!(host.scene.get(ClientId(3), 381).is_none());
    input.buttons_pressed = buttons::MOUSE_LEFT;
    vm.step(&mut host, input, 100).unwrap();
    assert_eq!(vm.state.vars.eval("V010").unwrap(), 2);
    for id in [380, 381] {
        assert!(host.scene.get(ClientId(3), id).is_none());
    }
}
#[test]
fn graphics_effect_and_named_sprite_patch() {
    let mut vm = player();
    let mut host = Host::default();
    vm.script = Some(Script::parse(b"!S016=5\n*gra S000,17\n@spr #actor,1\n+").unwrap());
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(1000));
    assert_eq!(host.layer(1)["paint"]["color"], json!([0, 0, 0, 255]));
    host.time = 1000;
    assert_eq!(run(&mut vm, &mut host), VmYield::WaitUntil(1240));
    assert_eq!(host.layer(2)["paint"]["asset"], "gra/wide");
    assert_eq!(host.layer(6)["paint"]["asset"], "gra/hero");
    assert_eq!(host.layer(6)["rect"], json!([134, 20, 32, 64]));
}
#[test]
fn spaced_conditional_call_and_name_substitution() {
    let mut vm = player();
    let mut host = Host::default();
    vm.state.strings[1] = "Name".to_owned();
    vm.execute(&mut host, "＄１<name>").unwrap();
    assert_eq!(vm.state.text, "Name（name）");
    vm.execute(&mut host, "@if (E901=0) @chain test").unwrap();
    assert_eq!(vm.state.cursor.path, "test.S");
}

#[test]
fn portrait_masks_and_nonfatal_native_lookups() {
    let mut h = Host::default();
    let mut vm = player();
    vm.script = Some(Script::parse(b"@spr Bunit,0\n@go missing\n@spr Bmissing,0\n+").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(2)["paint"]["asset"], "gra/Bunit");
    assert_eq!(h.layer(2)["filter"]["mask"]["asset"], "gra/Munit");
}

#[test]
fn named_switch_matches_the_full_group_and_skips_other_bodies() {
    for profile in [Profile::Marble64, Profile::Marble65] {
        for n in [0, 1, 2] {
            let mut vm = player();
            vm.config.profile = profile;
            let mut h = Host::default();
            vm.script=Some(Script::parse(format!("@calc V001={n}\n@switch x\n{{:xx\n@special invalid\n}}:xx\n{{:x(V001=0)\n@switch inner\n{{:inner\n!V003=10\n}}:inner\n{{:x(V001=1)\n!V003=11\n{{:x\n!V003=12\n}}:x\n@switch z\n{{:z(V001=9)\n@special invalid\n}}:z\n+").as_bytes()).unwrap());
            assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
            assert_eq!(vm.state.vars.eval("V003").unwrap(), 10 + n);
        }
    }
    assert!(
        Script::parse(b"{:a\n}:aa")
            .unwrap()
            .group_end(0, "a")
            .is_err()
    );
}

#[test]
fn graphic_transition_operands_apply_after_asset_preparation() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script = Some(
        Script::parse(b"!S016=2\n@bg S000 1\n@ovr hero,7,2,3\n@ovr OFF,4\n@scroll wide,3,10,2\n+")
            .unwrap(),
    );
    for (now, duration) in [(0, 240), (240, 900), (1140, 1800), (2940, 320)] {
        h.time = now;
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(now + duration));
        if now == 240 {
            assert_eq!(h.layer(190)["rect"], json!([2, 3, 32, 64]));
        }
        if now == 1140 {
            assert!(h.scene.get(ClientId(3), 190).is_none());
        }
    }
    assert_eq!(h.layer(1)["rect"], json!([-32, 0, 832, 600]));
}

struct PaletteAssets;
struct PaletteJob(bool, u32);
impl crysirror_core::image_processing::ImageProcess for PaletteJob {
    fn poll(&mut self) -> CoreResult<crysirror_core::image_processing::ImageProcessState> {
        use crysirror_core::image_processing::{ImageProcessState, RgbaImage};
        if !self.0 {
            self.0 = true;
            return Ok(ImageProcessState::Pending);
        }
        let mut rgba = vec![0; 32 * self.1 as usize * 4];
        rgba[4..8].copy_from_slice(&[0xab, 0xfa, 0x13, 255]);
        Ok(ImageProcessState::Ready(Arc::new(RgbaImage::new(
            ClientId(3),
            [32, self.1],
            rgba.into(),
        )?)))
    }
}
impl crysirror_core::service::ImageMetadata for PaletteAssets {
    fn size(&self, _: &str) -> CoreResult<[u32; 2]> {
        Ok([32, 64])
    }
    fn begin_process(
        &self,
        input: crysirror_core::image_processing::ImageInput,
        effects: Arc<[u8]>,
    ) -> CoreResult<crysirror_core::image_processing::ImageJob> {
        if matches!(
            input,
            crysirror_core::image_processing::ImageInput::Raster { .. }
        ) {
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&effects).unwrap()[0]["kind"],
                "copy_channel"
            );
            return Ok(Box::new(PaletteJob(false, 32)));
        }
        assert!(
            matches!(input,crysirror_core::image_processing::ImageInput::Asset{path,..} if path=="gra/hero")
        );
        assert_eq!(&effects[..], b"[]");
        Ok(Box::new(PaletteJob(false, 64)))
    }
}
#[test]
fn clickmap_rgb_uses_resident_pixels_and_rebuilds_after_restore() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script = Some(
        Script::parse(b"@partsload hero,wide\n@clickmap rgb\n{\n!V003=1\n{\n!V003=2\n}\n+")
            .unwrap(),
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert!(h.scene.get(ClientId(3), 300).is_none());
    let snapshot = vm.snapshot().unwrap();
    vm.restore(&snapshot).unwrap();
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    let input = |x| InputFrame {
        pointer_x: x,
        pointer_y: 0,
        buttons_pressed: buttons::MOUSE_LEFT,
        ..Default::default()
    };
    for x in [-1, 0, 33] {
        assert_eq!(
            vm.step(&mut h, input(x), 100).unwrap(),
            VmYield::WaitForInput
        )
    }
    vm.script = Some(
        Script::parse(b"@partsload hero,wide\n@clickmap rgb\n{\n!V003=1\n{\n!V003=2\n}\n+")
            .unwrap(),
    );
    assert_eq!(
        vm.step(&mut h, input(1), 100).unwrap(),
        VmYield::WaitForInput
    );
    assert_eq!(vm.state.vars.eval("V003").unwrap(), 2);
}

#[test]
fn named_protagonist_reentry_compares_against_config_defaults() {
    let mut vm = player();
    vm.state.default_names = ["A".into(), "B".into()];
    vm.state.strings[0] = "A".into();
    vm.state.strings[1] = "B".into();
    vm.script = Some(Script::parse(b"@setname\n@setname\n@setname\n@exitgame").unwrap());
    let mut h = Host::default();
    let click = |vm: &mut Player, h: &mut Host, x, y| {
        vm.step(
            h,
            InputFrame {
                buttons_pressed: buttons::MOUSE_LEFT,
                pointer_x: x,
                pointer_y: y,
                ..Default::default()
            },
            100,
        )
        .unwrap()
    };
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    h.committed = "C".into();
    click(&mut vm, &mut h, 432, 280);
    click(&mut vm, &mut h, 502, 370);
    assert_eq!(vm.state.strings[1], "BC");
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    click(&mut vm, &mut h, 502, 370);
    assert_eq!(vm.state.vars.system[6], 1);
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    click(&mut vm, &mut h, 180, 370);
    click(&mut vm, &mut h, 502, 370);
    assert_eq!(vm.state.vars.system[6], 0);
    assert_eq!(vm.state.strings[1], "B");
    assert_eq!(run(&mut vm, &mut h), VmYield::Halted);
}

#[test]
fn exit_returns_only_from_a_viewer() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script = Some(Script::parse(b"@exit\n!V003=8\n@exitgame\n!V003=9").unwrap());
    assert_eq!(run(&mut vm, &mut h), VmYield::Halted);
    assert_eq!(vm.state.vars.eval("V003").unwrap(), 8);
    let mut vm = player();
    vm.state.visited.insert("SUB".to_owned());
    let data = Script::parse(b":A\nvisible,sub\n:END").unwrap();
    vm.apply_companion(sidecar::Action::Catalogue(None), data, 0)
        .unwrap();
    vm.choose_catalogue(0).unwrap();
    assert!(vm.replay.is_some());
    vm.execute(&mut h, "@exit").unwrap();
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert!(matches!(vm.state.menu, Some(Menu::Catalogue(_))));
}

#[test]
fn dialogue_continuations_do_not_dispatch_script_prefixes() {
    for profile in [Profile::Marble64, Profile::Marble65] {
        let mut vm = player();
        vm.config.profile = profile;
        let mut h = Host::default();
        let src = "!V001=4\n@string 2,Hi\n[2][col 3][$2][?V001+3][wait 2]@exitgame〓[1]z▼\n+";
        vm.script = Some(Script::parse(&encoding_rs::SHIFT_JIS.encode(src).0).unwrap());
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(110));
        assert_eq!(h.layer(201)["paint"]["size"], 30);
        assert_eq!(vm.state.dialogue.color_index, 3);
        assert_eq!(vm.state.text, "Hi7");
        let state = vm.snapshot().unwrap();
        vm.restore(&state).unwrap();
        h.time = 110;
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
        assert_eq!(vm.state.text, "Hi7@exitgame");
        assert_eq!(
            button(&mut vm, &mut h, buttons::ENTER),
            VmYield::WaitForInput
        );
        let paint = &h.layer(201)["paint"];
        assert_eq!(paint["kind"], "glyph_run");
        let glyphs = paint["glyphs"].as_array().unwrap();
        assert_eq!(glyphs[0]["size"], 30);
        assert_eq!(glyphs.last().unwrap()["size"], 19);
        assert_eq!(glyphs.last().unwrap()["character"], "z");
        assert_eq!(vm.state.text, "Hi7@exitgamez");
    }
}
#[test]
fn glyph_reveal_and_control_skip_leave_unrelated_waits_intact() {
    for profile in [Profile::Marble64, Profile::Marble65] {
        let mut vm = player();
        vm.config.profile = profile;
        let mut h = Host::default();
        vm.script = Some(Script::parse(b"[delay 3]abc[wait 4]d%2e\n@sleep 90\n@end").unwrap());
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(165));
        h.time = 10;
        assert_eq!(
            button(&mut vm, &mut h, buttons::MOUSE_LEFT),
            VmYield::WaitUntil(230)
        );
        assert_eq!(vm.state.text, "abc");
        assert_eq!(
            button(&mut vm, &mut h, buttons::ENTER),
            VmYield::WaitUntil(230)
        );
        h.time = 20;
        assert_eq!(
            button(&mut vm, &mut h, buttons::CTRL),
            VmYield::WaitUntil(110)
        );
        assert_eq!(vm.state.text, "abcde");
    }
}

#[test]
fn shift_uses_versioned_auto_interval_and_reveal_policy() {
    for profile in [Profile::Marble64, Profile::Marble65] {
        let mut vm = player();
        vm.config.profile = profile;
        vm.configure_text(&json!({"FONTSIZE":22,"Delay":1}))
            .unwrap();
        let mut h = Host::default();
        vm.script =
            Some(Script::parse(b"abcdefghijklmnopqrstuvwx\n+\n[delay 2]ab\n+\n@end").unwrap());
        let deadline = if profile == Profile::Marble64 {
            13 * 55
        } else {
            11 * 55
        };
        assert_eq!(
            button(&mut vm, &mut h, buttons::SHIFT),
            VmYield::WaitUntil(deadline)
        );
        assert_eq!(h.layer(201)["paint"]["size"], 22);
        h.time = deadline;
        h.voice = Some("voice/alt".into());
        assert_eq!(button(&mut vm, &mut h, 0), VmYield::BudgetExhausted);
        h.voice = None;
        let y = button(&mut vm, &mut h, 0);
        if profile == Profile::Marble64 {
            assert_eq!(vm.state.text, "ab");
            assert_eq!(y, VmYield::WaitUntil(deadline + 12 * 55));
            assert_eq!(
                button(&mut vm, &mut h, buttons::SHIFT),
                VmYield::WaitForInput
            );
        } else {
            assert_eq!(vm.state.text, "a");
            assert_eq!(y, VmYield::WaitUntil(deadline + 110));
        }
    }
}

#[test]
fn dialogue_reveal_and_inline_scene_changes_obey_waits() {
    let mut vm = player();
    let mut h = Host::default();
    vm.script = Some(
        Script::parse(b"@spr hero,0\n[clrb 0][gra S000,0][delay 1]ab[delay 0]%3c\n+").unwrap(),
    );
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(55));
    assert!(vm.state.portraits.is_empty());
    assert_eq!(h.layer(1)["paint"]["color"], json!([0, 0, 0, 255]));
    assert_eq!(vm.state.text, "a");
    h.time = 55;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(110));
    assert_eq!(vm.state.text, "ab");
    h.time = 110;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(275));
    h.time = 275;
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(vm.state.text, "abc");
    vm.execute(&mut h, "▽").unwrap();
    assert!(vm.state.text.is_empty());
    assert!(vm.execute(&mut h, "[unknown]").is_err());
}

#[test]
fn roll_picture_and_text_fades_advance_absolute_cues() {
    let mut vm = player();
    let mut h = Host::default();
    let script = Script::parse(b"@GRA wide,2\n@GRA hero\nText\n@PUT 1\n@ERA 1\n@WAIT 36").unwrap();
    vm.apply_companion(sidecar::Action::Roll(roll::Kind::Roll), script, 0)
        .unwrap();
    for (now, ms) in [(0, 960), (960, 480), (1440, 960), (2400, 960)] {
        h.time = now;
        assert_eq!(
            run(&mut vm, &mut h),
            VmYield::WaitUntil(if now == 2400 { 3601 } else { now + ms })
        );
        assert_eq!(
            h.frame["layers"].as_array().unwrap().last().unwrap()["transition"]["duration_ms"],
            ms
        );
    }
}
#[test]
fn inline_voice_respects_the_renamed_protagonist_variant() {
    for (mode, name, want) in [
        (0, "alt", "voice/alt"),
        (1, "alt", "voice/altX"),
        (1, "plain", "voice/plain"),
    ] {
        let mut vm = player();
        let mut h = Host::default();
        vm.script =
            Some(Script::parse(format!("!S006={mode}\n[cv {name}]Text\n+").as_bytes()).unwrap());
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
        assert_eq!(h.voice.as_deref(), Some(want));
        assert_eq!(vm.state.text, "Text");
    }
}

const VIEWER_FIXTURE: &[u8] = b":VIEW_0
{
M1:2,2,82,42
M2:100,2,180,42
M4:200,2,280,42
}
:VIEW_1
{
TYPE:0
SET:2
THM_SIZE:60,50
PLATE:cover
1:150,100
NEXT:300,500,340,540
PREV:200,500,240,540
EXIT:600,500,650,540
P0:20,100,60,160
PER_NUM:num
PER_POS:640,90
}
{
GRA:first,focus
1:a,b
}
{
GRA:second,focus
1:c
}
:VIEW_2
{
TYPE:1
SET:1
THM_SIZE:60,50
PLATE:cover
1:150,100
CAPTION:120,210,590,250
}
{
GRA:replays,focus
1:700,sub,Event
}
:VIEW_4
{
TYPE:3
SET:0
GRA:music,music_on
THM_SIZE:60,50
1:150,100
EXIT:600,500,650,540
}";
#[test]
fn authored_gallery_navigation_replay_and_resume() {
    let mut h = Host::default();
    let mut vm = player();
    let source = Script::parse(VIEWER_FIXTURE).unwrap();
    assert_eq!(gallery::catalog(&source, None).unwrap(), ["a", "b", "c"]);
    let viewer = viewer::Viewer::parse(&source, "VIEW_1").unwrap();
    vm.state.seen.insert("A".into());
    vm.state.seen.insert("B".into());
    vm.open_viewer(&mut h, Box::new(viewer)).unwrap();
    let click = |vm: &mut Player, h: &mut Host, x, y| {
        vm.step(
            h,
            InputFrame {
                pointer_x: x,
                pointer_y: y,
                buttons_pressed: buttons::MOUSE_LEFT,
                ..Default::default()
            },
            100,
        )
        .unwrap()
    };
    assert_eq!(click(&mut vm, &mut h, 310, 506), VmYield::WaitForInput);
    assert_eq!(h.layer(500)["paint"]["asset"], "gra/second");
    assert_eq!(h.layer(501)["paint"]["asset"], "gra/cover");
    click(&mut vm, &mut h, 180, 110);
    assert_eq!(h.layer(500)["paint"]["asset"], "gra/second");
    click(&mut vm, &mut h, 30, 110);
    click(&mut vm, &mut h, 180, 110);
    assert_eq!(h.layer(500)["paint"]["asset"], "gra/A");
    button(&mut vm, &mut h, buttons::ENTER);
    assert_eq!(h.layer(500)["paint"]["asset"], "gra/B");
    button(&mut vm, &mut h, buttons::MOUSE_RIGHT);
    click(&mut vm, &mut h, 120, 20);
    click(&mut vm, &mut h, 180, 110);
    assert!(vm.replay.is_none());
    vm.state.vars.assign("E700=1").unwrap();
    assert_eq!(click(&mut vm, &mut h, 180, 110), VmYield::BudgetExhausted);
    assert_eq!(vm.state.cursor.path, "sub.S");
    assert!(vm.replay.is_some());
    vm.execute(&mut h, "@chain other").unwrap();
    vm.execute(&mut h, "@vend").unwrap();
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.layer(500)["paint"]["asset"], "gra/replays");
    assert!(vm.replay.is_none());
    click(&mut vm, &mut h, 220, 20);
    assert_eq!(h.layer(500)["paint"]["asset"], "gra/music");
    assert!(!vm.preparation_pending());
    assert_eq!(click(&mut vm, &mut h, 180, 110), VmYield::BudgetExhausted);
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(h.music.as_deref(), Some("bgm/M01"));
    assert_eq!(click(&mut vm, &mut h, 620, 510), VmYield::BudgetExhausted);
    assert!(vm.modal.is_none());
    assert!(h.music.is_none());
}
#[test]
fn authored_gallery_rejects_bad_types_geometry_and_script_targets() {
    let text = std::str::from_utf8(VIEWER_FIXTURE).unwrap();
    for (from, to) in [
        ("TYPE:1", "TYPE:5"),
        ("P0:", "P3:"),
        ("700,sub", "700,../bad"),
        ("1:150,100", "1:780,100"),
        ("SET:2", "SET:3"),
    ] {
        let data = Script::parse(text.replace(from, to).as_bytes()).unwrap();
        assert!(viewer::Viewer::parse(&data, "VIEW_1").is_err(), "{to}");
    }
}

fn at_dialogue(h: &mut Host) -> Player {
    let mut vm = player();
    vm.state.cursor.path = "Dialog.S".into();
    assert_eq!(run(&mut vm, h), VmYield::WaitForInput);
    assert_eq!(vm.state.text, "One");
    vm
}
fn click_at(vm: &mut Player, h: &mut Host, x: i32, y: i32) {
    vm.step(
        h,
        InputFrame {
            pointer_x: x,
            pointer_y: y,
            buttons_pressed: buttons::MOUSE_LEFT,
            ..Default::default()
        },
        100,
    )
    .unwrap();
}
#[test]
fn dialogue_ui_consumes_input_and_history_branches() {
    let mut h = Host::default();
    let mut vm = at_dialogue(&mut h);
    button(&mut vm, &mut h, buttons::MOUSE_RIGHT);
    assert!(matches!(vm.ui.panel, Some(interface::Panel::Menu(0))));
    click_at(&mut vm, &mut h, 300, 186);
    assert!(vm.ui.hidden);
    assert!(h.scene.get(vm.id, 201).is_none());
    click_at(&mut vm, &mut h, 300, 186);
    assert_eq!(vm.state.text, "One");
    button(&mut vm, &mut h, buttons::KEY_Z);
    assert_eq!(vm.state.text, "Two");
    button(&mut vm, &mut h, buttons::WHEEL_UP);
    assert!(matches!(vm.ui.panel, Some(interface::Panel::History(1))));
    button(&mut vm, &mut h, buttons::UP);
    click_at(&mut vm, &mut h, 452, 510);
    assert_eq!(vm.state.text, "One");
    button(&mut vm, &mut h, buttons::RIGHT);
    assert_eq!(vm.state.text, "Two");
    button(&mut vm, &mut h, buttons::LEFT);
    button(&mut vm, &mut h, buttons::ENTER);
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(vm.state.text, "Two");
    assert_eq!(vm.ui.history.len(), 2);
}
#[test]
fn save_dialog_edits_and_confirms_without_advancing() {
    let mut h = Host::default();
    let mut vm = at_dialogue(&mut h);
    button(&mut vm, &mut h, buttons::KEY_S);
    run(&mut vm, &mut h);
    click_at(&mut vm, &mut h, 240, 130);
    assert_eq!(vm.state.selected, 1);
    assert!(vm.state.menu.is_some());
    click_at(&mut vm, &mut h, 530, 540);
    run(&mut vm, &mut h);
    let path = menu::slot(1).unwrap();
    assert!(h.files.exists(&path));
    assert_eq!(vm.state.text, "One");
    button(&mut vm, &mut h, buttons::KEY_S);
    run(&mut vm, &mut h);
    button(&mut vm, &mut h, buttons::DOWN);
    button(&mut vm, &mut h, buttons::ENTER);
    assert!(vm.records.overwrite);
    button(&mut vm, &mut h, buttons::ESCAPE);
    assert!(!vm.records.overwrite);
    button(&mut vm, &mut h, buttons::TAB);
    assert!(h.input_open);
    h.committed = "セーブ".into();
    button(&mut vm, &mut h, buttons::ENTER);
    run(&mut vm, &mut h);
    assert!(!h.input_open);
    assert_eq!(vm.records.info[1].as_ref().unwrap().comment, "セーブ");
    button(&mut vm, &mut h, buttons::DELETE);
    button(&mut vm, &mut h, buttons::ESCAPE);
    assert!(h.files.exists(&path));
    button(&mut vm, &mut h, buttons::DELETE);
    button(&mut vm, &mut h, buttons::ENTER);
    run(&mut vm, &mut h);
    assert!(!h.files.exists(&path));
    button(&mut vm, &mut h, buttons::ESCAPE);
    assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
    assert_eq!(vm.state.text, "One");
}
#[test]
fn quick_load_preserves_global_progress_and_preferences() {
    let mut h = Host::default();
    let mut vm = at_dialogue(&mut h);
    assert!(!vm.state.already_read);
    button(&mut vm, &mut h, buttons::KEY_Q);
    run(&mut vm, &mut h);
    assert!(h.files.exists(&menu::slot(records::QUICK).unwrap()));
    button(&mut vm, &mut h, buttons::ENTER);
    assert_eq!(vm.state.text, "Two");
    vm.state.marks.insert(49);
    vm.ui.prefs.font = 24;
    vm.records.changed = true;
    button(&mut vm, &mut h, buttons::MOUSE_RIGHT);
    click_at(&mut vm, &mut h, 300, 272);
    run(&mut vm, &mut h);
    assert_eq!(vm.state.text, "One");
    assert!(vm.state.marks.contains(&49));
    assert_eq!(vm.ui.history.len(), 1);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while vm.records.writer.is_some() || vm.records.changed {
        assert!(std::time::Instant::now() < end);
        vm.sync_progress(&mut h).unwrap();
        std::thread::yield_now();
    }
    let next = at_dialogue(&mut h);
    assert_eq!(next.text_settings.normal, 24);
    assert!(next.state.already_read);
    assert!(next.state.marks.contains(&49));
    assert!(next.state.vars.event(42));
}
#[test]
fn graphic_codes_and_skip_policy_are_profile_specific() {
    assert_eq!(transition(Profile::Marble65, "-1").unwrap(), Some(1));
    assert_eq!(transition(Profile::Marble65, "4").unwrap(), None);
    assert_eq!(transition(Profile::Marble65, "23").unwrap(), None);
    assert_eq!(transition(Profile::Marble64, "4").unwrap(), Some(4));
    assert_eq!(transition(Profile::Marble64, "25").unwrap(), None);
    for (profile, code, dir) in [(Profile::Marble64, 7, 0), (Profile::Marble65, 10, 2)] {
        let mut h = Host::default();
        let mut vm = player();
        vm.config.profile = profile;
        vm.state.background = Some([0; 4]);
        vm.transition = Some(code);
        vm.dirty = true;
        vm.present(&mut h).unwrap();
        let fx = &h.frame["layers"].as_array().unwrap().last().unwrap()["transition"]["effect"];
        assert_eq!(fx["pattern"]["kind"], "comb");
        assert_eq!(fx["pattern"]["columns"], dir == 2);
        vm.state.dialogue.fast = true;
        vm.transition = Some(code);
        vm.dirty = true;
        vm.present(&mut h).unwrap();
        assert!(
            h.frame["layers"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["op"] != "transition")
        );
    }
}
#[test]
fn last_page_keeps_quick_separate_from_the_last_manual_slot() {
    let mut h = Host::default();
    let mut vm = at_dialogue(&mut h);
    button(&mut vm, &mut h, buttons::KEY_Q);
    run(&mut vm, &mut h);
    let quick = menu::slot(98).unwrap();
    assert!(h.files.exists(&quick));
    button(&mut vm, &mut h, buttons::ENTER);
    assert_eq!(vm.state.text, "Two");
    button(&mut vm, &mut h, buttons::KEY_S);
    run(&mut vm, &mut h);
    button(&mut vm, &mut h, buttons::PAGE_UP);
    run(&mut vm, &mut h);
    assert_eq!(h.layer(315)["paint"]["text"], "Save 98   (empty)");
    assert_eq!(h.layer(317)["paint"]["text"], "Cancel");
    click_at(&mut vm, &mut h, 100, 345);
    button(&mut vm, &mut h, buttons::ENTER);
    run(&mut vm, &mut h);
    assert!(h.files.exists(&menu::slot(97).unwrap()));
    button(&mut vm, &mut h, buttons::KEY_L);
    run(&mut vm, &mut h);
    click_at(&mut vm, &mut h, 528, 498);
    run(&mut vm, &mut h);
    assert_eq!(h.layer(317)["paint"]["text"], "Quick");
    click_at(&mut vm, &mut h, 100, 386);
    button(&mut vm, &mut h, buttons::ENTER);
    run(&mut vm, &mut h);
    assert_eq!(vm.state.text, "One");
}
#[test]
fn system_options_apply_and_exit_requires_confirmation() {
    let mut h = Host::default();
    let mut vm = at_dialogue(&mut h);
    button(&mut vm, &mut h, buttons::MOUSE_RIGHT);
    click_at(&mut vm, &mut h, 300, 430);
    click_at(&mut vm, &mut h, 655, 396);
    assert!(vm.ui.prefs.swap);
    click_at(&mut vm, &mut h, 355, 110);
    click_at(&mut vm, &mut h, 173, 195);
    assert_eq!(vm.ui.prefs.gain(1, ""), 0.);
    click_at(&mut vm, &mut h, 173, 195);
    click_at(&mut vm, &mut h, 440, 315);
    assert_eq!(vm.ui.prefs.gain(1, ""), 0.95);
    button(&mut vm, &mut h, buttons::ESCAPE);
    button(&mut vm, &mut h, buttons::CTRL);
    assert!(vm.state.dialogue.auto > 0);
    button(&mut vm, &mut h, buttons::MOUSE_RIGHT);
    click_at(&mut vm, &mut h, 300, 513);
    assert!(matches!(vm.ui.panel, Some(interface::Panel::Quit)));
    button(&mut vm, &mut h, buttons::ESCAPE);
    assert_eq!(vm.state.text, "One");
    button(&mut vm, &mut h, buttons::MOUSE_RIGHT);
    click_at(&mut vm, &mut h, 300, 513);
    button(&mut vm, &mut h, buttons::ENTER);
    assert_eq!(run(&mut vm, &mut h), VmYield::Halted);
}
#[test]
fn stop_unread_cancels_held_skip_at_the_next_new_mark() {
    let mut h = Host::default();
    let mut vm = player();
    vm.ui.prefs.stop_unread = true;
    vm.state.already_read = true;
    vm.script = Some(Script::parse(b"@mark 91\nStop\x81\xa5\n@end").unwrap());
    button(&mut vm, &mut h, buttons::CTRL);
    assert!(!vm.state.dialogue.skipping());
    assert_eq!(vm.state.text, "Stop");
    assert_eq!(
        button(&mut vm, &mut h, buttons::CTRL),
        VmYield::WaitForInput
    );
}

#[test]
fn object_buffer_base_is_staged_until_show_and_wait_uses_milliseconds() {
    for profile in [Profile::Marble64, Profile::Marble65] {
        let mut vm = player();
        vm.config.profile = profile;
        let mut h = Host::default();
        vm.script=Some(Script::parse(b"@obj_b_make wide\n@obj_b_reset\n@obj_load 1,hero\n@obj_b_set 1,37,143\n+\n@obj_b_show\n@obj_del 1\n@obj_b_end\n+\n@obj_load 1,hero\n@obj_set 1,10,20,37\n@obj_era 1,10,20,9\n+").unwrap());
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
        assert!(vm.state.image.is_none());
        let data = vm.snapshot().unwrap();
        assert!(
            serde_json::from_slice::<(Config, State)>(&data)
                .unwrap()
                .1
                .objects
                .valid()
        );
        button(&mut vm, &mut h, buttons::ENTER);
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
        assert_eq!(
            vm.state.image.as_deref(),
            (profile == Profile::Marble65).then_some("gra/wide")
        );
        assert_eq!(vm.state.objects.visible.len(), 1);
        h.time = 100;
        button(&mut vm, &mut h, buttons::ENTER);
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(137));
        h.time = 137;
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitUntil(146));
        assert_eq!(vm.state.objects.visible.len(), 1);
    }
}

#[test]
fn actor_volume_works_on_either_side_of_the_name_row() {
    for (profile, src) in [
        (Profile::Marble64, ">Actor\n@cv plain\nLine▼"),
        (Profile::Marble65, "@cv plain\n>Actor\nLine▼"),
    ] {
        let mut vm = player();
        vm.config.profile = profile;
        vm.ui.prefs.speakers.insert("Actor".into(), 40);
        vm.script = Some(Script::parse(&encoding_rs::SHIFT_JIS.encode(src).0).unwrap());
        let mut h = Host::default();
        assert_eq!(run(&mut vm, &mut h), VmYield::WaitForInput);
        assert_eq!(vm.state.speaker, "Actor");
        assert_eq!(h.voice_gain, 0.4);
        h.voice = None;
        button(&mut vm, &mut h, buttons::KEY_V);
        assert_eq!(h.voice.as_deref(), Some("voice/plain"));
        assert_eq!(h.voice_gain, 0.4);
    }
}
