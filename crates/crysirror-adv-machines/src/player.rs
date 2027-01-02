// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::scene::{Layers, Scene};
#[path = "age_save_player.rs"]
mod age_save_player;
#[path = "age_present.rs"]
mod composite;
#[path = "age_d2d_player.rs"]
mod drawings;
#[path = "age_live_player.rs"]
mod live;
#[path = "age_movie.rs"]
mod movies;
#[path = "pj_playback_host.rs"]
mod pj_playback_host;
use anyhow::bail;
use crysirror_core::image_processing::{ImageInput, ImageJob, ImageProcessState};
use crysirror_core::service::{
    FontCatalogFace, FontHandle, FontJob, FontLibrary, FontLoadSource, FontLoadSpec, FontLoadState,
    MemoryAssetReader, PcmAudio, ResidentAudioJob, ResidentAudioState,
};
use crysirror_core::{
    Error,
    service::{
        AudioAsset, AudioParameters, AudioRequest, HostServices, InputFrame, PcmBus,
        PreparedAudioChannels,
    },
    vm::{VmAdapter, VmYield},
};
use crysirror_tasks::{Task, TaskPool};
pub(crate) use movies::{MovieProperty, MovieSpec};
use serde_json::json;
use std::collections::BTreeMap;

enum MusicSeek {
    Blocks(u32),
    Ticket(u64),
}

// AGE 2.90 447159 and 447227 divide a two-second DirectSound
// ring into four blocks. Compute the equivalent decoded-source cursor.
fn music_cursor(position: u64, rate: u32, blocks: u32, frames: Option<u64>, looping: bool) -> u64 {
    let next = position.saturating_add(u64::from(blocks) * u64::from(rate) / 2);
    match frames {
        Some(n) if n > 0 && looping => next % n,
        Some(n) => next.min(n),
        None => next,
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct State {
    #[serde(default)]
    pub neko: neko::ContextState,
    #[serde(default)]
    pub age: age::Display,
    #[serde(default)]
    pub pj: pajamas::Settings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pj_checkpoint: Option<Box<pajamas::Checkpoint>>,
    pub pc: u32,
    pub module: u32,
    pub returns: Vec<u32>,
    pub switch: BTreeMap<i32, i32>,
    pub ints: BTreeMap<u32, i32>,
    pub floats: BTreeMap<u32, u32>,
    pub strings: BTreeMap<u32, String>,
    pub frames: Vec<age::Frame>,
    pub scene: Scene,
    pub menu: crate::hotspot::Menu,
    pub chapter: String,
    pub append: bool,
    pub size: i32,
    pub color: Option<[u8; 4]>,
    pub spacing: i32,
    pub lines: u64,
    pub ops: u64,
    pub halted: bool,
}
impl State {
    pub fn call(&mut self, dest: u32) -> Result<()> {
        ensure!(self.returns.len() < 256, "return stack overflow");
        self.returns.push(self.pc);
        self.pc = dest;
        Ok(())
    }
    pub fn put(&mut self, id: u32, value: i32) -> Result<()> {
        ensure!(
            self.ints.len() < 262144 || self.ints.contains_key(&id),
            "variable budget"
        );
        self.ints.insert(id, value);
        Ok(())
    }
    pub fn choice(&mut self, text: String, target: u32) -> Result<()> {
        ensure!(self.scene.choices.len() < 12, "choice capacity exceeded");
        self.scene.choices.push((text, target));
        Ok(())
    }
}
pub(crate) enum Output {
    PjCapture(pajamas::capture::Request),
    GraphicText(pajamas::graphic::text::Run),
    Continue,
    Frame,
    Font(u32, age::FontQuery),
    ReloadLegacySounds,
    ResetSfx(u32),
    ResetVoices,
    StartSfx(u32, bool),
    Playing(u32, u32),
    VoicePan(u32, i32),
    VoicePlaying(u32),
    Restart,
    NekoText(i32),
    NekoCg(String, Option<String>),
    NekoParticles(i32, Vec<String>),
    NekoMovie(i32, String),
    NekoChapter([String; 3]),
    NekoPanel([String; 3]),
    AgeLock(u32, bool),
    AgeScreen(bool),
    AgeResize([i32; 2]),
    AgeBackground,
    RotateAge(age::old_ops::Rotation),
    AgeKeepAlpha(u32, [i32; 5]),
    ToggleMoviePause(u32),
    NekoChoice(String),
    NekoSlash(String, String),
    AgeEdit(age::edit::Dialog),
    PjSlot(pajamas::slots::Request),
    AgeModule(u32),
    NekoReturn(bool),
    NekoCredits,
    AgeDigits(Vec<agf::Copy>),
    AgeResident(u32),
    AgeMask(u32, agf::Copy),
    WarpPointer([i32; 2]),
    AgeSampleTime,
    AgeSave(age::save::Request),
    AgeText(u32, age::objects::SurfaceText),
    AgeTextureMemory([u32; 3]),
    PjVoicePlaying(bool),
    PjVoicePause(bool),
    PjStopSelected(Vec<u32>, u32),
    Audio(u32, String, bool),
    PjMusic(u32, String, bool, u32),
    PjMusicPause(bool),
    NekoMusicPause(bool),
    Pan(u32, String, bool, i32),
    Wipe(String, u32),
    MaskTransition(String, u32),
    Transition(i32, u32),
    Picture(i32, String),
    ButtonImages(i32, String, [i32; 2]),
    WaitMark(usize, String, [i32; 2], Option<crate::pj_mark::Atlas>),
    GraphicTransfer(String, pajamas::graphic::Transfer),
    GraphicObject(i32, String),
    GraphicStamp(i32, String, i32, i32),
    GraphicWrite(i32, i32),
    ThumbRead(i32, i32, bool),
    ThumbWrite(i32, i32),
    ObjectCopy(i32, i32),
    Movie(String, bool),
    Music(bool),
    AdvanceMusic(u32),
    MixerChanged(usize),
    MusicFade(u32, u32, bool),
    ChannelFade(u32, age::music::channels::Command),
    SurfaceMovie(MovieSpec),
    MovieQuery(u32, u32, MovieProperty),
    MovieControl(u32, i32, bool),
    Mirror(u32, bool, bool),
    Mosaic([i32; 11]),
    Filter(age::filter::Filter),
    FieldRegister(String, [i32; 13]),
    PjWindow(pajamas::PjWindow),
    Foreground(bool),
    Fullscreen(Option<bool>),
    StopMovie,
    Sand([i32; 4]),
    Switch,
    EnterScript,
    Surface(u32, u32),
    Fill(u32, [i32; 5]),
    Autorun,
    Windowed(u32),
    Preload(u32, u32),
    LoadMesh,
    AgeLive(age::live::Load),
    Present,
    PresentRange(i32, i32),
    ClearTarget,
    Unload(u32),
    Size(u32, [u32; 3]),
    TextureSize(u32, [u32; 2]),
    FreeSurfaces(u32, u32),
    PrepareTransition(u32),
    Flip(u32, bool),
    Fade(age::screen::Fade, bool),
    Reveal(age::screen::Pattern),
    Blit(agf::Copy),
    Profile(u32, bool, bool),
    Sound(u32, String, bool, i32, i32, i32),
    Stop(u32, u32),
    StopGroup(u32, u32),
    PjGain(usize),
    StopEffects(u32),
    Mix(u32, bool, i32, u32),
}
enum Program {
    Pajamas(pajamas::Script),
    Neko(neko::Script),
    Age(Arc<age::Script>),
}
impl Program {
    fn start(&self) -> u32 {
        match self {
            Self::Pajamas(_) => 32,
            Self::Neko(p) => p.first,
            Self::Age(_) => 0,
        }
    }
    fn step(&self, s: &mut State) -> Result<Output> {
        match self {
            Self::Pajamas(p) => p.step(s),
            Self::Neko(p) => p.step(s),
            Self::Age(p) => p.step(s),
        }
    }
}
#[derive(Serialize, Deserialize, Default)]
struct Profile {
    #[serde(default)]
    screen_mode: Option<bool>,
    #[serde(default)]
    window_size: Option<[u32; 2]>,
    #[serde(default)]
    pub(crate) opened: std::collections::BTreeSet<u32>,
    #[serde(default)]
    play_seconds: u32,
    #[serde(skip)]
    extend: Option<Arc<[u8]>>,
    #[serde(default)]
    read: age::ReadDb,
    #[serde(skip)]
    last_settings: (Option<u8>, Option<u32>),
    ints: BTreeMap<u32, i32>,
    strings: BTreeMap<u32, String>,
}
struct ExtendedFace {
    library: Arc<dyn FontLibrary>,
    job: Option<FontJob>,
    published: Option<(FontHandle, String)>,
}
impl ExtendedFace {
    fn begin(library: Arc<dyn FontLibrary>, bytes: Arc<[u8]>) -> Result<Self> {
        let job = library.begin(FontLoadSpec {
            name: "AGE Extend".into(),
            source: FontLoadSource::Bytes(bytes),
            face_index: 0,
        })?;
        Ok(Self {
            library,
            job: Some(job),
            published: None,
        })
    }
    fn ready(&mut self, scene: &mut Scene) -> Result<bool> {
        if let Some(job) = self.job {
            match self.library.status(job)? {
                FontLoadState::Pending => return Ok(false),
                FontLoadState::Ready(info) => self.published = Some((info.handle, info.alias)),
                FontLoadState::Failed(e) => bail!("AGE Extend: {e}"),
            }
            self.library.release_job(job)?;
            self.job = None;
        }
        if scene.extended_face.is_none() {
            scene.extended_face = self.published.as_ref().map(|(_, alias)| alias.clone());
        }
        Ok(true)
    }
}
impl Drop for ExtendedFace {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            let _ = self.library.release_job(job);
        }
        if let Some((handle, _)) = self.published.take() {
            let _ = self.library.release_font(handle);
        }
    }
}
fn profile_path() -> crysirror_core::Result<VfsPath> {
    VfsPath::new(Mount::Save, "age-profile.json")
}
fn retain_age_range(layers: &mut Layers, first: i32, count: i32) {
    let end = i64::from(first) + i64::from(count);
    layers.retain(|_, layer| {
        let order = &layer["order"];
        let handle = order[0].as_i64().unwrap_or_default();
        // Weather is emitted before crossing its threshold, including
        // the terminal visit at first + count.
        if matches!(order[1].as_i64(), Some(-5..=-2)) && !drawings::is_layer(layer) {
            handle <= end
        } else {
            handle >= i64::from(first) && handle < end
        }
    });
}
enum GraphicTarget {
    Capture(Box<pajamas::capture::Pending>),
    Text(pajamas::graphic::text::Run),
    Transfer(pajamas::graphic::Transfer),
    Thumb(i32),
    Object(i32, String),
    ObjectAnim(i32, Option<String>),
    Stamp(i32, [i32; 2]),
}
enum Loaded {
    PjSlot(pajamas::slots::Completed),
    TextCells(Vec<age::filter::Write>),
    NekoChapter([String; 3], [[i32; 2]; 3]),
    NekoPanel([String; 3], [[i32; 2]; 3]),
    NekoChoice(String, [i32; 2], Vec<String>),
    NekoReturn(Vec<String>, Vec<[i32; 2]>, Option<String>, bool),
    NekoTitlePage(Vec<String>, Vec<[i32; 2]>, [u8; 11]),
    NekoCredits(Vec<String>),
    AgeSave(age::save::Completed),
    AgeCursor(u32, Vec<u8>),
    AgeBackground(u32, agf::Bitmap),
    WaitMark(usize, crate::pj_mark::Mark),
    SizedMark(usize, crate::pj_mark::Mark),
    MarkDefinition(usize, Vec<u8>),
    ButtonImages(i32, crate::pj_buttons::Images),
    Cursor(serde_json::Value),
    NoDiscTrack,
    Music(age::music::range::Track),
    Movie(movies::Opened),
    Slot(u32, u32, Arc<age::Script>),
    Mesh(u32, age::weather::Mesh),
    Live(age::live::Load, Result<live::Asset>),
    Sound(u32, String, Arc<[u8]>),
    Surface(u32, agf::Bitmap, Option<agf::Plane>),
    Raster(u32, agf::Bitmap),
    Filtered(Option<age::filter::Write>),
    Profile(Profile),
    Thumbnail(i32, Option<agf::Bitmap>),
    ThumbCopy(i32, agf::Bitmap),
    ThumbWritten(bool),
    GraphicWritten,
}
pub(crate) struct Player {
    cursor: bool,
    cursor_defined: bool,
    age_custom: Option<u32>,
    age_background: age::border::Background,
    screenshots: age::input::Screenshots,
    edit: Option<age::edit::Dialog>,
    age_visible: Option<bool>,
    kind: Engine,
    id: ClientId,
    config: Config,
    loading: Option<Task<Program>>,
    pending: Option<Task<Loaded>>,
    thumb_job: Option<(GraphicTarget, ImageJob)>,
    target_job: Option<(u32, ImageJob)>,
    pass: Option<composite::Pass>,
    captures: composite::Cache,
    mask_movie: Option<composite::MaskMovie>,
    thumb_leases: BTreeMap<i32, (String, Arc<[u8]>)>,
    profile: Option<Profile>,
    fonts: Option<Vec<FontCatalogFace>>,
    extend: Option<ExtendedFace>,
    samples: BTreeMap<u32, PcmAudio>,
    muted_samples: u64,
    source_master: [u32; age::music::channels::COUNT],
    fades: [age::music::channels::Channel; age::music::channels::COUNT],
    preparing: Option<(u32, ResidentAudioJob)>,
    stop_samples: Vec<u32>,
    flush: bool,
    surfaces: BTreeMap<u32, (String, [u32; 2])>,
    bitmaps: BTreeMap<u32, agf::Bitmap>,
    slots: BTreeMap<u32, (u32, Arc<age::Script>)>,
    retire: Vec<String>,
    mark_lease: Option<(String, Arc<[u8]>)>,
    mark_job: Option<crate::pj_mark::BlitJob>,
    sizing: Option<(i32, Task<([i32; 2], Option<crate::pj_buttons::Atlas>)>)>,
    catalog: Arc<std::sync::OnceLock<age::Catalog>>,
    age_masks: Arc<agf::Masks>,
    weather: Arc<std::sync::OnceLock<Option<i32>>>,
    pool: Option<TaskPool>,
    program: Option<Program>,
    state: State,
    fresh: bool,
    clock: Option<u64>,
    down: u64,
    audio: PreparedAudioChannels,
    shown: Layers,
    transition: Option<age::screen::Transition>,
    reveal: Option<(age::screen::Reveal, Option<ImageJob>)>,
    reveal_path: Option<String>,
    movie: Option<String>,
    bgm: Option<((u32, bool), bool, f32)>,
    music_seek: Option<MusicSeek>,
    // Only SYS4422/4433 expose retained music and voice buffers to dsPlay.
    ds: DirectSoundBuffers,
    pj_movies: pj_playback_host::Movies,
    drawings: drawings::Renderer,
    live: live::Runtime,
    movies: BTreeMap<u32, movies::Playback>,
    remove_media: Vec<u32>,
}

