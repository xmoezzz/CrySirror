// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_core::service::{AudioAsset, AudioParameters, AudioRequest, PcmBus};

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Sound {
    pub missing_cd: Option<i32>,
    gains: BTreeMap<u8, u8>,
    tracks: Option<[i32; 2]>,
    music: Option<(String, bool)>,
    #[serde(default)]
    playing_music: Option<(String, bool)>,
    voice: Option<String>,
    effects: BTreeMap<i32, String>,
    speakers: BTreeMap<i32, Vec<String>>,
    speaker_count: Option<i32>,
    groups: Option<voices::Voices>,
}
fn wave(stem: &str) -> String {
    let mut stem = stem.to_ascii_uppercase();
    if !stem.contains('.') {
        stem.push_str(".WAV");
    }
    stem
}
impl Sound {
    pub fn checked(&self) -> bool {
        let count = self.speaker_count.unwrap_or(256);
        (0..=256).contains(&count)
            && self.speakers.iter().all(|(i, names)| {
                (0..count).contains(i)
                    && names.len() <= 256
                    && names.iter().all(|s| {
                        !s.is_empty() && !s.contains(['/', '\\', ':']) && s != "." && s != ".."
                    })
            })
            && self
                .groups
                .as_ref()
                .is_none_or(|g| g.checked(&self.speakers))
            && self.gains.iter().all(|(&k, &value)| k <= 2 && value <= 100)
    }
    pub fn configure_voices(&mut self, a: &mut Args<'_>) -> Result<()> {
        let selector = a.byte()?;
        let first = a.dword()?;
        let second = a.dword()?;
        ensure!(a.0.is_empty(), "unexpected EF operands");
        self.groups = Some(voices::Voices::new(
            selector,
            first,
            second,
            &self.speakers,
        )?);
        Ok(())
    }
    pub fn gain(&self, key: u8) -> u8 {
        self.gains.get(&key).copied().unwrap_or(100)
    }
    pub fn set_gain(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        key: u8,
        percent: u8,
    ) -> Result<()> {
        let range = match key {
            0 => 1..2,
            1 => 0..1,
            2 => 2..34,
            _ => bail!("invalid mixer gain selector {key}"),
        };
        let levels = range
            .map(|channel| (channel, f32::from(percent) / 100.))
            .collect::<Vec<_>>();
        h.set_playback_gains(id, &levels, &[])?;
        self.gains.insert(key, percent);
        Ok(())
    }
    pub fn resume_music(
        &self,
        h: &mut dyn HostServices,
        audio: &mut PreparedAudioChannels,
    ) -> Result<()> {
        if let Some((name, repeat)) = &self.playing_music {
            self.play(h, audio, 0, name, *repeat, 0, PcmBus::Music)?;
        }
        Ok(())
    }
    pub fn has_voice_options(&self) -> bool {
        self.groups.is_some()
    }
    pub fn open_options(&mut self) -> bool {
        if let Some(group) = self.groups.as_mut() {
            group.open();
            true
        } else {
            false
        }
    }
    pub fn poll_options(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        input: InputFrame,
        keys: u64,
    ) -> Result<bool> {
        match self.groups.as_mut() {
            Some(group) => group.poll(&self.speakers, id, h, input, keys),
            None => Ok(false),
        }
    }
    pub fn inline_voice(
        &mut self,
        h: &mut dyn HostServices,
        audio: &mut PreparedAudioChannels,
        vm: &Machine,
        name: &str,
    ) -> Result<()> {
        let asset = vm.asset("voice", &wave(name));
        self.play(h, audio, 1, &asset, false, 0, PcmBus::Voice)?;
        self.voice = Some(asset);
        Ok(())
    }
    fn play(
        &self,
        h: &mut dyn HostServices,
        audio: &mut PreparedAudioChannels,
        channel: u32,
        asset: &str,
        looping: bool,
        fade_ms: i32,
        bus: PcmBus,
    ) -> Result<()> {
        if channel == 1
            && self
                .groups
                .as_ref()
                .is_some_and(|group| group.muted(&self.speakers, asset))
        {
            audio.stop(h, 1, 0.)?;
            return Ok(());
        }
        let path = VfsPath::new(Mount::Asset, asset)?;
        audio.begin(
            h,
            AudioRequest::PlayAsset {
                channel,
                source: AudioAsset {
                    path,
                    frame_limit: None,
                },
                intro: None,
                parameters: AudioParameters {
                    gain: f32::from(
                        *self
                            .gains
                            .get(&match channel {
                                0 => 1,
                                1 => 0,
                                _ => 2,
                            })
                            .unwrap_or(&100),
                    ) / 100.,
                    bus,
                    looping,
                    fade_ms: fade_ms.max(0) as f32,
                    ..Default::default()
                },
            },
        )?;
        Ok(())
    }
    pub fn effect(
        &self,
        h: &mut dyn HostServices,
        audio: &mut PreparedAudioChannels,
        slot: i32,
        fade: i32,
    ) -> Result<()> {
        ensure!((0..96).contains(&slot), "invalid SE play mode");
        let repeat = slot >= 64;
        let slot = slot % 32;
        let path = self
            .effects
            .get(&slot)
            .with_context(|| format!("undefined SE buffer {slot}"))?;
        self.play(h, audio, 2 + slot as u32, path, repeat, fade, PcmBus::Sfx)?;
        Ok(())
    }
    pub fn cd(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        audio: &mut PreparedAudioChannels,
        vm: &Machine,
        track: i32,
        repeat: bool,
        fade: i32,
    ) -> Result<()> {
        ensure!(
            self.tracks
                .is_some_and(|[lo, hi]| (lo..=hi).contains(&track)),
            "invalid CD track"
        );
        // At 00433D8D the Windows VM explicitly allows the CD
        // device to be absent. A missing disc is distinct from a
        // declared but unreadable digital music asset.
        let root = h.storage(id)?;
        let mut roots = vec![String::from("CDDA"), format!("ikura-{}", vm.volume("wmsc"))];
        roots.extend(
            h.mounted_media(id)?
                .volumes()
                .iter()
                .map(|v| v.root.clone()),
        );
        for root_dir in roots {
            for track_name in [
                format!("MP{track:02}.WAV"),
                format!("Track{track:02}.wav"),
                format!("Track{track:02}.ogg"),
            ] {
                let path = if root_dir.is_empty() {
                    track_name
                } else {
                    format!("{root_dir}/{track_name}")
                };
                if root.open_asset(&VfsPath::new(Mount::Asset, &path)?).is_ok() {
                    self.missing_cd = None;
                    self.play(h, audio, 0, &path, repeat, fade, PcmBus::Music)?;
                    self.playing_music = Some((path, repeat));
                    return Ok(());
                }
            }
        }
        self.missing_cd = Some(track);
        Ok(())
    }

