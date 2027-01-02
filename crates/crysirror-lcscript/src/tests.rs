// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_core::{
    Result as CoreResult,
    service::{
        AudioPreparation, AudioPreparePhase, AudioRequest, ClientStorage, EngineQuery, FileSystem,
        FontHandle, FontInfo, FontJob, FontLibrary, FontLoadSpec, FontLoadState, PcmBus,
    },
    state::Command,
};
use crysirror_tasks::Cancellation;

const PUSH: [u32; 3] = [0x11, 2, 0];
const TEXT: [u32; 3] = [0x0d, 0x2c, 0];
const CHOICE: [u32; 3] = [0x0d, 0x4f, 0];

fn fixture(rows: &[[u32; 3]], strings: &[&[u8]]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend((rows.len() as u32).to_le_bytes());
    bytes.extend(
        strings
            .iter()
            .map(|s| 4 + s.len() as u32)
            .sum::<u32>()
            .to_le_bytes(),
    );
    for row in rows {
        for word in row {
            bytes.extend(word.to_le_bytes());
        }
    }
    for s in strings {
        bytes.extend((s.len() as u32).to_le_bytes());
        bytes.extend(*s);
    }
    bytes
}
fn script(data: Vec<u8>) -> Result<Script> {
    Script::read(data, &Cancellation::default())
}

#[derive(Default)]
pub(super) struct Host {
    pub(super) calls: Vec<serde_json::Value>,
    events: Vec<serde_json::Value>,
    hover: Option<u32>,
    pans: Vec<(u32, f32)>,
    storage: Option<Arc<dyn ClientStorage>>,
    audio: Vec<String>,
    channel: u32,
    pub(super) clock: u64,
}
impl FileSystem for Host {
    fn read(&mut self, _: ClientId, _: &VfsPath) -> CoreResult<Vec<u8>> {
        unreachable!()
    }
    fn write_atomic(&mut self, _: ClientId, _: &VfsPath, _: &[u8]) -> CoreResult<()> {
        unreachable!()
    }
}
struct Fonts;
impl FontLibrary for Fonts {
    fn begin(&self, _: FontLoadSpec) -> CoreResult<FontJob> {
        unreachable!()
    }
    fn status(&self, _: FontJob) -> CoreResult<FontLoadState> {
        unreachable!()
    }
    fn resolve(&self, _: &str) -> CoreResult<Option<FontInfo>> {
        unreachable!()
    }
    fn is_loaded(&self, _: &str) -> CoreResult<bool> {
        unreachable!()
    }
    fn release_job(&self, _: FontJob) -> CoreResult<()> {
        unreachable!()
    }
    fn release_font(&self, _: FontHandle) -> CoreResult<()> {
        unreachable!()
    }
    fn resolve_alias(&self, name: &str) -> CoreResult<Option<String>> {
        Ok((name == "Test").then(|| "test-face".to_owned()))
    }
}
impl HostServices for Host {
    fn begin_audio(&mut self, id: ClientId, request: AudioRequest) -> CoreResult<u64> {
        let AudioRequest::PlayAsset {
            channel,
            source,
            parameters,
            ..
        } = request
        else {
            panic!("expected asset audio")
        };
        assert_eq!(id, ClientId(7));
        self.channel = channel;
        match channel {
            1 => assert!(matches!(parameters.bus, PcmBus::Voice)),
            2 => {
                assert!(matches!(parameters.bus, PcmBus::Music));
                assert!(parameters.looping);
                assert_eq!(parameters.gain, 0.7);
            }
            _ => panic!("unexpected SNX channel"),
        }
        self.audio.push(source.path.relative().to_string());
        Ok(93)
    }
    fn audio_preparation(&mut self, id: ClientId, ticket: u64) -> CoreResult<AudioPreparation> {
        assert_eq!((id, ticket), (ClientId(7), 93));
        let phase = if self.audio.len() == 1 {
            AudioPreparePhase::Pending
        } else {
            AudioPreparePhase::Ready
        };
        self.audio.push("poll".into());
        Ok(AudioPreparation {
            channel: self.channel,
            phase,
            error: None,
        })
    }
    fn release_audio(&mut self, id: ClientId, ticket: u64) -> CoreResult<()> {
        assert_eq!((id, ticket), (ClientId(7), 93));
        self.audio.push("release".into());
        Ok(())
    }
    fn submit_audio(&mut self, id: ClientId, request: AudioRequest) -> CoreResult<()> {
        assert_eq!(id, ClientId(7));
        if let AudioRequest::SetPan { channel, pan, .. } = request {
            self.pans.push((channel, pan));
            return Ok(());
        }
        assert!(matches!(request, AudioRequest::Stop { channel, .. } if channel==self.channel));
        self.audio.push("stop".into());
        Ok(())
    }
    fn font_library(&mut self, id: ClientId) -> CoreResult<Arc<dyn FontLibrary>> {
        assert_eq!(id, ClientId(7));
        Ok(Arc::new(Fonts))
    }
    fn query_engine(&mut self, id: ClientId, kind: EngineQuery) -> CoreResult<Vec<u8>> {
        assert_eq!(id, ClientId(7));
        if let EngineQuery::UiInteraction(i) = kind {
            return Ok(serde_json::to_vec(&json!({"hovered":self.hover==Some(i)})).unwrap());
        }
        assert!(matches!(
            kind,
            EngineQuery::DialogEvents | EngineQuery::UiSubtreeEvents(0x6000 | 0x7000)
        ));
        Ok(serde_json::to_vec(&self.events).unwrap())
    }
    fn image_size(&mut self, id: ClientId, _: &str) -> CoreResult<[u32; 2]> {
        assert_eq!(id, ClientId(7));
        Ok([800, 2048])
    }
    fn now_ms(&self) -> u64 {
        self.clock
    }
    fn submit(&mut self, _: ClientId, _: &[Command]) -> CoreResult<()> {
        unreachable!()
    }
    fn storage(&mut self, id: ClientId) -> CoreResult<Arc<dyn ClientStorage>> {
        assert_eq!(id, ClientId(7));
        Ok(self.storage.clone().unwrap())
    }
    fn submit_engine(&mut self, id: ClientId, schema: u32, data: &[u8]) -> CoreResult<()> {
        assert_eq!(id, ClientId(7));
        assert_eq!(schema, 1);
        self.calls.push(serde_json::from_slice(data).unwrap());
        Ok(())
    }
}
fn machine() -> Vm {
    Vm::new(
        ClientId(7),
        Config {
            entry: "INIT.SNX".into(),
            canvas: [640, 480],
        },
    )
    .unwrap()
}
fn answer() -> InputFrame {
    InputFrame {
        buttons_down: buttons::ENTER,
        ..Default::default()
    }
}

