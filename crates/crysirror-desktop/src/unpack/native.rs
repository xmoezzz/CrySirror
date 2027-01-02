// SPDX-License-Identifier: MPL-2.0
//! Bridge the private VM indices to a worker-owned, read-only export view.
use super::discovery::{Provider, Reader};
use super::*;
use crysirror_resource::{io::memory, read_exact_at, subrange};
use std::io::{self, Read, Seek, SeekFrom};

mod novel;

type Open = dyn Fn(&str) -> Result<Reader> + Send + Sync;
pub(super) struct Members {
    name: String,
    files: Vec<String>,
    open: Box<Open>,
}
impl Members {
    pub(super) fn provider(
        name: &str,
        mut files: Vec<String>,
        open: impl Fn(&str) -> Result<Reader> + Send + Sync + 'static,
    ) -> Result<Provider> {
        files.sort_unstable();
        ensure!(
            !files.windows(2).any(|p| p[0] == p[1]),
            "duplicate member in {name}"
        );
        for path in &files {
            canonical(path)?;
        }
        Ok(Arc::new(Self {
            name: name.into(),
            files,
            open: Box::new(open),
        }))
    }
    pub(super) fn indexed<T: Send + Sync + 'static>(
        name: &str,
        entries: impl IntoIterator<Item = (String, T)>,
        open: impl Fn(&T) -> Result<Reader> + Send + Sync + 'static,
    ) -> Result<Provider> {
        let mut index = BTreeMap::new();
        for (path, item) in entries {
            let path = path.replace('\\', "/");
            canonical(&path)?;
            ensure!(index.len() < 1_000_000, "member count limit");
            ensure!(
                index.insert(path, item).is_none(),
                "duplicate member in {name}"
            );
        }
        Self::provider(name, index.keys().cloned().collect(), move |path| {
            open(index.get(path).context("member not found")?)
        })
    }
    fn ranges(
        name: &str,
        reader: Reader,
        entries: impl IntoIterator<Item = (String, (u64, u64))>,
    ) -> Result<Provider> {
        let len = reader.len()?;
        let mut checked = Vec::new();
        for (path, (at, size)) in entries {
            ensure!(at <= len && size <= len - at, "{path} outside {name}");
            checked.push((path, (at, size)));
        }
        Self::indexed(name, checked, move |&(at, size)| {
            subrange(reader.clone(), at, size)
        })
    }
}
impl VfsProvider for Members {
    fn kind(&self) -> &'static str {
        "export"
    }
    fn container_source(&self) -> Option<&str> {
        Some(&self.name)
    }
    fn list(&self) -> crysirror_core::Result<Vec<String>> {
        Ok(self.files.clone())
    }
    fn open(&self, path: &str) -> crysirror_core::Result<Reader> {
        self.files
            .binary_search_by(|key| key.as_str().cmp(path))
            .map_err(|_| crysirror_core::Error::NotFound)?;
        (self.open)(path).map_err(|e| crysirror_core::Error::Io(format!("{e:#}")))
    }
    fn read(&self, path: &str) -> crysirror_core::Result<Vec<u8>> {
        crysirror_resource::read_all(self.open(path)?.as_ref(), MAX_DECODED_BYTES as u64)
            .map_err(|e| crysirror_core::Error::Io(format!("{e:#}")))
    }
}

