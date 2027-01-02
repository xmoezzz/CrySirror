// SPDX-License-Identifier: MPL-2.0
//! `cook-switch CAPTURE OUT`: compile every captured renderer module/entry
//! (crysirror-wgpu-deko3d `Capture`) to DKSH with devkitPro's UAM, and write
//! `OUT/index.json` for the backend's `Cooked` library. The index key is the
//! blake3 of the exact source the renderer passed to create_shader_module.
use anyhow::{Context, Result, bail, ensure};
use naga::back::glsl;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn uam() -> PathBuf {
    std::env::var_os("UAM").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/opt/devkitpro/tools/bin/uam"))
}

pub fn run(args: Vec<String>) -> Result<()> {
    ensure!(args.len() >= 2, "usage: crysirror-shader-tools cook-switch CAPTURE_DIR OUT_DIR [PROGRAM_DIR ...]");
    let (capture, out) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]));
    std::fs::create_dir_all(&out)?;
    let mut modules = serde_json::Map::new();
    let mut failures = Vec::new();
    let mut count = 0;
    let mut sources = super::programs::Sources::default();
    for path in std::fs::read_dir(&capture)? {
        let path = path?.path();
        if !path.extension().is_some_and(|e| e == "wgsl") { continue; }
        let hash = path.file_stem().unwrap().to_string_lossy();
        let source = std::fs::read_to_string(&path)?;
        ensure!(blake3::hash(source.as_bytes()).to_hex()[..32] == hash, "{hash}: captured source does not match its hash");
        sources.add(source, &std::fs::read_to_string(path.with_extension("entries"))?)?;
    }
    for dir in &args[2..] {
        sources.add_programs(Path::new(dir))?;
    }
    for (hash, (source, entries)) in sources.0 {
        let wanted: BTreeSet<_> = entries
            .lines()
            .map(|line| -> Result<_> {
                let mut fields = line.splitn(3, ' ');
                let stage = fields.next().context("missing shader stage")?.to_owned();
                let entry = fields.next().context("missing shader entry")?.to_owned();
                let constants: BTreeMap<String, u64> = match fields.next() {
                    Some(json) => serde_json::from_str(json).context("pipeline constants")?,
                    None => BTreeMap::new(),
                };
                Ok((stage, entry, constants))
            })
            .collect::<Result<_>>()?;
        let lowered = super::lower_depth_reads(&source);
        let module = match naga::front::wgsl::parse_str(&lowered) {
            Ok(m) => m,
            Err(e) => {
                failures.push(format!("{hash}: {}", e.emit_to_string(&source)));
                continue;
            }
        };
        let module_info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module)?;
        let mut entries = Vec::new();
        for (stage, entry, constants) in &wanted {
            let st = match stage.as_str() {
                "vertex" => naga::ShaderStage::Vertex,
                "fragment" => naga::ShaderStage::Fragment,
                _ => naga::ShaderStage::Compute,
            };
            let candidates: Vec<&naga::EntryPoint> = module.entry_points.iter().filter(|e| e.stage == st && (entry == "-" || &e.name == entry)).collect();
            let ep = match candidates.as_slice() {
                [one] => *one,
                _ => {
                    failures.push(format!("{hash}: {stage} entry {entry} not found uniquely"));
                    continue;
                }
            };
            match compile(&out, &hash, &module, &module_info, ep, constants) {
                Ok(v) => {
                    count += 1;
                    entries.push(v)
                }
                Err(e) => failures.push(format!("{hash}-{}: {e:#}", ep.name)),
            }
        }
        modules.insert(hash, Value::Array(entries));
    }
    println!("{count} entries cooked, {} failures", failures.len());
    for f in &failures {
        eprintln!("{f}");
    }
    if !failures.is_empty() {
        bail!("cook incomplete");
    }
    ensure!(count != 0, "no Switch shader entries to cook");
    std::fs::write(out.join("index.json"), serde_json::to_vec_pretty(&json!({ "modules": modules }))?)?;
    Ok(())
}

