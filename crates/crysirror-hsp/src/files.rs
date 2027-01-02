// SPDX-License-Identifier: MPL-2.0
//! The worker sees immutable request data and a client storage capability.
//! Only the owner can publish a read into a guest variable or resume the VM.
use super::*;
use command::Host;
use crysirror_core::service::ClientStorage;
use memory::{MAX, Slot, span};

use crysirror_resource::{ArchiveMount, DecodeContext};
enum Op {
    Shader(gp::shader::Binding, VfsPath),
    Bundle(Slot, String, String, VfsPath),
    Pack,
    Translate(Arc<BTreeMap<(usize, i32), i32>>, bool, bool),
    Parameter(Vec<u8>),
    Size,
    Remove,
    Mkdir,
    Change(String),
    List(Slot, String, i32),
    Copy(VfsPath),
    Read(Slot, usize, usize, bool),
    Write(Vec<u8>, Option<usize>),
}
pub struct Request {
    client: ClientId,
    pack: Vec<String>,
    cached: BTreeMap<String, Arc<ArchiveMount>>,
    asset: VfsPath,
    save: VfsPath,
    op: Op,
}
#[derive(Default)]
pub struct Completion {
    device_status: Option<i32>,
    shader: Option<(gp::shader::Binding, gp::shader::Shader)>,
    bundle: Option<(Slot, gp::bundle::Bundle)>,
    mounted: Vec<(String, Arc<ArchiveMount>)>,
    translation: Option<Option<BTreeMap<i32, String>>>,
    directory: Option<String>,
    listing: Option<(Slot, String, i32)>,
    size: Option<i32>,
    load: Option<(Slot, Vec<u8>, bool)>,
}
impl Completion {
    pub(super) fn bitmap(var: usize, bytes: Vec<u8>) -> Self {
        Self {
            load: Some(((var, 0), bytes, false)),
            ..Default::default()
        }
    }
    pub fn apply(self, m: &mut Machine, utf8: bool) -> Result<()> {
        if let Some(status) = self.device_status {
            m.stat = status;
        }
        for (name, mount) in self.mounted {
            if !m.internal.pack.contains(&name) {
                m.internal.pack.push(name.clone());
            }
            m.internal.mounted.insert(name, mount);
        }
        if let Some((request, shader)) = self.shader
            && let Some(((id, at), slot)) = m.gp.install_shader(request, shader)?
        {
            m.set(id, at, vec![V::I(slot)])?;
        }
        if let Some(((id, at), bundle)) = self.bundle {
            let result = m.gp.install_bundle(bundle)?;
            m.set(id, at, vec![V::I(result)])?;
        }
        if let Some(map) = self.translation {
            m.stat = if map.is_some() { 0 } else { -1 };
            m.internal.translations = map.unwrap_or_default();
        }
        if let Some(dir) = self.directory {
            m.internal.directory = dir;
        }
        if let Some(((id, at), names, count)) = self.listing {
            m.set(id, at, vec![V::S(names)])?;
            m.stat = count;
        }
        if let Some((slot, bytes, note)) = self.load {
            if note {
                let text = ax::decode(bytes.split(|&b| b == 0).next().unwrap_or_default(), utf8)?;
                m.set(slot.0, slot.1, vec![V::S(text)])?;
            } else {
                let mut dst = m.block(slot, utf8)?;
                ensure!(bytes.len() <= dst.len(), "invalid read length");
                dst[..bytes.len()].copy_from_slice(&bytes);
                m.commit_block(slot, dst, utf8)?;
            }
        }
        if let Some(n) = self.size {
            m.internal.strsize = n
        }
        Ok(())
    }
}
pub fn resolve(cwd: &str, name: &str) -> Result<String> {
    let name = name.replace('\\', "/");
    let (cwd, name) = if let Some(relative) = name.strip_prefix("game:/") {
        ("", if relative.is_empty() { "." } else { relative })
    } else {
        (cwd, name.as_str())
    };
    ensure!(
        !name.is_empty() && !name.starts_with('/') && !name.contains(':') && name.len() <= 4096,
        "invalid HSP filename"
    );
    let mut parts = if cwd.is_empty() {
        vec![]
    } else {
        cwd.split('/').collect::<Vec<_>>()
    };
    for segment in name.split('/') {
        match segment {
            "" | "." => (),
            ".." => {
                parts.pop().context("HSP path outside client root")?;
            }
            s => parts.push(s),
        }
    }
    let path = parts.join("/");
    ensure!(path.len() <= 4096, "HSP path length");
    Ok(path)
}
pub fn save_path(name: &str) -> Result<VfsPath> {
    Ok(VfsPath::new(
        Mount::Save,
        &format!("hsp-files/{}", asset("", name)?),
    )?)
}
impl Request {
    pub fn execute(
        self,
        fs: &dyn ClientStorage,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<Completion> {
        check()?;
        let Self {
            asset,
            save,
            op,
            client,
            pack,
            cached,
        } = self;
        let mut result = Completion::default();
        // A snapshot retains only the canonical client-relative pack path.
        // Reopen it on the worker, never during snapshot deserialization.
        let mut member = None;
        for path in pack {
            let mount = if let Some(mount) = cached.get(&path) {
                mount.clone()
            } else {
                let file = VfsPath::new(Mount::Asset, &path)?;
                let source = fs.open_asset(&file)?;
                let mut ctx = DecodeContext::new(client);
                ctx.source_name = Some(path.clone());
                let format = crysirror_formats_arc::legacy_archive("hsp/dpm")
                    .context("DPM reader unavailable")?;
                let arc = format.open(source, &ctx)?;
                check()?;
                let mount = Arc::new(ArchiveMount::new(arc, ctx)?);
                result.mounted.push((path, mount.clone()));
                mount
            };
            if matches!(op, Op::Pack) {
                return Ok(result);
            }
            let name = save
                .relative()
                .strip_prefix("hsp-files/")
                .context("invalid DPM member request")?;
            member = mount
                .entries()
                .iter()
                .find(|row| row.path.eq_ignore_ascii_case(name))
                .map(|row| mount.open_entry(&row.path))
                .transpose()?;
            if member.is_some() {
                break;
            }
        }
        let exists = || member.is_some() || fs.exists(&save) || fs.exists(&asset);
        let open = || -> Result<Arc<dyn AssetReader>> {
            Ok(if let Some(r) = &member {
                r.clone()
            } else if fs.exists(&save) {
                fs.open_read(&save)?
            } else {
                fs.open_asset(&asset)?
            })
        };
        let read = || -> Result<Vec<u8>> {
            crysirror_resource::io::read_all_checked(open()?.as_ref(), MAX as u64, check)
        };
        match op {
            Op::Shader(request, fragment) => {
                let source = |path: &VfsPath| -> Result<String> {
                    let data = crysirror_resource::io::read_all_checked(
                        fs.open_asset(path)?.as_ref(),
                        65536,
                        check,
                    )?;
                    Ok(String::from_utf8_lossy(&data).into_owned())
                };
                let base = asset.relative().rsplit_once('/').map_or("", |(dir, _)| dir);
                let shader = gp::shader::Shader::compile(
                    &source(&asset)?,
                    &source(&fragment)?,
                    &request.paths[2],
                    request.slot.is_none(),
                    &|name| source(&VfsPath::new(Mount::Asset, &resolve(base, name)?)?),
                )?;
                result.shader = Some((request, shader));
            }
            Op::Bundle(slot, root, node, material) => {
                let bundle = if exists() && fs.exists(&material) {
                    let text = crysirror_resource::io::read_all_checked(
                        fs.open_asset(&material)?.as_ref(),
                        1 << 20,
                        check,
                    )?;
                    gp::bundle::Bundle::decode(
                        &read()?,
                        std::str::from_utf8(&text)?,
                        &root,
                        &node,
                        check,
                    )?
                } else {
                    gp::bundle::Bundle::default()
                };
                result.bundle = Some((slot, bundle));
            }
            Op::Pack => bail!("missing DPM mount"),
            Op::Translate(keys, utf8, strict) => {
                result.translation = Some(if exists() {
                    options::parse_map(&read()?, utf8, &keys, strict)?
                } else {
                    None
                });
            }
            Op::Change(dir) => {
                ensure!(
                    fs.metadata(Mount::Save, save.relative())?
                        .is_some_and(|m| m.is_directory)
                        || fs
                            .metadata(Mount::Asset, asset.relative())?
                            .is_some_and(|m| m.is_directory),
                    "invalid HSP directory"
                );
                result.directory = Some(dir);
            }
            Op::List(slot, pattern, mode) => {
                ensure!(
                    matches!(mode,0..=3|5..=7)
                        && !pattern.contains('?')
                        && pattern.matches('*').count() <= 1,
                    "unsupported dirlist filter"
                );
                let mut entries = BTreeMap::new();
                let pattern = pattern.to_ascii_lowercase();
                for p in [&asset, &save] {
                    let dir = p.relative().rsplit_once('/').map_or("", |(d, _)| d);
                    if !dir.is_empty()
                        && !fs.metadata(p.mount(), dir)?.is_some_and(|m| m.is_directory)
                    {
                        continue;
                    }
                    for n in fs.list(p.mount(), dir)? {
                        check()?;
                        ensure!(entries.len() < 65536, "directory entry limit");
                        let name = n.to_ascii_lowercase();
                        if !match pattern.split_once('*') {
                            Some((a, b)) => {
                                pattern == "*.*"
                                    || name.len() >= a.len() + b.len()
                                        && name.starts_with(a)
                                        && name.ends_with(b)
                            }
                            None => name == pattern,
                        } {
                            continue;
                        }
                        let path = if dir.is_empty() {
                            n.clone()
                        } else {
                            format!("{dir}/{n}")
                        };
                        let selected = (mode & 2 != 0 && name.starts_with('.'))
                            || (mode & 1 != 0
                                && fs
                                    .metadata(p.mount(), &path)?
                                    .is_some_and(|m| m.is_directory));
                        if selected != (mode & 4 != 0) {
                            continue;
                        }
                        entries.insert(name, n);
                    }
                }
                let count = entries.len() as i32;
                let mut names = String::new();
                for n in entries.values() {
                    names.push_str(n);
                    names.push_str("\r\n");
                    ensure!(names.len() <= MAX, "directory list too large");
                }
                result.listing = Some((slot, names, count));
            }
            Op::Size => {
                result.size = Some(if exists() {
                    i32::try_from(open()?.len()?)?
                } else {
                    -1
                })
            }
            Op::Remove => fs.remove(&save)?,
            Op::Mkdir => {
                let root = VfsPath::new(Mount::Save, "hsp-files")?;
                if fs.metadata(Mount::Save, root.relative())?.is_none() {
                    fs.create_directory(&root)?;
                }
                fs.create_directory(&save)?;
            }
            Op::Copy(target) => {
                let bytes = read()?;
                check()?;
                fs.write_atomic(&target, &bytes)?;
            }
            Op::Parameter(bytes) => {
                // Console echo_file opens an existing file for writing,
                // without truncating the rest. Never open a host device.
                let result_bytes = if fs.exists(&save) { read().ok() } else { None };
                check()?;
                result.device_status = Some(if let Some(mut out) = result_bytes {
                    out.resize(bytes.len().max(out.len()), 0);
                    out[..bytes.len()].copy_from_slice(&bytes);
                    if fs.write_atomic(&save, &out).is_ok() {
                        0
                    } else {
                        -1
                    }
                } else {
                    -1
                });
            }
            Op::Write(bytes, offset) => {
                let n = bytes.len();
                let out = if let Some(pos) = offset {
                    let range = span(i32::try_from(pos)?, n, MAX)?;
                    let mut out = if exists() { read()? } else { vec![] };
                    out.resize(out.len().max(range.end), 0);
                    out[range].copy_from_slice(&bytes);
                    out
                } else {
                    bytes
                };
                check()?;
                fs.write_atomic(&save, &out)?;
                result.size = Some(n as i32);
            }
            Op::Read(slot, offset, limit, note) => {
                let reader = open()?;
                let mut bytes = vec![
                    0;
                    (reader.len()?.saturating_sub(offset as u64)).min(limit as u64)
                        as usize
                ];
                let mut at = 0;
                while at < bytes.len() {
                    check()?;
                    let n = reader.read_at((offset + at) as u64, &mut bytes[at..])?;
                    ensure!(n > 0 && n <= bytes.len() - at, "short HSP file");
                    at += n;
                }
                result.size = Some(at as i32);
                result.load = Some((slot, bytes, note));
            }
        }
        Ok(result)
    }
}
impl Machine {
    pub fn load_shader(
        &mut self,
        h: &Host,
        slot: Option<Slot>,
        paths: [String; 3],
        color: i32,
        flags: i32,
    ) -> Result<()> {
        let path = |name: &str| -> Result<VfsPath> {
            Ok(VfsPath::new(
                Mount::Asset,
                &asset(h.root, &resolve(&self.internal.directory, name)?)?,
            )?)
        };
        let vertex = path(&paths[0])?;
        let fragment = path(&paths[1])?;
        self.pending = Some(Request {
            client: h.id,
            pack: Default::default(),
            cached: Default::default(),
            save: save_path(vertex.relative())?,
            asset: vertex,
            op: Op::Shader(
                gp::shader::Binding {
                    slot,
                    paths,
                    color,
                    flags,
                },
                fragment,
            ),
        });
        Ok(())
    }
    pub fn load_bundle(&mut self, h: &Host, slot: Slot, name: &str, node: String) -> Result<()> {
        let name = resolve(
            &self.internal.directory,
            name.strip_suffix(".gpb").unwrap_or(name),
        )?;
        let path = format!("{name}.gpb");
        let material = VfsPath::new(Mount::Asset, &asset(h.root, &format!("{name}.material"))?)?;
        self.pending = Some(Request {
            client: h.id,
            pack: Default::default(),
            cached: Default::default(),
            asset: VfsPath::new(Mount::Asset, &asset(h.root, &path)?)?,
            save: save_path(&path)?,
            op: Op::Bundle(slot, h.root.to_owned(), node, material),
        });
        Ok(())
    }
    pub fn translate(&mut self, p: &Program, h: &mut Host, s: &mut &[Token]) -> Result<()> {
        ensure!(self.modules.depth == 0, "file access inside HSP expression");
        let args = self.args(p, Some(h), s, false, 0)?;
        let name = string(&args, 0)?;
        let strict = arg(&args, 1, 0) & 1 != 0;
        let Some(keys) = &p.options.strings else {
            self.stat = -1;
            return Ok(());
        };
        if name.is_empty() {
            self.internal.translations.clear();
            self.stat = 0;
        } else if name.eq_ignore_ascii_case("mem:") {
            let map = self
                .internal
                .memory
                .as_ref()
                .map(|b| options::parse_map(b, p.utf8, keys, strict))
                .transpose()?
                .flatten();
            Completion {
                translation: Some(map),
                ..Default::default()
            }
            .apply(self, p.utf8)?;
        } else {
            let name = resolve(&self.internal.directory, &name)?;
            self.pending = Some(Request {
                client: h.id,
                pack: self.internal.pack.clone(),
                cached: self.internal.mounted.clone(),
                asset: VfsPath::new(Mount::Asset, &asset(h.root, &name)?)?,
                save: save_path(&name)?,
                op: Op::Translate(keys.clone(), p.utf8, strict),
            });
        }
        Ok(())
    }
    pub fn device_file(&mut self, p: &Program, h: &Host, key: &str, value: &str) -> Result<()> {
        let Ok(name) = resolve(&self.internal.directory, key) else {
            self.stat = -1;
            return Ok(());
        };
        let mut bytes = value::encoded(value, p.utf8);
        ensure!(bytes.len() < MAX, "device parameter limit");
        bytes.push(0);
        self.pending = Some(Request {
            client: h.id,
            pack: vec![],
            cached: Default::default(),
            asset: VfsPath::new(Mount::Asset, &asset(h.root, &name)?)?,
            save: save_path(&name)?,
            op: Op::Parameter(bytes),
        });
        Ok(())
    }
    pub fn file(&mut self, p: &Program, h: &mut Host, k: i32, s: &mut &[Token]) -> Result<()> {
        ensure!(self.modules.depth == 0, "file access inside HSP expression");
        let mut parts = modules::args(s, false)?.into_iter();
        let mut slot = None;
        if k == 0x15 {
            let mut field = parts.next().context("missing list destination")?;
            slot = Some(self.operand(p, h, &mut field)?);
            ensure!(field.is_empty(), "bad list variable");
        }
        let mut first = parts.next().context("missing filename")?;
        let name = string(&self.tail_args(p, h, &mut first)?, 0)?;
        let mut name = name.replace('\\', "/");
        if matches!(k, 0x16 | 0x17) {
            let mut field = parts.next().context("missing buffer")?;
            slot = Some(self.operand(p, h, &mut field)?);
            ensure!(field.is_empty(), "invalid buffer expression");
        }
        let mut args = vec![];
        for mut field in parts {
            let mut v = self.tail_args(p, h, &mut field)?;
            ensure!(v.len() <= 1, "bad file argument");
            args.push(v.pop().unwrap_or(V::Omitted));
        }
        let limit = |max: usize| (arg(&args, 0, -1) as usize).min(max);
        let op = match k {
            0x1e => {
                ensure!(
                    arg(&args, 0, -1) == -1 && arg(&args, 1, -1) == -1,
                    "only plain DPM files are supported"
                );
                Op::Pack
            }
            0x11 => Op::Size,
            0x12 => Op::Remove,
            0x13 => Op::Mkdir,
            0x14 => {
                name = resolve(&self.internal.directory, &name)?;
                if name.is_empty() {
                    self.internal.directory.clear();
                    return Ok(());
                }
                Op::Change(name.clone())
            }
            0x15 => {
                let (dir, pat) = name.rsplit_once('/').unwrap_or(("", &name));
                let op = Op::List(
                    slot.context("missing directory output")?,
                    pat.to_string(),
                    arg(&args, 0, 0),
                );
                name = if dir.is_empty() {
                    "_".into()
                } else {
                    format!("{dir}/_")
                };
                op
            }
            0x18 => Op::Copy(save_path(&resolve(
                &self.internal.directory,
                &string(&args, 0)?,
            )?)?),
            0x16 | 0x17 => {
                let slot = slot.context("missing buffer")?;
                let mut bytes = self.block(slot, p.utf8)?;
                let n = limit(bytes.len());
                let offset = arg(&args, 1, -1);
                if k == 0x16 {
                    Op::Read(slot, offset.max(0) as usize, n, false)
                } else {
                    bytes.truncate(n);
                    Op::Write(bytes, usize::try_from(offset).ok())
                }
            }
            0x25 => Op::Read(self.selected()?, 0, limit(MAX), true),
            0x26 => Op::Write(
                value::encoded(self.text_cell(self.selected()?)?, p.utf8),
                None,
            ),
            _ => bail!("unsupported HSP file command"),
        };
        if name.eq_ignore_ascii_case("mem:") {
            let data = self.internal.memory.as_ref().context("no memfile")?;
            return match op {
                Op::Size => {
                    self.internal.strsize = data.len() as i32;
                    Ok(())
                }
                Op::Read(slot, offset, limit, note) => {
                    let bytes = data.get(offset..).unwrap_or_default();
                    let n = limit.min(bytes.len());
                    Completion {
                        device_status: None,
                        shader: None,
                        bundle: None,
                        mounted: vec![],
                        size: Some(n as i32),
                        translation: None,
                        directory: None,
                        listing: None,
                        load: Some((slot, bytes[..n].to_vec(), note)),
                    }
                    .apply(self, p.utf8)
                }
                _ => bail!("read-only memfile"),
            };
        }
        if k != 0x14 {
            name = resolve(&self.internal.directory, &name)?;
        }
        let (pack, cached) = match op {
            Op::Pack => {
                let path = asset(h.root, &name)?;
                ensure!(
                    self.internal.pack.len() < 64 || self.internal.pack.contains(&path),
                    "HSP archive count limit"
                );
                (vec![path], Default::default())
            }
            Op::Read(..) | Op::Size | Op::Copy(..) => {
                (self.internal.pack.clone(), self.internal.mounted.clone())
            }
            _ => Default::default(),
        };
        self.pending = Some(Request {
            client: h.id,
            pack,
            cached,
            asset: VfsPath::new(Mount::Asset, &asset(h.root, &name)?)?,
            save: save_path(&name)?,
            op,
        });
        Ok(())
    }
}