#[test]
fn worker_and_vm_preserve_string_order_wait_and_held_input() -> Result<()> {
    let data = fixture(
        &[PUSH, [0x11, 2, 6], TEXT, TEXT],
        &[b"A\0", b"B\x01\x82\xa0\x02\x03\0"],
    );
    let dir = tempfile::tempdir()?;
    let state = tempfile::tempdir()?;
    std::fs::write(dir.path().join("INIT.SNX"), &data)?;
    let mut fs = crysirror_runtime::vfs::DiskVfs::new(dir.path(), state.path())?;
    fs.register(ClientId(7), "lcscript", "fixture")?;
    let mut host = Host {
        storage: Some(fs.storage(ClientId(7))?),
        ..Host::default()
    };
    let mut vm = machine();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while vm.preparation_pending() {
        vm.step(&mut host, InputFrame::default(), 0)?;
        assert!(std::time::Instant::now() < until);
        std::thread::yield_now();
    }
    assert_eq!(vm.step(&mut host, answer(), 2)?, VmYield::BudgetExhausted);
    assert_eq!(vm.step(&mut host, answer(), 1)?, VmYield::WaitForInput);
    assert_eq!(
        host.calls[0]["layers"][0]["layer"]["paint"]["text"],
        "B\nあ"
    );
    let save = vm.snapshot()?;
    let mut restored = machine();
    restored.script = Some(script(data)?);
    restored.restore(&save)?;
    assert_eq!(
        restored.step(&mut host, answer(), 8)?,
        VmYield::WaitForInput
    );
    assert_eq!(host.calls.len(), 1);
    restored.step(&mut host, InputFrame::default(), 8)?;
    assert_eq!(
        restored.step(&mut host, answer(), 8)?,
        VmYield::WaitForInput
    );
    assert_eq!(host.calls[1]["layers"][0], json!({"op":"remove","id":1}));
    assert_eq!(host.calls[2]["layers"][0]["layer"]["paint"]["text"], "A");
    restored.step(&mut host, InputFrame::default(), 8)?;
    assert_eq!(restored.step(&mut host, answer(), 8)?, VmYield::Halted);
    Ok(())
}

#[test]
fn strict_refs_and_incomplete_records() {
    let good = fixture(&[PUSH, TEXT], &[b"A\0"]);
    for n in 0..good.len() {
        assert!(script(good[..n].to_vec()).is_err());
    }
    assert!(script(fixture(&[[0x11, 2, 4]], &[b"A\0"])).is_err());
    assert!(script(fixture(&[PUSH], &[b"A"])).is_err());
    assert!(script(fixture(&[PUSH], &[b""])).is_err());
    let c = Cancellation::default();
    c.cancel();
    assert!(Script::read(good, &c).is_err());
}

#[test]
fn unsupported_subselectors_and_choice_do_not_consume_state() -> Result<()> {
    let mut host = Host::default();
    for row in [
        CHOICE,
        [0x0d, 93, 0],
        [0x0d, 0x4f, 1],
        [0x0d, 0x2c, 1],
        [0x11, 1, 2],
        [0x1234, 1, 2],
    ] {
        let mut vm = machine();
        vm.script = Some(script(fixture(&[PUSH, PUSH, row], &[b"A\0"]))?);
        let result = vm.step(&mut host, answer(), 8).unwrap_err().to_string();
        assert!(result.contains("record 2"), "{result}");
        assert_eq!(vm.state.stack, [Operand::Str(0), Operand::Str(0)]);
        assert_eq!(vm.state.pc, 2);
        assert!(host.calls.is_empty());
    }
    Ok(())
}

#[test]
fn snapshot_rejects_invalid_pc_or_operands_atomically() -> Result<()> {
    let mut vm = machine();
    vm.script = Some(script(fixture(&[PUSH, TEXT], &[b"A\0"]))?);
    vm.step(&mut Host::default(), answer(), 1)?;
    let saved = vm.snapshot()?;
    let mut invalid: serde_json::Value = serde_json::from_slice(&saved)?;
    invalid[2]["stack"] = json!([Operand::Str(1)]);
    assert!(vm.restore(&serde_json::to_vec(&invalid)?).is_err());
    assert_eq!(vm.snapshot()?, saved);
    invalid[2]["pc"] = json!(99);
    assert!(vm.restore(&serde_json::to_vec(&invalid)?).is_err());
    assert_eq!(vm.snapshot()?, saved);
    vm.script = Some(script(fixture(&[PUSH, TEXT], &[b"B\0"]))?);
    assert!(vm.restore(&saved).is_err());
    Ok(())
}

#[test]
fn likec_background_font_and_integer_argument() -> Result<()> {
    let mut host = Host::default();
    let mut vm = machine();
    vm.script = Some(script(fixture(
        &[
            PUSH,
            [13, 18, 0],
            [17, 2, 13],
            [13, 30, 0],
            [17, 2, 22],
            TEXT,
            [17, 0, u32::MAX],
        ],
        &[b"a\\bg.png\0", b"Test\0", b"abc\0"],
    ))?);
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 10)?,
        VmYield::WaitForInput
    );
    let bg = &host.calls[0]["layers"][0]["layer"];
    assert_eq!(bg["paint"]["asset"], "a/bg.png");
    assert_eq!(bg["rect"], json!([0, 0, 640, 480]));
    assert_eq!(
        host.calls[1]["layers"][0]["layer"]["paint"]["font"],
        "test-face"
    );
    assert_eq!(vm.step(&mut host, answer(), 1)?, VmYield::BudgetExhausted);
    assert_eq!(vm.state.stack, [Operand::Int(u32::MAX)]);
    vm.state.validate(vm.script.as_ref().unwrap())?;
    Ok(())
}

#[test]
fn modal_wait_accepts_only_matching_result() -> Result<()> {
    let mut host = Host::default();
    let mut vm = machine();
    vm.script = Some(script(fixture(
        &[PUSH, [17, 2, 6], [13, 77, 0]],
        &[b"M\0", b"T\0"],
    ))?);
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 5)?,
        VmYield::WaitForInput
    );
    let dialog = &host.calls[0]["ui"][0]["dialog"];
    assert_eq!(dialog["title"], "T");
    assert_eq!(dialog["message"], "M");
    let id = dialog["id"].clone();
    host.events
        .push(json!({"kind":"dialog_result","widget":{"id":id,"owner":6},"value":1}));
    assert_eq!(vm.step(&mut host, answer(), 8)?, VmYield::WaitForInput);
    host.events
        .push(json!({"kind":"dialog_result","widget":{"id":id,"owner":7},"value":1}));
    assert_eq!(vm.step(&mut host, answer(), 8)?, VmYield::Halted);
    Ok(())
}

#[test]
fn rejected_resources_leave_operands_at_failing_record() -> Result<()> {
    let mut host = Host::default();
    for (selector, text) in [
        (18, b"../image.bmp\0".as_slice()),
        (30, b"unregistered\0"),
        (44, b"\x04\x01\0"),
    ] {
        let mut vm = machine();
        vm.script = Some(script(fixture(&[PUSH, [13, selector, 0]], &[text]))?);
        assert!(vm.step(&mut host, answer(), 2).is_err());
        assert_eq!(vm.state.stack, [Operand::Str(0)]);
        assert_eq!(vm.state.pc, 1);
        assert!(host.calls.is_empty());
    }
    Ok(())
}

#[test]
fn voiced_message_releases_receipt_and_uses_the_voice_bus() -> Result<()> {
    let line = [17, 2, 10];
    for rows in [[PUSH, line, TEXT], [line, PUSH, TEXT]] {
        let mut host = Host::default();
        let mut vm = machine();
        vm.script = Some(script(fixture(&rows, &[b"v.ogg\0", b"A\x01B\0"]))?);
        assert_eq!(
            vm.step(&mut host, InputFrame::default(), 3)?,
            VmYield::BudgetExhausted
        );
        assert!(vm.snapshot().is_err());
        assert_eq!(
            vm.step(&mut host, InputFrame::default(), 3)?,
            VmYield::BudgetExhausted
        );
        assert_eq!(
            vm.step(&mut host, InputFrame::default(), 3)?,
            VmYield::WaitForInput
        );
        assert_eq!(host.calls.len(), 1);
        assert_eq!(host.calls[0]["layers"][0]["layer"]["paint"]["text"], "A\nB");
        assert_eq!(vm.step(&mut host, answer(), 3)?, VmYield::Halted);
        assert_eq!(host.audio, ["v.ogg", "poll", "poll", "release", "stop"]);
    }
    Ok(())
}

