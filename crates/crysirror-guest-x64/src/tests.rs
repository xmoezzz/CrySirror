// SPDX-License-Identifier: MPL-2.0
use crate::*;
use std::sync::{Arc, Mutex};

struct NoFiles;
impl Files for NoFiles {
    fn read(&self, path: &str) -> Option<Arc<Vec<u8>>> {
        (path == "a/b.txt").then(|| Arc::new(b"text".to_vec()))
    }
    fn stat(&self, _: &str) -> Option<Stat> {
        None
    }
}

fn machine(jit: bool, code: &[u8]) -> (Machine, u64) {
    let mut m = Machine::new(Box::new(NoFiles), jit).unwrap();
    let at = 0x1_8000_0000;
    m.map(at, 0x1000).unwrap();
    m.write(at, code).unwrap();
    m.executable(at, 0x1000).unwrap();
    m.start().unwrap();
    (m, at)
}

#[test]
fn guest_code_returns_the_same_result_with_and_without_the_jit() {
    // xor eax,eax; L: add rax,rcx; dec rcx; jnz L; ret
    let code = [
        0x31, 0xc0, 0x48, 0x01, 0xc8, 0x48, 0xff, 0xc9, 0x75, 0xf8, 0xc3,
    ];
    for jit in [false, true] {
        let (mut m, at) = machine(jit, &code);
        assert_eq!(m.call(at, &[100_000]).unwrap(), 5_000_050_000);
    }
}

#[test]
fn provided_imports_receive_arguments_and_may_call_back() {
    // sub rsp,0x28; call [rip+7]; add rsp,0x28; ret
    let mut code = vec![
        0x48, 0x83, 0xec, 0x28, 0xff, 0x15, 0x06, 0, 0, 0, 0x48, 0x83, 0xc4, 0x28, 0xc3, 0xcc,
    ];
    code.extend([0; 8]);
    code.extend([0x48, 0x8d, 0x04, 0x11, 0xc3]); // lea rax,[rcx+rdx]; ret
    let (mut m, at) = machine(false, &code);
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let stub = m.provide(
        "Test::Import",
        Arc::new(move |m| {
            let args = [m.arg(0)?, m.arg(1)?, m.arg(2)?, m.arg(3)?, m.arg(4)?];
            log.lock().unwrap().push(args);
            Ok(Out::Ret(m.call(at + 24, &[args[0], args[1]])? * 2))
        }),
    );
    m.w64(at + 16, stub).unwrap();
    // The guest's own stack slot, not the outer caller's, holds argument 4.
    assert_eq!(m.call(at, &[3, 4, 5, 6]).unwrap(), 14);
    assert_eq!(seen.lock().unwrap()[0][..4], [3, 4, 5, 6]);
}

#[test]
fn unknown_imports_stop_with_their_name() {
    let (mut m, _) = machine(false, &[0xc3]);
    let stub = m.stub("NoSuchFunction");
    let error = m.call(stub, &[]).unwrap_err().to_string();
    assert!(
        error.contains("NoSuchFunction") && error.contains("not implemented"),
        "{error}"
    );
}

#[test]
fn waiting_threads_let_the_signalling_thread_run() {
    // Worker: sub rsp,0x28; call [rip+..]=SetEvent; add rsp,0x28; ret
    let mut code = vec![
        0x48, 0x83, 0xec, 0x28, 0xff, 0x15, 0x06, 0, 0, 0, 0x48, 0x83, 0xc4, 0x28, 0xc3, 0xcc,
    ];
    code.extend([0; 8]);
    let (mut m, at) = machine(false, &code);
    let set = m.stub("SetEvent");
    m.w64(at + 16, set).unwrap();
    let event = m.handle(Object::Event {
        manual: false,
        set: false,
    });
    m.spawn(at, event, 1 << 20, false).unwrap();
    let wait = m.stub("WaitForSingleObjectEx");
    assert_eq!(m.call(wait, &[event, 0xffff_ffff]).unwrap(), 0);
    assert_eq!(m.call(wait, &[event, 0]).unwrap(), 0x102);
}