#[derive(Default)]
struct DirectSoundBuffers {
    music: Option<(crysirror_core::service::EncodedAudio, f32)>,
    voice_gain: Option<f32>,
}
impl DirectSoundBuffers {
    // Play from frame zero. Keep the live BGM selector and its loop policy
    // separate from the playback mode supplied by the script's b5/ba.
    fn restart(
        &self,
        channel: u32,
        looping: bool,
        voice: Option<&PcmAudio>,
        initial_gain: f32,
    ) -> Option<AudioRequest> {
        match channel {
            11 => {
                let (source, gain) = self.music.as_ref()?;
                Some(AudioRequest::Play {
                    channel,
                    source: source.clone(),
                    intro: None,
                    parameters: AudioParameters {
                        bus: PcmBus::Music,
                        gain: *gain,
                        start_frame: Some(0),
                        looping,
                        ..Default::default()
                    },
                })
            }
            12 => Some(AudioRequest::PlayPcm {
                channel,
                source: voice?.clone(),
                parameters: AudioParameters {
                    bus: PcmBus::Voice,
                    gain: self.voice_gain.unwrap_or(initial_gain),
                    looping,
                    ..Default::default()
                },
            }),
            _ => None,
        }
    }
}
impl Player {
    pub fn new(kind: Engine, id: ClientId, config: Config) -> Self {
        Self {
            cursor: false,
            cursor_defined: false,
            age_custom: None,
            age_background: Default::default(),
            screenshots: Default::default(),
            edit: None,
            age_visible: None,
            kind,
            id,
            config,
            loading: None,
            pending: None,
            thumb_job: None,
            target_job: None,
            pass: None,
            captures: Default::default(),
            mask_movie: None,
            thumb_leases: BTreeMap::new(),
            profile: None,
            fonts: None,
            extend: None,
            samples: BTreeMap::new(),
            muted_samples: 0,
            source_master: [10000; age::music::channels::COUNT],
            fades: [Default::default(); age::music::channels::COUNT],
            preparing: None,
            stop_samples: Vec::new(),
            flush: false,
            surfaces: BTreeMap::new(),
            slots: BTreeMap::new(),
            bitmaps: BTreeMap::new(),
            retire: Vec::new(),
            mark_lease: None,
            mark_job: None,
            sizing: None,
            catalog: Arc::default(),
            age_masks: Arc::default(),
            weather: Arc::default(),
            pool: None,
            program: None,
            state: State::default(),
            fresh: true,
            clock: None,
            down: 0,
            audio: PreparedAudioChannels::new(id),
            shown: Layers::new(),
            transition: None,
            reveal: None,
            reveal_path: None,
            movie: None,
            bgm: None,
            music_seek: None,
            ds: DirectSoundBuffers::default(),
            pj_movies: Default::default(),
            drawings: Default::default(),
            live: Default::default(),
            movies: Default::default(),
            remove_media: Vec::new(),
        }
    }
    fn decode_graphic(
        &mut self,
        h: &mut dyn HostServices,
        path: String,
        target: GraphicTarget,
    ) -> Result<()> {
        let size = h.image_size(self.id, &path)?;
        let input = ImageInput::Asset {
            path,
            size,
            fingerprint: None,
        };
        let job = h
            .image_metadata(self.id)?
            .begin_process(input, Arc::from(&b"[]"[..]))?;
        self.thumb_job = Some((target, job));
        Ok(())
    }
    fn prepare_live(&mut self, h: &mut dyn HostServices, load: age::live::Load) -> Result<()> {
        let catalog = self.catalog.clone();
        let fs = h.storage(self.id)?;
        self.pending = Some(self.pool.as_ref().context("missing model worker")?.spawn(
            move |_| {
                let cat = catalog.get().context("missing model catalog")?;
                Ok(Loaded::Live(load, live::load(cat, &*fs, load)))
            },
        )?);
        Ok(())
    }
    fn ready(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        if let Some(job) = &mut self.mark_job {
            let Some((id, mark)) = job.poll(h, self.id)? else {
                return Ok(false);
            };
            self.mark_job = None;
            self.state.pj.marks[id] = Some(mark);
            self.state.scene.dirty = true;
        }
        if self.kind == Engine::Neko {
            self.state
                .neko
                .poll_movies(h, self.id, &mut self.state.scene)?;
        }
        if self.kind == Engine::Neko && !self.state.neko.fx.poll(h, self.id, &mut self.retire)? {
            return Ok(false);
        }
        for id in self.remove_media.drain(..) {
            h.media_request(
                self.id,
                crysirror_core::service::MediaRequest::Remove { id },
            )?;
        }
        for channel in self.stop_samples.drain(..) {
            self.audio.stop(h, channel, 0.)?;
        }
        for path in self.retire.drain(..) {
            h.release_image_resource(self.id, &path)
                .with_context(|| format!("retiring image {path}"))?;
        }
        if let Some((slot, job)) = &mut self.target_job {
            match job.poll()? {
                ImageProcessState::Pending => return Ok(false),
                ImageProcessState::Failed(reason) => {
                    bail!("render to AGE surface {slot}: {reason}")
                }
                ImageProcessState::Ready(img) => {
                    let slot = *slot;
                    self.target_job = None;
                    self.replace_pixels(
                        h,
                        slot,
                        agf::Bitmap {
                            size: img.size(),
                            rgba: img.rgba(),
                        },
                    )?;
                }
            }
        }
        if let Some((target, job)) = &mut self.thumb_job {
            match job.poll()? {
                ImageProcessState::Pending => return Ok(false),
                ImageProcessState::Failed(reason) => bail!("graphic object decode: {reason}"),
                ImageProcessState::Ready(src) => {
                    let slot = match target {
                        GraphicTarget::Capture(req) => {
                            if req.preparing() {
                                req.accept(src);
                                *job = req.next(h, self.id, &mut self.retire)?;
                                return Ok(false);
                            }
                            req.request.finish(
                                &mut self.state,
                                agf::Bitmap {
                                    size: src.size(),
                                    rgba: src.rgba(),
                                },
                            )?;
                            self.thumb_job = None;
                            return Ok(true);
                        }
                        GraphicTarget::Text(run) => {
                            run.paint(
                                &mut self.state.pj.graphic,
                                &agf::Bitmap {
                                    size: src.size(),
                                    rgba: src.rgba(),
                                },
                            )?;
                            self.thumb_job = None;
                            return Ok(true);
                        }
                        GraphicTarget::Transfer(op) => {
                            op.finish(
                                &mut self.state,
                                agf::Bitmap {
                                    size: src.size(),
                                    rgba: src.rgba(),
                                },
                            )?;
                            self.thumb_job = None;
                            return Ok(true);
                        }
                        GraphicTarget::Thumb(slot) => *slot,
                        GraphicTarget::ObjectAnim(slot, name) => {
                            self.state.pj.accept_object_image(
                                *slot,
                                name.take(),
                                agf::Bitmap {
                                    size: src.size(),
                                    rgba: src.rgba(),
                                },
                            )?;
                            self.thumb_job = None;
                            return Ok(true);
                        }
                        GraphicTarget::Object(handle, path) => {
                            let image = agf::Bitmap {
                                size: src.size(),
                                rgba: src.rgba(),
                            };
                            self.state.pj.graphic.load(*handle, image)?;
                            self.state.pj.objects.insert(*handle, std::mem::take(path));
                            self.state.put(0x40000000, *handle)?;
                            self.thumb_job = None;
                            return Ok(true);
                        }
                        GraphicTarget::Stamp(handle, at) => {
                            let image = agf::Bitmap {
                                size: src.size(),
                                rgba: src.rgba(),
                            };
                            self.state.pj.graphic.stamp(*handle, &image, *at)?;
                            self.thumb_job = None;
                            return Ok(true);
                        }
                    };
                    let image = self
                        .state
                        .pj
                        .thumbnails
                        .0
                        .get(&slot)
                        .context("lost thumbnail layer")?
                        .clone();
                    self.pending = Some(
                        self.pool
                            .as_ref()
                            .context("missing thumbnail worker")?
                            .spawn(move |_| {
                                let src = agf::Bitmap {
                                    size: src.size(),
                                    rgba: src.rgba(),
                                };
                                Ok(Loaded::ThumbCopy(slot, pj_thumb::copy(image, &src)?))
                            })?,
                    );
                    self.thumb_job = None;
                    return Ok(false);
                }
            }
        }
        if let Some(t) = &mut self.pending {
            let Some(item) = t.poll_owner()? else {
                return Ok(false);
            };
            match item {
                Loaded::MarkDefinition(id, data) => {
                    let Output::WaitMark(id, name, origin, atlas) =
                        crate::pj_mark::definition(id, &data)?
                    else {
                        bail!("invalid click definition")
                    };
                    ensure!(
                        !name.to_ascii_lowercase().ends_with(".def"),
                        "nested PJADV click definition"
                    );
                    self.load_mark(h, id, name, origin, atlas)?;
                    return Ok(false);
                }
                Loaded::WaitMark(id, mut mark) => {
                    for (path, _) in mark.images() {
                        *path = self.resource(h, path, &["graph", ""])?;
                    }
                    let fs = h.storage(self.id)?;
                    self.pending = Some(
                        self.pool
                            .as_ref()
                            .context("missing indicator worker")?
                            .spawn(move |_| {
                                for (path, size) in mark.images() {
                                    *size = neko::size(&*fs, path)?;
                                }
                                ensure!(mark.valid(), "invalid ANM1 wait frames");
                                Ok(Loaded::SizedMark(id, mark))
                            })?,
                    );
                    return Ok(false);
                }
                Loaded::SizedMark(id, mark) => {
                    if mark.needs_blits() {
                        self.pending = None;
                        self.mark_job = Some(crate::pj_mark::BlitJob::new(id, mark, h, self.id)?);
                        return Ok(false);
                    }
                    self.state.pj.marks[id] = Some(mark);
                    self.state.scene.dirty = true;
                }
                Loaded::ButtonImages(slot, mut images) => {
                    for visual in &mut images.states {
                        if let Some(asset) = &mut visual.image {
                            *asset = self.resource(h, asset, &["graph", ""])?;
                        }
                    }
                    if self.state.pj.menus.animated(slot) {
                        self.state
                            .pj
                            .menus
                            .publish_images(&mut self.state.scene, slot, images)?;
                    } else {
                        let g = &mut self.state.pj.groups;
                        g.publish_images(slot, images)?;
                        g.initial_image(&mut self.state.scene, slot);
                    }
                }
                Loaded::Cursor(definition) => {
                    h.submit_engine(
                        self.id,
                        1,
                        &serde_json::to_vec(&json!({"ui":[definition]}))?,
                    )?;
                    self.cursor_defined = true;
                }
                Loaded::Movie(opened) => self.start_surface_movie(h, opened)?,
                Loaded::NoDiscTrack => self.state.age.music.active = None,
                Loaded::Music(track) => {
                    self.fades[11] = Default::default();
                    self.source_master[11] = self.state.age.read.mixer.master();
                    let music = &self.state.age.music;
                    let gain = self.state.age.read.mixer.bgm_gain(music);
                    let stream = music.active.context("music cleared during preparation")?;
                    if self.fixed_sound_buffers() && self.state.age.read.mixer.direct_sound_music()
                    {
                        self.ds.music = Some((track.source.clone(), gain));
                    }
                    self.audio.begin(
                        h,
                        AudioRequest::Play {
                            channel: 11,
                            source: track.source,
                            intro: track.intro,
                            parameters: AudioParameters {
                                gain,
                                paused: music.fx.will_apply(11),
                                start_frame: Some(track.start_frame),
                                loop_start: track.loop_start,
                                loop_end: track.loop_end,
                                looping: stream.1,
                                bus: PcmBus::Music,
                                ..Default::default()
                            },
                        },
                    )?;
                    self.state.age.music.fx.loaded(11);
                    self.bgm = Some((stream, false, gain));
                }
                Loaded::Live(load, asset) => {
                    self.state.age.live.texture_result(load, asset.is_ok());
                    match (load, asset) {
                        (_, Ok(asset)) => self.live.apply(
                            h,
                            self.id,
                            &self.state.age.live,
                            asset,
                            &mut self.retire,
                        )?,
                        (age::live::Load::Model { slot, .. }, Err(e)) => {
                            self.state.age.live.slots.remove(&slot);
                            self.live.sync(&self.state.age.live, &mut self.retire);
                            return Err(e);
                        }
                        (
                            age::live::Load::Texture {
                                file,
                                cubism3: true,
                                ..
                            },
                            Err(e),
                        ) => {
                            // SYS4485 op_345 reports a failed PNG and continues.
                            eprintln!("AGE: Live2D texture {file} failed: {e:#}");
                        }
                        (_, Err(e)) => return Err(e),
                    }
                }
                Loaded::Mesh(file, mesh) => self.state.age.weather.cache(file, mesh)?,
                Loaded::PjSlot(done) => {
                    let Some(Program::Pajamas(script)) = &self.program else {
                        bail!("save result without PJADV program")
                    };
                    if done.apply(script, &mut self.state)? {
                        self.retire.extend(
                            std::mem::take(&mut self.thumb_leases)
                                .into_values()
                                .map(|(p, _)| p),
                        );
                        self.audio.shutdown(h)?;
                        for (ch, (name, pan)) in self.state.pj.loops.clone() {
                            self.start_sound(
                                h,
                                Output::Pan(ch, name, true, (pan * 20000. - 10000.).round() as i32),
                            )?;
                        }
                        self.state.scene.dirty = true;
                    }
                }
                Loaded::TextCells(writes) => {
                    for w in writes {
                        self.replace_pixels(h, w.slot, w.image)?;
                    }
                }
                Loaded::Filtered(result) => {
                    if let Some(write) = result {
                        if write.release_scratch {
                            self.free_surfaces(h, 32, 32)?;
                        }
                        self.replace_pixels(h, write.slot, write.image)?;
                    } else {
                        eprintln!("AGE: surface filter refused invalid operands");
                    }
                }
                Loaded::Raster(slot, image) => {
                    self.state.age.rasters.insert(slot, image);
                }
                Loaded::Slot(slot, module, script) => {
                    self.state.age.register_script(slot, module);
                    self.slots.insert(slot, (module, script));
                }
                Loaded::Surface(slot, image, plane) => {
                    if let Some(plane) = plane {
                        self.state.age.install_plane(slot, plane);
                    }
                    self.publish_surface(h, slot, image)?;
                }
                Loaded::AgeBackground(file, image) => {
                    self.publish_age_background(h, file, image)?
                }
                Loaded::AgeCursor(id, commands) => {
                    h.submit_engine(self.id, 1, &commands)?;
                    self.age_custom = Some(id);
                }
                Loaded::AgeSave(done) => self.age_save_complete(h, done)?,
                Loaded::NekoChapter(paths, sizes) => {
                    self.state.neko.chapter.bind(paths, sizes)?;
                    self.state.scene.dirty = true;
                }
                Loaded::NekoPanel(paths, sizes) => {
                    self.state.neko.panel.bind(paths, sizes)?;
                    self.state.scene.dirty = true;
                }
                Loaded::NekoChoice(path, size, mut files) => {
                    self.state
                        .neko
                        .bind_choice(path, size, self.config.canvas)?;
                    if !files.is_empty() {
                        ensure!(files.len() == 3, "invalid selection decoration list");
                        for f in &mut files {
                            *f = self.resource(h, f, &[""])?;
                        }
                        let fs = h.storage(self.id)?;
                        let mut sizes = [[0; 2]; 3];
                        for (source, size) in files.iter_mut().zip(&mut sizes) {
                            *size = neko::size(&*fs, source)?;
                            *source = neko::ContextState::flow_image(&*fs, std::mem::take(source))?;
                        }
                        self.state.neko.bind_choice_frame(files, sizes)?;
                    }
                }
                Loaded::NekoTitlePage(files, sizes, occupied) => {
                    self.state.neko.bind_title_page(files, sizes, occupied)?;
                    self.state.scene.dirty = true;
                }
                Loaded::NekoReturn(files, sizes, music, history) => {
                    self.state.neko.bind_return(files, sizes, history)?;
                    if let Some(path) = music {
                        self.start_sound(h, Output::Audio(0, path, true))?;
                    }
                    self.state.scene.dirty = true;
                }
                Loaded::NekoCredits(mut files) => {
                    ensure!(files.len() >= 4, "incomplete Neko credit assets");
                    for f in &mut files {
                        *f = self.resource(h, f, &[""])?;
                    }
                    let fs = h.storage(self.id)?;
                    let sizes = [neko::size(&*fs, &files[2])?, neko::size(&*fs, &files[3])?];
                    for file in &mut files {
                        *file = neko::ContextState::flow_image(&*fs, std::mem::take(file))?;
                    }
                    self.state.neko.bind_credits(files, sizes)?;
                }
                Loaded::Profile(mut profile) => {
                    if let Some(bytes) = profile.extend.take() {
                        self.extend = Some(ExtendedFace::begin(h.font_library(self.id)?, bytes)?);
                        self.fonts = None;
                    }
                    if self.state.ops == 0 {
                        self.restore_age_screen(h, profile.screen_mode)?;
                        if let Some(size) = profile.window_size
                            && !profile
                                .screen_mode
                                .or(h.window_fullscreen(self.id)?)
                                .unwrap_or(false)
                            && let (Some(geometry), Some(display)) =
                                (h.window_geometry(self.id)?, h.display_info())
                            && let Some(plan) = age::resize::restore(size, geometry, display)?
                        {
                            h.submit_engine(self.id, 1, &plan.commands()?)?;
                        }
                        self.state.scene.glyph_ms = profile.read.message_speed();
                    }
                    profile.last_settings = profile.read.settings();
                    self.state.age.read = std::mem::take(&mut profile.read);
                    self.profile = Some(profile);
                }
                Loaded::Thumbnail(slot, image) => {
                    let handle = if let Some(image) = image {
                        let size = image.size;
                        self.state.pj.thumbnails.set(slot, image)?;
                        self.state.pj.planes.forget(slot);
                        self.state.scene.remove(slot);
                        self.state.scene.set_sprite(slot, 0, 0);
                        self.state.scene.sprites.get_mut(&slot).unwrap().size =
                            Some(size.map(|n| n as i32));
                        slot
                    } else {
                        0
                    };
                    self.state.put(0x40000000, handle)?;
                }
                Loaded::ThumbCopy(slot, image) => {
                    self.state.pj.thumbnails.set(slot, image)?;
                    self.state.scene.dirty = true;
                }
                Loaded::GraphicWritten => {}
                Loaded::ThumbWritten(ok) => self.state.put(0x40000000, i32::from(ok))?,
                Loaded::Sound(channel, name, bytes) => {
                    let job = h.begin_resident_audio(
                        self.id,
                        Arc::new(MemoryAssetReader(bytes)),
                        &name,
                        Some(8 * 1024 * 1024),
                    )?;
                    self.preparing = Some((channel, job));
                }
            }
            self.pending = None;
            self.clock = None;
        }
        if self.kind == Engine::Age {
            if !self.sync_age_background(h)? {
                return Ok(false);
            }
            let cursor = self.state.age.cursor;
            if self.age_custom != cursor.custom {
                if let Some(id) = cursor.custom {
                    if self.catalog.get().is_some() {
                        let fs = h.storage(self.id)?;
                        let cat = self.catalog.clone();
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .context("missing AGE cursor worker")?
                                .spawn(move |_| {
                                    let bytes = cat
                                        .get()
                                        .context("missing AGE cursor catalog")?
                                        .read_member(&*fs, id)?;
                                    Ok(Loaded::AgeCursor(id, age::cursor::selection(Some(&bytes))?))
                                })?,
                        );
                        return Ok(false);
                    }
                    ensure!(self.program.is_none(), "AGE cursor requires catalog");
                } else {
                    h.submit_engine(self.id, 1, &age::cursor::selection(None)?)?;
                    self.age_custom = None;
                }
            }
            let visible = cursor.visible(
                h.window_fullscreen(self.id)?.unwrap_or(false),
                self.state.age.saves.waiting(),
            );
            if self.age_visible != Some(visible) {
                h.submit_engine(
                    self.id,
                    1,
                    &serde_json::to_vec(
                        &json!({"ui":[{"op":"set_cursor_visible","visible":visible}]}),
                    )?,
                )?;
                self.age_visible = Some(visible);
            }
        }
        if self.kind == Engine::Pajamas && self.cursor != self.state.pj.cursor {
            if self.state.pj.cursor && !self.cursor_defined {
                let fs = h.storage(self.id)?;
                self.pending = Some(
                    self.pool
                        .as_ref()
                        .context("missing PJADV cursor worker")?
                        .spawn(move |_| Ok(Loaded::Cursor(crate::pj_cursor::definition(&*fs)?)))?,
                );
                return Ok(false);
            }
            let selection = if self.state.pj.cursor {
                json!({"kind":"custom","id":crate::pj_cursor::ID})
            } else {
                json!({"kind":"standard","shape":"default"})
            };
            h.submit_engine(
                self.id,
                1,
                &serde_json::to_vec(&json!({"ui":[{"op":"set_cursor","cursor":selection}]}))?,
            )?;
            self.cursor = self.state.pj.cursor;
        }
        if let Some((slot, job)) = &mut self.preparing {
            ensure!(job.client() == self.id, "foreign audio preparation");
            match job.poll()? {
                ResidentAudioState::Pending => return Ok(false),
                ResidentAudioState::Failed(e) => bail!("AGE sound channel {slot}: {e}"),
                ResidentAudioState::Ready(pcm) => {
                    self.state.age.music.fx.loaded(*slot);
                    if *slot == 12 {
                        self.ds.voice_gain = None;
                        self.muted_samples &= !(1 << 12);
                    }
                    self.samples.insert(*slot, pcm);
                }
            }
            self.preparing = None;
            self.clock = None;
        }
        if self.program.is_some()
            && let Some(file) = self.state.age.weather.missing()
        {
            let catalog = self.catalog.clone();
            let fs = h.storage(self.id)?;
            self.pending = Some(self.pool.as_ref().context("missing mesh worker")?.spawn(
                move |_| {
                    let cat = catalog.get().context("missing mesh catalog")?;
                    Ok(Loaded::Mesh(
                        file,
                        age::weather::Mesh::load(cat, &*fs, file)
                            .with_context(|| format!("AGE mesh {file}"))?,
                    ))
                },
            )?);
            return Ok(false);
        }
        if self.kind == Engine::Age && self.program.is_some() {
            self.state
                .age
                .weather
                .sync_textures(h, self.id, &mut self.retire)?;
            self.live.sync(&self.state.age.live, &mut self.retire);
            if let Some(load) = self.live.missing(&self.state.age.live) {
                self.prepare_live(h, load)?;
                return Ok(false);
            }
        }
        if self.program.is_some() && self.samples.len() < self.state.age.sounds.len() {
            let (&slot, &file) = self
                .state
                .age
                .sounds
                .iter()
                .find(|(k, _)| !self.samples.contains_key(k))
                .context("missing sound descriptor")?;
            let fs = h.storage(self.id)?;
            let catalog = self.catalog.clone();
            self.pending = Some(self.pool.as_ref().context("missing audio worker")?.spawn(
                move |_| {
                    let catalog = catalog.get().context("AGE resource catalog required")?;
                    Ok(Loaded::Sound(
                        slot,
                        catalog.member_name(file)?,
                        catalog.read_member(&*fs, file)?.into(),
                    ))
                },
            )?);
            return Ok(false);
        }
        if self.program.is_some() && self.surfaces.len() < self.state.age.sources.len() {
            let (&slot, &file) = self
                .state
                .age
                .sources
                .iter()
                .find(|(k, _)| !self.surfaces.contains_key(k))
                .context("missing surface descriptor")?;
            let fs = h.storage(self.id)?;
            let catalog = self.catalog.clone();
            let blank = self.state.age.blank.get(&slot).copied();
            let raster = self.state.age.rasters.get(&slot).cloned();
            let tile = self.state.age.tiles.get(&slot).copied();
            let rgb = self.state.age.load_color_key(slot);
            let fills = self.state.age.fills.get(&slot).cloned().unwrap_or_default();
            self.pending = Some(
                self.pool
                    .as_ref()
                    .context("missing resource worker")?
                    .spawn(move |_| {
                        let mut plane = None;
                        let mut image = if let Some(saved) = raster {
                            saved
                        } else if let Some([w, height]) = blank {
                            ensure!(
                                w > 0 && height > 0 && (w as u64) * (height as u64) <= 16 << 20,
                                "AGE surface limit"
                            );
                            agf::Bitmap {
                                size: [w, height],
                                rgba: vec![0; (w * height * 4) as usize].into(),
                            }
                        } else {
                            let cat = catalog.get().context("AGE resource catalog required")?;
                            let data = cat.read_member(&*fs, file)?;
                            let mut image = agf::decode(&data)?;
                            if cat.separate_picture_alpha() {
                                plane = agf::Plane::extract(&data, &mut image);
                            }
                            image.with_load_color_key(rgb)
                        };
                        for fill in fills {
                            image.fill(fill, tile);
                        }
                        Ok(Loaded::Surface(slot, image, plane))
                    })?,
            );
            return Ok(false);
        }
        if let Some((slot, job)) = &mut self.sizing {
            let Some((size, frames)) = job.poll_owner()? else {
                return Ok(false);
            };
            let sp = self
                .state
                .scene
                .sprites
                .get_mut(slot)
                .context("lost image slot")?;
            if let Some([x, y, w, h]) = sp.crop {
                ensure!(
                    x as i64 + w as i64 <= size[0] as i64 && y as i64 + h as i64 <= size[1] as i64,
                    "graphic rectangle exceeds image"
                );
            }
            if let Some((frames, cues)) = frames {
                if self.state.pj.scrolls.animation(*slot).is_some() {
                    self.state
                        .pj
                        .scrolls
                        .publish(*slot, size, sp.crop, frames, cues)?;
                } else {
                    self.state.pj.groups.publish(*slot, size, sp.crop, frames)?;
                    self.state.pj.groups.publish_images(*slot, cues)?;
                }
            }
            self.state.pj.validate_sheet(*slot, size)?;
            sp.size = Some(size);
            if self.kind == Engine::Neko {
                self.state.neko.sized(*slot, sp)?;
            }
            if let Some([x, y]) =
                self.state
                    .pj
                    .planes
                    .sized(*slot, size, sp.crop, self.config.canvas)
            {
                let mut pose = sp.pose;
                pose[0] = pose[0]
                    .checked_add(x)
                    .context("PJADV horizontal placement")?;
                pose[1] = pose[1].checked_add(y).context("PJADV vertical placement")?;
                sp.animate(pose, 0)?;
            }
            self.sizing = None;
            self.clock = None;
        }
        if self.program.is_some() {
            return Ok(true);
        }
        if let Some(slot) = self.state.age.active_slot()
            && let Some((module, script)) = self.slots.get(&slot)
            && *module == self.state.module
        {
            self.program = Some(Program::Age(script.clone()));
            return Ok(self.surfaces.len() == self.state.age.sources.len());
        }
        if let Some(t) = &mut self.loading {
            if let Some(p) = t.poll_owner()? {
                let pj_boot = self.fresh && self.kind == Engine::Pajamas;
                if self.fresh {
                    self.state.pc = p.start();
                    self.fresh = false;
                }
                self.program = Some(p);
                self.loading = None;
                self.clock = None;
                if pj_boot {
                    let fs = h.storage(self.id)?;
                    self.pending = Some(
                        self.pool
                            .as_ref()
                            .context("missing PJ system worker")?
                            .spawn(move |_| {
                                Ok(Loaded::PjSlot(
                                    pajamas::slots::Request::ReadSystem.run(&*fs)?,
                                ))
                            })?,
                    );
                    return Ok(false);
                }
                return Ok(self.samples.len() == self.state.age.sounds.len()
                    && self.surfaces.len() == self.state.age.sources.len());
            }
        } else {
            let fs = h.storage(self.id)?;
            let mut c = self.config.clone();
            if self.kind == Engine::Neko {
                if let Some(name) = &self.state.neko.script {
                    c.entry = self.resource(h, name, &[""])?;
                }
                self.state.neko.flow = c.entry.to_ascii_lowercase().split('/').any(|v| v == "flow");
            }
            let macro_path = if self.kind == Engine::Neko && self.state.neko.flow {
                self.find_resource(h, "macrolist.ini", &["cfg"])?
            } else {
                None
            };
            let init_path = if self.kind == Engine::Neko && !self.state.neko.flow {
                self.find_resource(h, "init.ini", &["cfg"])?
            } else {
                None
            };
            let weather = self.weather.clone();
            let kind = self.kind;
            let module = self.state.module;
            if self.pool.is_none() {
                self.pool = Some(TaskPool::new(kind.id(), 1, 2)?);
            }
            let catalog = self.catalog.clone();
            self.loading = Some(self.pool.as_ref().unwrap().spawn(move |_| {
                if let Some(dir) = catalog.get() {
                    return Ok(Program::Age(Arc::new(age::Script::load(
                        &*fs, dir, module,
                    )?)));
                }
                let bytes = read(&*fs, &c.entry)?;
                Ok(match kind {
                    Engine::Pajamas => {
                        let mut script = pajamas::Script::new(
                            bytes,
                            c.text
                                .as_ref()
                                .map(|n| read(&*fs, n))
                                .transpose()?
                                .unwrap_or_default(),
                            c.names
                                .as_ref()
                                .map(|n| read(&*fs, n))
                                .transpose()?
                                .unwrap_or_default(),
                        )?;
                        for root in std::iter::once("").chain(c.roots.iter().map(String::as_str)) {
                            if let Some(name) = fs.list(Mount::Asset, root)?.into_iter().find(|f| {
                                f.eq_ignore_ascii_case("graphic.def")
                                    || f.eq_ignore_ascii_case("graphic.bin")
                            }) {
                                let path = if root.is_empty() {
                                    name
                                } else {
                                    format!("{root}/{name}")
                                };
                                script = script.definitions(&read(&*fs, &path)?)?;
                                break;
                            }
                        }
                        for root in std::iter::once("").chain(c.roots.iter().map(String::as_str)) {
                            if let Some(name) = fs
                                .list(Mount::Asset, root)?
                                .into_iter()
                                .find(|f| f.eq_ignore_ascii_case("bgm.ini"))
                            {
                                let path = if root.is_empty() {
                                    name
                                } else {
                                    format!("{root}/{name}")
                                };
                                script.music_table(&read(&*fs, &path)?)?;
                                break;
                            }
                        }
                        let mut needed = script.layer_definitions()?;
                        let mut total = 0usize;
                        for root in std::iter::once("").chain(c.roots.iter().map(String::as_str)) {
                            if needed.is_empty() {
                                break;
                            }
                            for file in fs.list(Mount::Asset, root)? {
                                let lower = file.to_ascii_lowercase();
                                let Some(key) = lower.strip_suffix(".def") else {
                                    continue;
                                };
                                if !needed.remove(key) {
                                    continue;
                                }
                                let path = if root.is_empty() {
                                    file
                                } else {
                                    format!("{root}/{file}")
                                };
                                let asset = fs.open_asset(&VfsPath::new(Mount::Asset, &path)?)?;
                                let bytes = read_all(asset.as_ref(), 65536)?;
                                total += bytes.len();
                                ensure!(total <= 8 << 20, "PJADV layer definition budget");
                                script.layer_definition(key, &bytes)?;
                            }
                        }
                        script.fonts = crate::pj_text::Fonts::load(&*fs, &c.roots)?;
                        script.screen_size = c.canvas;
                        script.star = crate::pajamas::screen::Stars::load(&*fs, &c.roots)?;
                        script.load_sheets(&*fs, &c.roots)?;
                        script.load_playlists(&*fs, &c.roots)?;
                        script.load_extensions(&*fs, &c.roots)?;
                        Program::Pajamas(script)
                    }
                    Engine::Neko => Program::Neko(neko::Script::load(
                        bytes,
                        &*fs,
                        macro_path.as_deref(),
                        init_path.as_deref(),
                        &weather,
                        &c.entry,
                        &c.roots,
                    )?),
                    Engine::Age if bytes.starts_with(AGE_INDEX) || bytes.starts_with(b"S3IC") => {
                        let dir = age::Catalog::mount(&*fs, &bytes)?;
                        Program::Age(Arc::new(age::Script::load(
                            &*fs,
                            catalog.get_or_init(|| dir),
                            module,
                        )?))
                    }
                    Engine::Age => {
                        ensure!(module == 0, "SYS4INI.BIN required for script {module}");
                        Program::Age(Arc::new(age::Script::new(bytes)?))
                    }
                })
            })?);
        }
        Ok(false)
    }
    fn resource(&self, h: &mut dyn HostServices, name: &str, folders: &[&str]) -> Result<String> {
        self.find_resource(h, name, folders)?
            .with_context(|| format!("missing resource {name}"))
    }
    fn find_resource(
        &self,
        h: &mut dyn HostServices,
        name: &str,
        folders: &[&str],
    ) -> Result<Option<String>> {
        let fs = h.storage(self.id)?;
        let name = name.replace('\\', "/");
        VfsPath::new(Mount::Asset, &name)?;
        for root in std::iter::once("").chain(self.config.roots.iter().map(String::as_str)) {
            'dir: for &folder in folders {
                let mut path = String::new();
                for part in root
                    .split('/')
                    .chain([folder])
                    .chain(name.split('/'))
                    .filter(|s| !s.is_empty())
                {
                    let entries = match fs.list(Mount::Asset, &path) {
                        Ok(v) => v,
                        Err(Error::NotFound) => continue 'dir,
                        Err(e) => return Err(e.into()),
                    };
                    let Some(actual) = entries.into_iter().find(|v| v.eq_ignore_ascii_case(part))
                    else {
                        continue 'dir;
                    };
                    if !path.is_empty() {
                        path.push('/');
                    }
                    path += &actual;
                }
                return Ok(Some(path));
            }
        }
        Ok(None)
    }
    fn with_extensions(
        &self,
        h: &mut dyn HostServices,
        name: &str,
        folders: &[&str],
        extensions: &[&str],
    ) -> Result<Option<String>> {
        if let Some(path) = self.find_resource(h, name, folders)? {
            return Ok(Some(path));
        }
        if !name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(name)
            .contains('.')
        {
            for extension in extensions {
                if let Some(path) =
                    self.find_resource(h, &format!("{name}.{extension}"), folders)?
                {
                    return Ok(Some(path));
                }
            }
        }
        Ok(None)
    }
    fn edges(&mut self, f: InputFrame) -> u64 {
        let keys = f.buttons_pressed | (f.buttons_down & !self.down);
        self.down = f.buttons_down;
        keys
    }
    fn fixed_sound_buffers(&self) -> bool {
        matches!(&self.program, Some(Program::Age(script)) if script.fixed_sys4_tables())
    }
    fn sample_category(channel: u32) -> usize {
        match channel {
            11 => 1,
            12..=14 => 3,
            _ => 2,
        }
    }
    fn sample_level(&self, channel: u32) -> f32 {
        let cat = Self::sample_category(channel);
        let mixer = &self.state.age.read.mixer;
        let scale = self.state.age.messages.voice_scale(channel);
        if matches!(&self.program, Some(Program::Age(script)) if script.xaudio_tracks()) {
            mixer.xaudio_gain(
                cat,
                self.source_master[channel as usize],
                self.state.age.messages.voice_override(channel),
            ) * self.fades[channel as usize].gain()
        } else {
            mixer.sample_gain(cat, scale)
        }
    }
    fn publish_fade(&mut self, h: &mut dyn HostServices, ch: u32) -> Result<()> {
        self.source_master[ch as usize] = self.state.age.read.mixer.master();
        if ch == 11 {
            if let Some((_, _, level)) = &mut self.bgm {
                let gain = self.state.age.read.mixer.bgm_gain(&self.state.age.music)
                    * self.fades[11].gain();
                self.audio.gain(h, 11, gain, 0.)?;
                if let Some((_, last)) = &mut self.ds.music {
                    *last = gain;
                }
                *level = gain;
            }
        } else if self.muted_samples & (1 << ch) == 0 {
            self.audio.gain(h, ch, self.sample_level(ch), 0.)?;
        }
        Ok(())
    }
    fn tick_fades(&mut self, h: &mut dyn HostServices, ms: u32) -> Result<()> {
        for i in 0..self.fades.len() {
            let ch = i as u32;
            if self.fades[i].running()
                && !self.audio.is_pending(ch)
                && self.fades[i].tick(ms, h.audio_playing(self.id, ch)?)
            {
                self.publish_fade(h, ch)?;
            }
        }
        Ok(())
    }
    fn apply_mixer(&mut self, h: &mut dyn HostServices, category: usize) -> Result<bool> {
        let mixer = &self.state.age.read.mixer;
        if category == 1 {
            self.source_master[11] = mixer.master();
        }
        for &channel in self.samples.keys() {
            let cat = Self::sample_category(channel);
            if category != 0 && category != cat {
                continue;
            }
            if category != 0 {
                self.source_master[channel as usize] = mixer.master();
            }
            if !mixer.enabled(cat) {
                self.audio.stop(h, channel, 0.)?;
            } else if self.muted_samples & (1 << channel) == 0
                && h.audio_playing(self.id, channel)?
            {
                let gain = self.sample_level(channel);
                self.audio.gain(h, channel, gain, 0.)?;
                if channel == 12 {
                    self.ds.voice_gain = Some(gain);
                }
            }
        }
        self.update_movie_gains(h, category)?;
        self.sync_music(h, false)
    }
    fn play_sample(
        &mut self,
        h: &mut dyn HostServices,
        channel: u32,
        looping: bool,
        muted: bool,
    ) -> Result<()> {
        if let Some(source) = self.samples.get(&channel) {
            let route = Self::sample_category(channel);
            let mixer = &self.state.age.read.mixer;
            if !mixer.enabled(route) {
                return Ok(());
            }
            self.fades[channel as usize] = Default::default();
            self.source_master[channel as usize] = mixer.master();
            self.muted_samples =
                (self.muted_samples & !(1 << channel)) | (u64::from(muted) << channel);
            let bus = match channel {
                11 => PcmBus::Music,
                12..=14 => PcmBus::Voice,
                _ => PcmBus::Sfx,
            };
            let gain = if muted {
                0.
            } else {
                self.sample_level(channel)
            };
            if channel == 12 {
                self.ds.voice_gain = Some(gain);
            }
            h.submit_audio(
                self.id,
                AudioRequest::PlayPcm {
                    channel,
                    source: source.clone(),
                    parameters: AudioParameters {
                        looping,
                        bus,
                        paused: self.state.age.music.fx.has_loaded(channel),
                        pan: self.state.age.music.fx.pan(channel),
                        gain,
                        ..Default::default()
                    },
                },
            )?;
            if self.state.age.music.fx.publish(h, self.id, channel)? {
                self.audio.pause(h, channel, false, 0.)?;
            }
        }
        Ok(())
    }
    fn poll_music_seek(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        use crysirror_core::service::AudioPreparePhase;
        let ticket = match self.music_seek {
            None => return Ok(true),
            Some(MusicSeek::Blocks(_)) if self.audio.is_pending(11) => return Ok(false),
            Some(MusicSeek::Blocks(blocks)) => {
                self.music_seek = None;
                let Some(info) = h.audio_info(self.id, 11)? else {
                    return Ok(true);
                };
                let frame = music_cursor(
                    info.position_frames,
                    info.source_rate,
                    blocks,
                    info.source_frames,
                    info.looping,
                );
                if !info.looping && info.source_frames == Some(frame) {
                    self.audio.stop(h, 11, 0.)?;
                    self.bgm = None;
                    self.state.age.music.active = None;
                    return Ok(true);
                }
                let ticket = h.begin_audio_seek(self.id, 11, frame)?;
                self.music_seek = Some(MusicSeek::Ticket(ticket));
                ticket
            }
            Some(MusicSeek::Ticket(ticket)) => ticket,
        };
        let status = h.audio_seek_preparation(self.id, ticket);
        if matches!(&status, Ok(s) if s.phase == AudioPreparePhase::Pending) {
            return Ok(false);
        }
        self.music_seek = None;
        h.release_audio_seek(self.id, ticket)?;
        let status = status?;
        ensure!(
            status.phase == AudioPreparePhase::Ready,
            "AGE music seek: {:?}",
            status.error
        );
        Ok(true)
    }

    fn sync_music(&mut self, h: &mut dyn HostServices, restart: bool) -> Result<bool> {
        let m = &self.state.age.music;
        let mixer = &self.state.age.read.mixer;
        if !mixer.enabled(1) {
            if self.bgm.take().is_some() {
                self.audio.stop(h, 11, 0.)?;
            }
            return Ok(true);
        }
        if self
            .bgm
            .is_some_and(|(old, _, _)| restart || Some(old) != m.active)
        {
            self.audio.stop(h, 11, 0.)?;
            self.bgm = None;
        }
        if let Some((_, paused, level)) = &mut self.bgm {
            if *paused != m.paused {
                self.audio.pause(h, 11, m.paused, 0.)?;
                *paused = m.paused;
            }
            let gain = mixer.playing_bgm_gain(m, self.source_master[11]) * self.fades[11].gain();
            if gain != *level {
                self.audio.gain(h, 11, gain, 0.)?;
                if let Some((_, last)) = &mut self.ds.music {
                    *last = gain;
                }
                *level = gain;
            }
        } else if let Some((track, looping)) = m.active {
            let use_table = m.use_table;
            let packed = m.packed_resource(&self.state.age.lists, track)?;
            let regions = m.current;
            let disc = self.state.age.read.legacy.disc();
            ensure!(
                !self.state.age.read.legacy.midi(),
                "AGE SYS3087 missing MIDI catalog track {track}"
            );
            let fs = h.storage(self.id)?;
            let catalog = self.catalog.clone();
            self.pending = Some(
                self.pool
                    .as_ref()
                    .context("missing AGE music worker")?
                    .spawn(move |_| {
                        if disc {
                            return Ok(match age::legacy::disc_track(&*fs, track)? {
                                Some(data) => Loaded::Music(age::music::range::Track::whole(data)),
                                None => Loaded::NoDiscTrack,
                            });
                        }
                        let catalog = catalog.get().context("missing AGE catalog")?;
                        let data = if use_table {
                            let id = match packed {
                                Some(id) => id,
                                None => catalog.track_resource(track)?,
                            };
                            catalog.read_member(&*fs, id)?.into()
                        } else {
                            catalog.music(&*fs, track)?
                        };
                        Ok(Loaded::Music(regions.prepare(data, looping)?))
                    })?,
            );
            return Ok(false);
        }
        Ok(true)
    }
    fn publish_surface(
        &mut self,
        h: &mut dyn HostServices,
        slot: u32,
        image: agf::Bitmap,
    ) -> Result<()> {
        self.bitmaps.insert(slot, image.clone());
        let [w, height] = image.size;
        let path = h.upload_rgba_lease(self.id, 0x51000000 + slot, w, height, image.rgba)?;
        let path = path.relative().to_string();
        if let Some((old, _)) = self.surfaces.insert(slot, (path.clone(), image.size))
            && old != path
        {
            self.retire.push(old);
        }
        self.state.scene.dirty = true;

        Ok(())
    }
    fn queue_surface(&mut self, h: &mut dyn HostServices, slot: u32, file: u32) -> Result<bool> {
        self.state.age.staging.release(slot);
        self.state.age.forget_resident(slot);
        self.detach_movie(h, slot)?;
        self.state.age.clips.remove(&slot);
        let was_filled = self.state.age.fills.remove(&slot).is_some()
            | self.state.age.rasters.remove(&slot).is_some();
        if self.state.age.load_key_changed(slot)
            | (self.state.age.sources.insert(slot, file) != Some(file))
            || was_filled
            || file == u32::MAX
        {
            self.state.age.drop_plane(slot);
            if let Some((old, _)) = self.surfaces.remove(&slot) {
                self.retire.push(old);
            }
            return Ok(true);
        }
        Ok(false)
    }
    fn free_surfaces(&mut self, h: &mut dyn HostServices, first: u32, last: u32) -> Result<()> {
        self.detach_range(h, first, last)?;
        if self
            .state
            .age
            .target
            .is_some_and(|slot| (first..=last).contains(&slot))
        {
            self.state.age.target = None;
        }
        self.state.scene.dirty = true;
        for slot in first..=last {
            self.state.age.staging.release(slot);
            self.state.age.sources.remove(&slot);
            self.state.age.blank.remove(&slot);
            self.state.age.set_target_kind(slot, 0);
            self.state.age.drop_load_color_key(slot);
            self.state.age.fills.remove(&slot);
            self.state.age.tiles.remove(&slot);
            self.state.age.clips.remove(&slot);
            self.state.age.drop_plane(slot);
            self.state.age.rasters.remove(&slot);
            self.bitmaps.remove(&slot);
            if let Some((name, _)) = self.surfaces.remove(&slot) {
                self.retire.push(name);
            }
            if slot == 0 {
                self.state.age.front = false;
                self.state.scene.dirty = true;
            }
        }

        Ok(())
    }
    fn replace_pixels(
        &mut self,
        h: &mut dyn HostServices,
        slot: u32,
        image: agf::Bitmap,
    ) -> Result<()> {
        self.publish_surface(h, slot, image.clone())?;
        let display = &mut self.state.age;
        display.front |= slot == 0;
        display.sources.entry(slot).or_insert(u32::MAX);
        display.fills.remove(&slot);
        display.rasters.insert(slot, image);
        Ok(())
    }
    fn submit_layers(&mut self, h: &mut dyn HostServices, next: Layers) -> Result<()> {
        let mut ops = vec![];
        for (id, layer) in &next {
            if self.shown.get(id) != Some(layer) {
                ops.push(json!({"op":"put","layer":layer}))
            }
        }
        for id in self.shown.keys() {
            if !next.contains_key(id) {
                ops.push(json!({"op":"remove","id":id}))
            }
        }
        if !ops.is_empty() {
            h.submit_engine(self.id, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        if self.kind == Engine::Neko {
            self.state.neko.release_active();
            self.state.neko.finish_sand_frame(&self.state.scene);
        }
        self.shown = next;
        Ok(())
    }
    fn tick_reveal(&mut self, h: &mut dyn HostServices, dt: u32, skip: bool) -> Result<VmYield> {
        let (mut reveal, mut job) = self.reveal.take().context("missing strip transition")?;
        if let Some(capture) = &mut job {
            match capture.poll()? {
                ImageProcessState::Pending if !skip || reveal.needs_source_on_skip() => {
                    self.reveal = Some((reveal, job));
                    return Ok(VmYield::BudgetExhausted);
                }
                ImageProcessState::Pending => {}
                ImageProcessState::Failed(reason) => bail!("AGE preceding frame: {reason}"),
                ImageProcessState::Ready(img) => {
                    reveal.old = Some(agf::Bitmap {
                        size: img.size(),
                        rgba: img.rgba(),
                    });
                }
            }
        }
        let legacy = reveal.legacy;
        let frame = reveal.tick_with_age(dt, skip, &mut self.state.age)?;
        if !reveal.done() {
            self.reveal = Some((reveal, None));
        }
        if let Some(frame) = frame {
            if legacy {
                self.replace_pixels(h, 0, frame)?;
                return self.present(h, true, None, false);
            }
            self.show_screen_frame(h, frame)?;
        }
        Ok(VmYield::BudgetExhausted)
    }
    fn show_screen_frame(&mut self, h: &mut dyn HostServices, frame: agf::Bitmap) -> Result<()> {
        // SYS4 presents to the backbuffer, without overwriting slot 0
        // or rendering retained objects again on top of the reveal.
        let [w, ht] = frame.size;
        let asset = h
            .upload_rgba_lease(self.id, 0x53000000, w, ht, frame.rgba)?
            .relative()
            .to_owned();
        let layer = json!({"id":89998,"rect":[0,0,w,ht],"order":[-1,0],"paint":{"kind":"image","asset":asset}});
        self.submit_layers(h, Layers::from([(89998, layer)]))?;
        if let Some(old) = self.reveal_path.replace(asset.clone())
            && old != asset
        {
            self.retire.push(old);
        }
        self.state.scene.dirty = false;
        Ok(())
    }
    fn tick_fade(&mut self, h: &mut dyn HostServices, dt: u32, skip: bool) -> Result<()> {
        if let Some(fade) = &mut self.transition {
            let legacy = fade.legacy;
            let mosaic = fade.mosaic && !legacy;
            let image = fade.tick(dt, skip);
            let split = image.as_ref().and_then(|_| fade.split_copies());
            let release = fade.release_scratch();
            if fade.done() {
                self.transition = None;
            }
            if release {
                self.free_surfaces(h, 32, 32)?;
            }
            if let Some(image) = image {
                if mosaic {
                    self.replace_pixels(h, 32, image.clone())?;
                    if self.transition.is_none() {
                        let blank = agf::Bitmap {
                            size: image.size,
                            rgba: vec![0; image.rgba.len()].into(),
                        };
                        self.replace_pixels(h, 36, blank.clone())?;
                        self.replace_pixels(h, 37, blank)?;
                    }
                }
                if legacy {
                    if let Some([back, scratch]) = split {
                        self.replace_pixels(h, 1, back)?;
                        self.replace_pixels(h, 2, scratch)?;
                    }
                    self.replace_pixels(h, 0, image)?;
                } else {
                    self.show_screen_frame(h, image)?;
                }
            }
        }
        Ok(())
    }
    fn neko_title_assets(
        &mut self,
        h: &mut dyn HostServices,
        names: Vec<String>,
        init: Option<String>,
    ) -> Result<()> {
        let files = names
            .into_iter()
            .map(|name| self.resource(h, &name, &[""]))
            .collect::<Result<Vec<_>>>()?;
        let fs = h.storage(self.id)?;
        let probe = self.state.neko.has_last_index();
        let load = self.state.neko.loading_data_page();
        self.pending = Some(self.pool.as_ref().context("missing title worker")?.spawn(
            move |_| {
                let mut sizes = Vec::with_capacity(files.len());
                let mut paths = Vec::with_capacity(files.len());
                for file in files {
                    sizes.push(neko::size(&*fs, &file)?);
                    paths.push(neko::ContextState::flow_image(&*fs, file)?);
                }
                if let Some(init) = init {
                    let (_, music) = neko::ContextState::title_config(&read(&*fs, &init)?, false)?;
                    let history = probe
                        && neko::ContextState::has_history_slot(|path| fs.open_read(path).is_ok())?;
                    Ok(Loaded::NekoReturn(paths, sizes, music, history))
                } else {
                    let occupied = if load {
                        neko::ContextState::data_slots(|name| {
                            match fs.metadata(Mount::Save, name) {
                                Ok(m) => Ok(m.is_some_and(|entry| !entry.is_directory)),
                                Err(crysirror_core::Error::NotFound) => Ok(false),
                                Err(e) => Err(e.into()),
                            }
                        })?
                    } else {
                        [0; 11]
                    };
                    Ok(Loaded::NekoTitlePage(paths, sizes, occupied))
                }
            },
        )?);
        Ok(())
    }
    fn neko_image(&self, h: &mut dyn HostServices, name: &str) -> Result<String> {
        let path = self.resource(h, name, &[""])?;
        neko::ContextState::flow_image(&*h.storage(self.id)?, path)
    }
    fn load_picture(&mut self, h: &mut dyn HostServices, slot: i32, name: String) -> Result<()> {
        let path = match self.resource(h, &name, &["graph", ""]) {
            Err(_) if self.kind == Engine::Pajamas && !name.contains('.') => {
                self.resource(h, &format!("{name}.epa"), &["graph", ""])?
            }
            other => other?,
        };
        self.load_picture_at(h, slot, name, path)
    }
    fn load_picture_at(&mut self, h: &mut dyn HostServices, slot: i32, name: String, path: String) -> Result<()> {
        if self.kind == Engine::Neko
            && self.state.neko.fx.wants_outline(slot)
            && let Some((stem, ext)) = name.rsplit_once('.')
            && let Some(outline) =
                self.find_resource(h, &format!("{stem}_ol.{ext}"), &["graph", ""])?
        {
            let fs = h.storage(self.id)?;
            let size = neko::size(&*fs, &outline)?;
            self.state.neko.fx.outline(
                slot,
                neko::ContextState::flow_image(&*fs, outline)?,
                Some(size),
            );
            if let Some(sidecar) = self.find_resource(h, &format!("{stem}.txt"), &["graph", ""])? {
                self.state.neko.fx.bind_aura(slot, &read(&*fs, &sidecar)?)?;
            }
        }
        if self.state.scene.sprites.contains_key(&slot) {
            let fs = h.storage(self.id)?;
            let source = path.clone();
            let animation = self
                .state
                .pj
                .groups
                .animation(slot)
                .or_else(|| self.state.pj.scrolls.animation(slot))
                .map(|name| self.resource(h, name, &["graph", ""]))
                .transpose()?;
            self.sizing = Some((
                slot,
                self.pool.as_ref().unwrap().spawn(move |_| {
                    let frames = animation
                        .map(|name| crate::pj_buttons::button_frames(&read(&*fs, &name)?))
                        .transpose()?;
                    Ok((neko::size(&*fs, &source)?, frames))
                })?,
            ));
        }
        let path = if self.kind == Engine::Neko && self.state.neko.fx.is_sequence(slot) {
            self.state
                .neko
                .fx
                .bind_sequence(slot, &*h.storage(self.id)?, &path)?
        } else if self.kind == Engine::Neko {
            // Size the BMP above. At draw time ALP supplies its per-pixel opacity.
            neko::ContextState::flow_image(&*h.storage(self.id)?, path)?
        } else {
            path
        };
        self.state.scene.pictures.insert(slot, path);
        self.state.scene.dirty = true;
        Ok(())
    }
    fn load_pj_children(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        while let Some(Program::Pajamas(script)) = &self.program {
            if let Some((slot, name)) = self.state.pj.object_image() {
                let path = if let Some(n) = &name {
                    self.resource(h, n, &["graph", ""])?
                } else {
                    self.state
                        .scene
                        .pictures
                        .get(&slot)
                        .context("missing ANM1 destination")?
                        .clone()
                };
                self.decode_graphic(h, path, GraphicTarget::ObjectAnim(slot, name))?;
                return Ok(false);
            }
            let Some(output) = script.pending_object(&mut self.state)? else {
                break;
            };
            let Output::Picture(slot, name) = output else {
                bail!("expected PJADV child picture");
            };
            self.load_picture(h, slot, name)?;
            if self.sizing.is_some() {
                return Ok(false);
            }
        }
        if self.kind == Engine::Pajamas {
            for cue in self.state.pj.object_sounds()? {
                self.start_sound(h, cue)?;
            }
        }
        Ok(true)
    }
    fn load_mark(
        &mut self,
        h: &mut dyn HostServices,
        id: usize,
        name: String,
        origin: [i32; 2],
        atlas: Option<crate::pj_mark::Atlas>,
    ) -> Result<()> {
        let path = self.resource(h, &name, &["graph", "graphic", ""])?;
        let fs = h.storage(self.id)?;
        if name.to_ascii_lowercase().ends_with(".def") {
            self.pending = Some(
                self.pool
                    .as_ref()
                    .context("missing definition worker")?
                    .spawn(move |_| Ok(Loaded::MarkDefinition(id, read(&*fs, &path)?)))?,
            );
            return Ok(());
        }
        let Some(Program::Pajamas(script)) = &self.program else {
            bail!("missing PJADV script for wait animation");
        };
        let limit = script.mark_blend_limit();
        self.pending = Some(
            self.pool
                .as_ref()
                .context("missing indicator worker")?
                .spawn(move |_| {
                    let mark =
                        crate::pj_mark::Mark::read_bound(&read(&*fs, &path)?, origin, atlas)?;
                    mark.check_blends(limit)?;
                    Ok(Loaded::WaitMark(id, mark))
                })?,
        );

        Ok(())
    }

    fn pj_gain(&mut self, h: &mut dyn HostServices, bus: usize) -> Result<()> {
        let pj = &self.state.pj;
        for channel in [0, 1, 6].into_iter().chain(pj.active_effects()) {
            if pj.mixer(channel) == bus
                && (self.audio.is_pending(channel) || h.audio_playing(self.id, channel)?)
            {
                self.audio.gain(h, channel, pj.gain(channel), 0.)?;
            }
        }
        Ok(())
    }
    fn start_sound(&mut self, h: &mut dyn HostServices, effect: Output) -> Result<()> {
        match effect {
            Output::PjMusic(channel, ref name, looping, _)
            | Output::Audio(channel, ref name, looping)
            | Output::Pan(channel, ref name, looping, ..)
            | Output::Sound(channel, ref name, looping, ..) => {
                if self.kind == Engine::Neko {
                    self.state.neko.channels.insert(channel);
                    self.state.neko.pans.remove(&channel);
                }
                if self.kind == Engine::Pajamas && channel == 1 {
                    if !self.state.pj.prepare_voice(name) {
                        return Ok(());
                    }
                    if let Some(fade) = self.state.pj.stop_before_voice() {
                        self.audio.stop(h, 1, fade as f32)?;
                    }
                }
                let (gain, pan, fade_ms) = match effect {
                    Output::PjMusic(_, _, _, ms) => (self.state.pj.gain(channel), 0.5, ms as f32),
                    Output::Sound(_, _, _, v, p, f) => {
                        (v as f32 / 100., (p + 100) as f32 / 200., f as f32)
                    }
                    Output::Pan(_, _, _, pan) => (
                        self.state.pj.gain(channel),
                        (pan + 10000) as f32 / 20000.,
                        0.,
                    ),
                    _ => (self.state.pj.gain(channel), 0.5, 0.),
                };
                let (bus, folder) = match channel {
                    6 if self.kind == Engine::Pajamas => (PcmBus::Voice, "voice"),
                    2.. if self.kind == Engine::Pajamas => (PcmBus::Sfx, "se"),
                    0 | 256..=511 => (PcmBus::Music, "bgm"),
                    1 | 512..=767 => (PcmBus::Voice, "voice"),
                    _ => (PcmBus::Sfx, "se"),
                };
                let mut intro = None;
                let file = if let Some(Program::Pajamas(script)) = &self.program {
                    let (track, lead) = if channel == 0 {
                        script.music_files(name)
                    } else {
                        (name.as_str(), None)
                    };
                    if let Some(lead) = lead {
                        let asset = self
                            .with_extensions(h, lead, &[folder, "sound", ""], &["wav", "ogg"])?
                            .with_context(|| format!("missing intro {lead} for {name}"))?;
                        intro = Some(AudioAsset {
                            path: VfsPath::new(Mount::Asset, &asset)?,
                            frame_limit: None,
                        });
                    }
                    self.with_extensions(h, track, &[folder, "sound", ""], &["wav", "ogg"])?
                        .with_context(|| format!("missing audio {track} for {name}"))?
                } else {
                    self.resource(h, name, &[folder, "sound", ""])?
                };
                let path = VfsPath::new(Mount::Asset, &file)?;
                self.audio.begin(
                    h,
                    AudioRequest::PlayAsset {
                        channel,
                        source: AudioAsset {
                            path,
                            frame_limit: None,
                        },
                        intro,
                        parameters: AudioParameters {
                            gain,
                            pan,
                            fade_ms,
                            looping,
                            bus,
                            ..Default::default()
                        },
                    },
                )?;
                if matches!(&self.program,Some(Program::Neko(script)) if script.records_music())
                    && matches!(channel, 256..=511)
                {
                    self.state.neko.chapter.heard(name);
                }
                if self.kind == Engine::Pajamas {
                    if looping {
                        self.state.pj.loops.insert(channel, (name.clone(), pan));
                    } else {
                        self.state.pj.loops.remove(&channel);
                    }
                }
            }
            _ => bail!("expected a sound request"),
        }
        Ok(())
    }
    fn tick(
        &mut self,
        h: &mut dyn HostServices,
        mut f: InputFrame,
        budget: u32,
    ) -> Result<VmYield> {
        if self.drawings.pending() {
            return self.poll_drawings(h);
        }
        if self.pass.is_some() {
            return self.poll_composite(h);
        }
        // A detached capture needs presenter frames, but the scenario and
        // the transition clock must not advance while waiting for its pixels.
        if self.state.neko.fx.screen_pending() {
            if !self.state.neko.fx.poll_screen(h, self.id)? {
                return Ok(VmYield::BudgetExhausted);
            }
            return self.present(h, false, None, false);
        }
        if !self.ready(h)? || !self.load_pj_children(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if self.kind == Engine::Age && self.profile.is_none() {
            let fs = h.storage(self.id)?;
            let catalog = (self.extend.is_none()).then(|| self.catalog.clone());
            self.pending = Some(self.pool.as_ref().unwrap().spawn(move |_| {
                let mut profile = match fs.read(&profile_path()?) {
                    Ok(b) => {
                        ensure!(b.len() <= 8 << 20, "AGE profile size");
                        serde_json::from_slice(&b)?
                    }
                    Err(Error::NotFound) => Profile::default(),
                    Err(e) => return Err(e.into()),
                };
                if let Some(dir) = catalog.as_ref().and_then(|c| c.get()) {
                    profile.read.mixer.init(dir)?;
                    profile.extend = dir.extended_face(&*fs)?;
                }
                Ok(Loaded::Profile(profile))
            })?);

            return Ok(VmYield::BudgetExhausted);
        }
        if self.kind == Engine::Age && !self.age_save_ready(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        if let Some(face) = &mut self.extend
            && !face.ready(&mut self.state.scene)?
        {
            return Ok(VmYield::BudgetExhausted);
        }
        let loading_track = self.kind == Engine::Age && self.audio.is_pending(11);
        if let Some(err) = self.audio.poll(h)?.first() {
            bail!("audio {err:?}")
        }
        if loading_track
            && !self.audio.is_pending(11)
            && self.state.age.music.fx.publish(h, self.id, 11)?
        {
            self.audio.pause(h, 11, self.state.age.music.paused, 0.)?;
        }
        if self.music_seek.is_some() && !self.poll_music_seek(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        for (channel, (pan, fade)) in std::mem::take(&mut self.state.neko.pans) {
            if self.audio.is_pending(channel) {
                self.state.neko.pans.insert(channel, (pan, fade));
            } else {
                h.submit_audio(
                    self.id,
                    AudioRequest::SetPan {
                        channel,
                        pan: (pan + 100) as f32 / 200.,
                        fade_ms: fade as f32,
                    },
                )?;
            }
        }
        let now = h.now_ms();
        let dt = now
            .saturating_sub(self.clock.replace(now).unwrap_or(now))
            .min(u32::MAX as u64) as u32;
        use crysirror_core::service::{MediaPhase, MediaRequest};
        const MOVIE: u32 = 1;
        if self.kind == Engine::Age {
            self.state.age.music.tick(dt);
            self.tick_fades(h, dt)?;
            if !self.sync_music(h, false)? {
                return Ok(VmYield::BudgetExhausted);
            }
        }
        if self.kind == Engine::Age {
            f = self.state.age.admit_input(
                h,
                self.id,
                f,
                self.state.scene.waiting,
                self.state.scene.revealing.is_some(),
            )?;
            self.state.scene.dirty |=
                self.state
                    .age
                    .cursor
                    .moved(f.pointer_x, f.pointer_y, self.config.canvas);
        }
        let previous = self.down;
        let mut keys = self.edges(f);
        self.state.neko.anime_skip = f.buttons_down & crysirror_core::service::buttons::CTRL != 0;
        if let Some(dialog) = &mut self.edit {
            let (next, done) = dialog.tick(h, self.id, &mut self.state, f, keys)?;
            if done {
                self.edit = None;
            }
            if let Some(next) = next {
                self.submit_layers(h, next)?;
            }
            return Ok(VmYield::BudgetExhausted);
        }
        if self.kind == Engine::Age {
            self.screenshots.tick(
                h,
                self.id,
                self.pool.as_ref(),
                self.state.age.allow_screenshot(keys),
            )?;
        }
        // Keep the endpoint visible for this frame before the next command.
        if self.reveal.is_some() {
            let force = self
                .state
                .age
                .read
                .force_effect(self.state.age.actions(keys), keys);
            return self.tick_reveal(h, dt, force);
        }
        let mut modal = self.transition.is_some();
        if modal {
            let force = self
                .state
                .age
                .read
                .force_effect(self.state.age.actions(keys), keys);
            self.tick_fade(h, dt, force)?;
        }
        if self.kind == Engine::Pajamas {
            self.sync_pj_movies(h)?;
        }
        if !self.movies.is_empty() {
            modal |= self.tick_movies(h, now, &mut keys)?;
        }
        if self.movie.is_some() {
            match h.media_info(self.id, MOVIE)?.phase {
                MediaPhase::Loading | MediaPhase::Playing => return Ok(VmYield::BudgetExhausted),
                MediaPhase::Failed => bail!("movie decode failed"),
                _ => {
                    h.media_request(self.id, MediaRequest::Stop { id: MOVIE })?;
                    self.movie = None;
                    self.state.scene.dirty = true;
                    keys = 0;
                }
            }
        }
        if self.kind == Engine::Neko
            && !self.audio.is_pending(1)
            && !h.audio_playing(self.id, 1)?
            && let Some(effect) = self.state.neko.next_voice()
        {
            self.start_sound(h, effect)?;
        }
        if self.kind == Engine::Pajamas {
            self.state.pj.prune_effects(|ch| {
                Ok(self.audio.is_pending(ch) || h.audio_playing(self.id, ch)?)
            })?;
            if self
                .state
                .pj
                .voice_active(self.audio.is_pending(1) || h.audio_playing(self.id, 1)?)
                && (self.audio.is_pending(0) || h.audio_playing(self.id, 0)?)
            {
                self.audio.gain(h, 0, self.state.pj.gain(0), 0.)?;
            }
            keys = self
                .state
                .pj
                .filter_choice_keys(&mut self.state.scene, keys);
            if let Some(cue) = self
                .state
                .pj
                .choice_input(&mut self.state.scene, &f, self.config.canvas, keys)
                .or_else(|| self.state.pj.groups.cue.take())
            {
                let file = self
                    .with_extensions(h, &cue, &["se", "sound", ""], &["wav", "ogg"])?
                    .with_context(|| format!("missing selection sound {cue}"))?;
                self.audio.begin(
                    h,
                    AudioRequest::PlayAsset {
                        channel: pajamas::UI_SOUND,
                        source: AudioAsset {
                            path: VfsPath::new(Mount::Asset, &file)?,
                            frame_limit: None,
                        },
                        intro: None,
                        parameters: AudioParameters {
                            bus: PcmBus::Sfx,
                            gain: self.state.pj.gain(pajamas::UI_SOUND),
                            ..Default::default()
                        },
                    },
                )?;
            }
            keys = crate::pj_buttons::Groups::hover(&mut self.state, &f, keys)?;
            keys = pajamas::pj_menu::Menus::input(
                &mut self.state,
                &f,
                keys,
                previous,
                self.config.canvas,
            )?;
            if self.state.scene.waiting && !self.state.scene.choosing {
                keys = self
                    .state
                    .pj
                    .groups
                    .callback_edges(keys, f.buttons_down, previous);
            }
            self.state.pj.input(f.buttons_down);
            if let Some(Program::Pajamas(program)) = &self.program {
                keys = program.history_input(&mut self.state, &f, keys)?;
                if let Some(Output::Picture(slot, name)) =
                    program.controller_tick(&mut self.state, &f)?
                {
                    self.load_picture(h, slot, name)?;
                    if self.sizing.is_some() {
                        return Ok(VmYield::BudgetExhausted);
                    }
                }
            }
            keys = self.state.pj.extra_input(&mut self.state.scene, keys);
            keys = crate::pj_scroll::Scrolls::input(&mut self.state, &f, keys)?;
            if let Some(bus) = self.state.pj.scrolls.take_gain() {
                self.pj_gain(h, bus)?;
            }
            if self.state.scene.waiting && !self.state.scene.choosing {
                self.state.pj.manual_confirm(keys);
            }
            if self.state.pj.auto() && self.state.scene.waiting {
                let pending = self.audio.is_pending(1);
                let voice = if self.state.pj.has_voice && !pending {
                    h.audio_info(self.id, 1)?.and_then(|i| {
                        let frames = i.source_frames?;
                        Some(
                            (frames
                                .saturating_mul(1000)
                                .checked_div(i.source_rate as u64)?)
                            .min(u32::MAX as u64) as u32,
                        )
                    })
                } else {
                    None
                };
                keys = self
                    .state
                    .pj
                    .auto_key(&self.state.scene, keys, dt, pending, voice);
            }
            if self.state.pj.typing.is_none() {
                keys = crate::pj_buttons::Groups::message_input(&mut self.state, &f, keys)?;
            }
            keys = self.state.pj.tick_message(&mut self.state.scene, dt, keys);
            keys = crate::pj_buttons::Groups::event(&mut self.state, keys)?;
            use crysirror_core::service::buttons as b;
            if self.state.pj.skip & 3 != 0 && self.state.scene.waiting && !self.state.scene.choosing
            {
                keys |= b::ENTER;
            }
            let skip =
                self.state.scene.skippable && keys & (b::MOUSE_LEFT | b::ENTER | b::SPACE) != 0;
            let elapsed = if skip { self.state.scene.delay } else { dt };
            self.state.pj.play_time.tick(dt);
            self.state.pj.advance(&mut self.state.scene, elapsed)?;
            for sound in self.state.pj.mark_sounds()? {
                self.start_sound(h, sound)?;
            }
            if let Some(Program::Pajamas(p)) = &self.program {
                let sounds = p.timeline_sounds(&mut self.state.pj)?;
                for sound in sounds {
                    self.start_sound(h, sound)?;
                }
            }
        }
        if !self.load_pj_children(h)? {
            return Ok(VmYield::BudgetExhausted);
        }
        let finishing_range =
            self.state.age.waiting_effects() && !self.state.age.commands.is_empty();
        if self.kind == Engine::Age && !modal {
            let mut playing = [false; 3];
            for (n, active) in playing.iter_mut().enumerate() {
                let ch = 12 + n as u32;
                *active = self.samples.contains_key(&ch) && h.audio_playing(self.id, ch)?;
            }
            let foreground = self.state.age.messages.foreground(playing);
            if self.state.age.actions(keys) & (1 << 4) != 0 {
                keys |= crysirror_core::service::buttons::ENTER;
            }
            let held = self.state.age.held_actions(f.buttons_down);
            let s = &mut self.state;
            if age::Display::poll_text_view(s, self.catalog.get(), &mut keys)? {
                self.fresh = true;
                self.program = None;
                return Ok(VmYield::BudgetExhausted);
            }
            if age::Display::service_window(s, &mut keys)?
                && s.age.messages.input(
                    keys,
                    held,
                    s.scene.waiting,
                    s.scene.revealing.is_some(),
                    foreground,
                    dt,
                )
            {
                keys |= crysirror_core::service::buttons::ENTER;
            }
            let mut started = false;
            for (ch, looping, muted) in self.state.age.messages.starts(dt) {
                self.play_sample(h, ch, looping, muted)?;
                if self.samples.contains_key(&ch)
                    && self.state.age.read.mixer.enabled(Self::sample_category(ch))
                    && let Some(delayed) = self.state.age.messages.duck_start(ch)
                {
                    self.state.age.music.voice_start(delayed);
                    playing[(ch - 12) as usize] = true;
                    started = true;
                }
            }
            for ch in self.state.age.messages.pause_background(playing) {
                self.audio.pause(h, ch, true, 0.)?;
            }
            self.state.age.music.poll_voice(started || foreground);
            if started && !self.sync_music(h, false)? {
                return Ok(VmYield::BudgetExhausted);
            }
            let due = self.state.age.messages.due(dt, playing);
            if !due.is_empty() {
                for (channel, file) in due {
                    self.state.age.sounds.insert(channel, file);
                    if self.samples.remove(&channel).is_some() {
                        self.audio.stop(h, channel, 0.)?;
                    }
                }
                return Ok(VmYield::BudgetExhausted);
            }
            self.state.age.advance_clock(dt, keys);
            self.state.scene.dirty |= self.state.age.advance_weather(dt);
            self.state.scene.dirty |= self.state.age.sample_presentation(now, dt);
            self.live.update(&mut self.state.age.live)?;
        }
        if self.kind == Engine::Neko {
            self.state.neko.canvas = self.config.canvas;
            self.state.neko.advance(&mut self.state.scene, dt);
            if let Some(paths) = self.state.neko.title_page_assets() {
                self.neko_title_assets(h, paths, None)?;
                return Ok(VmYield::BudgetExhausted);
            }
            if let Some(slot) = self.state.neko.resume_slot() {
                bail!(
                    "Neko load requires native save slot {}",
                    i64::from(slot) + 80
                );
            }
            if self.state.neko.title_exited() {
                self.state.halted = true;
                return self.present(h, false, None, false);
            }
            if let Some(main) = self.state.neko.take_title_start() {
                let init = self.resource(h, "init.ini", &["cfg"])?;
                let (entry, _) =
                    neko::ContextState::title_config(&read(&*h.storage(self.id)?, &init)?, main)?;
                self.state.neko.script = Some(entry);
                self.state.scene = Default::default();
                self.state.pc = 0;
                self.program = None;
                self.fresh = true;
                return Ok(VmYield::BudgetExhausted);
            }
            if self.state.neko.fx.sequence_dirty() {
                self.state
                    .neko
                    .fx
                    .refresh_sequences(&mut self.state.scene, &*h.storage(self.id)?)?;
            }
            for cue in self.state.neko.fx.take_sounds() {
                self.start_sound(h, cue)?;
            }
        }
        if !modal {
            self.state.scene.animate(dt);
        }
        let s = &mut self.state;
        if self.kind == Engine::Age && !modal && age::Display::poll_interrupt(s, &mut keys)? {
            self.fresh = false;
            self.program = None;
            return Ok(VmYield::BudgetExhausted);
        }
        if !modal
            && self.kind == Engine::Neko
            && s.neko.chapter.music_active()
            && !self.audio.is_pending(0)
            && !h.audio_playing(self.id, 0)?
        {
            s.neko.chapter.music_ended();
        }
        let mut explicit_present = false;
        let mut handle_range = None;
        let mut clear_screen = false;
        if !modal
            && !finishing_range
            && !s.age.window_hidden()
            && !s.age.waiting_effects()
            && s.pj.typing.is_none()
            && (self.kind != Engine::Neko || s.neko.chapter.tick(&mut s.scene, &f, keys))
            && (self.kind != Engine::Neko || s.neko.flow_input(&mut s.scene, &f, keys)?)
            && crate::hotspot::Menu::service(s, &f, keys)?
            && {
                let choosing = s.scene.choosing;
                let was_waiting = s.scene.waiting;
                let advance = s
                    .scene
                    .resume(dt, &f, keys, self.config.canvas, &mut s.pc)?;
                if choosing && !s.scene.choosing && self.kind == Engine::Pajamas {
                    s.pj.commit_choice(s.scene.selected)?;
                }
                if self.kind == Engine::Age {
                    age::Display::publish_lines(s, false)?;
                    if let Some(job) = age::Display::take_text_cells(s, &self.bitmaps)? {
                        let fonts = h.font_library(self.id)?;
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .unwrap()
                                .spawn(move |_| Ok(Loaded::TextCells(job.render(&*fonts)?)))?,
                        );
                        return Ok(VmYield::BudgetExhausted);
                    }
                }
                if was_waiting && advance && self.kind == Engine::Age {
                    s.age.completed_page(s.module);
                    s.age.explicit_marker = false;
                    s.age.marker = None;
                    s.scene.dirty = true;
                }
                advance
            }
        {
            if self.kind == Engine::Pajamas {
                crate::pj_buttons::Groups::dispatch(&mut self.state, &f, keys)?;
            }
            for _ in 0..budget.min(4096) {
                if self.state.halted
                    || self.state.pj.typing.is_some()
                    || self.state.scene.blocked()
                    || self.state.neko.fx.blocked()
                    || self.state.menu.blocking()
                {
                    break;
                }
                let at = self.state.pc;
                let effect = self
                    .program
                    .as_ref()
                    .unwrap()
                    .step(&mut self.state)
                    .with_context(|| format!("script {} at {at:#x}", self.state.module))?;
                self.state.ops = self.state.ops.saturating_add(1);
                if self.kind == Engine::Pajamas
                    && let Some(name) = self.state.pj.weather.pending()
                {
                    let path = self.resource(h, name, &["graph", ""])?;
                    let size = h.image_size(self.id, &path)?;
                    self.state.pj.weather.bind(path, size, self.config.canvas)?;
                }
                match effect {
                    Output::Continue => {}
                    Output::PjVoicePlaying(matches) => {
                        let yes =
                            matches && (self.audio.is_pending(1) || h.audio_playing(self.id, 1)?);
                        self.state.put(0x40000000, i32::from(yes))?;
                    }
                    Output::PjStopSelected(channels, ms) => {
                        for channel in channels {
                            self.state.pj.loops.remove(&channel);
                            self.audio.stop(h, channel, ms as f32)?;
                        }
                    }
                    Output::PjVoicePause(paused) => self.audio.pause(h, 1, paused, 0.)?,
                    Output::PjSlot(req) => {
                        let fs = h.storage(self.id)?;
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .context("missing save worker")?
                                .spawn(move |_| Ok(Loaded::PjSlot(req.run(&*fs)?)))?,
                        );
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::AgeSave(req) => {
                        if !self.age_save_request(h, req)? {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::WarpPointer([x, y]) => match h.warp_pointer(self.id, x, y) {
                        Ok(()) | Err(Error::Unsupported(_)) => {}
                        Err(e) => return Err(e.into()),
                    },
                    Output::AgeSampleTime => {
                        self.state.scene.dirty |= self.state.age.resample_presentation(h.now_ms())
                    }
                    Output::AgeText(slot, text) => {
                        if let Some(dst) = self.bitmaps.get(&slot).cloned() {
                            let fonts = h.font_library(self.id)?;
                            self.pending = Some(
                                self.pool
                                    .as_ref()
                                    .context("missing AGE glyph worker")?
                                    .spawn(move |_| {
                                        Ok(Loaded::Filtered(Some(text.render(&*fonts, slot, dst)?)))
                                    })?,
                            );
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::AgeTextureMemory(dest) => {
                        let bytes = self.state.age.texture_memory(&self.bitmaps);
                        for (k, v) in dest.into_iter().zip(bytes) {
                            self.state.put(k, v)?;
                        }
                    }
                    Output::AgeModule(file) => {
                        let name = self
                            .catalog
                            .get()
                            .context("missing AGE module catalog")?
                            .member_name(file)?;
                        self.state.age.agerc.load(&name)?;
                    }
                    Output::AgeEdit(mut dialog) => {
                        let next = dialog.open(h, self.id, self.config.canvas, &self.shown)?;
                        self.edit = Some(dialog);
                        self.submit_layers(h, next)?;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::NekoSlash(name, sound) => {
                        let path = self.neko_image(h, &name)?;
                        self.state.neko.fx.slash_path = Some(path);
                        let mut paths = self
                            .state
                            .neko
                            .fx
                            .slash_assets()
                            .into_iter()
                            .map(|name| self.resource(h, &name, &[""]))
                            .collect::<Result<Vec<_>>>()?;
                        let fs = h.storage(self.id)?;
                        if sound.is_empty() {
                            let raw = self.resource(h, &name, &[""])?;
                            self.state.neko.fx.slash_sizes(&*fs, &raw, &paths)?;
                            let flares = paths.get(4..6).context("missing slash flare pair")?;
                            self.state.neko.fx.slash_flare_size([
                                neko::size(&*fs, &flares[0])?,
                                neko::size(&*fs, &flares[1])?,
                            ])?;
                        }
                        for path in &mut paths {
                            *path = neko::ContextState::flow_image(&*fs, std::mem::take(path))?;
                        }
                        self.state.neko.fx.bind_slash_assets(paths)?;
                        if !sound.is_empty() {
                            let se = self.resource(h, &sound, &[""])?;
                            self.audio.begin(
                                h,
                                AudioRequest::PlayAsset {
                                    channel: 1024,
                                    source: AudioAsset {
                                        path: VfsPath::new(Mount::Asset, &se)?,
                                        frame_limit: None,
                                    },
                                    intro: None,
                                    parameters: AudioParameters {
                                        gain: 1.,
                                        pan: 0.5,
                                        bus: PcmBus::Sfx,
                                        ..Default::default()
                                    },
                                },
                            )?;
                        }
                    }
                    Output::NekoPanel(_) | Output::NekoChapter(_) => {
                        let chapter = matches!(&effect, Output::NekoChapter(_));
                        let mut paths = match effect {
                            Output::NekoPanel(v) | Output::NekoChapter(v) => v,
                            _ => unreachable!(),
                        };
                        for (i, p) in paths.iter_mut().enumerate() {
                            if i == 2 && !chapter {
                                if !p.is_empty() {
                                    *p = self.find_resource(h, p, &[""])?.unwrap_or_default();
                                }
                            } else {
                                *p = self.resource(h, p, &[""])?;
                            }
                        }
                        let fs = h.storage(self.id)?;
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .context("missing slide panel worker")?
                                .spawn(move |_| {
                                    let mut sizes = [[0; 2]; 3];
                                    for (path, size) in paths.iter_mut().zip(&mut sizes) {
                                        if !path.is_empty() {
                                            *size = neko::size(&*fs, path)?;
                                            *path = neko::ContextState::flow_image(
                                                &*fs,
                                                std::mem::take(path),
                                            )?;
                                        }
                                    }
                                    Ok(if chapter {
                                        Loaded::NekoChapter(paths, sizes)
                                    } else {
                                        Loaded::NekoPanel(paths, sizes)
                                    })
                                })?,
                        );
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::NekoChoice(name) => {
                        let path = self.resource(h, &name, &[""])?;
                        let fs = h.storage(self.id)?;
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .context("missing selection worker")?
                                .spawn(move |_| {
                                    let size = neko::size(&*fs, &path)?;
                                    let path = neko::ContextState::flow_image(&*fs, path)?;
                                    Ok(Loaded::NekoChoice(
                                        path,
                                        size,
                                        neko::ContextState::choice_names(&*fs)?,
                                    ))
                                })?,
                        );
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::NekoReturn(view) => {
                        let init = self.resource(h, "init.ini", &["cfg"])?;
                        self.neko_title_assets(
                            h,
                            neko::ContextState::return_assets(view)?,
                            Some(init),
                        )?;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::NekoCredits => {
                        let fs = h.storage(self.id)?;
                        self.pending =
                            Some(self.pool.as_ref().context("missing staff worker")?.spawn(
                                move |_| {
                                    Ok(Loaded::NekoCredits(neko::ContextState::credit_names(&*fs)?))
                                },
                            )?);
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::Frame => break,
                    Output::ClearTarget => {
                        if let Some(slot) = self.state.age.target {
                            let size = self
                                .bitmaps
                                .get(&slot)
                                .context("unallocated AGE target")?
                                .size;
                            let image = agf::Bitmap {
                                size,
                                rgba: vec![0; size[0] as usize * size[1] as usize * 4].into(),
                            };
                            self.replace_pixels(h, slot, image)?;
                            continue;
                        }
                        clear_screen = true;
                        explicit_present = true;
                        self.state.scene.dirty = true;
                        break;
                    }
                    Output::PresentRange(first, count) => {
                        explicit_present = true;
                        handle_range = Some((first, count));
                        break;
                    }
                    Output::Present => {
                        explicit_present = true;
                        break;
                    }
                    Output::AgeLive(load) => {
                        self.prepare_live(h, load)?;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::LoadMesh => return Ok(VmYield::BudgetExhausted),
                    Output::MixerChanged(category) => {
                        if !self.apply_mixer(h, category)? {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::AdvanceMusic(blocks) => {
                        if self.bgm.is_some() {
                            self.music_seek = Some(MusicSeek::Blocks(blocks));
                            if !self.poll_music_seek(h)? {
                                return Ok(VmYield::BudgetExhausted);
                            }
                        }
                    }
                    Output::Music(restart) => {
                        if !self.sync_music(h, restart)? {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::ChannelFade(ch, command) => {
                        let playing = self.audio.is_pending(ch) || h.audio_playing(self.id, ch)?;
                        if self.fades[ch as usize].command(command, playing) {
                            self.publish_fade(h, ch)?;
                        }
                    }
                    Output::MusicFade(target, ms, early) => {
                        let playing = self.audio.is_pending(11) || h.audio_playing(self.id, 11)?;
                        let restart = self.state.age.music.arm(target, ms, playing, early);
                        if !self.sync_music(h, restart)? {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::Restart => {
                        self.detach_range(h, 0, u32::MAX)?;
                        self.bgm = None;
                        if self.ds.music.take().is_some() {
                            self.stop_samples.push(11);
                        }
                        self.ds.voice_gain = None;
                        self.fades.fill(Default::default());
                        self.slots.clear();
                        self.bitmaps.clear();
                        self.stop_samples
                            .extend(std::mem::take(&mut self.samples).into_keys());
                        self.retire.extend(
                            std::mem::take(&mut self.surfaces)
                                .into_values()
                                .map(|(p, _)| p),
                        );
                        self.audio.shutdown(h)?;
                        self.program = None;
                        self.fresh = true;
                        break;
                    }
                    Output::Font(key, query) => {
                        if self.fonts.is_none() {
                            self.fonts = Some(h.font_library(self.id)?.catalog()?);
                        }
                        query.execute(self.fonts.as_deref().unwrap(), &mut self.state, key)?;
                    }
                    Output::ReloadLegacySounds => {
                        for slot in 0..10 {
                            if self.samples.remove(&slot).is_some() {
                                self.audio.stop(h, slot, 0.)?;
                            }
                        }
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::ResetVoices => {
                        for slot in 12..=14 {
                            self.fades[slot as usize] = Default::default();
                            if self.samples.contains_key(&slot) {
                                self.audio.stop(h, slot, 0.)?;
                            }
                        }
                    }
                    Output::ResetSfx(slot) => {
                        self.fades[slot as usize] = Default::default();
                        if self.samples.remove(&slot).is_some() {
                            self.audio.stop(h, slot, 0.)?;
                        }
                        if self.state.age.sounds.contains_key(&slot) {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::StartSfx(channel, looping) if self.fixed_sound_buffers() => {
                        // The caller checks the SE switch, even for BGM and voice.
                        if self.state.age.read.mixer.enabled(2) {
                            if channel < 10 && self.samples.contains_key(&channel) {
                                self.play_sample(h, channel, looping, false)?;
                            } else if let Some(request) = self.ds.restart(
                                channel,
                                looping,
                                self.samples.get(&12),
                                self.sample_level(12),
                            ) {
                                if channel == 11 {
                                    self.audio.begin(h, request)?;
                                    if let Some((_, paused, _)) = &mut self.bgm {
                                        *paused = false;
                                    }
                                } else {
                                    h.submit_audio(self.id, request)?;
                                }
                            } else {
                                eprintln!("AGE dsPlay: no sound loaded on channel {channel}");
                            }
                        }
                    }
                    Output::StartSfx(channel, looping) => {
                        if self.state.age.read.legacy.wave_out() {
                            for slot in 0..10 {
                                if self.samples.contains_key(&slot) {
                                    self.audio.stop(h, slot, 0.)?;
                                }
                            }
                        }
                        self.play_sample(h, channel, looping, false)?
                    }
                    Output::VoicePlaying(key) => {
                        let mut active = [false; 3];
                        for (n, v) in active.iter_mut().enumerate() {
                            let ch = n as u32 + 12;
                            *v = self.samples.contains_key(&ch) && h.audio_playing(self.id, ch)?;
                        }
                        self.state
                            .put(key, i32::from(self.state.age.messages.foreground(active)))?;
                    }
                    Output::Playing(key, channel) => {
                        let loaded = self.samples.contains_key(&channel)
                            || (channel == 11 && self.ds.music.is_some());
                        let playing = loaded && h.audio_playing(self.id, channel)?;
                        self.state.put(key, playing as i32)?;
                    }
                    Output::VoicePan(channel, pan) => {
                        if self.samples.contains_key(&channel)
                            && h.audio_playing(self.id, channel)?
                        {
                            let balance = if pan == 0 {
                                0.5
                            } else {
                                let quiet = 0.5 * 10f32.powf(-pan.abs() as f32 / 2000.);
                                if pan > 0 { 1. - quiet } else { quiet }
                            };
                            h.submit_audio(
                                self.id,
                                AudioRequest::SetPan {
                                    channel,
                                    pan: balance,
                                    fade_ms: 0.,
                                },
                            )?;
                        }
                    }
                    Output::Autorun => {
                        if let Some(catalog) = self.catalog.get()
                            && age::run_appends(&mut self.state, catalog.autorun())?
                        {
                            self.program = None;
                            break;
                        }
                    }
                    Output::Preload(slot, module) => {
                        let catalog = self.catalog.clone();
                        let fs = h.storage(self.id)?;
                        self.pending = Some(self.pool.as_ref().context("missing loader")?.spawn(
                            move |_| {
                                let script = age::Script::load(
                                    &*fs,
                                    catalog.get().context("missing script directory")?,
                                    module,
                                )?;
                                Ok(Loaded::Slot(slot, module, Arc::new(script)))
                            },
                        )?);
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::Unload(slot) => {
                        self.slots.remove(&slot);
                    }
                    Output::TextureSize(slot, dest) => {
                        let size = self.bitmaps.get(&slot).map_or([0, 0], |b| b.size);
                        for (k, v) in dest.into_iter().zip(size) {
                            self.state.put(k, v as i32)?;
                        }
                    }
                    Output::Size(slot, dest) => {
                        let [w, h] = self
                            .bitmaps
                            .get(&slot)
                            .map(|image| image.size)
                            .unwrap_or(if slot < 3 { self.config.canvas } else { [0, 0] });
                        for (key, value) in dest.into_iter().zip([w, h, 0]) {
                            self.state.put(key, value as i32)?;
                        }
                    }
                    Output::FreeSurfaces(first, last) => self.free_surfaces(h, first, last)?,
                    Output::Filter(f) => {
                        let a = f.args[0] as u32;
                        let b = f.args[1] as u32;
                        if let (Some(src), Some(dst)) =
                            (self.bitmaps.get(&a).cloned(), self.bitmaps.get(&b).cloned())
                        {
                            let opaque = self.state.age.render_targets.contains(&a);
                            let target = self.state.age.render_targets.contains(&b);
                            self.pending = Some(
                                self.pool
                                    .as_ref()
                                    .context("missing AGE filter worker")?
                                    .spawn(move |_| {
                                        Ok(Loaded::Filtered(f.apply(&src, dst, opaque, target)?))
                                    })?,
                            );
                            return Ok(VmYield::BudgetExhausted);
                        } else {
                            eprintln!("AGE: surface filter {:#x} missing image {a} or {b}", f.op);
                        }
                    }
                    Output::Mosaic(args) => {
                        let opaque = self.state.age.render_targets.contains(&(args[0] as u32));
                        if let Some(image) = agf::Bitmap::mosaic_copy(&self.bitmaps, args, opaque)?
                        {
                            self.replace_pixels(h, args[1] as u32, image)?;
                        } else {
                            eprintln!("AGE: MosaicTexture refused {args:?}");
                        }
                    }
                    Output::Mirror(slot, horizontal, vertical) => {
                        if let Some(mut image) = self.bitmaps.get(&slot).cloned() {
                            if horizontal {
                                image.flip(true);
                            }
                            if vertical {
                                image.flip(false);
                            }
                            self.replace_pixels(h, slot, image)?;
                        }
                    }
                    Output::Flip(slot, horizontal) => {
                        if let Some(mut image) = self.bitmaps.get(&slot).cloned() {
                            image.flip(horizontal);
                            self.replace_pixels(h, slot, image)?;
                        }
                    }
                    Output::NekoParticles(slot, names) => {
                        let fs = h.storage(self.id)?;
                        let mut paths = Vec::with_capacity(names.len());
                        let mut sizes = Vec::with_capacity(names.len());
                        for name in names {
                            let path = self.resource(h, &name, &["graph", ""])?;
                            sizes.push(neko::size(&*fs, &path)?.map(|v| v as u32));
                            paths.push(neko::ContextState::flow_image(&*fs, path)?);
                        }
                        self.state.neko.fx.bind_particles(slot, paths, sizes)?;
                        self.state.scene.dirty = true;
                    }
                    Output::NekoText(slot) => {
                        self.state
                            .neko
                            .measure_text(h, slot, &mut self.state.scene)?
                    }
                    Output::NekoMovie(slot, name) => {
                        let mut asset = self.find_resource(h, &name, &["movie", ""])?;
                        if asset.is_none() && name.ends_with(".wmv") {
                            asset = self.find_resource(
                                h,
                                name.trim_end_matches(".wmv"),
                                &["movie", ""],
                            )?;
                        }
                        let asset = asset.with_context(|| format!("missing Neko movie {name}"))?;
                        self.state.neko.begin_movie(h, self.id, slot, asset)?;
                        self.state.scene.dirty = true;
                        break;
                    }
                    Output::ToggleMoviePause(id) => self.toggle_movie_pause(h, id)?,
                    Output::AgeKeepAlpha(slot, rect) => self.age_keep_alpha(h, slot, rect)?,
                    Output::AgeScreen(full) => {
                        if self.age_screen(h, full)? {
                            self.program = None;
                            break;
                        }
                        if !self.sync_age_background(h)? {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::AgeBackground => {
                        if !self.sync_age_background(h)? {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::AgeResize(size) => {
                        let dpi = h
                            .window_dpi(self.id)?
                            .context("AGE resize needs window DPI")?;
                        let geometry = h
                            .window_geometry(self.id)?
                            .context("AGE resize needs client geometry")?;
                        let display = h
                            .display_info()
                            .context("AGE resize needs monitor dimensions")?;
                        let full = self
                            .state
                            .age
                            .effective_fullscreen(h.window_fullscreen(self.id)?);
                        if let Some(plan) = age::resize::plan(size, dpi, geometry, display, full)? {
                            let entered = plan.leave_fullscreen && self.age_screen(h, false)?;
                            h.submit_engine(self.id, 1, &plan.commands()?)?;
                            self.profile
                                .as_mut()
                                .context("AGE resize without profile")?
                                .window_size = Some(plan.size);
                            self.flush = true;
                            if entered {
                                self.program = None;
                                break;
                            }
                            if !self.sync_age_background(h)? {
                                return Ok(VmYield::BudgetExhausted);
                            }
                        }
                    }
                    Output::AgeLock(slot, lock) => self.age_lock(h, slot, lock)?,
                    Output::RotateAge(r) => {
                        if let Some((slot, image)) = r.apply(&self.bitmaps)? {
                            self.replace_pixels(h, slot, image)?;
                        }
                    }
                    Output::Reveal(pattern) => {
                        let pattern = pattern.with_area(self.state.age.transition_area);
                        if let Some(reveal) = pattern.begin(&self.bitmaps, self.config.canvas)? {
                            let job = if reveal.legacy {
                                self.replace_pixels(h, 1, reveal.scratch_image())?;
                                None
                            } else if reveal.done() {
                                None
                            } else {
                                Some(h.begin_frame_capture(self.id)?)
                            };
                            self.reveal = Some((reveal, job));
                            return self.tick_reveal(h, 0, false);
                        }
                    }
                    Output::Fade(fade, skip) => {
                        let fade = fade.with_area(self.state.age.transition_area);
                        let t = fade.capture(&self.bitmaps, self.config.canvas)?;
                        if t.mosaic && !t.legacy {
                            let [from, to] = t.copies();
                            let blank = agf::Bitmap {
                                size: from.size,
                                rgba: vec![0; from.rgba.len()].into(),
                            };
                            self.replace_pixels(h, 36, from)?;
                            self.replace_pixels(h, 37, to)?;
                            self.replace_pixels(h, 32, blank)?;
                        } else if let Some(scratch) = t.scratch(skip) {
                            self.replace_pixels(h, 32, scratch)?;
                        }
                        let legacy = t.legacy;
                        self.transition = Some(t);
                        self.tick_fade(h, 0, skip)?;
                        if !legacy {
                            return Ok(VmYield::BudgetExhausted);
                        }
                        break;
                    }
                    Output::AgeResident(slot) => {
                        let image = self
                            .bitmaps
                            .get(&slot)
                            .context("missing AGE resident surface")?
                            .clone();
                        self.publish_surface(h, slot, image)?;
                    }
                    Output::AgeMask(file, b) => {
                        let Some(agf::Blend::Pair(other, _, _)) = b.blend else {
                            bail!("missing mask base")
                        };
                        let image = |slot| {
                            self.bitmaps
                                .get(&slot)
                                .cloned()
                                .context("missing AGE mask image")
                        };
                        let (src, other, dst) =
                            (image(b.source)?, image(other)?, image(b.destination)?);
                        let clips = self.state.age.clips.clone();
                        let catalog = self.catalog.clone();
                        let masks = self.age_masks.clone();
                        let fs = h.storage(self.id)?;
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .context("missing AGE mask worker")?
                                .spawn(move |_| {
                                    let cat =
                                        catalog.get().context("missing AGE mask directory")?;
                                    let alpha = masks.get(file, || cat.read_member(&*fs, file))?;
                                    Ok(Loaded::Filtered(alpha.blend(&src, &other, dst, b, clips)?))
                                })?,
                        );
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::Blit(_) | Output::AgeDigits(_) => {
                        let (mut b, rest) = match effect {
                            Output::Blit(b) => (b, Vec::new()),
                            Output::AgeDigits(mut digits) => {
                                if digits.is_empty() {
                                    continue;
                                }
                                (digits.remove(0), digits)
                            }
                            _ => unreachable!(),
                        };
                        let canvas = self.config.canvas;
                        let resolve = |slot| -> Result<agf::Bitmap> {
                            if let Some(img) = self.bitmaps.get(&slot) {
                                return Ok(img.clone());
                            }
                            ensure!(
                                slot < 3 && canvas[0] as u64 * canvas[1] as u64 <= 16 << 20,
                                "missing surface {slot}"
                            );
                            Ok(agf::Bitmap {
                                size: canvas,
                                rgba: vec![0; (canvas[0] * canvas[1] * 4) as usize].into(),
                            })
                        };
                        let other = match b.blend {
                            Some(agf::Blend::Pair(k, _, _)) => Some(resolve(k)?),
                            _ => None,
                        };
                        let src = resolve(b.source)?;
                        let mut dst = resolve(b.destination)?;
                        if b.present {
                            b.src = src.bounds();
                            b.dst = dst.bounds();
                        }
                        let age = &mut self.state.age;
                        let slot = b.destination;
                        age.front |= slot == 0;
                        age.sources.entry(slot).or_insert(u32::MAX);
                        age.fills.remove(&slot);
                        if let Some((name, _)) = self.surfaces.remove(&slot) {
                            self.retire.push(name);
                        }
                        let mut params = age::Display::default();
                        params.clips = age.clips.clone();
                        params.keys = age.keys.clone();
                        params.copy_plane(age, b.source);
                        self.pending =
                            Some(self.pool.as_ref().context("missing blit worker")?.spawn(
                                move |_| {
                                    dst.blit(&src, other.as_ref(), b, &params);
                                    for digit in rest {
                                        ensure!(
                                            digit.destination == slot && digit.source == b.source,
                                            "inconsistent digit slots"
                                        );
                                        if digit.source == slot {
                                            let current = dst.clone();
                                            dst.blit(&current, None, digit, &params);
                                        } else {
                                            dst.blit(&src, None, digit, &params);
                                        }
                                    }
                                    Ok(Loaded::Raster(slot, dst))
                                },
                            )?);
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::Fill(slot, rect) => {
                        let display = &mut self.state.age;
                        if display
                            .staging
                            .fill(slot, rect, display.tiles.get(&slot).copied())
                        {
                            continue;
                        }
                        if slot <= 2 && !display.sources.contains_key(&slot) {
                            display.sources.insert(slot, u32::MAX);
                            display.blank.insert(slot, self.config.canvas);
                        }
                        ensure!(
                            display.sources.contains_key(&slot),
                            "missing surface {slot}"
                        );
                        display.front |= slot == 0;
                        let fills = display.fills.entry(slot).or_default();
                        let size = display
                            .blank
                            .get(&slot)
                            .copied()
                            .or_else(|| self.surfaces.get(&slot).map(|s| s.1))
                            .context("missing picture dimensions")?;
                        if rect[0] == 0
                            && rect[1] == 0
                            && rect[2] >= size[0] as i32
                            && rect[3] >= size[1] as i32
                        {
                            fills.clear();
                        }
                        ensure!(fills.len() < 256, "picture fill history limit");
                        fills.push(rect);
                        if let Some((old, _)) = self.surfaces.remove(&slot) {
                            self.retire.push(old);
                        }
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::PrepareTransition(slot) => {
                        // A following object binding can see the target before presentation.
                        if self.state.age.prepare_transition(
                            slot,
                            &self.bitmaps,
                            self.config.canvas,
                        )? && self.queue_surface(h, slot, u32::MAX)?
                        {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::Surface(slot, file) => {
                        if self.queue_surface(h, slot, file)? {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::Profile(key, save, string) => {
                        let prof = self.profile.as_mut().context("missing AGE profile")?;
                        if save {
                            if string {
                                prof.strings.insert(
                                    key,
                                    self.state.strings.get(&key).cloned().unwrap_or_default(),
                                );
                            } else {
                                prof.ints
                                    .insert(key, self.state.ints.get(&key).copied().unwrap_or(0));
                            }
                            self.flush = true;
                        } else if string {
                            self.state
                                .strings
                                .insert(key, prof.strings.get(&key).cloned().unwrap_or_default());
                        } else {
                            self.state
                                .put(key, prof.ints.get(&key).copied().unwrap_or(0))?;
                        }
                    }
                    Output::Switch | Output::EnterScript => {
                        // A zero return address can be the caller's end sentinel.
                        self.fresh = matches!(effect, Output::EnterScript);
                        self.program = None;
                        break;
                    }
                    Output::Transition(kind, ms) if self.kind == Engine::Neko => {
                        self.state.neko.prepare_entry_maps(
                            h,
                            self.id,
                            &mut self.retire,
                            &self.state.scene,
                        )?;
                        self.state.neko.media_transition(
                            &mut self.state.scene,
                            kind,
                            ms,
                            &self.shown,
                        );
                    }
                    Output::Transition(kind, ms) => self.state.pj.ui.text_transition(
                        &mut self.state.scene,
                        kind,
                        ms,
                        &self.shown,
                    ),
                    Output::MaskTransition(name, ms) => {
                        let asset = if name.contains('.') {
                            self.resource(h, &name, &["graph", ""])?
                        } else {
                            self.with_extensions(h, &name, &["graph", ""], &["epa", "tga"])?
                                .with_context(|| format!("missing PJADV transition map {name}"))?
                        };
                        self.state
                            .pj
                            .ui
                            .text_transition(&mut self.state.scene, 1, ms, &self.shown);
                        self.state.scene.mask = Some(asset);
                    }
                    Output::Wipe(name, ms) => {
                        let mask = self.resource(h, &name, &[""])?;
                        self.state.neko.prepare_entry_maps(
                            h,
                            self.id,
                            &mut self.retire,
                            &self.state.scene,
                        )?;
                        self.state
                            .neko
                            .media_transition(&mut self.state.scene, 2, ms, &self.shown);
                        self.state.scene.mask = Some(mask);
                    }
                    Output::Stop(channel, fade) => {
                        self.state.pj.loops.remove(&channel);
                        self.state.neko.channels.remove(&channel);
                        self.state.neko.pans.remove(&channel);
                        self.audio.stop(h, channel, fade as f32)?;
                    }
                    Output::PjGain(bus) => self.pj_gain(h, bus)?,
                    Output::StopEffects(ms) => {
                        self.state.pj.loops.retain(|&ch, _| ch == 0);
                        for channel in self.state.pj.active_effects() {
                            self.audio.stop(h, channel, ms as f32)?;
                        }
                    }
                    Output::StopGroup(base, fade) => {
                        let g = &mut self.state.neko;
                        for channel in g.channels.clone() {
                            if base == 0
                                || (channel & !255) == base
                                || (base == 512 && channel == 1)
                            {
                                self.audio.stop(h, channel, fade as f32)?;
                                g.channels.remove(&channel);
                                g.pans.remove(&channel);
                            }
                        }
                    }
                    Output::Mix(channel, volume, level, fade) => {
                        if volume {
                            self.audio
                                .gain(h, channel, level as f32 / 100., fade as f32)?;
                        } else if self.audio.is_pending(channel) {
                            self.state.neko.pans.insert(channel, (level, fade));
                        } else {
                            h.submit_audio(
                                self.id,
                                AudioRequest::SetPan {
                                    channel,
                                    pan: (level + 100) as f32 / 200.,
                                    fade_ms: fade as f32,
                                },
                            )?;
                        }
                    }
                    Output::NekoMusicPause(paused) | Output::PjMusicPause(paused) => {
                        self.audio.pause(h, 0, paused, 0.)?
                    }
                    Output::PjMusic(..)
                    | Output::Audio(..)
                    | Output::Pan(..)
                    | Output::Sound(..) => self.start_sound(h, effect)?,
                    Output::Sand(args) => {
                        let mut paths = [String::new(), String::new(), String::new()];
                        for (i, path) in paths.iter_mut().enumerate() {
                            *path = self.neko_image(h, &format!("parts/0_000_{i:03}.bmp"))?;
                        }
                        self.state
                            .neko
                            .set_sand(Some(neko::Sand::start(paths, args)?));
                        self.state.scene.dirty = true;
                    }
                    Output::ThumbRead(slot, index, blank) => {
                        let dimensions = self.state.pj.thumbnail_size.unwrap_or([160, 90]);
                        let fs = h.storage(self.id)?;
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .context("missing thumbnail worker")?
                                .spawn(move |_| {
                                    Ok(Loaded::Thumbnail(
                                        slot,
                                        pj_thumb::load(&*fs, index, blank, dimensions)?,
                                    ))
                                })?,
                        );
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::ThumbWrite(slot, index) => {
                        let Some(image) = self.state.pj.thumbnails.0.get(&slot).cloned() else {
                            ensure!(
                                !self.state.scene.pictures.contains_key(&slot),
                                "writing ordinary picture as thumbnail is unsupported"
                            );
                            self.state.put(0x40000000, 0)?;
                            continue;
                        };
                        let path = pj_thumb::path(index)?;
                        let fs = h.storage(self.id)?;
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .context("missing thumbnail worker")?
                                .spawn(move |_| {
                                    let data = pj_thumb::encode(&image)?;
                                    Ok(Loaded::ThumbWritten(fs.write_atomic(&path, &data).is_ok()))
                                })?,
                        );
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::GraphicWrite(handle, index) => {
                        let writer = self.state.pj.graphic.writer(handle)?;
                        let dimensions = self.state.pj.thumbnail_size.unwrap_or([160, 90]);
                        let fs = h.storage(self.id)?;
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .context("missing thumbnail worker")?
                                .spawn(move |_| {
                                    writer.write(&*fs, index, dimensions)?;
                                    Ok(Loaded::GraphicWritten)
                                })?,
                        );
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::GraphicTransfer(path, op) => {
                        self.decode_graphic(h, path, GraphicTarget::Transfer(op))?;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::ObjectCopy(handle, dest) => {
                        let pj = &mut self.state.pj;
                        let slot = pj.planes.slot(dest);
                        if pj.graphic.copy_to(&mut pj.thumbnails, handle, slot)? {
                            self.state.scene.dirty = true;
                            continue;
                        }
                        if let Some(path) = self.state.scene.pictures.get(&slot).cloned() {
                            if pj.graphic.contains(handle) {
                                let op = pajamas::graphic::Transfer::Write { id: handle, slot };
                                self.decode_graphic(h, path, GraphicTarget::Transfer(op))?;
                                return Ok(VmYield::BudgetExhausted);
                            }
                            ensure!(
                                !pj.objects.contains_key(&handle),
                                "graphic not restored for layer copy"
                            );
                        }
                        let Some(path) = pj.objects.get(&handle).cloned() else {
                            continue;
                        };
                        if !pj.thumbnails.0.contains_key(&slot) {
                            continue;
                        }
                        let size = h.image_size(self.id, &path)?;
                        let input = ImageInput::Asset {
                            path,
                            size,
                            fingerprint: None,
                        };
                        let job = h
                            .image_metadata(self.id)?
                            .begin_process(input, Arc::from(&b"[]"[..]))?;
                        self.thumb_job = Some((GraphicTarget::Thumb(slot), job));
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::GraphicText(run) => {
                        let job = run.begin(h, self.id)?;
                        self.thumb_job = Some((GraphicTarget::Text(run), job));
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::PjCapture(req) => {
                        let canvas = self.config.canvas;
                        let mut layers = self.picture_layers(h, canvas)?;
                        self.state.pj.decorate(&self.state.scene, &mut layers);
                        let mut pending =
                            Box::new(pajamas::capture::Pending::new(req, canvas, layers)?);
                        let job = pending.next(h, self.id, &mut self.retire)?;
                        self.thumb_job = Some((GraphicTarget::Capture(pending), job));
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::GraphicStamp(handle, name, x, y) => {
                        let Some(path) =
                            self.with_extensions(h, &name, &["graph", ""], &["epa", "tga", "bmp"])?
                        else {
                            // 460026..460068: missing stamps leave the destination and RET alone.
                            continue;
                        };
                        self.decode_graphic(h, path, GraphicTarget::Stamp(handle, [x, y]))?;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::GraphicObject(handle, name) => {
                        // LYRSADV 0x4541e9 tries .epa then .tga and .bmp for a
                        // graphic with neither an explicit suffix nor a definition.
                        let Some(path) =
                            self.with_extensions(h, &name, &["graph", ""], &["epa", "tga", "bmp"])?
                        else {
                            self.state.put(0x40000000, 0)?;
                            continue;
                        };
                        ensure!(
                            self.state.pj.objects.len() < 4096
                                || self.state.pj.objects.contains_key(&handle),
                            "graphic object limit"
                        );
                        self.decode_graphic(h, path.clone(), GraphicTarget::Object(handle, path))?;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::Windowed(out) => {
                        let full = self
                            .state
                            .age
                            .effective_fullscreen(h.window_fullscreen(self.id)?);
                        self.state.put(out, i32::from(!full))?;
                    }
                    Output::FieldRegister(file, args) => {
                        if let Some(path) =
                            self.with_extensions(h, &file, &["graph", ""], &["epa", "tga", "bmp"])?
                        {
                            let size = h.image_size(self.id, &path)?;
                            self.state.pj.register_emitter(file, path, size, &args)?;
                            self.state.put(0x40000000, args[0])?;
                        } else {
                            self.state.put(0x40000000, 0)?;
                        }
                    }
                    Output::Foreground(foreground) => h.submit_engine(
                        self.id,
                        1,
                        &serde_json::to_vec(
                            &json!({"ui":[{"op":"set_window_foreground","foreground":foreground}]}),
                        )?,
                    )?,
                    Output::PjWindow(cmd) => h.submit_engine(self.id, 1, &cmd.commands()?)?,
                    Output::Fullscreen(set) => {
                        let current = h.window_fullscreen(self.id)?.unwrap_or(false);
                        if let Some(enabled) = set {
                            if enabled != current {
                                h.submit_engine(
                                    self.id,
                                    1,
                                    &serde_json::to_vec(
                                        &json!({"ui":[{"op":"set_fullscreen","enabled":enabled}]}),
                                    )?,
                                )?;
                            }
                        } else {
                            self.state
                                .put(0x40000000, if current { i32::MIN } else { 0 })?;
                        }
                    }
                    Output::SurfaceMovie(spec) => {
                        ensure!(
                            spec.legacy_by_name.is_some() || self.surfaces.contains_key(&spec.slot),
                            "AGE movie surface {} not ready",
                            spec.slot
                        );
                        let fs = h.storage(self.id)?;
                        let catalog = self.catalog.clone();
                        self.pending =
                            Some(self.pool.as_ref().context("missing media worker")?.spawn(
                                move |cancel| {
                                    Ok(Loaded::Movie(movies::Opened::prepare(
                                        catalog.get().context("missing AGE catalog")?,
                                        &*fs,
                                        spec,
                                        &cancel,
                                    )?))
                                },
                            )?);
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::MovieQuery(key, id, property) => {
                        let value = self.movie_query(h, id, property)?;
                        self.state.put(key, value)?
                    }
                    Output::MovieControl(id, value, rate) => {
                        self.control_movie(h, id, value, rate)?
                    }
                    Output::Movie(name, stop_music) => {
                        if stop_music {
                            self.audio.stop(h, 0, 0.)?;
                            self.state.pj.loops.remove(&0);
                        }
                        // tsadv 0x4034d0 returns to the caller on an absent
                        // movie. Keep decode and I/O failures observable.
                        if let Some(asset) = self.find_resource(h, &name, &["movie", ""])? {
                            let path = h.media_request(
                                self.id,
                                MediaRequest::Play {
                                    id: MOVIE,
                                    asset,
                                    looping: false,
                                    audio: true,
                                    gain: self.state.pj.movie_gain(),
                                },
                            )?;
                            self.movie = Some(path.relative().to_string());
                            self.state.scene.dirty = true;
                            break;
                        }
                    }
                    Output::StopMovie => {
                        if self.movie.take().is_some() {
                            h.media_request(self.id, MediaRequest::Stop { id: MOVIE })?;
                            self.state.scene.dirty = true;
                        }
                    }
                    Output::WaitMark(id, name, origin, atlas) => {
                        self.load_mark(h, id, name, origin, atlas)?;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::ButtonImages(slot, name, size) => {
                        let path = self.resource(h, &name, &["graph", ""])?;
                        let fs = h.storage(self.id)?;
                        self.pending = Some(self.pool.as_ref().unwrap().spawn(move |_| {
                            Ok(Loaded::ButtonImages(
                                slot,
                                crate::pj_buttons::images(&read(&*fs, &path)?, size)?,
                            ))
                        })?);
                        return Ok(VmYield::BudgetExhausted);
                    }
                    Output::NekoCg(name, retry) => {
                        let folders = &["graph", ""];
                        let path = match self.find_resource(h, &name, folders)? {
                            Some(path) => path,
                            None => {
                                let retry = retry.with_context(|| format!("missing CG {name}"))?;
                                self.resource(h, &retry, folders).with_context(|| format!("missing CG {name} and {retry}"))?
                            }
                        };
                        self.load_picture_at(h, 102, name, path)?;
                        if self.sizing.is_some() {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                    Output::Picture(slot, name) => {
                        self.load_picture(h, slot, name)?;
                        if self.sizing.is_some() {
                            return Ok(VmYield::BudgetExhausted);
                        }
                    }
                }
                if self.kind == Engine::Age {
                    if let Some(job) =
                        age::Display::take_text_cells(&mut self.state, &self.bitmaps)?
                    {
                        let fonts = h.font_library(self.id)?;
                        self.pending = Some(
                            self.pool
                                .as_ref()
                                .unwrap()
                                .spawn(move |_| Ok(Loaded::TextCells(job.render(&*fonts)?)))?,
                        );
                        return Ok(VmYield::BudgetExhausted);
                    }
                }
            }
        }
        if self.pending.is_none()
            && self.sizing.is_none()
            && let Some(Program::Pajamas(script)) = &self.program
            && let Some(Output::Picture(slot, name)) = script.pending_speaker(&mut self.state)?
        {
            self.load_picture(h, slot, name)?;
            return Ok(VmYield::BudgetExhausted);
        }
        if self.pending.is_none()
            && let Some(Program::Pajamas(script)) = &self.program
            && let Some(req) = script.system_flush(&mut self.state)?
        {
            let fs = h.storage(self.id)?;
            self.pending = Some(
                self.pool
                    .as_ref()
                    .context("missing PJ system worker")?
                    .spawn(move |_| Ok(Loaded::PjSlot(req.run(&*fs)?)))?,
            );
            if self.state.halted {
                return Ok(VmYield::BudgetExhausted);
            }
        }
        if self.pending.is_none()
            && let Some(Program::Pajamas(script)) = &self.program
            && let Some(Output::WaitMark(id, name, origin, atlas)) =
                script.wait_mark(&self.state)?
        {
            self.load_mark(h, id, name, origin, atlas)?;
        }
        // Scripts can set the reveal speed temporarily for a group of
        // labels and restore it before yielding. Coalesce those writes.
        if (self.flush
            || self.state.age.read.dirty
            || self
                .profile
                .as_ref()
                .is_some_and(|p| p.last_settings != self.state.age.read.settings()))
            && let Some(mut profile) = self.profile.take()
        {
            self.state.age.read.dirty = false;
            profile.play_seconds = self.state.age.saves.play_seconds();
            profile.read = std::mem::take(&mut self.state.age.read);
            let fs = h.storage(self.id)?;
            self.pending = Some(self.pool.as_ref().unwrap().spawn(move |_| {
                let b = serde_json::to_vec(&profile)?;
                ensure!(b.len() <= 8 << 20, "AGE profile size");
                fs.write_atomic(&profile_path()?, &b).context("writing AGE profile")?;
                Ok(Loaded::Profile(profile))
            })?);
            self.flush = false;
            // A profile update and a display command can land on the same
            // tick. Preserve the display walk for the next capture or wipe.
            if !explicit_present && !finishing_range {
                return Ok(VmYield::BudgetExhausted);
            }
        }
        if self.state.age.marker.is_some() {
            if self.state.scene.waiting || self.state.age.explicit_marker {
                self.state.age.elapsed = self.state.age.elapsed.wrapping_add(dt);
            } else {
                self.state.age.marker = None;
            }
            self.state.scene.dirty = true;
        }
        if let Some(m) = &self.mask_movie
            && !self
                .state
                .age
                .commands
                .values()
                .any(|cmd| cmd.pending() && cmd.mask().is_some_and(|mask| mask.file == m.file))
        {
            self.mask_movie = None;
        }
        if self.state.age.commands.is_empty() {
            self.captures = Default::default();
        }
        if self.kind == Engine::Age
            && self.state.scene.dirty
            && !clear_screen
            && (explicit_present || !self.state.age.batching() || finishing_range)
            && (!self.state.age.d2d.empty() || !self.drawings.layers.is_empty())
        {
            return self.begin_drawings(h, explicit_present || finishing_range, handle_range);
        }
        if self.state.scene.dirty
            && !clear_screen
            && !self.state.age.commands.is_empty()
            && (explicit_present || !self.state.age.batching() || finishing_range)
        {
            return self.begin_composite(h, explicit_present || finishing_range, handle_range);
        }
        if self.kind == Engine::Pajamas {
            self.sync_pj_movies(h)?;
        }
        self.present(h, explicit_present, handle_range, clear_screen)
    }
    fn picture_layers(&mut self, h: &mut dyn HostServices, size: [u32; 2]) -> Result<Layers> {
        // Generated paths are host leases, and never belong in a VM save.
        if self.kind == Engine::Pajamas {
            let thumbs = &self.state.pj.thumbnails.0;
            self.thumb_leases.retain(|slot, (path, _)| {
                if thumbs.contains_key(slot) {
                    true
                } else {
                    self.retire.push(path.clone());
                    false
                }
            });
            for (&slot, image) in thumbs {
                if self
                    .thumb_leases
                    .get(&slot)
                    .is_none_or(|(_, rgba)| !Arc::ptr_eq(rgba, &image.rgba))
                {
                    let [w, ht] = image.size;
                    let path = h
                        .upload_rgba_lease(
                            self.id,
                            0x52000000 + slot as u32,
                            w,
                            ht,
                            image.rgba.clone(),
                        )?
                        .relative()
                        .to_owned();
                    if let Some((old, _)) = self
                        .thumb_leases
                        .insert(slot, (path.clone(), image.rgba.clone()))
                        && old != path
                    {
                        self.retire.push(old);
                    }
                }
                self.state
                    .scene
                    .pictures
                    .insert(slot, self.thumb_leases[&slot].0.clone());
            }
        }
        let mut next = self.state.scene.layers(size);
        self.pj_movies.decorate(&self.state.scene, &mut next);
        for slot in self.thumb_leases.keys() {
            self.state.scene.pictures.remove(slot);
        }
        Ok(next)
    }
    fn present(
        &mut self,
        h: &mut dyn HostServices,
        explicit_present: bool,
        handle_range: Option<(i32, i32)>,
        clear_screen: bool,
    ) -> Result<VmYield> {
        if self.state.scene.dirty && (explicit_present || !self.state.age.batching()) {
            let target = self.state.age.target;
            let size = if let Some(slot) = target {
                self.bitmaps
                    .get(&slot)
                    .with_context(|| format!("unallocated AGE target {slot}"))?
                    .size
            } else {
                self.config.canvas
            };
            let mut next = self.picture_layers(h, size)?;
            if self.kind == Engine::Neko {
                self.state.neko.prepare_entry_maps(
                    h,
                    self.id,
                    &mut self.retire,
                    &self.state.scene,
                )?;
                self.state.neko.draw_sand(&self.state.scene, &mut next);
                self.state
                    .neko
                    .draw_media(&self.state.scene, &mut next, size);
                self.state.neko.decorate(&self.state.scene, &mut next, size);
                self.state
                    .neko
                    .fx
                    .draw_aura(h, self.id, &self.state.scene, &mut next, &mut self.retire)?;
                self.state.neko.fx.draw(&self.state.scene, &mut next, size);
                if !self.state.neko.fx.screen_frame(
                    h,
                    self.id,
                    &mut next,
                    size,
                    self.state.scene.neko_screen_phase(),
                    self.state.scene.mask.as_deref(),
                    &mut self.retire,
                )? {
                    return Ok(VmYield::BudgetExhausted);
                }
                self.state
                    .neko
                    .fx
                    .blur(h, self.id, &mut next, size, &mut self.retire)?;
                self.state.neko.panel.draw(&mut next, size);
                self.state.neko.chapter.draw(&mut next, size);
                self.state.neko.draw_flow(&mut next, size);
            }
            if self.kind == Engine::Pajamas {
                self.state.pj.decorate(&self.state.scene, &mut next);
                crate::pj_mark::publish_blit(
                    &self.state.pj.marks,
                    &mut next,
                    h,
                    self.id,
                    &mut self.mark_lease,
                    &mut self.retire,
                )?;
                self.state.pj.ui.glyphs_presented();
                if let Some(Program::Pajamas(script)) = &mut self.program {
                    script.fonts.finish(h, self.id, &mut next)?;
                    script.star.bind(&mut next)?;
                }
                self.state.pj.weather.decorate(&mut next, size);
                if let Some(asset) = &self.movie {
                    let [w, height] = self.config.canvas;
                    next.insert(800001,json!({"id":800001,"rect":[0,0,w,height],"order":[1000000,0],"paint":{"kind":"image","asset":asset}}));
                }
            }
            self.state
                .age
                .decorate(&self.state.scene, &mut next, &self.surfaces);
            if self.state.age.front
                && let Some((path, _)) = self.surfaces.get(&0)
            {
                let [w, h] = self.config.canvas;
                next.insert(89998,json!({"id":89998,"order":[-1,0],"rect":[0,0,w,h],"paint":{"kind":"image","asset":path}}));
            }
            next.extend(self.drawings.layers.clone());
            self.state
                .age
                .draw_polygons(&mut next, &self.surfaces, size);
            if self.kind == Engine::Age {
                self.live.draw(
                    &mut self.state.age.live,
                    &mut next,
                    size,
                    self.config.canvas,
                    handle_range,
                )?;
                if handle_range.is_none() {
                    self.state.age.draw_models(&mut next, size)?;
                }
            }
            if !self.state.age.commands.is_empty() {
                next.retain(|_, l| {
                    let o = &l["order"];
                    !(matches!(o[1].as_i64(), Some(-6 | -1 | 0)) || drawings::is_layer(l))
                        || !o[0].as_i64().is_some_and(|id| {
                            self.state
                                .age
                                .commands
                                .values()
                                .any(|c| c.captures(id as i32))
                        })
                });
            }
            self.state
                .age
                .weather
                .draw(&mut next, &self.surfaces, size)?;
            let clear_before =
                self.state.age.clear & if handle_range.is_some() { 2 } else { 1 } != 0;
            if let Some((first, count)) = handle_range {
                retain_age_range(&mut next, first, count);
                if target.is_none() && !clear_before {
                    for (&id, layer) in &self.shown {
                        next.entry(id).or_insert_with(|| layer.clone());
                    }
                }
            }
            if let Some(slot) = target {
                // Snapshot the old generation before assigning the result. No
                // temporary layer is visible to the on-screen camera.
                if !next.is_empty() || clear_before {
                    let (asset, _) = self
                        .surfaces
                        .get(&slot)
                        .context("missing AGE target generation")?;
                    let mut base = u32::MAX;
                    while next.contains_key(&base) {
                        base -= 1;
                    }
                    if !clear_before {
                        next.insert(base,json!({"id":base,"order":[i32::MIN,0],"rect":[0,0,size[0],size[1]],"paint":{"kind":"image","asset":asset}}));
                    } else if next.is_empty() {
                        self.replace_pixels(
                            h,
                            slot,
                            agf::Bitmap {
                                size,
                                rgba: vec![0; size[0] as usize * size[1] as usize * 4].into(),
                            },
                        )?;
                        self.state.scene.dirty = false;
                        return Ok(VmYield::BudgetExhausted);
                    }
                    let commands = next
                        .into_values()
                        .map(|layer| {
                            let mut cmd = json!({"op":"put"});
                            cmd["layer"] = layer;
                            cmd
                        })
                        .collect::<Vec<_>>();
                    let job = h.begin_detached_layers_image(
                        self.id,
                        size,
                        [i32::MAX; 2],
                        &serde_json::to_vec(&commands)?,
                    )?;
                    self.target_job = Some((slot, job));
                }
                self.state.scene.dirty = false;
                return Ok(VmYield::BudgetExhausted);
            }
            if clear_screen {
                next.clear();
            }
            // An empty explicit walk presents the existing backbuffer.
            // Surface clearing has its own instruction.
            if explicit_present
                && !clear_screen
                && !clear_before
                && next.is_empty()
                && self.state.age.commands.is_empty()
            {
                self.state.scene.dirty = false;
                return Ok(VmYield::BudgetExhausted);
            }
            if self.kind == Engine::Age {
                self.state
                    .age
                    .cursor
                    .overlay(&mut next, self.surfaces.get(&34));
            }
            self.submit_layers(h, next)?;
            self.state.scene.neko_removed_before_capture.clear();
            self.drawings.collect(&self.shown, &mut self.retire);
            self.live.collect(&self.shown, &mut self.retire);
            self.retire.extend(self.reveal_path.take());
            self.state.scene.dirty = false;
        }
        if self.state.halted {
            self.detach_range(h, 0, u32::MAX)?;
            for channel in std::mem::take(&mut self.samples).into_keys() {
                self.audio.stop(h, channel, 0.)?;
            }
            self.audio.shutdown(h)?;
            if self.kind == Engine::Pajamas {
                self.clear_pj_movies(h)?;
                self.state.pj.check_external_exit()?;
            }
            return Ok(VmYield::Halted);
        }
        Ok(VmYield::BudgetExhausted)
    }
}
impl VmAdapter for Player {
    fn engine_id(&self) -> &'static str {
        self.kind.id()
    }
    fn snapshot_schema(&self) -> u32 {
        1
    }
    fn preparation_pending(&self) -> bool {
        // A detached render completes through the presenter. Treating it as
        // boot preparation would spin before the first presenter frame.
        // In particular, an asset opened just before a SYS4 present can
        // also enqueue a profile write. ready() must see the image first.
        if self.target_job.is_some()
            || self.pass.is_some()
            || self.drawings.pending()
            || self.state.neko.fx.capture_pending()
            || self.state.neko.fx.screen_pending()
            || matches!(&self.thumb_job, Some((GraphicTarget::Capture(req), _)) if !req.preparing())
        {
            return false;
        }
        self.program.is_none()
            || self.extend.as_ref().is_some_and(|v| v.job.is_some())
            || self.thumb_job.is_some()
            || self.sizing.is_some()
            || self.pending.is_some()
            || self.mark_job.is_some()
            || self.preparing.is_some()
            || self.samples.len() != self.state.age.sounds.len()
            || self.surfaces.len() != self.state.age.sources.len()
    }
    fn step(
        &mut self,
        h: &mut dyn HostServices,
        f: InputFrame,
        budget: u32,
    ) -> crysirror_core::Result<VmYield> {
        self.tick(h, f, budget).map_err(|e| {
            let entry = match self.kind {
                Engine::Neko => self
                    .state
                    .neko
                    .script
                    .as_deref()
                    .unwrap_or(&self.config.entry),
                _ => &self.config.entry,
            };
            Error::Io(format!("{} {}: {e:#}", self.kind.id(), entry))
        })
    }
    fn diagnostics(&self) -> Vec<u8> {
        let s = &self.state;
        let mut value = json!({"module":s.module,"script":s.neko.script,"pc":s.pc,"lines":s.lines,"ops":s.ops,"waiting":s.scene.waiting,"choosing":s.scene.choosing,"halted":s.halted});
        if self.kind == Engine::Neko
            && let Some((kind, step)) = s.scene.neko_screen_phase()
        {
            value["neko_transition"] = json!({"selector":kind,"step_of_1024":step});
        }
        if self.kind == Engine::Age {
            value["age_system_menu_disabled"] = json!(s.age.saves.disabled_commands(&s.scene));
        }
        serde_json::to_vec(&value).unwrap_or_default()
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        if self.program.is_none()
            || self.movie.is_some()
            || !self.movies.is_empty()
            || !self.pj_movies.is_empty()
            || self.transition.is_some()
            || self.state.age.saves.waiting()
            || self.music_seek.is_some()
            || self.state.neko.fx.blurring()
            || self.state.neko.fx.screen_pending()
            || self.state.neko.movies_busy()
            || self.state.neko.frozen_entry_maps()
            || self.state.neko.fx.aura_in_transition()
            || !self.state.age.staging.is_empty()
            || self.edit.is_some()
            || self.reveal.is_some()
            || self.extend.as_ref().is_some_and(|v| v.job.is_some())
            || self.thumb_job.is_some()
            || self.target_job.is_some()
            || self.pass.is_some()
            || self.drawings.pending()
            || self.sizing.is_some()
            || self.pending.is_some()
            || self.mark_job.is_some()
            || self.preparing.is_some()
            || self.samples.len() != self.state.age.sounds.len()
            || self.surfaces.len() != self.state.age.sources.len()
        {
            return Err(Error::Unsupported("script still loading"));
        }
        serde_json::to_vec(&(self.kind, &self.config.entry, self.down, &self.state))
            .map_err(|e| Error::Io(e.to_string()))
    }
    fn restore(&mut self, bytes: &[u8]) -> crysirror_core::Result<()> {
        let (kind, entry, held, mut s): (Engine, String, u64, State) =
            serde_json::from_slice(bytes).map_err(|e| Error::Io(e.to_string()))?;
        if self.music_seek.is_some() {
            return Err(Error::Unsupported("music seek pending"));
        }
        if self.edit.is_some()
            || kind != self.kind
            || entry != self.config.entry
            || s.returns.len() > 256
            || s.frames.len() > 64
            || !s.age.music.valid()
            || !s.age.lists.valid()
            || (kind != Engine::Age && s.age.music.active.is_some())
            || !s.age.valid_graphics()
            || (kind == Engine::Age && !age::Display::valid_vectors(&s))
            || s.age
                .sounds
                .keys()
                .any(|k| *k as usize >= age::music::channels::COUNT)
            || s.age
                .fills
                .iter()
                .any(|(k, v)| v.len() > 256 || !s.age.sources.contains_key(k))
            || s.age
                .rasters
                .iter()
                .any(|(slot, img)| !img.valid() || !s.age.sources.contains_key(slot))
            || s.neko
                .pans
                .iter()
                .any(|(channel, (pan, _))| *channel >= 1024 || !(-100..=100).contains(pan))
            || s.age.sources.keys().any(|k| *k >= 4096)
            || (!s.age.sources.is_empty() && kind != Engine::Age)
            || s.pj.banks.len() > 255
            || !s.pj.valid()
            || !s.pj.context_valid(s.returns.len())
            || s.pj_checkpoint
                .as_ref()
                .is_some_and(|c| kind != Engine::Pajamas || !c.valid())
            || s.pj.objects.len() > 4096
            || s.pj
                .objects
                .values()
                .any(|v| VfsPath::new(Mount::Asset, v).is_err())
            || s.pj.banks.iter().any(|v| !matches!(v.len(), 256 | 1000))
            || s.neko.stack.len() > 64
            || !s.neko.chapter.valid()
            || !s.neko.panel.valid()
            || !s.neko.fx.valid()
            || !s.neko.scene_valid()
            || !s.neko.valid_flow(&s.scene, self.config.canvas)
            || !s.neko.sand_valid()
            || !(if self.kind == Engine::Pajamas {
                s.pj.valid_choice_scene(&s.scene)
            } else {
                s.scene.valid()
            })
            || !s.menu.valid()
            || !(0..=512).contains(&s.size)
            || !(-512..=512).contains(&s.spacing)
        {
            return Err(Error::Unsupported("invalid ADV snapshot"));
        }
        s.scene.dirty = true;
        self.pending = None;
        self.preparing = None;
        self.stop_samples
            .extend(std::mem::take(&mut self.samples).into_keys());
        let retained = std::mem::take(&mut self.ds);
        if self.bgm.take().is_some() || retained.music.is_some() {
            self.stop_samples.push(11);
        }
        self.profile = None;
        self.thumb_job = None;
        self.target_job = None;
        self.drawings.reset(&mut self.retire);
        self.live.clear(&mut self.retire);
        self.pass = None;
        self.mask_movie = None;
        self.captures = Default::default();
        self.retire.extend(
            std::mem::take(&mut self.thumb_leases)
                .into_values()
                .map(|(path, _)| path),
        );
        self.flush = false;
        self.retire.extend(
            std::mem::take(&mut self.surfaces)
                .into_values()
                .map(|(p, _)| p),
        );
        self.bitmaps.clear();
        self.slots.clear();
        self.remove_media
            .extend(std::mem::take(&mut self.movies).into_keys());
        self.transition = None;
        self.reveal = None;
        self.retire.extend(self.reveal_path.take());
        self.retire
            .extend(self.mark_lease.take().map(|(path, _)| path));
        self.mark_job = None;
        self.state.neko.discard_entry_maps(&mut self.retire);
        self.state.neko.fx.discard_aura(&mut self.retire);
        self.state.neko.retire_movies(&mut self.remove_media);
        self.pj_movies.retire(&mut self.remove_media);
        self.state.neko.fx.discard_blur(&mut self.retire);
        self.state.neko.fx.discard_screen(&mut self.retire);
        if let Some(Program::Pajamas(script)) = &mut self.program {
            script.fonts.retire(&mut self.retire);
        }
        s.age.weather.inherit_device(&self.state.age.weather);
        s.age.screen_mode = self.state.age.screen_mode;
        self.fades.fill(Default::default());
        self.state = s;
        self.fresh = false;
        self.loading = None;
        self.sizing = None;
        self.program = None;
        self.clock = None;
        self.down = held;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::service::buttons;
    fn loaded() -> Player {
        let config = Config {
            entry: "sample.bin".into(),
            canvas: [800, 600],
            text: None,
            names: None,
            roots: vec![],
        };
        let mut p = Player::new(Engine::Neko, ClientId(1), config);
        p.program = Some(Program::Neko(
            neko::Script::new(crate::tests::neko_bytes()).unwrap(),
        ));
        p.fresh = false;
        p.state.pc = 10;
        p.program.as_ref().unwrap().step(&mut p.state).unwrap();
        p
    }
    #[test]
    fn restore_preserves_held_confirm_and_rejects_wrong_entry() {
        let f = InputFrame {
            buttons_down: buttons::ENTER,
            ..Default::default()
        };
        let mut source = loaded();
        assert_eq!(source.edges(f), buttons::ENTER);
        let saved = source.snapshot().unwrap();
        let mut dst = loaded();
        dst.state.pc = 10;
        dst.config.entry = "other.bin".into();
        assert!(dst.restore(&saved).is_err());
        assert!(!dst.preparation_pending());
        dst.config.entry = "sample.bin".into();
        dst.restore(&saved).unwrap();
        assert!(dst.preparation_pending());
        assert_eq!(dst.state.pc, 3);
        assert!(dst.state.scene.waiting);
        assert_eq!(dst.edges(f), 0);
        dst.edges(InputFrame::default());
        assert_eq!(dst.edges(f), buttons::ENTER);
    }
}

#[cfg(test)]
mod retained_sound_tests {
    use super::*;

    #[test]
    fn age_music_block_cursor_wraps_loops_and_bounds_one_shots() {
        assert_eq!(music_cursor(12, 44100, 3, None, false), 66162);
        assert_eq!(music_cursor(120, 48000, 7, Some(48000), true), 24120);
        assert_eq!(music_cursor(120, 48000, 7, Some(48000), false), 48000);
        assert_eq!(music_cursor(120, 48000, 7, Some(0), true), 0);
    }

    #[test]
    fn dsplay_restarts_at_zero_with_its_own_mode_and_previous_levels() {
        let mut ds = DirectSoundBuffers::default();
        let pcm = PcmAudio::new(8000, vec![[0.25, 0.25]; 8]).unwrap();
        assert!(ds.restart(10, true, Some(&pcm), 1.).is_none());
        assert!(ds.restart(11, true, Some(&pcm), 1.).is_none());
        assert!(ds.restart(12, true, None, 1.).is_none());
        let bytes: Arc<[u8]> = Arc::from([1u8, 2, 3, 4]);
        ds.music = Some((age::music::range::Track::whole(bytes.clone()).source, 0.125));
        ds.voice_gain = Some(0.);
        for looping in [true, false] {
            let Some(AudioRequest::Play {
                channel: 11,
                parameters,
                source,
                ..
            }) = ds.restart(11, looping, None, 1.)
            else {
                panic!("missing buffered music")
            };
            assert!(Arc::ptr_eq(&bytes, &source.bytes));
            assert_eq!(parameters.gain, 0.125);
            assert_eq!(parameters.start_frame, Some(0));
            assert_eq!(parameters.looping, looping);
            assert!(matches!(parameters.bus, PcmBus::Music));
            let Some(AudioRequest::PlayPcm {
                channel: 12,
                parameters,
                ..
            }) = ds.restart(12, looping, Some(&pcm), 1.)
            else {
                panic!("missing buffered voice")
            };
            assert_eq!(parameters.gain, 0.);
            assert_eq!(parameters.looping, looping);
            assert!(matches!(parameters.bus, PcmBus::Voice));
        }
    }
}