const DROP: [u32; 3] = [12, 0, 0];
const RET: [u32; 3] = [14, 0, 0];

pub(super) fn program(code: &[[u32; 3]], strings: &[&[u8]]) -> Result<Vm> {
    let mut vm = machine();
    vm.script = Some(script(fixture(code, strings))?);
    Ok(vm)
}

#[test]
fn integer_arithmetic_is_signed_and_errors_are_atomic() -> Result<()> {
    let mut host = Host::default();
    for (op, expected) in [(1, -6i32), (2, -12), (3, -27), (4, -3), (5, 0)] {
        let mut vm = program(&[[17, 0, 9], [6, 0, 0], [17, 0, 3], [op, 0, 0]], &[])?;
        vm.step(&mut host, InputFrame::default(), 4)?;
        assert_eq!(vm.state.stack, [Operand::Int(expected as u32)]);
    }
    for rows in [
        vec![[17, 0, 1], [17, 0, 0], [4, 0, 0]],
        vec![[17, 0, 0], [15, 3, 8]],
        vec![[17, 0, 1], [10, 0, 99]],
        vec![[17, 0, 1], [16, u32::MAX, 1]],
        vec![[17, 0, 1], [7, 1, 0]],
        vec![[16, 1, 2], [18, 0, 0]],
        vec![[17, 0, 1], [7, 6, 0]],
    ] {
        let mut vm = program(&rows, &[])?;
        vm.step(&mut host, InputFrame::default(), rows.len() as u32 - 1)?;
        let saved = vm.snapshot()?;
        assert!(vm.step(&mut host, InputFrame::default(), 1).is_err());
        assert_eq!(vm.snapshot()?, saved);
    }
    Ok(())
}

#[test]
fn absolute_targets_compare_all_six_relations_and_short_circuit() -> Result<()> {
    let mut host = Host::default();
    for (cmp, truth) in [false, true, true, true, false, false]
        .into_iter()
        .enumerate()
    {
        for (branch, jump_truth) in [(9, true), (10, false)] {
            let mut vm = program(
                &[
                    [17, 0, u32::MAX],
                    [17, 0, 3],
                    [7, cmp as u32, 0],
                    [branch, 1, 6],
                    [17, 1, 0],
                    [8, 0, 7],
                    [21, 465, 0],
                    DROP,
                    RET,
                ],
                &[],
            )?;
            assert_eq!(
                vm.step(&mut host, InputFrame::default(), 4)?,
                VmYield::BudgetExhausted
            );
            let taken = truth == jump_truth;
            assert_eq!(vm.state.pc, if taken { 6 } else { 4 });
            assert_eq!(
                vm.state.stack,
                if taken {
                    vec![Operand::Bool(truth)]
                } else {
                    vec![]
                }
            );
            assert_eq!(
                vm.step(&mut host, InputFrame::default(), 10)?,
                VmYield::Halted
            );
            assert_eq!(vm.state.marker, taken.then_some(465));
        }
    }
    Ok(())
}

#[test]
fn indexed_registers_loop_snapshot_and_increment() -> Result<()> {
    let mut vm = program(
        &[
            [17, 0, 1],
            [16, 2, 13],
            [17, 0, 5],
            [11, 0, 0],
            DROP,
            [16, 3, 12],
            [19, 0, 0],
            [17, 0, 0],
            [7, 4, 0],
            [9, 0, 5],
            [16, 22, 0],
            [18, 0, 0],
            DROP,
            [16, 61, 2],
            [17, 1, 1],
            [11, 0, 0],
            DROP,
            [15, 61, 2],
            [15, 22, 0],
            [17, 0, 2],
            [15, 1, 13],
        ],
        &[],
    )?;
    let mut host = Host::default();
    vm.step(&mut host, InputFrame::default(), 11)?;
    assert_eq!(vm.state.pc, 6);
    let save = vm.snapshot()?;
    vm.step(&mut host, InputFrame::default(), 30)?;
    let final_state = vm.snapshot()?;
    assert_eq!(
        vm.state.stack,
        [Operand::Bool(true), Operand::Int(1), Operand::Int(0)]
    );
    vm.restore(&save)?;
    vm.step(&mut host, InputFrame::default(), 30)?;
    assert_eq!(vm.snapshot()?, final_state);
    Ok(())
}

#[test]
fn select_writes_zero_based_destination_then_runs_the_correct_branch() -> Result<()> {
    for choice in [1, 2] {
        let mut vm = program(
            &[
                [15, 40, 6],
                [16, 3, 0],
                PUSH,
                [17, 2, 6],
                [17, 0, 4],
                CHOICE,
                DROP,
                [15, 3, 0],
                [17, 0, 0],
                [7, 0, 0],
                [10, 0, 13],
                [21, 100, 0],
                [8, 0, 14],
                [21, 200, 0],
                RET,
            ],
            &[b"A\0", b"B\0"],
        )?;
        let mut host = Host::default();
        assert_eq!(vm.step(&mut host, answer(), 20)?, VmYield::WaitForInput);
        let widget = host.calls[0]["ui"][0]["dialog"]["id"].clone();
        assert_eq!(host.calls[0]["ui"][0]["dialog"]["message"], "1. A\n2. B");
        let save = vm.snapshot()?;
        vm.restore(&save)?;
        host.events
            .push(json!({"kind":"dialog_result","widget":{"owner":6,"id":widget},"value":choice}));
        assert_eq!(vm.step(&mut host, answer(), 2)?, VmYield::WaitForInput);
        host.events
            .push(json!({"kind":"dialog_result","widget":{"owner":7,"id":widget},"value":choice}));
        assert_eq!(vm.step(&mut host, answer(), 12)?, VmYield::Halted);
        assert_eq!(vm.state.marker, Some(choice * 100));
        assert_eq!(host.calls.len(), 1);
    }
    Ok(())
}

#[test]
fn grouped_menu_ready_retains_order_and_rejects_invalid_prefix() -> Result<()> {
    let ready = [13, 93, 0];
    let mut vm = program(
        &[
            PUSH,
            ready,
            DROP,
            [17, 2, 8],
            ready,
            DROP,
            [17, 2, 16],
            ready,
        ],
        &[b"G\x01A\0", b"G\x01B\0", b"C\0"],
    )?;
    let mut host = Host::default();
    assert!(vm.step(&mut host, answer(), 8).is_err());
    assert_eq!(vm.state.pc, 7);
    assert_eq!(
        vm.state.menu,
        [("G".into(), "A".into()), ("G".into(), "B".into())]
    );
    assert!(host.calls.is_empty());
    Ok(())
}

#[test]
fn delays_follow_the_simulation_clock_and_only_click_skips() -> Result<()> {
    let mut vm = program(
        &[
            [17, 0, 13],
            [13, 14, 0],
            DROP,
            [17, 0, 30],
            [13, 15, 0],
            DROP,
            [13, 1, 0],
        ],
        &[],
    )?;
    let mut host = Host {
        clock: 10,
        ..Default::default()
    };
    let click = InputFrame {
        buttons_pressed: buttons::MOUSE_LEFT,
        ..Default::default()
    };
    assert_eq!(vm.step(&mut host, click, 10)?, VmYield::WaitUntil(23));
    assert_eq!(vm.step(&mut host, click, 10)?, VmYield::WaitUntil(23));
    host.clock = 23;
    assert_eq!(vm.step(&mut host, answer(), 10)?, VmYield::BudgetExhausted);
    assert_eq!(vm.step(&mut host, answer(), 10)?, VmYield::BudgetExhausted);
    assert_eq!(vm.step(&mut host, click, 10)?, VmYield::Halted);
    Ok(())
}

