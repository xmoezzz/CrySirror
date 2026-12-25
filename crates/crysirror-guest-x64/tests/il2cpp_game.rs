// SPDX-License-Identifier: MPL-2.0
//! Boots an installed game's GameAssembly.dll and calls managed code in it.
use crysirror_guest_x64::{Files, Machine, Res, Stat};
use std::path::PathBuf;
use std::sync::Arc;

struct Directory(PathBuf);
impl Files for Directory {
    fn read(&self, path: &str) -> Option<Arc<Vec<u8>>> {
        std::fs::read(self.0.join(path)).ok().map(Arc::new)
    }
    fn stat(&self, path: &str) -> Option<Stat> {
        let m = std::fs::metadata(self.0.join(path)).ok()?;
        Some(if m.is_dir() {
            Stat::Directory
        } else {
            Stat::File(m.len())
        })
    }
}

#[test]
#[ignore = "needs CRYSIRROR_IL2CPP_GAME, the directory of an installed IL2CPP game"]
fn game_assembly_initializes_and_runs_managed_code() {
    let root =
        PathBuf::from(std::env::var_os("CRYSIRROR_IL2CPP_GAME").expect("CRYSIRROR_IL2CPP_GAME"));
    let data = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .find(|n| n.ends_with("_Data"))
        .expect("data directory");
    let image = std::fs::read(root.join("GameAssembly.dll")).unwrap();
    let mut m = Machine::new(
        Box::new(Directory(root)),
        std::env::var_os("CRYSIRROR_NO_JIT").is_none(),
    )
    .unwrap();
    let run = |m: &mut Machine| -> Res<(u32, String)> {
        let export = |m: &Machine, name: &str| m.exports[name];
        m.load(&image, "GameAssembly.dll")?;
        let dir = m.new_cstr(&format!("C:\\game\\{data}\\il2cpp_data"))?;
        m.call(export(m, "il2cpp_set_data_dir"), &[dir])?;
        let name = m.new_cstr("IL2CPP Root Domain")?;
        let started = std::time::Instant::now();
        m.call(export(m, "il2cpp_init"), &[name])?;
        eprintln!("il2cpp_init took {:?}", started.elapsed());
        let corlib = m.call(export(m, "il2cpp_get_corlib"), &[])?;
        let (ns, class, parse) = (
            m.new_cstr("System")?,
            m.new_cstr("Int32")?,
            m.new_cstr("Parse")?,
        );
        let class = m.call(export(m, "il2cpp_class_from_name"), &[corlib, ns, class])?;
        let method = m.call(
            export(m, "il2cpp_class_get_method_from_name"),
            &[class, parse, 1],
        )?;
        let (args, thrown) = (m.alloc(8)?, m.alloc(8)?);
        let parse = |m: &mut Machine, text: &str| -> Res<(u64, u64)> {
            let s = m.new_cstr(text)?;
            let s = m.call(export(m, "il2cpp_string_new"), &[s])?;
            m.w64(args, s)?;
            m.w64(thrown, 0)?;
            Ok((
                m.call(
                    export(m, "il2cpp_runtime_invoke"),
                    &[method, 0, args, thrown],
                )?,
                m.r64(thrown)?,
            ))
        };
        let (boxed, _) = parse(m, "12345")?;
        let value = m.r32(boxed + 16)?;
        let (_, exception) = parse(m, "oops")?;
        let class = m.call(export(m, "il2cpp_object_get_class"), &[exception])?;
        let name = m.call(export(m, "il2cpp_class_get_name"), &[class])?;
        Ok((value, m.cstr(name)?))
    };
    assert_eq!(run(&mut m).unwrap(), (12345, "FormatException".into()));
}

#[test]
#[ignore = "needs CRYSIRROR_IL2CPP_GAME, the directory of an installed IL2CPP game"]
fn startup_methods_reach_provided_engine_calls() {
    use crysirror_guest_x64::{
        Out,
        il2cpp::{Il2Cpp, Outcome},
    };
    let root =
        PathBuf::from(std::env::var_os("CRYSIRROR_IL2CPP_GAME").expect("CRYSIRROR_IL2CPP_GAME"));
    let data = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .find(|n| n.ends_with("_Data"))
        .expect("data directory");
    let image = std::fs::read(root.join("GameAssembly.dll")).unwrap();
    let startup: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join(&data).join("RuntimeInitializeOnLoads.json")).unwrap(),
    )
    .unwrap();
    let mut m = Machine::new(Box::new(Directory(root)), true).unwrap();
    m.load(&image, "GameAssembly.dll").unwrap();
    let vm = Arc::new(Il2Cpp::start(&mut m, &data).unwrap());
    let strings = vm.clone();
    vm.provide(
        &mut m,
        "UnityEngine.Application::get_unityVersion",
        Arc::new(move |m| Ok(Out::Ret(strings.new_string(m, "2020.3.33f1")?))),
    )
    .unwrap();
    // Players strip the wrapper when nothing uses it.
    if let Some(method) = vm
        .method(
            &mut m,
            "UnityEngine.CoreModule",
            "UnityEngine",
            "Application",
            "get_unityVersion",
            0,
        )
        .unwrap()
    {
        let Outcome::Returned(s) = vm.invoke(&mut m, method, 0, &[]).unwrap() else {
            panic!("get_unityVersion threw")
        };
        assert_eq!(vm.string(&mut m, s).unwrap(), "2020.3.33f1");
    }
    let (mut returned, mut threw) = (0, 0);
    for entry in startup["root"].as_array().unwrap() {
        let field = |n: &str| entry[n].as_str().unwrap_or("").to_owned();
        let label = format!(
            "{}.{}::{}",
            field("nameSpace"),
            field("className"),
            field("methodName")
        );
        let Some(method) = vm
            .method(
                &mut m,
                &field("assemblyName"),
                &field("nameSpace"),
                &field("className"),
                &field("methodName"),
                0,
            )
            .unwrap()
        else {
            eprintln!("STRIPPED {label}");
            continue;
        };
        match vm.invoke(&mut m, method, 0, &[]) {
            Ok(Outcome::Returned(_)) => {
                returned += 1;
                eprintln!("RETURNED {label}")
            }
            Ok(Outcome::Threw { class, message }) => {
                threw += 1;
                eprintln!(
                    "THREW {label}: {class}: {}",
                    message.lines().next().unwrap_or("")
                )
            }
            Err(e) => {
                eprintln!(
                    "STOPPED {label}: {}",
                    e.to_string().lines().next().unwrap_or("")
                );
                break;
            }
        }
    }
    eprintln!("{returned} startup methods returned, {threw} threw");
}