fn compile(out: &Path, hash: &str, module: &naga::Module, module_info: &naga::valid::ModuleInfo, ep: &naga::EntryPoint, constants: &BTreeMap<String, u64>) -> Result<Value> {
    let values = constants.iter().map(|(k, bits)| (k.clone(), f64::from_bits(*bits))).collect();
    let (specialized, _) = naga::back::pipeline_constants::process_overrides(module, module_info, Some((ep.stage, &ep.name)), &values)?;
    let mut single = specialized.into_owned();
    small_arrays_to_uniforms(&mut single);
    naga::compact::compact(&mut single, naga::compact::KeepUnused::No);
    let aliases = super::combined::split(&mut single)?;
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&single)?;
    let mut map = glsl::BindingMap::default();
    let mut slots: BTreeMap<&str, u8> = BTreeMap::new();
    let (mut uniforms, mut storage, mut images) = (Vec::new(), Vec::new(), Vec::new());
    let mut texture_slot = BTreeMap::new();
    for (_, global) in single.global_variables.iter() {
        let Some(b) = global.binding else { continue };
        let kind = match global.space {
            naga::AddressSpace::Uniform => "uniform",
            naga::AddressSpace::Storage { .. } => "storage",
            _ => match single.types[global.ty].inner {
                naga::TypeInner::Sampler { .. } => "sampler",
                naga::TypeInner::Image { class: naga::ImageClass::Storage { .. }, .. } => "image",
                _ => "texture",
            },
        };
        let slot = slots.entry(kind).or_default();
        map.insert(b, *slot);
        match kind {
            "uniform" => uniforms.push(json!([b.group, b.binding, *slot])),
            "storage" => storage.push(json!([b.group, b.binding, *slot])),
            "image" => images.push(json!([b.group, b.binding, *slot])),
            "texture" => {
                texture_slot.insert((b.group, b.binding), *slot);
            }
            _ => {}
        }
        *slot += 1;
    }
    ensure!(slots.get("uniform").copied().unwrap_or(0) <= 14, "deko3d uniform buffer limit");
    ensure!(slots.get("storage").copied().unwrap_or(0) <= 16, "deko3d storage buffer limit");
    ensure!(slots.get("texture").copied().unwrap_or(0) <= 32, "deko3d texture limit");
    ensure!(slots.get("image").copied().unwrap_or(0) <= 8, "deko3d image limit");
    let options = glsl::Options {
        version: glsl::Version::Desktop(460),
        writer_flags: glsl::WriterFlags::DRAW_PARAMETERS,
        binding_map: map,
        zero_initialize_workgroup_memory: true,
    };
    let pipeline = glsl::PipelineOptions { shader_stage: ep.stage, entry_point: ep.name.clone(), multiview: None };
    let mut text = String::new();
    let reflection = glsl::Writer::new(&mut text, &single, &info, &options, &pipeline, Default::default())?.write()?;
    let text = without_early_return(text);
    let text = exact_remainders(text);
    let mut textures = Vec::new();
    let mut used_slots = BTreeMap::new();
    for (_, mapping) in reflection.texture_mapping {
        let tb = single.global_variables[mapping.texture].binding.context("texture binding")?;
        let slot = *texture_slot.get(&(tb.group, tb.binding)).context("texture slot")?;
        let sampler = mapping.sampler.and_then(|s| single.global_variables[s].binding);
        if let Some(previous) = used_slots.insert(slot, sampler) {
            ensure!(previous == sampler, "texture ({},{}) is sampled with two samplers", tb.group, tb.binding);
            continue;
        }
        let tb = aliases.original(tb);
        let (sg, sb) = sampler.map_or((u32::MAX, 0), |s| (s.group, s.binding));
        textures.push(json!([slot, tb.group, tb.binding, sg, sb]));
    }
    let (stage, uam_stage) = match ep.stage {
        naga::ShaderStage::Vertex => ("vertex", "vert"),
        naga::ShaderStage::Fragment => ("fragment", "frag"),
        _ => ("compute", "comp"),
    };
    let mut name = format!("{hash}-{}", ep.name);
    if !constants.is_empty() {
        let digest = blake3::hash(&serde_json::to_vec(constants)?);
        name.push_str(&format!("-{}", &digest.to_hex()[..32]));
    }
    let glsl_path = out.join(format!("{name}.glsl"));
    std::fs::write(&glsl_path, &text)?;
    let dksh = format!("{name}.dksh");
    let result = std::process::Command::new(uam())
        .arg(format!("--stage={uam_stage}"))
        .arg(format!("--out={}", out.join(&dksh).display()))
        .arg(&glsl_path)
        .output()
        .context("run uam")?;
    ensure!(result.status.success(), "uam: {}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
    std::fs::remove_file(&glsl_path)?;
    Ok(json!({
        "entry": ep.name, "stage": stage, "file": dksh, "constants": constants,
        "uniforms": uniforms, "storage": storage, "textures": textures, "images": images,
    }))
}