#[test]
fn files_stay_inside_the_game_directory() {
    let (mut m, _) = machine(false, &[0xc3]);
    let open = m.stub("CreateFileW");
    for (path, found) in [
        ("C:\\game\\a\\b.txt", true),
        ("a/x/../b.txt", true),
        ("..\\a\\b.txt", false),
        ("C:\\Windows\\a\\b.txt", false),
    ] {
        let p = m.new_wstr(path).unwrap();
        let handle = m.call(open, &[p, 0x8000_0000, 0, 0, 3, 0, 0]).unwrap();
        assert_eq!(handle != u64::MAX, found, "{path}");
    }
}

#[test]
fn stub_table_supports_more_than_4096_imports() {
    let (mut m, _) = machine(true, &[0xc3]);
    for i in 0..5000 {
        m.stub(&format!("Dummy::Import{i}"));
    }
    let last = m.provide(
        "Dummy::Last",
        Arc::new(|m| Ok(Out::Ret(m.arg(0)? + 7))),
    );
    assert_eq!(m.call(last, &[35]).unwrap(), 42);
}

#[test]
fn truncated_images_are_errors() {
    let (mut m, _) = machine(false, &[0xc3]);
    assert!(m.load(b"MZ", "short.dll").is_err());
    let mut image = vec![0; 0x80];
    image[0x3c] = 0x70;
    assert!(m.load(&image, "short.dll").is_err());
}

#[test]
fn float_arguments_and_returns_work_with_and_without_jit() {
    // Guest function (rcx = ptr to [f32, f32, f64], rdx = ptr to output f64):
    //   sub rsp, 0x28
    //   mov rbx, rdx
    //   movss xmm0, [rcx]
    //   movss xmm1, [rcx+4]
    //   movsd xmm2, [rcx+8]
    //   call [rip + offset_to_import_slot]
    //   movsd [rbx], xmm0
    //   add rsp, 0x28
    //   ret
    let mut code = vec![
        0x53, // push rbx
        0x48, 0x83, 0xec, 0x20, // sub rsp, 0x20
        0x48, 0x89, 0xd3, // mov rbx, rdx
        0xf3, 0x0f, 0x10, 0x01, // movss xmm0, [rcx]
        0xf3, 0x0f, 0x10, 0x49, 0x04, // movss xmm1, [rcx+4]
        0xf2, 0x0f, 0x10, 0x51, 0x08, // movsd xmm2, [rcx+8]
        0xff, 0x15, 0x0a, 0x00, 0x00, 0x00, // call [rip+10] -> at + 38
        0xf2, 0x0f, 0x11, 0x03, // movsd [rbx], xmm0
        0x48, 0x83, 0xc4, 0x20, // add rsp, 0x20
        0x5b, // pop rbx
        0xc3, // ret
    ];
    assert_eq!(code.len(), 38);
    code.extend([0u8; 8]); // import pointer at + 38

    for jit in [false, true] {
        let (mut m, at) = machine(jit, &code);
        let stub = m.provide(
            "Test::FloatMix",
            Arc::new(|m| {
                let a = f32::from_bits(m.float_arg(0)? as u32);
                let b = f32::from_bits(m.float_arg(1)? as u32);
                let c = f64::from_bits(m.float_arg(2)?);
                let sum = f64::from(a + b) * c;
                m.return_float(sum.to_bits());
                Ok(Out::Ret(0))
            }),
        );
        m.w64(at + 38, stub).unwrap();
        let input = m.alloc(16).unwrap();
        let output = m.alloc(8).unwrap();
        m.write(input, &1.5f32.to_le_bytes()).unwrap();
        m.write(input + 4, &2.25f32.to_le_bytes()).unwrap();
        m.write(input + 8, &4.0f64.to_le_bytes()).unwrap();
        m.call(at, &[input, output]).unwrap();
        let got = f64::from_bits(m.r64(output).unwrap());
        assert_eq!(got, 15.0, "jit={jit}");
    }
}