impl Source {
    pub(super) fn native_bank(
        &self,
        path: &str,
        cancel: &Cancellation,
    ) -> Result<Option<Provider>> {
        if matches!(self.engine.as_str(), "unity" | "amanatsu") {
            return Ok(Some(unity::provider(
                &self.installation,
                path,
                &self.unity,
                cancel,
            )));
        }
        if self.engine == "yaneurao" {
            return Ok(Some(direct::mount(self, &direct::registry()?, path, "yumemiru/dat", cancel)?));
        }
        let file = self.reader(path)?;
        let len = file.len()?;
        let ext = extension(path);
        let limited =
            |max| crysirror_resource::io::read_all_checked(file.as_ref(), max, &|| cancel.check());
        let reader = match self.engine.as_str() {
            // The directory is a companion file.
            engine @ ("eagls" | "lcscript") => {
                let format = if engine == "eagls" {
                    "eagls/pak"
                } else {
                    "lcscript/lst"
                };
                let formats = direct::registry()?;
                return Ok(Some(direct::mount(self, &formats, path, format, cancel)?));
            }
            "hsp" => {
                let formats = direct::registry()?;
                return Ok(Some(direct::mount(self, &formats, path, "hsp/dpm", cancel)?));
            }
            "marble" | "ikura" | "lightvn" => {
                return novel::bank(self, path, file, cancel);
            }
            "cocos2d" => {
                use crysirror_resource::zip;
                let data = limited(64 << 20)?;
                let entries = zip::Archive::parse(&data)?
                    .into_entries()
                    .into_iter()
                    .filter(|e| !e.is_dir())
                    .map(|e| (e.name.clone(), e));
                Members::indexed(path, entries, move |e| {
                    Ok(memory(zip::read_entry(&data, e, MAX_DECODED_BYTES)?))
                })?
            }
            "kid" if len >= 4 && table(&file, 0, 4)? == b"LNK\0" => kid(path, file)?,
            "flash" => flash(path, file, cancel)?,
            "illusion" => {
                let name = path.rsplit_once('.').context("missing index extension")?.0;
                let pack = self.reader(&format!("{name}.pp"))?;
                let size = pack.len()?;
                let data = limited(crysirror_illusion::Index128::BYTES as u64)?;
                let index = crysirror_illusion::Index128::parse(&data, size)?;
                let ranges = index.positions.iter().enumerate().map(|(i, &start)| {
                    let stop = index
                        .positions
                        .get(i + 1)
                        .copied()
                        .map(u64::from)
                        .unwrap_or(size);
                    (
                        format!("{i:03}.bin"),
                        (start.into(), stop - u64::from(start)),
                    )
                });
                Members::ranges(path, pack, ranges)?
            }
            "leaf" => {
                if let Some(provider) = leaf(path, file.clone())? {
                    return Ok(Some(provider));
                }
                let mut cx = DecodeContext::new(self.client).with_cancellation(cancel.clone());
                cx.source_name = Some(path.to_string());
                let mut bank = None;
                for id in ["leaf/leafpack", "leaf/pak1", "leaf/pak2"] {
                    let fmt =
                        crysirror_formats_arc::legacy_archive(id).context("Leaf archive format")?;
                    if fmt.probe(file.as_ref())?.confidence > 0 {
                        bank = Some(fmt.open(file.clone(), &cx)?);
                        break;
                    }
                }
                let Some(bank) = bank else {
                    anyhow::bail!("unrecognized Leaf PAK or movie")
                };
                Arc::new(ArchiveMount::new(bank, cx)?) as Provider
            }
            "ai5win" => {
                let source = NativeFile(file.clone(), len);
                let Some(index) = crysirror_ai5win::formats::archive::Index::read(path, &source)
                else {
                    if ext == "dat" {
                        return Ok(None);
                    }
                    anyhow::bail!("unsupported elf index");
                };
                let encoding = if self.config["encoding"] == "gbk" {
                    encoding_rs::GBK
                } else {
                    encoding_rs::SHIFT_JIS
                };
                let names = index.entries.iter().map(|e| {
                    (
                        encoding.decode_without_bom_handling(&e.name).0.into_owned(),
                        (u64::from(e.at), u64::from(e.size)),
                    )
                });
                Members::ranges(path, file, names)?
            }
            "system3" => {
                let folder = path
                    .rsplit_once('/')
                    .map_or(String::new(), |(dir, _)| format!("{dir}/"));
                let name = path.rsplit('/').next().unwrap();
                let volumes = crysirror_system3::services::Volumes::open(name, |n| {
                    self.reader(&format!("{folder}{n}")).ok()
                })?;
                let pages = volumes
                    .pages()
                    .map(|n| (format!("{n:05}.adv"), n))
                    .collect::<Vec<_>>();
                Members::indexed(path, pages, move |&page| {
                    Ok(Arc::new(crysirror_core::service::MemoryAssetReader(
                        volumes.read(page).context("missing disk page")?,
                    )))
                })?
            }
            "rfvp" => {
                use crysirror_rfvp_native::{
                    script::parser::Nls, subsystem::resources::vfs::VfsFile,
                };
                let header = table(&file, 0, 8)?;
                let count = word(&header);
                let names = word(&header[4..]);
                ensure!(
                    count <= 1_000_000 && names <= 64 << 20 && 8 + 12 * count + names <= len,
                    "invalid RFVP pack header"
                );
                let bank = VfsFile::from_pack_source(
                    path.into(),
                    Arc::new(NativeFile(file.clone(), len)),
                    Nls::ShiftJIS,
                )?;
                ensure!(
                    bank.entries.len() as u64 == count,
                    "incomplete RFVP name table"
                );
                Members::ranges(
                    path,
                    file,
                    bank.entries
                        .iter()
                        .map(|(p, e)| (p.clone(), (e.offset, e.size))),
                )?
            }
            "cmvs" => cmvs(path, file)?,
            "reallive" => {
                let toc = table(&file, 0, 10_000 * 8)?;
                let mut entries = Vec::new();
                for (n, pair) in toc.chunks_exact(8).enumerate() {
                    let at = word(pair);
                    if at == 0 {
                        continue;
                    }
                    ensure!(at >= toc.len() as u64, "scene overlaps index");
                    entries.push((format!("SEEN{n:04}.TXT"), (at, word(&pair[4..]))));
                }
                Members::ranges(path, file, entries)?
            }
            "siglus" if ext == "pck" => scene_index(path, file)?,
            "softpal" => {
                use crysirror_softpal::native_asset::{Nls, PacArchive};
                // The PAL file reader only loads the header and index. Retire
                // the temporary mount once ranges refer to our scoped reader.
                use crysirror_softpal::native_vm::storage as pal_storage;
                let dir = crysirror_network::Directory::from_client_storage(
                    self.installation.clone(),
                    "",
                )?;
                let root = crysirror_network::embedded_directory!(pal_storage, dir)?;
                let mount = pal_storage::fs::Mount::new(root)?;
                let bank = PacArchive::from_file(mount.path().join(path))?;
                Members::ranges(
                    path,
                    file,
                    bank.entries().iter().map(|e| {
                        (
                            e.display_name_lossy(Nls::ShiftJis),
                            (e.data_offset.into(), e.data_size.into()),
                        )
                    }),
                )?
            }
            "avg32" => {
                if len < 4 || table(&file, 0, 4)? != b"PACL" {
                    return Ok(None);
                }
                let bank =
                    crysirror_avg32::vm::archive::PaclArchive::from_bytes(limited(256 << 20)?)?;
                let entries = bank
                    .entries()
                    .iter()
                    .cloned()
                    .map(|e| (e.name.clone(), e))
                    .collect::<Vec<_>>();
                Members::indexed(path, entries, move |e| Ok(memory(bank.read_entry(e)?)))?
            }
            "srpgstudio" if ext == "dts" => sdts(path, file, cancel)?,
            "srpgstudio" => {
                let bytes = limited(512 << 20)?;
                let bank = crysirror_srpgstudio::archive::srts::parse(&bytes)?;
                let mut entries = Vec::new();
                for rec in bank.records() {
                    cancel.check()?;
                    for (i, part) in rec.parts.iter().enumerate() {
                        entries.push((
                            format!(
                                "{:02}/{:06}-{}-{i}.{}",
                                rec.pool,
                                rec.index,
                                rec.name,
                                part.kind.label()
                            ),
                            (part.offset.into(), part.len.into()),
                        ));
                    }
                }
                Members::ranges(path, file, entries)?
            }
            _ => {
                let mut cx = DecodeContext::new(self.client).with_cancellation(cancel.clone());
                cx.source_name = Some(path.into());
                let archive = match self.engine.as_str() {
                    "luca" if self.config["scenario"]["dialect"] == "lb_en" => {
                        LucaPak::open_classic(file, &cx)?
                    }
                    "luca" => LucaPak.open(file, &cx)?,
                    "circus" => {
                        use crysirror_resource::{
                            circus_crm::CircusCrm,
                            circus_frames::CircusFramePack,
                            circus_pck::CircusPck,
                            circus_voice::{CircusVoice, CircusVoice52},
                        };
                        match ext.as_str() {
                            "crm" => CircusCrm.open(file, &cx)?,
                            "pck" if CircusPck.probe(file.as_ref())?.confidence > 0 => {
                                CircusPck.open(file, &cx)?
                            }
                            "pck" => CircusFramePack.open(file, &cx)?,
                            _ if CircusVoice.probe(file.as_ref())?.confidence > 0 => {
                                CircusVoice.open(file, &cx)?
                            }
                            _ => CircusVoice52.open(file, &cx)?,
                        }
                    }
                    "artemis" => crysirror_artemis::pfs::Pf8.open(file, &cx)?,
                    "bishop" => crysirror_bishop::archive::BsaFormat.open(file, &cx)?,
                    "bgi" => {
                        cx.limits.max_entry_size = cx.limits.max_entry_size.max(len);
                        crysirror_formats_arc::BgiArc.open(file, &cx)?
                    }
                    _ => {
                        let ids: &[&str] = match self.engine.as_str() {
                            "kid" => &["cri/afs"],
                            "mages" => &["cri/cpk", "mages/mpk"],
                            "siglus" if ext == "nwk" => &["real-live/nwk"],
                            "siglus" => &["real-live/ovk"],
                            "system35" if ext == "alk" => &["alice-soft/alk"],
                            "system35" => &["alice-soft/ald"],
                            "entisgls" | "entisgds" => &["entis/noa"],
                            _ => anyhow::bail!("unknown native bank"),
                        };
                        let mut selected = None;
                        for id in ids {
                            let format = crysirror_formats_arc::legacy_archive(id)
                                .context("missing archive reader")?;
                            if (ids.len() == 1 && self.engine != "kid")
                                || format.probe(file.as_ref())?.confidence > 0
                            {
                                selected = Some(format);
                                break;
                            }
                        }
                        if selected.is_none() && self.engine == "kid" && ext == "dat" {
                            return Ok(None);
                        }
                        selected
                            .context("unrecognized archive variant")?
                            .open(file, &cx)?
                    }
                };
                Arc::new(ArchiveMount::new(archive, cx)?) as Provider
            }
        };
        Ok(Some(reader))
    }
}