fn run_to_wait(vm: &mut Vm, host: &mut Host) -> Result<VmYield> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let out = vm.step(host, InputFrame::default(), 32)?;
        if out != VmYield::BudgetExhausted {
            return Ok(out);
        }
        ensure!(std::time::Instant::now() < until, "SNX worker timeout");
        std::thread::yield_now();
    }
}

#[test]
fn async_call_restore_and_return_to_caller_after_discard() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let state = tempfile::tempdir()?;
    let mut fs = crysirror_runtime::vfs::DiskVfs::new(dir.path(), state.path())?;
    fs.register(ClientId(7), "lcscript", "fixture")?;
    let mut host = Host {
        storage: Some(fs.storage(ClientId(7))?),
        ..Default::default()
    };
    let caller = fixture(
        &[
            PUSH,
            [13, 11, 0],
            DROP,
            [15, 4, 0],
            [10, 0, 7],
            [21, 37, 0],
            RET,
            [99, 0, 0],
        ],
        &[b"next\0"],
    );
    let callee = fixture(
        &[[16, 4, 0], [18, 0, 0], DROP, PUSH, TEXT, [13, 2, 0]],
        &[b"wait\0"],
    );
    std::fs::write(dir.path().join("INIT.SNX"), caller)?;
    std::fs::write(dir.path().join("NEXT.snx"), callee)?;
    let mut vm = machine();
    assert_eq!(run_to_wait(&mut vm, &mut host)?, VmYield::WaitForInput);
    assert_eq!(vm.state.callers.len(), 1);
    let save = vm.snapshot()?;
    let mut vm = machine();
    vm.restore(&save)?;
    assert_eq!(run_to_wait(&mut vm, &mut host)?, VmYield::WaitForInput);
    assert_eq!(vm.step(&mut host, answer(), 1)?, VmYield::BudgetExhausted);
    assert_eq!(run_to_wait(&mut vm, &mut host)?, VmYield::Halted);
    assert!(vm.state.callers.is_empty());
    assert_eq!(vm.state.marker, Some(37));
    assert_eq!(host.calls.len(), 1);
    Ok(())
}

#[test]
fn grid_uses_layer_atlas_and_only_enabled_cells_keep_their_original_indices() -> Result<()> {
    let layer = [15, 14, 6];
    let full = [17, 0, u32::MAX];
    let zero = [17, 0, 0];
    let dummy = [17, 2, 10];
    let mut code = vec![
        layer,
        PUSH,
        [13, 18, 0],
        DROP,
        layer,
        [17, 1, 1],
        [13, 20, 0],
        DROP,
        layer,
        [17, 0, 1],
        [17, 0, 5],
        [13, 21, 0],
        DROP,
        layer,
        zero,
        zero,
        full,
        full,
        [13, 22, 0],
        DROP,
        layer,
        full,
        [13, 23, 0],
        DROP,
        layer,
        full,
        dummy,
        full,
        dummy,
    ];
    for i in 0..2 {
        code.extend([
            [17, 0, 100 * i],
            zero,
            zero,
            zero,
            [17, 0, 100],
            [17, 0, 80],
            [17, 1, i],
        ]);
    }
    code.extend([
        [17, 0, 19],
        [13, 68, 0],
        DROP,
        zero,
        [17, 0, 32],
        [17, 1, 0],
        [17, 0, 3],
        [13, 26, 0],
        DROP,
        [16, 2, 0],
        [17, 1, 0],
        [13, 70, 0],
        DROP,
        [13, 69, 0],
        DROP,
        RET,
    ]);
    let mut vm = program(&code, &[b"sheet\0", b"dummy\0"])?;
    let mut host = Host::default();
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 100)?,
        VmYield::WaitForInput
    );
    assert_eq!(host.calls[3]["layers"][0]["crop"], json!([0, 0, 800, 2048]));
    assert_eq!(
        host.calls[4]["layers"][0],
        json!({"op":"set_filter","id":16,"filter":null})
    );
    assert_eq!(host.calls[5]["ui"][1]["widget"]["id"], 0x6002);
    assert_eq!(host.calls[6]["layers"][0]["transition"]["duration_ms"], 534);
    let save = vm.snapshot()?;
    vm.restore(&save)?;
    for (owner, id) in [(7, 0x6001), (8, 0x6002), (7, 0x6003)] {
        host.events = vec![json!({"kind":"activate","widget":{"owner":owner,"id":id}})];
        assert_eq!(
            vm.step(&mut host, InputFrame::default(), 100)?,
            VmYield::WaitForInput
        );
    }
    host.events = vec![json!({"kind":"activate","widget":{"owner":7,"id":0x6002}})];
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 100)?,
        VmYield::Halted
    );
    assert_eq!(
        vm.state.regs.get(cpu::Address { bank: 3, index: 2 })?,
        Operand::Int(1)
    );
    assert_eq!(host.calls[7]["ui"][0], json!({"op":"remove","id":0x6000}));
    Ok(())
}

#[test]
fn clear_is_idempotent_even_when_no_dialogue_layer_was_published() -> Result<()> {
    let mut vm = program(
        &[
            PUSH,
            TEXT,
            DROP,
            [17, 2, 6],
            TEXT,
            DROP,
            PUSH,
            TEXT,
            DROP,
            PUSH,
            TEXT,
            DROP,
            RET,
        ],
        &[b"\x03\0", b"A\0"],
    )?;
    let mut host = Host::default();
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 32)?,
        VmYield::WaitForInput
    );
    assert_eq!(host.calls.len(), 1);
    let snapshot = vm.snapshot()?;
    vm.restore(&snapshot)?;
    assert_eq!(vm.step(&mut host, answer(), 32)?, VmYield::Halted);
    assert_eq!(host.calls.len(), 2);
    assert_eq!(host.calls[1]["layers"][0], json!({"op":"remove","id":1}));
    Ok(())
}

#[test]
fn memory_constants_title_image_mask_and_effect_wait() -> Result<()> {
    let words = [3u32, 1, 0, 4, 0, 1, 2, 20, 2, 1, 1, 0, 2];
    let mut mem: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    mem.extend(b"T\0");
    let layer = [15, 2, 6];
    let mask = [15, 3, 6];
    let mut vm = program(
        &[
            [15, 0, 10],
            [13, 12, 0],
            DROP,
            [15, 0, 6],
            [13, 16, 0],
            DROP,
            [15, 1, 6],
            [13, 17, 0],
            DROP,
            layer,
            PUSH,
            [13, 18, 0],
            DROP,
            mask,
            [17, 2, 6],
            [13, 19, 0],
            DROP,
            layer,
            mask,
            [13, 23, 0],
            DROP,
            [17, 0, 0],
            [17, 0, 12],
            [17, 1, 0],
            [17, 0, 3],
            [13, 26, 0],
            DROP,
            [13, 13, 0],
            DROP,
            [15, 4, 6],
        ],
        &[b"A\0", b"B\0"],
    )?;
    let script = vm.script.as_mut().unwrap();
    for n in 0..mem.len() {
        assert!(script.bind_memory(&mem[..n]).is_err());
    }
    script.bind_memory(&mem)?;
    let mut host = Host::default();
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 100)?,
        VmYield::WaitUntil(200)
    );
    assert_eq!(host.calls[0]["ui"][0], json!({"op":"set_title","text":"T"}));
    assert_eq!(host.calls[1]["layers"][0]["layer"]["id"], 3);
    assert_eq!(
        host.calls[2]["layers"][0]["filter"]["mask"]["asset"],
        "B.PNG"
    );
    let mask = &host.calls[2]["layers"][0]["filter"]["mask"];
    assert_eq!(mask["scale"], -1);
    assert_eq!(mask["offset"], 255);
    assert_eq!(mask["source_space"], true);
    let snap = vm.snapshot()?;
    vm.restore(&snap)?;
    host.clock = 200;
    assert!(vm.step(&mut host, InputFrame::default(), 100).is_err());
    assert_eq!(vm.state.pc, 29);
    Ok(())
}