/// uam can lose the last block of `main` when `main` has an early `return`. The
/// return address is then the first instruction, and the shader starts again
/// with the registers of its first run. uam inlines every other function and
/// removes its returns, so `main` only calls the entry function here.
fn without_early_return(text: String) -> String {
    const MAIN: &str = "void main() {";
    match text.split_once(MAIN) {
        // naga always ends `main` with a `return;`.
        Some((head, body)) if body.matches("return;").count() > 1 => {
            format!("{head}void entry_function() {{{body}\n{MAIN}\n    entry_function();\n}}\n")
        }
        _ => text,
    }
}

/// Read-only arrays that fit a uniform buffer, by their WGSL name. The layer
/// filters are 144 bytes each, so 455 of them fit.
const SMALL_ARRAYS: &[&str] = &["filters"];
const UNIFORM_BYTES: u32 = 64 * 1024;

/// Bind `SMALL_ARRAYS` as uniform buffers. UAM reads storage buffers through
/// global addresses; in the long fragment entries of the quad shader the GPU
/// then reads from a wrong address and stops with a page fault. A uniform read
/// has no address register, is faster, and is zero outside the bound range.
fn small_arrays_to_uniforms(module: &mut naga::Module) {
    let arrays: Vec<_> = module
        .global_variables
        .iter()
        .filter(|(_, g)| matches!(g.space, naga::AddressSpace::Storage { access } if access == naga::StorageAccess::LOAD))
        .filter(|(_, g)| g.name.as_deref().is_some_and(|name| SMALL_ARRAYS.contains(&name)))
        .filter_map(|(handle, g)| match module.types[g.ty].inner {
            naga::TypeInner::Array { base, size: naga::ArraySize::Dynamic, stride } => Some((handle, base, stride)),
            _ => None,
        })
        .collect();
    for (handle, base, stride) in arrays {
        let Some(count) = std::num::NonZeroU32::new(UNIFORM_BYTES / stride) else { continue };
        let inner = naga::TypeInner::Array { base, size: naga::ArraySize::Constant(count), stride };
        let ty = module.types.insert(naga::Type { name: None, inner }, naga::Span::UNDEFINED);
        let global = module.global_variables.get_mut(handle);
        global.ty = ty;
        global.space = naga::AddressSpace::Uniform;
    }
}

/// uam turns an integer `a % b` into a float division and an `IMAD`, and it
/// emits no scoreboard for this `IMAD`. The next instruction can then read the
/// old register, for example as a texel coordinate: whole warps of 4x8 pixels
/// get a wrong color. The quotient can also be one too small, because uam
/// multiplies with a rounded reciprocal. Call a function with a subtraction
/// and a correction instead. uam makes a correct `AND` from an unsigned power of two.
fn exact_remainders(mut text: String) -> String {
    const OPERATOR: &str = " % ";
    let mut from = 0;
    let mut used = false;
    while let Some(at) = text[from..].find(OPERATOR).map(|at| from + at) {
        let right = at + OPERATOR.len();
        // naga puts every binary expression in parentheses.
        let (Some(start), Some(length)) = (
            unbalanced(text[..at].char_indices().rev(), ')', '('),
            unbalanced(text[right..].char_indices(), '(', ')'),
        ) else {
            from = right;
            continue;
        };
        let end = right + length;
        if text[right..end].strip_suffix('u').and_then(|n| n.parse::<u32>().ok()).is_some_and(u32::is_power_of_two) {
            from = right;
            continue;
        }
        let call = format!("integer_remainder({}, {})", &text[start + 1..at], &text[right..end]);
        text.replace_range(start..=end, &call);
        from = start;
        used = true;
    }
    let Some(first) = text.find("\nvoid ").filter(|_| used) else { return text };
    let first = text[..first].find("\nstruct ").unwrap_or(first).min(first);
    let functions: String = [("int", "uint"), ("ivec2", "uvec2"), ("ivec3", "uvec3"), ("ivec4", "uvec4")]
        .iter()
        .map(|(signed, unsigned)| {
            format!(
                "{signed} integer_remainder({signed} a, {signed} b) {{\n    \
                     {signed} direction = {signed}(1) - {signed}(2) * {signed}({less});\n    \
                     {signed} size = abs(b);\n    \
                     {signed} rest = (a - (a / b) * b) * direction;\n    \
                     rest += size * {signed}({negative});\n    \
                     return (rest - size * {signed}({over})) * direction;\n}}\n\
                 {unsigned} integer_remainder({unsigned} a, {unsigned} b) {{\n    \
                     {signed} size = {signed}(b);\n    \
                     {signed} rest = {signed}(a - (a / b) * b);\n    \
                     rest += size * {signed}({negative});\n    \
                     return {unsigned}(rest - size * {signed}({over}));\n}}\n",
                less = if *signed == "int" { "a < 0".into() } else { format!("lessThan(a, {signed}(0))") },
                negative = if *signed == "int" { "rest < 0".into() } else { format!("lessThan(rest, {signed}(0))") },
                over = if *signed == "int" { "rest >= size" } else { "greaterThanEqual(rest, size)" },
            )
        })
        .collect();
    text.insert_str(first + 1, &functions);
    text
}