fn sjis(bytes: &[u8]) -> String {
    encoding_rs::SHIFT_JIS
        .decode_without_bom_handling(bytes)
        .0
        .into_owned()
}
fn table(file: &Reader, offset: u64, len: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![0; len];
    read_exact_at(file.as_ref(), offset, &mut bytes)?;
    Ok(bytes)
}
fn word(data: &[u8]) -> u64 {
    u32::from_le_bytes(data[..4].try_into().unwrap()).into()
}

// Export stored scene blocks by index. Loading the VM or executing a scene
// is unnecessary and the scene payload remains in its native representation.
fn scene_index(name: &str, file: Reader) -> Result<Provider> {
    use crysirror_siglus_vm::scene_pck::{CIndex, PackScnHeader};
    let prefix = table(&file, 0, 12)?;
    let skip = if prefix.starts_with(b"pack_scn") {
        8
    } else {
        0
    };
    let size = word(&prefix[skip..]) as usize;
    ensure!((92..=65536).contains(&size), "invalid scene header");
    let header = table(&file, 0, skip + size)?;
    let h = PackScnHeader::read(&header, 0, header.starts_with(b"pack_scn"))?;
    let count = usize::try_from(if h.scn_data_cnt > 0 {
        h.scn_data_cnt
    } else {
        h.scn_data_index_cnt
    })?;
    ensure!(count <= 100_000, "scene count limit");
    let list = table(&file, h.scn_data_index_list_ofs.try_into()?, count * 8)?;
    let base = u64::try_from(h.scn_data_list_ofs)?;
    let mut entries = Vec::new();
    for i in 0..count {
        let e = CIndex::read(&list, i * 8)?;
        if e.size == 0 {
            continue;
        }
        entries.push((
            format!("{i:05}.scn"),
            (base + u64::try_from(e.offset)?, e.size.try_into()?),
        ));
    }
    Members::ranges(name, file, entries)
}