#[test]
fn original_confirm_dialog_writes_boolean_int_before_applying_fullscreen() -> Result<()> {
    for (button, enabled) in [(1, true), (2, false)] {
        let mut vm = program(
            &[
                [16, 0, 12],
                [13, 62, 0],
                DROP,
                PUSH,
                [17, 2, 6],
                [17, 0, 1],
                [16, 1, 0],
                [13, 77, 0],
                DROP,
                [16, 0, 12],
                [15, 1, 0],
                [11, 0, 0],
                DROP,
                [13, 66, 0],
                DROP,
                RET,
            ],
            &[b"M\0", b"T\0"],
        )?;
        let mut host = Host::default();
        assert_eq!(
            vm.step(&mut host, InputFrame::default(), 64)?,
            VmYield::WaitForInput
        );
        let snapshot = vm.snapshot()?;
        vm.restore(&snapshot)?;
        host.events
            .push(json!({"kind":"dialog_result","widget":{"owner":7,"id":1},"value":button}));
        assert_eq!(
            vm.step(&mut host, InputFrame::default(), 64)?,
            VmYield::Halted
        );
        assert_eq!(
            host.calls[1]["ui"][0],
            json!({"op":"set_fullscreen","enabled":enabled})
        );
    }
    Ok(())
}

fn looping_music_program() -> Result<Vm> {
    let ch = [15, 0, 6];
    program(
        &[
            [15, 1, 6],
            [13, 45, 0],
            DROP,
            [17, 0, 1],
            [13, 49, 0],
            DROP,
            [17, 0, 0],
            PUSH,
            [13, 50, 0],
            DROP,
            ch,
            [17, 0, 0],
            [13, 46, 0],
            DROP,
            ch,
            [17, 1, 1],
            [13, 47, 0],
            DROP,
            ch,
            ch,
            [16, 5, 13],
            [13, 65, 0],
            DROP,
            ch,
            [16, 5, 13],
            [17, 0, 70],
            [11, 0, 0],
            DROP,
            ch,
            [17, 2, 6],
            [17, 1, 1],
            [13, 48, 0],
            DROP,
            ch,
            [13, 51, 0],
            DROP,
            RET,
        ],
        &[b"P\0", b"test.ogg\0"],
    )
}

#[test]
fn slot_resumes_loops_with_bound_settings_and_forgets_stopped_sources() -> Result<()> {
    let mut vm = looping_music_program()?;
    let mut host = Host::default();
    vm.step(&mut host, InputFrame::default(), 80)?;
    while vm.audio_pending() {
        assert!(vm.audio.poll(&mut host)?.is_empty());
    }
    let mut saved = serde_json::to_value(&vm.state.sound)?;
    assert_eq!(saved["channels"][0]["loop_asset"], "test.ogg");
    vm.audio.shutdown(&mut host)?;
    vm.state.sound = serde_json::from_value(saved.clone())?;
    vm.state.sound.validate()?;
    vm.resume_loops(&mut host)?;
    assert!(vm.audio_pending());
    assert_eq!(host.audio.last().unwrap(), "test.ogg");
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 80)?,
        VmYield::Halted
    );
    assert_eq!(host.audio.last().unwrap(), "stop");
    vm.resume_loops(&mut host)?;
    assert!(!vm.audio_pending());
    saved["channels"][0]["loop_asset"] = json!("../bad.ogg");
    vm.state.sound = serde_json::from_value(saved)?;
    assert!(vm.state.sound.validate().is_err());
    Ok(())
}

#[test]
fn native_audio_uses_the_bound_volume_and_releases_before_stop() -> Result<()> {
    let mut vm = looping_music_program()?;
    let mut host = Host::default();
    for _ in 0..2 {
        assert_eq!(
            vm.step(&mut host, InputFrame::default(), 80)?,
            VmYield::BudgetExhausted
        );
    }
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 80)?,
        VmYield::Halted
    );
    assert_eq!(host.audio, ["test.ogg", "poll", "poll", "release", "stop"]);
    Ok(())
}

#[test]
fn explicit_label_is_a_branch_destination_independent_of_compiler_markers() -> Result<()> {
    let mut vm = program(&[[21, 4, 0], [8, 0, 3], [17, 0, 123], [20, 0, 0], RET], &[])?;
    assert_eq!(
        vm.step(&mut Host::default(), InputFrame::default(), 8)?,
        VmYield::Halted
    );
    assert_eq!((vm.state.label, vm.state.marker), (Some(0), Some(4)));
    assert!(vm.state.stack.is_empty());
    Ok(())
}

#[test]
fn indexed_string_store_preserves_an_earlier_read_and_rejects_dangling_saves() -> Result<()> {
    let mut vm = program(
        &[
            [17, 0, 1],
            [16, 2, 5],
            PUSH,
            [11, 0, 0],
            DROP,
            [15, 3, 4],
            [16, 3, 4],
            [17, 2, 6],
            [11, 0, 0],
            DROP,
            TEXT,
            [17, 0, 1],
            [15, 2, 5],
            TEXT,
            RET,
        ],
        &[b"A\0", b"B\0"],
    )?;
    let mut host = Host::default();
    vm.step(&mut host, InputFrame::default(), 10)?;
    let saved = vm.snapshot()?;
    let mut invalid: serde_json::Value = serde_json::from_slice(&saved)?;
    invalid[2]["strings"]["slots"]["3"] = json!(1);
    assert!(vm.restore(&serde_json::to_vec(&invalid)?).is_err());
    assert_eq!(vm.snapshot()?, saved);
    vm.restore(&saved)?;
    for (i, text) in ["A", "B"].iter().enumerate() {
        let mut input = answer();
        input.buttons_pressed = buttons::ENTER;
        assert_eq!(vm.step(&mut host, input, 32)?, VmYield::WaitForInput);
        assert_eq!(host.calls[i]["layers"][0]["layer"]["paint"]["text"], *text);
    }
    vm.step(&mut host, InputFrame::default(), 1)?;
    assert_eq!(vm.step(&mut host, answer(), 32)?, VmYield::Halted);
    Ok(())
}

