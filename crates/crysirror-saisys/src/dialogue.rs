// SPDX-License-Identifier: MPL-2.0
//! TScenario's separate callbacks at 0x430D75..0x431670. A choice
//! carries its destination, caption and evaluated condition. The native
//! control stores the caption at +0x1A and the tag at +0x5A (0x44F373).
use super::*;

#[derive(Serialize, Deserialize)]
pub(super) struct Choice {
    pub(super) label: String,
    caption: String,
    enabled: bool,
}

impl Choice {
    pub(super) fn new(
        label: &str,
        caption: &str,
        condition: &str,
        r: &registers::Registers,
    ) -> Result<Self> {
        let choice = Self {
            label: label.to_string(),
            caption: caption.to_string(),
            enabled: definitions::condition(condition, r)?,
        };
        ensure!(choice.valid(), "invalid choice");
        Ok(choice)
    }
    pub(super) fn valid(&self) -> bool {
        !self.label.is_empty()
            && self.label.len() <= 255
            && !self.caption.is_empty()
            && self.caption.len() <= 255
    }
    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }
}

// 0x406B68..0x406D13 centers rows in a 28-pixel pitch using the
// largest CP932 caption length, rounded up to an even byte count.
fn dimensions(rows: &[Choice]) -> (i32, i32, i32) {
    let bytes = rows
        .iter()
        .map(|r| encoding_rs::SHIFT_JIS.encode(&r.caption).0.len() as i32)
        .max()
        .unwrap_or(0);
    let width = (((bytes + 1) & !1) * 10 + 20).clamp(40, 640);
    ((640 - width) / 2, 240 - rows.len() as i32 * 14, width)
}

pub(super) fn hit(rows: &[Choice], x: i32, y: i32) -> Option<usize> {
    let (left, top, width) = dimensions(rows);
    if y < top || x < left || x >= left + width {
        return None;
    }
    let n = ((y - top) / 28) as usize;
    rows.get(n).filter(|c| c.enabled()).map(|_| n)
}

pub(super) fn layers(rows: &[Choice], hover: Option<usize>) -> Vec<Value> {
    let (left, top, width) = dimensions(rows);
    let mut ops = Vec::with_capacity(rows.len() * 2);
    for (i, c) in rows.iter().enumerate() {
        let id = 400 + 2 * i;
        let y = top + i as i32 * 28;
        let fill = if hover == Some(i) {
            [42, 93, 155, 238]
        } else {
            [0, 0, 0, 190]
        };
        let ink = if c.enabled {
            [255, 255, 255, 255]
        } else {
            [138, 138, 138, 255]
        };
        ops.push(json!({"op":"put","layer":{"id":id,"order":[id,0],"rect":[left,y,width,27],"paint":{"kind":"solid","color":fill}}}));
        ops.push(json!({"op":"put","layer":{"id":id+1,"order":[id+1,0],"rect":[left+10,y+2,width-20,24],"paint":{"kind":"text","text":c.caption,"font":"default","size":20,"color":ink}}}));
    }
    ops
}

pub(super) fn wave(name: &str) -> Result<String> {
    let mut path = name.trim().replace('\\', "/");
    if let Some(dot) = path.rfind('.')
        && !path[dot..].contains('/')
    {
        path.truncate(dot)
    }
    ensure!(!path.is_empty(), "missing waveform name");
    path.push_str(".wav");
    ensure!(definitions::valid_file(&path), "invalid waveform path");
    Ok(path)
}

pub(super) fn speaker(name: &str) -> Result<String> {
    let name = name.trim();
    ensure!(name.len() <= 255, "speaker name too long");
    if matches!(name, "" | "なし") {
        return Ok(String::new());
    }
    let visible = name.split('/').next().unwrap_or("");
    // The original stores both a written name and its reading.
    let visible = if visible == "主人公" {
        "武彦"
    } else {
        visible
    };
    Ok(format!("［{visible}］"))
}

#[test]
fn choices_and_voice_paths() -> Result<()> {
    let r = registers::Registers::default();
    let choices = [
        Choice::new("a", "First", "1==0", &r)?,
        Choice::new("b", "Second", "1==1", &r)?,
    ];
    assert_eq!(hit(&choices, 320, 214), None);
    assert_eq!(hit(&choices, 320, 255), Some(1));
    assert_eq!(hit(&choices, 320, 268), None);
    assert_eq!(wave("x\\v.ogg")?, "x/v.wav");
    assert!(wave("../v").is_err());
    assert_eq!(speaker("役/やく")?, "［役］");
    assert_eq!(speaker("なし")?, "");
    Ok(())
}

// TForm+0x410 defaults to 2. 0x448D80 selects the ordinary text delay
// at 0x500368. Layout and grapheme boundaries belong to the text service.
use crysirror_text::{
    reveal::{RevealState, Typewriter},
    rich::{RichText, TextStyle},
};

#[derive(Serialize, Deserialize)]
pub(super) struct Reveal {
    speed: u8,
    at: u64,
    saved: RevealState,
    #[serde(skip)]
    writer: Option<Typewriter>,
}

impl Reveal {
    const DELAY: [u64; 4] = [0, 10, 40, 90];
    fn writer(text: &str, speed: u8) -> Result<Typewriter> {
        ensure!((1..=3).contains(&speed), "invalid text speed");
        let delay = Self::DELAY[speed as usize] as f64;
        Typewriter::new(
            &RichText::plain(text, TextStyle::new("default", 20.)),
            1000. / delay,
        )
    }
    pub(super) fn start(text: &str, speed: u8, now: u64) -> Result<Option<Self>> {
        if speed == 0 || text.is_empty() {
            return Ok(None);
        }
        let mut writer = Self::writer(text, speed)?;
        writer.advance(Self::DELAY[speed as usize])?;
        Ok((writer.revealed() < writer.total()).then(|| Self {
            speed,
            at: now,
            saved: writer.state(),
            writer: Some(writer),
        }))
    }
    pub(super) fn valid(&self, text: &str) -> bool {
        Self::writer(text, self.speed)
            .and_then(|mut w| w.restore(self.saved.clone()))
            .is_ok()
            && !self.saved.paused
    }
    pub(super) fn visible(&self) -> &str {
        self.writer.as_ref().map_or("", Typewriter::visible_text)
    }
    pub(super) fn advance(&mut self, text: &str, now: u64, finish: bool) -> Result<bool> {
        if self.writer.is_none() {
            let mut w = Self::writer(text, self.speed)?;
            w.restore(self.saved.clone())?;
            self.writer = Some(w);
        }
        let w = self.writer.as_mut().unwrap();
        if finish {
            w.finish(false);
        } else {
            w.advance(now.saturating_sub(self.at).min(60000))?;
        }
        self.at = now;
        let changed = self.saved.revealed != w.revealed();
        self.saved = w.state();
        Ok(changed)
    }
    pub(super) fn done(&self) -> bool {
        self.saved.finished_emitted
    }
}
