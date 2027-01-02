// SPDX-License-Identifier: MPL-2.0
//! Map Win32 display and string media commands to client services. These
//! aliases are isolated from mmload slots and never name OS devices.
use super::*;
use command::Host;

#[derive(Serialize, Deserialize)]
pub struct Device {
    pub channel: u32,
    path: String,
    paused: bool,
    playing: bool,
}
impl Device {
    pub fn valid(&self) -> bool {
        (256..288).contains(&self.channel) && asset("", &self.path).is_ok()
    }
}
impl Machine {
    // The virtual display advertises one full-colour mode. The physical
    // desktop resolution and palette are outside the client's authority.
    pub fn display(&mut self, h: &mut Host, mode: i32, size: [i32; 2]) -> Result<()> {
        self.stat = 1;
        let enable = match mode {
            0 => {
                let Some(original) = self.internal.display else {
                    return Ok(());
                };
                original
            }
            1 if size == self.gfx.primary_size() => true,
            _ => return Ok(()),
        };
        let old = h.h.window_fullscreen(h.id)?.unwrap_or(false);
        h.h.submit_engine(
            h.id,
            1,
            &serde_json::to_vec(&json!({"ui":[{"op":"set_fullscreen","enabled":enable}]}))?,
        )?;
        if mode == 0 {
            self.internal.display = None;
        } else {
            self.internal.display.get_or_insert(old);
        }
        self.stat = 0;
        Ok(())
    }
    pub fn mci(&mut self, h: &mut Host, cmd: &str) -> Result<()> {
        self.stat = -1;
        self.refstr.clear();
        let mut words = Vec::new();
        let mut quoted = false;
        let mut word = String::new();
        ensure!(cmd.len() <= 8192, "MCI command too long");
        for ch in cmd.chars() {
            if ch == '"' {
                quoted = !quoted;
            } else if !quoted && ch.is_ascii_whitespace() {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            } else {
                word.push(ch)
            }
        }
        if !word.is_empty() {
            words.push(word);
        }
        if quoted || words.len() < 2 || self.media_disabled {
            return Ok(());
        }
        let device = words[1].clone();
        for word in &mut words {
            word.make_ascii_lowercase();
        }
        let args = words.iter().map(String::as_str).collect::<Vec<_>>();
        let slots = &mut self.internal.media;
        if let ["open", _, tail @ ..] = args.as_slice() {
            let name = match tail {
                ["alias", alias] | ["type", "waveaudio" | "mpegvideo", "alias", alias] => *alias,
                [] => args[1],
                _ => return Ok(()),
            };
            if name.is_empty() || slots.contains_key(name) || name == "all" {
                return Ok(());
            }
            let Some(channel) = (256..288).find(|i| slots.values().all(|s| s.channel != *i)) else {
                return Ok(());
            };
            let path = asset(h.root, &device)?;
            if !h
                .h
                .storage(h.id)?
                .exists(&VfsPath::new(Mount::Asset, &path)?)
            {
                return Ok(());
            }
            slots.insert(
                name.to_owned(),
                Device {
                    channel,
                    path,
                    paused: false,
                    playing: false,
                },
            );
        } else if args == ["close", "all"] {
            for d in slots.values() {
                h.audio.stop(h.h, d.channel, 0.)?;
            }
            slots.clear();
        } else {
            let Some(d) = slots.get_mut(args[1]) else {
                return Ok(());
            };
            let channel = d.channel;
            match args.as_slice() {
                ["play", _]
                | ["play", _, "repeat"]
                | ["play", _, "from", "0"]
                | ["play", _, "from", "0", "repeat"] => {
                    h.audio.begin(
                        h.h,
                        AudioRequest::PlayAsset {
                            channel,
                            source: AudioAsset {
                                path: VfsPath::new(Mount::Asset, &d.path)?,
                                frame_limit: None,
                            },
                            intro: None,
                            parameters: AudioParameters {
                                bus: PcmBus::Sfx,
                                looping: args.last() == Some(&"repeat"),
                                ..Default::default()
                            },
                        },
                    )?;
                    d.paused = false;
                    d.playing = true;
                }
                ["pause" | "resume", _] if d.playing => {
                    let pause = args[0] == "pause";
                    h.audio.pause(h.h, channel, pause, 0.)?;
                    d.paused = pause;
                }
                ["stop" | "close", _] => {
                    h.audio.stop(h.h, channel, 0.)?;
                    d.paused = false;
                    d.playing = false;
                    if args[0] == "close" {
                        slots.remove(args[1]);
                    }
                }
                ["status", _, "mode"] => {
                    self.refstr = if !d.playing {
                        "stopped"
                    } else if d.paused {
                        "paused"
                    } else if h.audio.is_pending(channel) || h.h.audio_playing(h.id, channel)? {
                        "playing"
                    } else {
                        "stopped"
                    }
                    .into();
                }
                ["status", _, what @ ("length" | "position")] => {
                    let Some(info) = h.h.audio_info(h.id, channel)? else {
                        return Ok(());
                    };
                    let frames = if *what == "length" {
                        let Some(total) = info.source_frames else {
                            return Ok(());
                        };
                        total
                    } else {
                        info.position_frames
                    };
                    self.refstr = (frames.saturating_mul(1000)
                        / u64::from(info.source_rate.max(1)))
                    .to_string();
                }
                _ => return Ok(()),
            }
        }
        self.stat = self.refstr.parse().unwrap_or(0);
        Ok(())
    }
}