#[test]
fn bank_five_survives_a_script_call_reload_and_return() -> Result<()> {
    let root = tempfile::tempdir()?;
    let state = tempfile::tempdir()?;
    let mut fs = crysirror_runtime::vfs::DiskVfs::new(root.path(), state.path())?;
    fs.register(ClientId(7), "lcscript", "fixture")?;
    let mut host = Host {
        storage: Some(fs.storage(ClientId(7))?),
        ..Host::default()
    };
    let caller = fixture(
        &[
            [16, 0, 4],
            PUSH,
            [11, 0, 0],
            DROP,
            [16, 1, 4],
            [17, 2, 11],
            [11, 0, 0],
            DROP,
            [15, 1, 4],
            [13, 11, 0],
            DROP,
            [15, 0, 4],
            TEXT,
            RET,
        ],
        &[b"caller\0", b"other\0"],
    );
    let callee = fixture(
        &[[15, 0, 4], TEXT, [16, 0, 4], PUSH, [11, 0, 0], DROP, RET],
        &[b"callee\0"],
    );
    std::fs::write(root.path().join("INIT.SNX"), caller)?;
    std::fs::write(root.path().join("other.SNX"), callee)?;
    let mut vm = machine();
    assert_eq!(run_to_wait(&mut vm, &mut host)?, VmYield::WaitForInput);
    assert_eq!(
        host.calls[0]["layers"][0]["layer"]["paint"]["text"],
        "caller"
    );
    let mut restored = machine();
    restored.restore(&vm.snapshot()?)?;
    assert_eq!(
        run_to_wait(&mut restored, &mut host)?,
        VmYield::WaitForInput
    );
    restored.step(&mut host, answer(), 32)?;
    assert_eq!(
        run_to_wait(&mut restored, &mut host)?,
        VmYield::WaitForInput
    );
    assert_eq!(
        host.calls[1]["layers"][0]["layer"]["paint"]["text"],
        "callee"
    );
    assert_eq!(restored.step(&mut host, answer(), 32)?, VmYield::Halted);
    Ok(())
}

#[test]
fn uninitialized_and_wrongly_typed_strings_fail_at_the_original_pc() -> Result<()> {
    for code in [vec![[15, 0, 4]], vec![[16, 0, 4], [17, 0, 0], [11, 0, 0]]] {
        let mut vm = program(&code, &[])?;
        assert!(
            vm.step(&mut Host::default(), InputFrame::default(), 32)
                .is_err()
        );
        assert_eq!(vm.state.pc, code.len() - 1);
    }
    Ok(())
}

#[test]
fn concat_in_place_compare_and_reference_select_labels() -> Result<()> {
    let a = [16, 0, 4];
    let b = [16, 1, 4];
    let mut vm = program(
        &[
            a,
            PUSH,
            [11, 0, 0],
            DROP,
            [15, 0, 4],
            [17, 2, 6],
            a,
            [13, 116, 0],
            DROP,
            [15, 0, 4],
            [17, 2, 12],
            [16, 2, 2],
            [13, 105, 0],
            DROP,
            b,
            [17, 2, 6],
            [11, 0, 0],
            DROP,
            [15, 0, 6],
            [16, 1, 0],
            [17, 0, 0],
            [16, 0, 5],
            [17, 0, 1],
            [16, 0, 5],
            [17, 0, 4],
            CHOICE,
            DROP,
            RET,
        ],
        &[b"A\0", b"B\0", b"AB\0"],
    )?;
    let mut host = Host::default();
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 60)?,
        VmYield::WaitForInput
    );
    assert_eq!(
        vm.state.regs.get(cpu::Address { bank: 4, index: 2 })?,
        Operand::Bool(true)
    );
    assert_eq!(host.calls[0]["ui"][0]["dialog"]["message"], "1. AB\n2. B");
    Ok(())
}

#[test]
fn independent_text_slots_use_their_own_font_color_bounds_and_clear() -> Result<()> {
    let slot = [15, 1, 6];
    let int = |n| [17, 0, n];
    let mut vm = program(
        &[
            [15, 2, 6],
            [13, 29, 0],
            DROP,
            slot,
            PUSH,
            int(24),
            int(400),
            [13, 30, 0],
            DROP,
            slot,
            int(255),
            int(123),
            int(42),
            [13, 35, 0],
            DROP,
            slot,
            int(0),
            int(0),
            int(620),
            int(100),
            int(10),
            int(8),
            int(600),
            int(80),
            [13, 38, 0],
            DROP,
            slot,
            int(u32::MAX),
            [13, 52, 0],
            DROP,
            slot,
            [17, 2, 9],
            int(2),
            int(0),
            TEXT,
            DROP,
            slot,
            [17, 2, 15],
            int(2),
            int(1),
            TEXT,
            DROP,
            RET,
        ],
        &[b"Test\0", b"A\0", b"\x03\0"],
    )?;
    let mut host = Host::default();
    assert_eq!(
        vm.step(&mut host, InputFrame::default(), 64)?,
        VmYield::WaitForInput
    );
    let layer = &host.calls[0]["layers"][0]["layer"];
    assert_eq!(layer["paint"]["font"], "test-face");
    assert_eq!(layer["paint"]["size"], 24);
    assert_eq!(layer["paint"]["color"], json!([255, 123, 42, 255]));
    assert_eq!(layer["rect"], json!([10, 8, 600, 80]));
    assert_eq!(layer["viewport_clip"], json!([0, 0, 620, 100]));
    let saved = vm.snapshot()?;
    vm.restore(&saved)?;
    assert_eq!(vm.step(&mut host, answer(), 64)?, VmYield::Halted);
    assert_eq!(
        host.calls[1]["layers"][0],
        json!({"op":"remove","id":0x5001})
    );
    Ok(())
}

#[test]
fn message_button_runs_child_and_restores_the_same_text_wait() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let state = tempfile::tempdir()?;
    let obj = [15, 0, 6];
    let yes = [17, 1, 1];
    let zero = [17, 0, 0];
    let width = [17, 0, 20];
    let data = fixture(
        &[
            obj,
            PUSH,
            [13, 18, 0],
            DROP,
            obj,
            yes,
            [13, 61, 0],
            DROP,
            [17, 0, 1],
            [13, 54, 0],
            DROP,
            obj,
            [13, 55, 0],
            DROP,
            obj,
            zero,
            zero,
            zero,
            zero,
            width,
            width,
            [17, 2, 6],
            [13, 58, 0],
            DROP,
            obj,
            yes,
            [13, 56, 0],
            DROP,
            obj,
            yes,
            [13, 57, 0],
            DROP,
            [13, 114, 0],
            DROP,
            [17, 2, 15],
            TEXT,
            DROP,
            RET,
        ],
        &[b"A\0", b"hide\0", b"line\x02\x03\0"],
    );
    std::fs::write(dir.path().join("INIT.SNX"), data)?;
    std::fs::write(
        dir.path().join("HIDE.SNX"),
        fixture(&[[13, 60, 0], DROP, RET], &[]),
    )?;
    let mut fs = crysirror_runtime::vfs::DiskVfs::new(dir.path(), state.path())?;
    fs.register(ClientId(7), "lcscript", "fixture")?;
    let mut h = Host {
        storage: Some(fs.storage(ClientId(7))?),
        ..Host::default()
    };
    let mut vm = machine();
    assert_eq!(run_to_wait(&mut vm, &mut h)?, VmYield::WaitForInput);
    let pc = vm.state.pc;
    h.events
        .push(json!({"kind":"activate","widget":{"owner":7,"id":0x7001}}));
    assert_eq!(vm.step(&mut h, answer(), 32)?, VmYield::BudgetExhausted);
    h.events.clear();
    assert_eq!(run_to_wait(&mut vm, &mut h)?, VmYield::WaitForInput);
    assert!(vm.state.dialogue.hidden);
    assert_eq!(vm.state.pc, pc);
    assert_eq!(vm.state.wait, Wait::TextClear { slot: None });
    assert_eq!(
        h.calls.last().unwrap()["layers"][0],
        json!({"op":"set_visible","id":2,"visible":false})
    );
    assert_eq!(vm.step(&mut h, answer(), 32)?, VmYield::WaitForInput);
    assert!(!vm.state.dialogue.hidden);
    assert_eq!(h.calls.last().unwrap()["layers"][0]["visible"], true);
    // When retained UI owns the pointer the VM sees an empty input frame.
    // The lower-priority canvas button must still deliver the advance edge.
    let advance = h.calls.last().unwrap()["ui"]
        .as_array()
        .unwrap()
        .iter()
        .map(|command| &command["widget"])
        .find(|w| w["kind"] == "button" && w["rect"] == json!([0, 0, 640, 480]))
        .unwrap();
    assert_eq!(advance["parent"], hud::ROOT);
    assert_eq!(advance["activate_on_press"], true);
    assert_eq!(advance["z"], -1);
    let advance_id = advance["id"].clone();
    assert_eq!(
        vm.step(&mut h, InputFrame::default(), 32)?,
        VmYield::WaitForInput
    );
    h.events
        .push(json!({"kind":"activate","widget":{"owner":7,"id":advance_id}}));
    assert_eq!(vm.step(&mut h, InputFrame::default(), 32)?, VmYield::Halted);
    assert_eq!(
        h.calls.last().unwrap()["layers"][0],
        json!({"op":"remove","id":1})
    );
    Ok(())
}