#[test]
fn stepped_reentrant_intercepted_imports_work_in_jit() {
    // Function A (at + 0): sub rsp, 0x28; call [rip+6]; add rsp, 0x28; ret (slot at +16)
    // Function B (at + 24): lea rax, [rcx + 100]; ret
    let mut code = vec![
        0x48, 0x83, 0xec, 0x28, 0xff, 0x15, 0x06, 0, 0, 0, 0x48, 0x83, 0xc4, 0x28, 0xc3, 0xcc,
    ];
    code.extend([0u8; 8]); // slot at +16
    code.extend([0x48, 0x8d, 0x41, 0x64, 0xc3]); // lea rax, [rcx+100]; ret at +24

    for jit in [false, true] {
        let (mut m, at) = machine(jit, &code);
        let stub = m.intercept("Test::Reentrant");
        m.w64(at + 16, stub).unwrap();

        let mut frame = m.begin_call(at, &[7]).unwrap();
        let pause = m.resume_call(&mut frame).unwrap();
        assert_eq!(pause, Pause::Import("Test::Reentrant".into()));
        let arg0 = m.arg(0).unwrap();
        assert_eq!(arg0, 7);
        // Reentrantly call guest Function B while outer frame is paused!
        let inner = m.call(at + 24, &[arg0 * 2]).unwrap();
        assert_eq!(inner, 114);
        m.complete_import(&mut frame, Ok(Out::Ret(inner + 1))).unwrap();
        let done = m.resume_call(&mut frame).unwrap();
        assert_eq!(done, Pause::Returned(115));
        m.end_call(frame);
    }
}

#[test]
fn crypt_gen_random_and_wait_on_address_work() {
    let (mut m, _) = machine(false, &[0xc3]);
    let buf = m.alloc(32).unwrap();
    let gen_rand = m.stub("CryptGenRandom");
    assert_eq!(m.call(gen_rand, &[0x55, 32, buf]).unwrap(), 1);
    let bytes = m.read(buf, 32).unwrap();
    assert!(bytes.iter().any(|&b| b != 0), "expected non-zero random bytes");

    // Worker thread: writes 1 to [rcx] then calls WakeByAddressAll(rcx).
    //   sub rsp, 0x28
    //   mov dword ptr [rcx], 1
    //   call [rip+6] -> slot at +17
    //   add rsp, 0x28
    //   ret
    let mut worker = vec![
        0x48, 0x83, 0xec, 0x28, // sub rsp, 0x28 (4)
        0xc7, 0x01, 0x01, 0x00, 0x00, 0x00, // mov dword ptr [rcx], 1 (6 -> 10)
        0xff, 0x15, 0x06, 0x00, 0x00, 0x00, // call [rip+6] (6 -> 16, target at 22)
        0x48, 0x83, 0xc4, 0x28, // add rsp, 0x28 (4 -> 20)
        0xc3, 0xcc, // ret, int3 (2 -> 22)
    ];
    worker.extend([0u8; 8]); // slot at +22
    let (mut m, at) = machine(true, &worker);
    let wake = m.stub("WakeByAddressAll");
    m.w64(at + 22, wake).unwrap();
    let flag = m.alloc(8).unwrap();
    let undesired = m.alloc(8).unwrap();
    m.w32(flag, 0).unwrap();
    m.w32(undesired, 0).unwrap();
    m.spawn(at, flag, 1 << 20, false).unwrap();
    let wait_addr = m.stub("WaitOnAddress");
    assert_eq!(
        m.call(wait_addr, &[flag, undesired, 4, 0xffff_ffff]).unwrap(),
        1
    );
    assert_eq!(m.r32(flag).unwrap(), 1);
}