struct NativeFile(Reader, u64);
impl crysirror_ai5win::formats::archive::Source for NativeFile {
    fn len(&self) -> u64 {
        self.1
    }
    fn read_at(&self, at: u64, buf: &mut [u8]) -> bool {
        read_exact_at(self.0.as_ref(), at, buf).is_ok()
    }
}
impl crysirror_rfvp_native::subsystem::resources::vfs::PackSource for NativeFile {
    fn len(&self) -> u64 {
        self.1
    }
    fn read_at(&self, at: u64, buf: &mut [u8]) -> Result<usize> {
        Ok(self.0.read_at(at, buf)?)
    }
}

// Each worker read has its own cursor, including simultaneous playback.
struct Cursor(Reader, u64);
impl Read for Cursor {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read_at(self.1, buf).map_err(io::Error::other)?;
        self.1 += n as u64;
        Ok(n)
    }
}
impl Seek for Cursor {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.1 = match from {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(n) => self.1.checked_add_signed(n),
            SeekFrom::End(n) => self
                .0
                .len()
                .map_err(io::Error::other)?
                .checked_add_signed(n),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.1)
    }
}
fn cmvs(path: &str, file: Reader) -> Result<Provider> {
    use crysirror_cmvs_native::format::cpz::ArchiveIndex;
    let index = ArchiveIndex::read(&mut Cursor(file.clone(), 0))?;
    let files = index
        .entries()
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let dir = sjis(&e.directory);
            let dir = dir.trim_matches(['/', '\\']);
            let name = sjis(&e.name);
            (
                if dir.is_empty() {
                    name
                } else {
                    format!("{dir}/{name}")
                },
                i,
            )
        })
        .collect::<Vec<_>>();
    Members::indexed(path, files, move |&i| {
        ensure!(
            index.entries()[i].size as usize <= MAX_DECODED_BYTES,
            "CPZ member exceeds byte limit"
        );
        Ok(memory(index.read_entry(&mut Cursor(file.clone(), 0), i)?))
    })
}