#[test]
fn extended_grid_ref_coordinates_preview_refresh_and_cancel() -> Result<()> {
    let slot = [15, 0, 6];
    let dummy = [17, 2, 6];
    let minus = [17, 0, u32::MAX];
    let zero = [17, 0, 0];
    let n = [17, 0, 30];
    let one = [17, 1, 1];
    let addr = [16, 0, 0];
    let mut code = vec![
        slot,
        PUSH,
        [13, 18, 0],
        DROP,
        addr,
        n,
        [11, 0, 0],
        DROP,
        slot,
        minus,
        dummy,
        minus,
        dummy,
    ];
    let cell = [zero, zero, addr, zero, n, n, n, n, zero, n, n, n, one];
    code.extend(cell);
    code.extend([
        [17, 0, 18],
        [13, 107, 0],
        DROP,
        addr,
        one,
        [13, 109, 0],
        DROP,
        zero,
    ]);
    code.extend(cell);
    code.extend([[13, 110, 0], DROP, [13, 108, 0], DROP, RET]);
    let mut vm = program(&code, &[b"A\0", b"dummy\0"])?;
    let mut h = Host {
        hover: Some(0x6001),
        ..Host::default()
    };
    assert_eq!(
        vm.step(&mut h, InputFrame::default(), 100)?,
        VmYield::WaitForInput
    );
    let saved = vm.snapshot()?;
    vm.restore(&saved)?;
    assert_eq!(
        vm.step(&mut h, InputFrame::default(), 100)?,
        VmYield::WaitForInput
    );
    assert_eq!(h.calls.last().unwrap()["layers"][0]["layer"]["id"], 0x6400);
    // Base x=30, two frames to the right for the hovered button.
    assert_eq!(
        h.calls.last().unwrap()["layers"][1]["layer"]["uv"][0],
        json!(90.0_f32 / 800.)
    );
    // Source x is a reference, so an update reads its current coordinate.
    h.events
        .push(json!({"kind":"activate","widget":{"owner":7,"id":0x6001}}));
    assert_eq!(
        vm.step(&mut h, InputFrame::default(), 100)?,
        VmYield::Halted
    );
    assert_eq!(
        h.calls[h.calls.len() - 2]["layers"][0]["layer"]["uv"][0],
        // Selection wrote x=0. SYS 110 installs the idle frame.
        json!(30.0_f32 / 800.)
    );
    let mut vm = program(&code, &[b"A\0", b"dummy\0"])?;
    vm.restore(&saved)?;
    let right = InputFrame {
        buttons_pressed: buttons::MOUSE_RIGHT,
        ..Default::default()
    };
    vm.step(&mut h, right, 0)?;
    assert_eq!(
        vm.state.regs.get(cpu::Address { bank: 3, index: 0 })?,
        Operand::Int(u32::MAX)
    );
    Ok(())
}

#[test]
fn sequence_wait_routes_and_reference_pan() -> Result<()> {
    let mut h = Host::default();
    let channel = [15, 0, 6];
    let r = [16, 0, 12];
    let mut vm = program(
        &[
            [15, 1, 6],
            [13, 45, 0],
            DROP,
            r,
            [17, 0, 10_000],
            [11, 0, 0],
            DROP,
            channel,
            r,
            [13, 131, 0],
            DROP,
            r,
            [17, 0, 10_000],
            [6, 0, 0],
            [11, 0, 0],
            DROP,
            channel,
            [13, 132, 0],
            DROP,
            [17, 0, 60],
            [17, 0, 0],
            [13, 134, 0],
            DROP,
            [17, 0, 90],
            [17, 0, 1],
            [13, 134, 0],
            DROP,
            RET,
        ],
        &[],
    )?;
    assert_eq!(
        vm.step(&mut h, InputFrame::default(), 64)?,
        VmYield::WaitUntil(60)
    );
    assert_eq!(h.pans, [(2, 1.), (2, 0.)]);
    let click = InputFrame {
        buttons_pressed: buttons::MOUSE_LEFT,
        ..Default::default()
    };
    assert_eq!(vm.step(&mut h, click, 64)?, VmYield::WaitUntil(60));
    h.clock = 61;
    assert_eq!(
        vm.step(&mut h, InputFrame::default(), 64)?,
        VmYield::BudgetExhausted
    );
    let saved = vm.snapshot()?;
    vm.restore(&saved)?;
    assert_eq!(vm.step(&mut h, click, 64)?, VmYield::Halted);
    Ok(())
}

#[test]
fn vacant_camera_slots_retain_positions_until_their_first_image() -> Result<()> {
    let slot = [15, 3, 6];
    let mut vm = program(
        &[
            [17, 0, 4],
            [13, 16, 0],
            DROP,
            slot,
            [17, 0, 20],
            [6, 0, 0],
            [17, 0, 12],
            [13, 21, 0],
            DROP,
            slot,
            PUSH,
            [13, 18, 0],
            DROP,
            RET,
        ],
        &[b"image\0"],
    )?;
    let mut h = Host::default();
    vm.step(&mut h, InputFrame::default(), 9)?;
    assert!(h.calls.is_empty());
    let saved = vm.snapshot()?;
    vm.restore(&saved)?;
    assert_eq!(vm.step(&mut h, InputFrame::default(), 64)?, VmYield::Halted);
    assert_eq!(
        h.calls[0]["layers"][0]["layer"]["rect"],
        json!([-20, 12, 800, 2048])
    );
    Ok(())
}