#[test]
fn synthetic_pe64_il2cpp_exports_boot_and_run_in_jit() {
    // Build a minimal valid PE64 DLL whose exports redirect to host-provided
    // mock IL2CPP C-API stubs, plus one real x86-64 "managed method" that
    // invokes an internal call registered via `il2cpp_add_internal_call`.
    let pe = build_mock_pe64(&[
        "il2cpp_set_data_dir",
        "il2cpp_init",
        "il2cpp_domain_get",
        "il2cpp_domain_get_assemblies",
        "il2cpp_assembly_get_image",
        "il2cpp_image_get_name",
        "il2cpp_image_get_class_count",
        "il2cpp_image_get_class",
        "il2cpp_class_from_name",
        "il2cpp_class_get_name",
        "il2cpp_class_get_namespace",
        "il2cpp_class_get_method_from_name",
        "il2cpp_add_internal_call",
        "il2cpp_resolve_icall",
        "il2cpp_runtime_invoke",
    ]);

    for jit in [false, true] {
        let mut m = Machine::new(Box::new(NoFiles), jit).unwrap();
        let base = m.load(&pe, "MockGameAssembly.dll").unwrap();
        assert_eq!(base, 0x1_8000_0000);

        // Allocate fake IL2CPP metadata pointers in guest memory.
        let asm_list = m.alloc(8).unwrap();
        let asm_ptr = m.alloc(8).unwrap();
        let img_ptr = m.alloc(8).unwrap();
        let cls_ptr = m.alloc(8).unwrap();
        let img_name = m.new_cstr("Assembly-CSharp.dll").unwrap();
        let cls_ns = m.new_cstr("Game").unwrap();
        let cls_name = m.new_cstr("Boot").unwrap();
        let icall_slot = m.alloc(8).unwrap();
        m.w64(asm_list, asm_ptr).unwrap();

        // Real x86-64 guest "managed method": calls [icall_slot](41) and adds 1.
        let code_at = m.region(0x1000).unwrap();
        let mut method_code = vec![
            0x48, 0x83, 0xec, 0x28, // sub rsp, 0x28
            0x48, 0xc7, 0xc1, 41, 0, 0, 0, // mov rcx, 41
            0x48, 0xb8, // mov rax, imm64 (icall_slot)
        ];
        method_code.extend(icall_slot.to_le_bytes());
        method_code.extend([
            0xff, 0x10, // call [rax]
            0x48, 0x83, 0xc0, 0x01, // add rax, 1
            0x48, 0x83, 0xc4, 0x28, // add rsp, 0x28
            0xc3, // ret
        ]);
        m.write(code_at, &method_code).unwrap();
        m.executable(code_at, 0x1000).unwrap();

        // Bind mock IL2CPP runtime exports as provided imports.
        m.provide("il2cpp_set_data_dir", Arc::new(|_| Ok(Out::Ret(0))));
        m.provide("il2cpp_init", Arc::new(|_| Ok(Out::Ret(1))));
        m.provide("il2cpp_domain_get", Arc::new(|_| Ok(Out::Ret(0x1000))));
        m.provide(
            "il2cpp_domain_get_assemblies",
            Arc::new(move |m| {
                let count_out = m.arg(1)?;
                m.w64(count_out, 1)?;
                Ok(Out::Ret(asm_list))
            }),
        );
        m.provide(
            "il2cpp_assembly_get_image",
            Arc::new(move |_| Ok(Out::Ret(img_ptr))),
        );
        m.provide(
            "il2cpp_image_get_name",
            Arc::new(move |_| Ok(Out::Ret(img_name))),
        );
        m.provide("il2cpp_image_get_class_count", Arc::new(|_| Ok(Out::Ret(1))));
        m.provide(
            "il2cpp_image_get_class",
            Arc::new(move |_| Ok(Out::Ret(cls_ptr))),
        );
        m.provide(
            "il2cpp_class_from_name",
            Arc::new(move |_| Ok(Out::Ret(cls_ptr))),
        );
        m.provide(
            "il2cpp_class_get_name",
            Arc::new(move |_| Ok(Out::Ret(cls_name))),
        );
        m.provide(
            "il2cpp_class_get_namespace",
            Arc::new(move |_| Ok(Out::Ret(cls_ns))),
        );
        m.provide(
            "il2cpp_class_get_method_from_name",
            Arc::new(move |_| Ok(Out::Ret(code_at))),
        );
        m.provide(
            "il2cpp_add_internal_call",
            Arc::new(move |m| {
                let fn_ptr = m.arg(1)?;
                m.w64(icall_slot, fn_ptr)?;
                Ok(Out::Ret(0))
            }),
        );
        m.provide(
            "il2cpp_resolve_icall",
            Arc::new(move |m| Ok(Out::Ret(m.r64(icall_slot)?))),
        );
        m.provide(
            "il2cpp_runtime_invoke",
            Arc::new(move |m| {
                let method = m.arg(0)?;
                let thrown = m.arg(3)?;
                m.w64(thrown, 0)?;
                let val = m.call(method, &[])?;
                Ok(Out::Ret(val))
            }),
        );

        let rt = crate::il2cpp::Il2Cpp::start(&mut m, "Test_Data").unwrap();
        assert_eq!(rt.images().len(), 1);
        assert_eq!(rt.images()[0].0, "Assembly-CSharp.dll");
        assert_eq!(rt.image_classes(&mut m, img_ptr).unwrap(), vec![cls_ptr]);
        assert_eq!(rt.class_name(&mut m, cls_ptr).unwrap(), "Boot");
        assert_eq!(rt.class_namespace(&mut m, cls_ptr).unwrap(), "Game");

        rt.provide(
            &mut m,
            "UnityEngine.Test::Double(System.Int32)",
            Arc::new(|m| Ok(Out::Ret(m.arg(0)? * 2))),
        )
        .unwrap();
        assert_ne!(
            rt.resolve_icall(&mut m, "UnityEngine.Test::Double(System.Int32)")
                .unwrap(),
            0
        );
        let method = rt
            .method(&mut m, "Assembly-CSharp", "Game", "Boot", "Init", 0)
            .unwrap()
            .unwrap();
        assert_eq!(
            rt.invoke(&mut m, method, 0, &[]).unwrap(),
            crate::il2cpp::Outcome::Returned(83)
        );
    }
}