fn sdts(path: &str, file: Reader, cancel: &Cancellation) -> Result<Provider> {
    use crysirror_srpgstudio::archive::sdts;
    let mut r = Cursor(file.clone(), 0);
    let h = sdts::read_header(&mut r)?;
    ensure!(h.payload_end <= file.len()?, "SDTS stores outside file");
    let mut entries = Vec::new();
    for (i, pair) in h.groups.windows(2).enumerate() {
        cancel.check()?;
        if pair[0] == pair[1] {
            continue;
        }
        for (n, rec) in sdts::read_group(&mut r, pair[0], pair[1])?
            .records
            .into_iter()
            .enumerate()
        {
            entries.push((
                format!("group-{i:02}/{n}-{}.stored", rec.name),
                (rec.payload_offset, rec.payload_len),
            ));
        }
    }
    let mut at = *h.groups.last().context("no SDTS groups")?;
    while at < h.payload_end {
        cancel.check()?;
        let store = sdts::read_store(&mut r, at)?;
        ensure!(
            store.end > at && store.end <= h.payload_end,
            "invalid SDTS store"
        );
        for rec in store.records {
            let suffix = if matches!(rec.state, sdts::RecordState::Plain) {
                ""
            } else {
                ".stored"
            };
            entries.push((
                format!("store-{at}/{0}{suffix}", rec.name),
                (rec.offset, rec.len.into()),
            ));
        }
        at = store.end;
    }
    Members::ranges(path, file, entries)
}

// Keep raw tag payloads for types with their own Flash-specific framing.
// DefineBitsJPEG2 embeds a complete encoded picture after its character ID.
fn flash(name: &str, file: Reader, cancel: &Cancellation) -> Result<Provider> {
    use swf::extensions::ReadSwfExt;
    let header = table(&file, 0, 8)?;
    ensure!(
        word(&header[4..]) <= 128 << 20 && file.len()? <= 128 << 20,
        "SWF size limit"
    );
    let swf = swf::decompress_swf(Cursor(file, 0))?;
    let data = swf.data;
    let mut entries = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        cancel.check()?;
        let mut r = swf::read::Reader::new(&data[at..], header[3]);
        let (code, n) = r.read_tag_code_and_length()?;
        let start = data.len() - r.as_slice().len();
        ensure!(n <= data.len() - start, "truncated Flash tag");
        at = start + n;
        if code == 0 {
            break;
        }
        if n == 0 {
            continue;
        }
        let bytes = &data[start..at];
        let (skip, ext) = match code {
            21 if bytes.get(2..).is_some_and(|b| b.starts_with(b"\x89PNG")) => (2, "png"),
            21 if bytes.get(2..).is_some_and(|b| b.starts_with(b"\xff\xd8")) => (2, "jpg"),
            21 if bytes.get(2..).is_some_and(|b| b.starts_with(b"GIF8")) => (2, "gif"),
            87 if n >= 6 => (6, "bin"),
            12 => (0, "avm1"),
            82 => (0, "doabc"),
            14 | 19 => (0, "swfsound"),
            61 => (0, "swfvideo"),
            _ => (0, "tag"),
        };
        ensure!(entries.len() < 250_000, "SWF tag count limit");
        entries.push((
            format!("{start:08x}-{code}.{ext}"),
            ((start + skip) as u64, (n - skip) as u64),
        ));
    }
    Members::ranges(name, memory(data), entries)
}