/// Byte offset of the first `close` without its `open`.
fn unbalanced(chars: impl Iterator<Item = (usize, char)>, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    for (at, c) in chars {
        if c == open {
            depth += 1;
        } else if c == close {
            if depth == 0 { return Some(at) }
            depth -= 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fragment(body: &str) -> String {
        let source = format!("@fragment fn fs(@location(0) a: vec4<f32>) -> @location(0) vec4<f32> {{ {body} }}");
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap();
        let options = glsl::Options { version: glsl::Version::Desktop(460), ..Default::default() };
        let pipeline =
            glsl::PipelineOptions { shader_stage: naga::ShaderStage::Fragment, entry_point: "fs".into(), multiview: None };
        let mut text = String::new();
        glsl::Writer::new(&mut text, &module, &info, &options, &pipeline, Default::default()).unwrap().write().unwrap();
        without_early_return(text)
    }

    #[test]
    fn main_never_returns_early() {
        let early = fragment("if a.x > 0.5 { return a * 2.0; } return a;");
        let (head, main) = early.split_once("void main() {").unwrap();
        assert!(head.contains("void entry_function() {"), "{early}");
        assert_eq!(head.matches("return;").count(), 2, "{early}");
        assert_eq!(main.trim(), "entry_function();\n}");
        naga::front::glsl::Frontend::default()
            .parse(&naga::front::glsl::Options::from(naga::ShaderStage::Fragment), &early.replace("#version 460 core", "#version 450 core"))
            .unwrap();
        let single = fragment("return a;");
        assert!(!single.contains("entry_function"), "{single}");
    }

    #[test]
    fn a_small_read_only_array_becomes_a_uniform_buffer() {
        let source = "
            struct Filter { color: vec4<f32>, scale: vec4<f32> }
            @group(0) @binding(0) var<storage, read> filters: array<Filter>;
            @group(0) @binding(1) var<storage, read> others: array<Filter>;
            @fragment fn main(@location(0) @interpolate(flat) i: u32) -> @location(0) vec4<f32> {
                let f = filters[i];
                return f.color * f.scale + others[i].color;
            }";
        let mut module = naga::front::wgsl::parse_str(source).unwrap();
        small_arrays_to_uniforms(&mut module);
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap();
        let space = |name: &str| module.global_variables.iter().find(|(_, g)| g.name.as_deref() == Some(name)).unwrap().1.space;
        assert_eq!(space("filters"), naga::AddressSpace::Uniform);
        assert!(matches!(space("others"), naga::AddressSpace::Storage { .. }));
        let options = glsl::Options { version: glsl::Version::Desktop(460), ..Default::default() };
        let pipeline = glsl::PipelineOptions { shader_stage: naga::ShaderStage::Fragment, entry_point: "main".into(), multiview: None };
        let mut text = String::new();
        glsl::Writer::new(&mut text, &module, &info, &options, &pipeline, Default::default()).unwrap().write().unwrap();
        assert!(text.contains("uniform") && text.contains("[2048]"), "{text}");
    }

    #[test]
    fn remainders_become_a_function() {
        let text = "#version 460\nvoid main() {\n    ivec2 p = (((pixel % size) + size) % size);\n    uint q = (n % 4u);\n    uint r = (f(n) % 3u);\n}\n";
        let text = super::exact_remainders(text.into());
        assert!(text.contains("ivec2 p = integer_remainder((integer_remainder(pixel, size) + size), size);"), "{text}");
        assert!(text.contains("uint q = (n % 4u);") && text.contains("uint r = integer_remainder(f(n), 3u);"), "{text}");
        assert_eq!(text.matches("\nuvec2 integer_remainder(").count(), 1);
        assert!(text.find("integer_remainder(ivec2 a").unwrap() < text.find("void main").unwrap());
        let plain = "void main() {\n    uint q = (n % 8u);\n}\n";
        assert_eq!(super::exact_remainders(plain.into()), plain);
    }
}