#[test]
fn system_menu_restores_main_mask_and_continuation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let state = tempfile::tempdir()?;
    let layer = [15, 0, 6];
    let script = fixture(
        &[
            [13, 91, 0],
            DROP,
            [17, 1, 1],
            [13, 73, 0],
            DROP,
            layer,
            PUSH,
            [13, 18, 0],
            DROP,
            layer,
            layer,
            [13, 23, 0],
            DROP,
            [17, 0, 1],
            [13, 29, 0],
            DROP,
            layer,
            [17, 2, 6],
            [17, 0, 2],
            [17, 0, 0],
            TEXT,
            DROP,
            RET,
        ],
        &[b"A\0", b"line\0"],
    );
    std::fs::write(dir.path().join("INIT.SNX"), script)?;
    std::fs::write(
        dir.path().join("RCLICK.SNX"),
        fixture(
            &[
                layer,
                PUSH,
                [13, 135, 0],
                DROP,
                [16, 0, 12],
                [17, 0, 42],
                [11, 0, 0],
                DROP,
                [13, 85, 0],
                DROP,
                RET,
            ],
            &[b"mask\0"],
        ),
    )?;
    let mut fs = crysirror_runtime::vfs::DiskVfs::new(dir.path(), state.path())?;
    fs.register(ClientId(7), "lcscript", "fixture")?;
    let mut h = Host {
        storage: Some(fs.storage(ClientId(7))?),
        ..Host::default()
    };
    let mut vm = machine();
    assert_eq!(run_to_wait(&mut vm, &mut h)?, VmYield::WaitForInput);
    let pc = vm.state.pc;
    let right = InputFrame {
        buttons_pressed: buttons::MOUSE_RIGHT,
        ..Default::default()
    };
    assert_eq!(vm.step(&mut h, right, 32)?, VmYield::BudgetExhausted);
    assert!(vm.snapshot().is_err());
    assert_eq!(run_to_wait(&mut vm, &mut h)?, VmYield::WaitForInput);
    assert_eq!(vm.entry(), "INIT.SNX");
    assert_eq!(vm.state.pc, pc);
    assert_eq!(
        vm.state.regs.get(cpu::Address { bank: 9, index: 0 })?,
        Operand::Int(42)
    );
    assert!(
        h.calls
            .iter()
            .any(|c| c["layers"][0]["layer"]["filter"]["mask"]["asset"] == "mask.PNG")
    );
    assert!(vm.snapshot().is_ok());
    assert_eq!(vm.step(&mut h, answer(), 16)?, VmYield::Halted);
    Ok(())
}

#[test]
fn loose_message_survives_system_menu_then_clears_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let state = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("INIT.SNX"),
        fixture(
            &[
                [13, 91, 0],
                DROP,
                [17, 1, 1],
                [13, 73, 0],
                DROP,
                PUSH,
                TEXT,
                DROP,
                RET,
            ],
            &[b"live\x02\x03\0"],
        ),
    )?;
    std::fs::write(
        dir.path().join("RCLICK.SNX"),
        fixture(&[[13, 85, 0], DROP, RET], &[]),
    )?;
    let mut fs = crysirror_runtime::vfs::DiskVfs::new(dir.path(), state.path())?;
    fs.register(ClientId(7), "lcscript", "fixture")?;
    let mut h = Host {
        storage: Some(fs.storage(ClientId(7))?),
        ..Host::default()
    };
    let mut vm = machine();
    assert_eq!(run_to_wait(&mut vm, &mut h)?, VmYield::WaitForInput);
    let save = vm.snapshot()?;
    vm.restore(&save)?;
    h.calls.clear();
    let right = InputFrame {
        buttons_pressed: buttons::MOUSE_RIGHT,
        ..Default::default()
    };
    assert_eq!(vm.step(&mut h, right, 32)?, VmYield::BudgetExhausted);
    assert_eq!(run_to_wait(&mut vm, &mut h)?, VmYield::WaitForInput);
    let remove = json!({"op":"remove","id":1});
    assert_eq!(h.calls[0]["layers"][0], remove);
    assert_eq!(h.calls[1]["layers"][0]["layer"]["paint"]["text"], "live");
    assert_eq!(vm.step(&mut h, answer(), 32)?, VmYield::Halted);
    assert_eq!(h.calls[2]["layers"][0], remove);
    vm.clear_stage(&mut h)?;
    vm.restore_stage(&mut h)?;
    assert_eq!(h.calls.len(), 3);
    Ok(())
}

#[test]
fn history_respects_hidden_dialogue_and_loose_lines() -> Result<()> {
    for hidden in [false, true] {
        let mut code = vec![PUSH, TEXT, DROP];
        if hidden {
            code.extend([[13, 60, 0], DROP]);
        }
        code.extend([
            [15, 0, 6],
            [17, 2, 9],
            [13, 18, 0],
            DROP,
            [17, 0, 1],
            [13, 29, 0],
            DROP,
            [15, 0, 6],
            [15, 0, 6],
            [13, 80, 0],
            DROP,
            [13, 82, 0],
            DROP,
            RET,
        ]);
        let mut vm = program(&code, &[b"live\0", b"log\0"])?;
        let mut h = Host::default();
        vm.state.dialogue.line(0, 1, "older", None, true, false, 0);
        assert_eq!(run_to_wait(&mut vm, &mut h)?, VmYield::WaitForInput);
        assert_eq!(vm.step(&mut h, answer(), 32)?, VmYield::WaitForInput);
        assert!(vm.state.dialogue.in_history());
        vm.step(&mut h, InputFrame::default(), 32)?;
        assert_eq!(
            h.calls.last().unwrap()["layers"][0],
            json!({"op":"set_visible","id":1,"visible":false})
        );
        assert_eq!(vm.step(&mut h, answer(), 32)?, VmYield::Halted);
        assert_eq!(
            h.calls.last().unwrap()["layers"][2],
            json!({"op":"set_visible","id":1,"visible":!hidden})
        );
    }
    Ok(())
}

#[test]
fn history_scroll_and_close_keep_the_live_text() -> Result<()> {
    let layer = [15, 0, 6];
    let window = [15, 1, 6];
    let mut vm = program(
        &[
            layer,
            PUSH,
            [13, 18, 0],
            DROP,
            [17, 0, 2],
            [13, 29, 0],
            DROP,
            window,
            layer,
            [13, 80, 0],
            DROP,
            [13, 82, 0],
            DROP,
            RET,
        ],
        &[b"log\0"],
    )?;
    let mut h = Host::default();
    vm.state.dialogue.line(0, 12, "older", None, true, false, 0);
    vm.state.dialogue.line(0, 13, "newer", None, true, false, 1);
    assert_eq!(
        vm.step(&mut h, InputFrame::default(), 64)?,
        VmYield::WaitForInput
    );
    assert_eq!(
        h.calls.last().unwrap()["layers"][1]["layer"]["paint"]["text"],
        "newer"
    );
    let snap = vm.snapshot()?;
    vm.restore(&snap)?;
    let scroll = InputFrame {
        buttons_pressed: buttons::WHEEL_UP,
        ..Default::default()
    };
    vm.step(&mut h, scroll, 64)?;
    assert_eq!(
        h.calls.last().unwrap()["layers"][1]["layer"]["paint"]["text"],
        "older"
    );
    vm.step(&mut h, answer(), 64)?;
    assert_eq!(h.calls.last().unwrap()["layers"][0]["op"], "remove");
    assert!(!vm.state.dialogue.in_history());
    Ok(())
}

#[test]
fn save_confirmation_interpolates_the_slot_number_before_the_embedded_nul() -> Result<()> {
    let mut vm = program(
        &[
            [16, 5, 0],
            [17, 0, 9],
            [11, 0, 0],
            DROP,
            [17, 0, 128],
            [17, 0, 96],
            [13, 94, 0],
            DROP,
            PUSH,
            [13, 93, 0],
            DROP,
            [17, 2, 10],
            [17, 2, 24],
            [17, 0, 1],
            [16, 1, 0],
            [13, 77, 0],
        ],
        &[b"Day 1\0", b"No:\x04\x05\0\0\0?\0", b"Save\0"],
    )?;
    let mut h = Host::default();
    vm.step(&mut h, InputFrame::default(), 32)?;
    assert_eq!(
        vm.step(&mut h, InputFrame::default(), 32)?,
        VmYield::WaitForInput
    );
    assert_eq!(h.calls[0]["ui"][0]["dialog"]["message"], "No:9?");
    assert_eq!(serde_json::to_value(&vm.state.progress)?["label"], "Day 1");
    Ok(())
}