/// Builds a minimal valid PE64 DLL at base `0x1_8000_0000` with a no-op
/// `DllMain` (`mov eax, 1; ret`) and an export table where each exported name
/// jumps through the IAT to an imported stub of the same name.
fn build_mock_pe64(exports: &[&str]) -> Vec<u8> {
    let mut img = vec![0u8; 0x6000];
    let w16 = |b: &mut [u8], o: usize, v: u16| b[o..o + 2].copy_from_slice(&v.to_le_bytes());
    let w32 = |b: &mut [u8], o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    let w64 = |b: &mut [u8], o: usize, v: u64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());

    // DOS header
    img[0..2].copy_from_slice(b"MZ");
    w32(&mut img, 0x3c, 0x80);
    // PE header at 0x80
    img[0x80..0x84].copy_from_slice(b"PE\0\0");
    w16(&mut img, 0x84, 0x8664); // AMD64
    w16(&mut img, 0x86, 2); // 2 sections: .text (RVA 0x1000) and .rdata (RVA 0x2000)
    w16(&mut img, 0x94, 0xf0); // SizeOfOptionalHeader
    // Optional header at 0x98
    w16(&mut img, 0x98, 0x20b); // PE32+
    w32(&mut img, 0x98 + 16, 0x1000); // AddressOfEntryPoint -> DllMain
    w64(&mut img, 0x98 + 24, 0x1_8000_0000); // ImageBase
    w32(&mut img, 0x98 + 56, 0x6000); // SizeOfImage
    w32(&mut img, 0x98 + 60, 0x400); // SizeOfHeaders
    // Export dir (index 0) at RVA 0x2000, size 0x1000
    w32(&mut img, 0x98 + 112, 0x2000);
    w32(&mut img, 0x98 + 116, 0x1000);
    // Import dir (index 1) at RVA 0x3000, size 0x1000
    w32(&mut img, 0x98 + 120, 0x3000);
    w32(&mut img, 0x98 + 124, 0x1000);

    // Section headers at 0x98 + 0xf0 = 0x188
    let sec0 = 0x188;
    img[sec0..sec0 + 5].copy_from_slice(b".text");
    w32(&mut img, sec0 + 8, 0x1000);
    w32(&mut img, sec0 + 12, 0x1000);
    w32(&mut img, sec0 + 16, 0x1000);
    w32(&mut img, sec0 + 20, 0x1000);
    w32(&mut img, sec0 + 36, 0x6000_0020); // RX code

    let sec1 = sec0 + 40;
    img[sec1..sec1 + 6].copy_from_slice(b".rdata");
    w32(&mut img, sec1 + 8, 0x4000);
    w32(&mut img, sec1 + 12, 0x2000);
    w32(&mut img, sec1 + 16, 0x4000);
    w32(&mut img, sec1 + 20, 0x2000);
    w32(&mut img, sec1 + 36, 0xc000_0040); // RW data (so IAT is writable)

    // DllMain at RVA 0x1000: mov eax, 1; ret
    img[0x1000..0x1006].copy_from_slice(&[0xb8, 1, 0, 0, 0, 0xc3]);

    // Import directory at 0x3000: 1 descriptor for "mock.dll"
    let dll_name_rva = 0x3040u32;
    img[0x3040..0x3049].copy_from_slice(b"mock.dll\0");
    let ilt_rva = 0x3100u32;
    let iat_rva = 0x3800u32;
    w32(&mut img, 0x3000, ilt_rva);
    w32(&mut img, 0x3000 + 12, dll_name_rva);
    w32(&mut img, 0x3000 + 16, iat_rva);

    // Export directory at 0x2000
    let mut sorted: Vec<&str> = exports.to_vec();
    sorted.sort_unstable();
    let count = sorted.len() as u32;
    let funcs_rva = 0x2040u32;
    let names_rva = 0x2200u32;
    let ords_rva = 0x2400u32;
    let mut str_cursor = 0x4000usize;

    w32(&mut img, 0x2000 + 20, count);
    w32(&mut img, 0x2000 + 24, count);
    w32(&mut img, 0x2000 + 28, funcs_rva);
    w32(&mut img, 0x2000 + 32, names_rva);
    w32(&mut img, 0x2000 + 36, ords_rva);

    for (i, name) in sorted.iter().enumerate() {
        // Thunk in .text: jmp qword ptr [rip + disp] to IAT[i]
        let thunk_rva = 0x1010 + (i as u32) * 8;
        let iat_slot_rva = iat_rva + (i as u32) * 8;
        let disp = (iat_slot_rva as i32) - (thunk_rva as i32 + 6);
        let t = thunk_rva as usize;
        img[t] = 0xff;
        img[t + 1] = 0x25;
        img[t + 2..t + 6].copy_from_slice(&disp.to_le_bytes());

        // Hint/Name entry at str_cursor
        let hint_name_rva = str_cursor as u32;
        w16(&mut img, str_cursor, 0);
        str_cursor += 2;
        let name_rva = str_cursor as u32;
        img[str_cursor..str_cursor + name.len()].copy_from_slice(name.as_bytes());
        str_cursor += name.len() + 1;
        str_cursor = (str_cursor + 1) & !1;

        w64(&mut img, ilt_rva as usize + i * 8, u64::from(hint_name_rva));
        w64(&mut img, iat_rva as usize + i * 8, u64::from(hint_name_rva));

        w32(&mut img, funcs_rva as usize + i * 4, thunk_rva);
        w32(&mut img, names_rva as usize + i * 4, name_rva);
        w16(&mut img, ords_rva as usize + i * 2, i as u16);
    }
    img
}