    pub fn execute(
        &mut self,
        id: ClientId,
        h: &mut dyn HostServices,
        audio: &mut PreparedAudioChannels,
        vm: &mut Machine,
        op: u8,
        a: &mut Args<'_>,
    ) -> Result<()> {
        match op {
            0x70 => {
                self.music = Some((vm.asset("wmsc", &wave(&a.name()?)), a.byte()? != 0));
            }
            0x71 => {
                let _mode = a.byte()?;
                let fade = vm.value(a)?;
                let (name, repeat) = self.music.as_ref().context("no BGM selected")?;
                self.play(h, audio, 0, name, *repeat, fade, PcmBus::Music)?;
                self.playing_music = self.music.clone();
            }
            0x72 | 0x92 => {
                let fade = vm.value(a)?;
                audio.stop(h, 0, fade.max(0) as f32)?;
                self.playing_music = None;
            }
            0x73 => {
                audio.stop(h, 0, 0.)?;
                self.music = None;
                self.playing_music = None;
            }
            0x74 => {
                let n = wave(&a.name()?);
                let slot = vm.value(a)?;
                ensure!((0..32).contains(&slot), "invalid SE buffer");
                self.effects.insert(slot, vm.asset("se", &n));
            }
            0x75 => {
                let slot = vm.value(a)?;
                let fade = vm.value(a)?;
                self.effect(h, audio, slot, fade)?;
            }
            0x76 => {
                let slot = vm.value(a)?;
                ensure!((0..=65535).contains(&slot), "invalid SE buffer");
                let slot = slot % 32;
                audio.stop(h, 2 + slot as u32, 0.)?;
                self.effects.remove(&slot);
            }
            0x78 => self.voice = Some(vm.asset("voice", &wave(&a.name()?))),
            0x77 => {
                if a.0.len() > 1 {
                    self.voice = Some(vm.asset("voice", &wave(&a.name()?)));
                }
                let _mode = a.byte()?;
                let voice = self
                    .voice
                    .as_ref()
                    .context("voice playback without source")?;
                self.play(h, audio, 1, voice, false, 0, PcmBus::Voice)?;
            }
            0x79 | 0x7b => {
                let channel = if op == 0x79 {
                    1
                } else {
                    let slot = vm.value(a)?;
                    ensure!(slot >= 0, "negative effect slot");
                    2 + slot as u32 % 32
                };
                let fade = vm.value(a)?;
                audio.stop(h, channel, fade.max(0) as f32)?;
            }
            0x7c..=0x7e => {
                let channel = if op == 0x7c {
                    0
                } else if op == 0x7d {
                    match vm.value(a)? {
                        slot @ 0..=31 => 2 + slot as u32,
                        32 => 1,
                        33 => 0,
                        _ => bail!("invalid sound position buffer"),
                    }
                } else {
                    1
                };
                let numeric = a.byte()? != 0;
                let target = a.word()?;
                // 00410870 scales the device cursor to whole milliseconds.
                // 00433420 and its siblings test that result for flag targets.
                let ms = h
                    .audio_info(id, channel)?
                    .filter(|v| v.source_playing && !v.paused && v.source_rate != 0)
                    .map_or(0, |v| {
                        (u128::from(v.position_frames) * 1000 / u128::from(v.source_rate)) as i32
                    });
                if numeric {
                    vm.set(target, ms)
                } else {
                    vm.set_flag(target, ms != 0)
                }
            }
            0x90 => {
                self.tracks = Some([vm.value(a)?, vm.value(a)?]);
            }
            0x91 => {
                let track = vm.value(a)?;
                let repeat = a.byte()? != 0;
                let fade = vm.value(a)?;
                self.cd(id, h, audio, vm, track, repeat, fade)?;
            }
            0x9f => {
                let key = a.byte()?;
                let percent = vm.value(a)?.clamp(0, 100) as u8;
                self.set_gain(id, h, key, percent)?;
            }
            0xda => {
                let count = vm.value(a)?;
                ensure!(
                    a.0.is_empty() && (0..=256).contains(&count),
                    "invalid voice type count"
                );
                ensure!(
                    self.speakers.keys().all(|&key| key < count),
                    "registered voice outside table"
                );
                self.speaker_count = Some(count);
            }
            0xd7 => {
                let slot = vm.value(a)?;
                let n = a.word()? as usize;
                ensure!(
                    n <= 256 && (0..self.speaker_count.unwrap_or(256)).contains(&slot),
                    "invalid voice mapping"
                );
                let mut aliases = Vec::new();
                for _ in 0..n {
                    aliases.push(a.name()?);
                }
                ensure!(
                    self.groups.is_none(),
                    "cannot replace active D7 voice groups"
                );
                self.speakers.insert(slot, aliases);
            }
            _ => bail!("unsupported sound command {op:#x}"),
        }
        Ok(())
    }
}