pub(super) fn elf_picture(
    kind: crysirror_ai5win::formats::picture::Kind,
    bytes: &[u8],
    nanpa: bool,
) -> Result<crysirror_image::ImageSurface> {
    use crysirror_ai5win::formats::picture::{self, Pixels};
    let pic = if nanpa && matches!(kind, picture::Kind::Gp4) {
        picture::decode_nanpa_gp4(bytes).context("invalid NANPA2 GP4 sheet")?
    } else {
        picture::decode(kind, bytes, false).map_err(anyhow::Error::msg)?
    };
    let bytes = pic
        .w
        .checked_mul(pic.h)
        .and_then(|n| n.checked_mul(4))
        .context("picture size")?;
    ensure!(bytes <= MAX_DECODED_BYTES, "picture exceeds byte limit");
    let mut rgba = Vec::with_capacity(bytes);
    match pic.pixels {
        Pixels::Indexed(indices, palette) => {
            for i in indices {
                rgba.extend(palette[usize::from(i)]);
                rgba.push(255);
            }
        }
        Pixels::Direct(colors) => {
            for argb in colors {
                let [a, r, g, b] = argb.to_be_bytes();
                rgba.extend([r, g, b, if pic.alpha { a } else { 255 }]);
            }
        }
    }
    ensure!(rgba.len() == bytes, "incorrect picture length");
    Ok(crysirror_image::ImageSurface {
        width: pic.w.try_into()?,
        height: pic.h.try_into()?,
        rgba,
    })
}

// The Windows KID VM reads the LNK members directly, with LND only for
// entries marked packed. Use that same interpretation for standalone banks.
pub(super) fn kid(path: &str, file: Reader) -> Result<Provider> {
    use crysirror_kid::{bytes::MAX_UNPACKED, lnd, lnk};
    let len = file.len()?;
    let size = lnk::index_len(&table(&file, 0, lnk::HEADER)?)?;
    ensure!(
        size <= 32_000_000 + lnk::HEADER && size as u64 <= len,
        "invalid KID index size"
    );
    let index = lnk::index(&table(&file, 0, size)?, len)?;
    let entries = index.into_iter().map(|e| (e.name.clone(), e));
    Members::indexed(path, entries, move |entry| {
        let reader = subrange(file.clone(), entry.offset as u64, entry.size as u64)?;
        if !entry.packed {
            return Ok(reader);
        }
        let bytes = crysirror_resource::read_all(reader.as_ref(), MAX_UNPACKED as u64)?;
        Ok(memory(lnd::unpack_file(&bytes)?))
    })
}

// KCAP has two different table layouts. Use the same selection and entry
// unpacking as the Leaf VM, including the fill byte for older archives.
fn leaf(path: &str, file: Reader) -> Result<Option<Provider>> {
    use crysirror_leaf::archive;
    let len = file.len()?;
    let head = table(&file, 0, len.min(archive::HEAD as u64) as usize)?;
    let Some((kind, count, start)) = archive::head(&head)? else {
        return Ok(None);
    };
    let size = count
        .checked_mul(kind.entry_size())
        .context("Leaf table size")?;
    ensure!((start + size) as u64 <= len, "truncated Leaf table");
    let index = kind.entries(&table(&file, start as u64, size)?)?;
    let entries = index.into_iter().map(|e| (e.name.clone(), e));
    Ok(Some(Members::indexed(path, entries, move |entry| {
        let reader = subrange(file.clone(), entry.offset, entry.size as u64)?;
        if !entry.packed {
            return Ok(reader);
        }
        let bytes = crysirror_resource::read_all(
            reader.as_ref(),
            crysirror_leaf::bytes::MAX_UNPACKED as u64,
        )?;
        Ok(memory(entry.unpack(bytes)?))
    })?))
}
