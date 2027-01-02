// SPDX-License-Identifier: MPL-2.0
use crate::scene::{Scene, slot};
use crate::wave::{Channel, Wave};
use crate::{
    event::{self, Event, Statement},
    registers::{Registers, decimal},
};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::service::{InputFrame, buttons};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Frame {
    pub name: String,
    pub pc: usize,
    pub(super) label: Option<String>,
    loops: Vec<Option<usize>>,
    branches: [bool; 17],
    marker: String,
}
// Native events have independent PCs, return stacks, and waits but
// share the register banks, layers and audio channels. Run one quantum at
// a time on the owner to make the integer lock instructions atomic.
#[derive(Serialize, Deserialize, Default)]
struct ScriptThread {
    frame: Frame,
    calls: Vec<Frame>,
    wait: u64,
    click: bool,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct State {
    #[serde(default)]
    pub system: crate::settings::System,
    #[serde(default)]
    pub controls: crate::controls::Controls,
    pub frame: Frame,
    pub scene: Scene,
    #[serde(default)]
    pub trail: crate::pointer::Trail,
    #[serde(default)]
    pub fade_ms: u32,
    #[serde(skip)]
    pub effect: Option<serde_json::Value>,
    #[serde(skip)]
    pub blend: Option<Blend>,
    #[serde(default)]
    pub light: Option<Light>,
    pub layers: crate::scene::layers::Layers,
    calls: Vec<Frame>,
    pub regs: Registers,
    timers: [u64; 10],
    random: u32,
    pub wait: u64,
    pub click: bool,
    pub previous: u64,
    #[serde(skip)]
    polls: [Option<(u64, usize, usize)>; 2],
    #[serde(skip)]
    mouse_edges: [Option<[i32; 2]>; 2],
    #[serde(skip)]
    wheel: i32,
    #[serde(skip)]
    keyboard_edges: u64,
    #[serde(default)]
    keyboard_click: bool,
    speaker: String,
    voice_args: [Option<i32>; 5],
    pub(super) message: String,
    #[serde(default)]
    pub(super) line: Option<crate::dialogue::Line>,
    #[serde(default)]
    pub(super) drawn: crate::dialogue::Drawn,
    pub(super) history: VecDeque<(String, usize)>,
    bookmark: usize,
    subtitle: String,
    pub quick: Option<Vec<u8>>,
    suspended: [bool; 5],
    pub current: usize,
    parked: [Option<ScriptThread>; 5],
    channels: [Channel; 7],
}
pub(crate) struct Blend {
    dest: u8,
    target: u8,
    duration: u32,
    rule: Option<String>,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Light {
    start: u64,
    duration: u32,
    outgoing: bool,
    white: bool,
}
impl Light {
    pub fn position(&self, now: u64) -> (f32, bool) {
        let p = now.saturating_sub(self.start) as f32 / self.duration.max(1) as f32;
        let weight = if self.outgoing {
            p.min(1.)
        } else {
            1. - p.min(1.)
        };
        (if self.white { weight } else { -weight }, p >= 1.)
    }
}
#[derive(Debug, PartialEq)]
pub(crate) enum Action {
    System,
    Controls,
    Run,
    Load,
    Halt,
    Rotate(usize),
    Exit,
    Text(String),
    Wait,
    Input,
    Audio(Wave),
    StreamLoop(Wave, u32),
    Picture(u8, String),
    Rule(u32, String),
    Present,
    SaveGlobals,
    ClearMessage,
    Masked(crate::SceneMaskCopy),
    ProbeDisplay(String),
    Sample(String, String, [i32; 2]),
    Warp(crate::pointer::Warp),
    Movie(crate::movie::Movie),
}
impl State {
    #[cfg(test)]
    pub fn new(name: String) -> Self {
        Self::with_canvas(name, [800, 600])
    }
    pub fn with_canvas(name: String, canvas: [u32; 2]) -> Self {
        Self {
            frame: Frame {
                name,
                ..Frame::default()
            },
            scene: Scene::new(canvas),
            fade_ms: 0,
            trail: Default::default(),
            effect: None,
            blend: None,
            light: None,
            system: Default::default(),
            controls: Default::default(),
            layers: Default::default(),
            calls: vec![],
            regs: Registers::default(),
            timers: [0; 10],
            random: 1,
            wait: 0,
            click: false,
            previous: 0,
            polls: [None; 2],
            mouse_edges: [None; 2],
            wheel: 0,
            keyboard_edges: 0,
            keyboard_click: false,
            speaker: String::new(),
            voice_args: [None; 5],
            message: String::new(),
            line: None,
            drawn: Default::default(),
            history: VecDeque::new(),
            bookmark: 0,
            subtitle: String::new(),
            quick: None,
            suspended: [false; 5],
            current: 0,
            parked: Default::default(),
            channels: Default::default(),
        }
    }
    pub fn set_quick(&mut self, on: bool) -> Result<()> {
        self.quick = None;
        if on {
            self.quick = Some(self.selection_snapshot()?);
        }
        Ok(())
    }
    fn transfer(&mut self, dst: u8, src: u8) -> Result<()> {
        let [_, _, w, h] = self.scene.screen;
        if dst != src {
            self.scene
                .copy(false, [i32::from(dst), 0, 0, w, h, i32::from(src), 0, 0, 0])?;
        }
        if dst != 0 {
            self.scene
                .copy(false, [0, 0, 0, w, h, i32::from(dst), 0, 0, 0])?;
        }
        Ok(())
    }
    pub fn complete_blend(&mut self, now: u64) -> Result<bool> {
        let Some(blend) = self.blend.take() else {
            return Ok(false);
        };
        self.transfer(blend.dest, blend.target)?;
        self.scene.transition = blend.duration;
        self.effect = blend
            .rule
            .map(|asset| serde_json::json!({"kind":"mask","asset":asset,"vague":64}));
        self.wait = now.saturating_add(u64::from(blend.duration));
        Ok(true)
    }
    pub fn validate(&self) -> Result<()> {
        if let Some(line) = &self.line {
            ensure!(
                self.waiting_for_line(line.owner) && line.speaker.len() <= 16384,
                "invalid EAGLS dialogue"
            );
        }
        self.trail.validate()?;
        self.system.validate()?;
        self.controls.validate()?;
        self.layers.validate()?;
        ensure!(
            self.calls.len() <= 16 && self.history.len() <= 500,
            "EAGLS stack overflow"
        );
        ensure!(
            self.current < 5
                && self.parked[self.current].is_none()
                && (self.current == 0 || self.parked[0].is_some()),
            "invalid EAGLS active thread"
        );
        for thread in self.parked.iter().flatten() {
            ensure!(thread.calls.len() <= 16, "EAGLS thread call overflow");
            for f in thread.calls.iter().chain([&thread.frame]) {
                ensure!(f.loops.len() <= 16, "EAGLS thread block overflow");
                crate::file_name(&f.name)?;
            }
        }
        for frame in self.calls.iter().chain([&self.frame]) {
            ensure!(frame.loops.len() <= 16, "EAGLS block overflow");
            crate::file_name(&frame.name)?;
        }
        Ok(())
    }
    // 454d90/454ec0 latch a press and its coordinates until the script
    // reads it. A Gra or Wave job may run for several ticks in between.
    pub fn capture_pointer(&mut self, input: InputFrame) {
        // Replays can supply just the held state. Latch its rising edge on
        // the arriving frame even when script execution is suspended.
        let pressed = input.buttons_pressed | (input.buttons_down & !self.previous);
        self.previous = input.buttons_down;
        for (i, (mouse, key)) in [
            (buttons::MOUSE_LEFT, buttons::ENTER),
            (buttons::MOUSE_RIGHT, buttons::SPACE),
        ]
        .into_iter()
        .enumerate()
        {
            if pressed & mouse != 0 || (self.keyboard_click && pressed & key != 0) {
                self.mouse_edges[i] = Some([input.pointer_x, input.pointer_y]);
            }
        }
        let delta = i32::from(pressed & buttons::WHEEL_DOWN != 0)
            - i32::from(pressed & buttons::WHEEL_UP != 0);
        if delta != 0 {
            self.wheel = if self.wheel.signum() == delta {
                self.wheel.saturating_add(delta)
            } else {
                delta
            };
        }
        self.keyboard_edges = pressed & (buttons::ENTER | buttons::SPACE);
    }
    // Consume a press once, even when the waiting script is not the
    // one taking this tick. In particular a background worker must not
    // steal the dialogue script's edge.
    pub fn accept_input(&mut self, input: InputFrame) {
        let pressed = input.buttons_pressed | (input.buttons_down & !self.previous);
        self.capture_pointer(input);
        if pressed & (buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE) == 0 {
            return;
        }
        for i in 0..self.parked.len() {
            if self.suspended[i] {
                continue;
            }
            let click = if i == self.current {
                &mut self.click
            } else if let Some(t) = &mut self.parked[i] {
                &mut t.click
            } else {
                continue;
            };
            if *click {
                *click = false;
                self.mouse_edges[0] = None;
                self.keyboard_edges = 0;
                break;
            }
        }
    }
    fn waiting_for_line(&self, slot: usize) -> bool {
        if slot == self.current {
            self.click && slot < 5
        } else {
            self.parked
                .get(slot)
                .is_some_and(|t| t.as_ref().is_some_and(|t| t.click))
        }
    }

    pub(super) fn resume_dialogue(&mut self) -> Result<()> {
        let slot = self.line.as_ref().context("missing EAGLS dialogue")?.owner;
        ensure!(self.waiting_for_line(slot), "missing EAGLS dialogue wait");
        if self.suspended[slot] {
            return Ok(());
        }
        if slot == self.current {
            self.click = false;
        } else {
            self.parked[slot].as_mut().unwrap().click = false;
        }
        self.line = None;
        self.mouse_edges[0] = None;
        self.keyboard_edges = 0;
        Ok(())
    }
    pub fn concurrent(&self) -> bool {
        self.parked.iter().any(Option::is_some)
    }
    pub fn suspended(&self) -> bool {
        self.suspended[self.current]
    }
    pub fn rotate(&mut self, finish: bool) -> Result<bool> {
        let Some(next) = (1..5)
            .map(|i| (self.current + i) % 5)
            .find(|&i| self.parked[i].is_some() && !self.suspended[i])
        else {
            ensure!(!finish && !self.suspended(), "all EAGLS threads suspended");
            return Ok(false);
        };
        let thread = self.parked[next].take().context("missing EAGLS thread")?;
        let old = ScriptThread {
            frame: std::mem::replace(&mut self.frame, thread.frame),
            calls: std::mem::replace(&mut self.calls, thread.calls),
            wait: std::mem::replace(&mut self.wait, thread.wait),
            click: std::mem::replace(&mut self.click, thread.click),
        };
        if !finish {
            self.parked[self.current] = Some(old);
        }
        self.current = next;
        Ok(true)
    }
    pub fn resolve(&mut self, event: &Event) -> Result<()> {
        if let Some(label) = self.frame.label.take() {
            self.frame.pc = *event
                .labels
                .get(&label)
                .with_context(|| format!("EAGLS missing label {label}"))?;
        }
        Ok(())
    }
    pub fn step(&mut self, e: &Event, now: u64, input: InputFrame) -> Result<Action> {
        use Action::*;
        use Statement::*;
        self.resolve(e)?;
        let start = self.frame.pc;
        match e.next(&mut self.frame.pc)? {
            End => return Ok(Halt),
            Skip => {}
            History => {
                if self.history.len() == 500 {
                    self.history.pop_front();
                }
                self.history.push_back((self.frame.name.clone(), start));
            }
            Marker(value) => self.frame.marker = self.regs.string(&value)?,
            Bookmark => self.bookmark = start,
            Open => self.enter(None)?,
            Close => {
                if let Some(dest) = self
                    .frame
                    .loops
                    .pop()
                    .context("EAGLS stray closing brace")?
                {
                    self.frame.pc = dest;
                }
            }
            Assign(dest, expr) => self.regs.put(&dest, self.regs.eval(&expr)?)?,
            Speaker(s) => {
                self.bookmark = start;
                self.voice_args = [None; 5];
                self.system.cue = None;
                if let Some((speaker, cue)) = s.split_once('=') {
                    self.speaker = speaker.to_owned();
                    let mut fields = cue.split(',');
                    let name = self
                        .regs
                        .string(fields.next().context("missing EAGLS voice")?)?;
                    crate::file_name(&name)?;
                    self.system.cue = Some(name.clone());
                    for (i, field) in fields.enumerate() {
                        ensure!(i < 5, "too many EAGLS voice fields");
                        self.voice_args[i] = Some(self.regs.int(field)?);
                    }
                    if input.buttons_down & buttons::CTRL == 0 {
                        // 421d45 selects the dedicated voice channel. A new
                        // cue restarts the clip even for the same speaker.
                        self.fade_ms = 0;
                        self.channels[6] = Channel::default();
                        if let Some(sound) = self.channels[6].change(6, name, 0, false)? {
                            return Ok(Audio(sound));
                        }
                    }
                } else {
                    self.speaker = s;
                }
            }
            Dialogue(number, s) => {
                self.message = s;
                let body = crate::lettering::plain(&self.message, &self.regs)?;
                self.layers.voice(now, self.voice_args, &body);
                let who = std::mem::take(&mut self.speaker);
                self.bookmark = start;
                self.click = true;
                // Without an explicit voice length use the same per-character
                // clock as the mouth animation and allow a reading pause.
                let delay = 1000 + 30 * body.chars().count() as u64;
                self.line = Some(crate::dialogue::Line {
                    number,
                    owner: self.current,
                    speaker: who.clone(),
                    hidden: false,
                    auto_at: now.saturating_add(delay),
                });
                return Ok(Text(if who.is_empty() {
                    body
                } else {
                    let name = crate::lettering::plain(&who, &self.regs)?;
                    format!("{name}\n{body}")
                }));
            }
            Command(id, args) => {
                // Neither the timer nor the pointer can change during a
                // host quantum. Yield on the second trip through a poll loop,
                // including when the pointer is outside the label map.
                let poll = (now, self.current, start);
                if matches!(id, 31 | 45)
                    && self.polls[usize::from(id == 45)].replace(poll) == Some(poll)
                {
                    self.frame.pc = start;
                    self.wait = now.saturating_add(1);
                    return Ok(Wait);
                }
                return self.command(id, &args, e, start, now, input);
            }
        }
        Ok(Run)
    }
    fn enter(&mut self, target: Option<usize>) -> Result<()> {
        ensure!(self.frame.loops.len() < 16, "EAGLS nesting exceeds 16");
        self.frame.loops.push(target);
        Ok(())
    }
    fn command(
        &mut self,
        id: u16,
        a: &[String],
        event: &Event,
        start: usize,
        now: u64,
        input: InputFrame,
    ) -> Result<Action> {
        use Action::*;
        if matches!(id, 10 | 13) {
            self.layers.effects(id, a, &self.regs, now)?;
            return Ok(Run);
        }
        if matches!(id,14..=19|29|110|114|134|152|155..=159) {
            self.layers.command(id, a, &self.regs, &mut self.scene)?;
            if id == 157 && self.regs.int(&a[0])? == -1 {
                self.message.clear();
                return Ok(ClearMessage);
            }
            if matches!(id, 114 | 159) && self.regs.int(&a[0])? == 0 {
                return Ok(Present);
            }
            if id != 110 {
                return Ok(Run);
            }
        }
        let a = if id == 100 && a.len() == 6 && a[5].is_empty() {
            &a[..5]
        } else {
            a
        };
        if matches!(id,70..=72|90..=94|130..=132|172) {
            return self.controls(id, a, now, input);
        }
        if matches!(id,113|135..=137|139|140|142..=147) {
            return self.settings(id, a, now, input);
        }
        let n = match id {
            3 | 30 if a.len() <= 1 => a.len(),
            6 if matches!(a.len(), 2 | 5) => a.len(),
            24 if matches!(a.len(), 2 | 3) => a.len(),
            0 | 1 | 74 | 80 | 82 | 84 | 85 | 115 => 2,
            81 | 83 | 86 => 1,
            133 | 141 | 171 if a.len() <= 1 => a.len(),
            4 if matches!(a.len(), 4 | 5) => a.len(),
            12 | 31 | 49 | 110 => 2,
            23 => 7,
            25 => 8,
            37 => 5,
            63 | 75 => 1,
            150 => 9,
            151 => 3,
            111 => 12,
            112 => 16,
            20 => 14,
            34 => 5,
            35 => 2,
            39 => 4,
            8 => 10,
            2 | 9 | 27 => 9,
            21 => 3,
            22 => 1,
            7 | 11 | 170 => 4,
            26 => 8,
            59 => 7,
            60 => 1,
            61 => 8,
            62 | 69 => 3,
            64 | 65 | 68 => 2,
            66 | 67 if a.len() <= 1 => a.len(),
            154 => 12,
            28 => 11,
            40 | 43 | 121 | 124 | 125 | 138 | 149 | 160 => 0,
            44 | 46 | 47 | 51 | 87 | 88 | 101 | 120 | 122 | 123 | 153 | 161 => 1,
            32 | 41 | 42 | 45 | 48 | 50 | 52 | 53 | 55 | 56 | 89 | 148 | 173 => 2,
            57 | 58 => 3,
            33 | 54 | 100 => 5,
            36 if matches!(a.len(), 2 | 3) => a.len(),
            38 => 4,
            _ => bail!("invalid EAGLS opcode {id} or operand count {}", a.len()),
        };
        ensure!(
            a.len() == n,
            "EAGLS {id} expects {n} operands, received {}",
            a.len()
        );
        let r = &mut self.regs;
        let f = &mut self.frame;
        match id {
            0 => {
                let name = r.picture_name(&a[0])?;
                let id = slot(r.int(&a[1])?)?;
                if name != "0" {
                    crate::file_name(&name)?;
                    ensure!(
                        encoding_rs::SHIFT_JIS.encode(&name).0.len() < 64,
                        "EAGLS CG name too long"
                    );
                    return Ok(Picture(id, name));
                }
                self.scene.clear(id);
                if id == 0 {
                    return Ok(Present);
                }
            }
            1 => self.scene.mask(slot(r.int(&a[0])?)?, r.int(&a[1])? != 0),
            8 => {
                let mut copy = [0; 9];
                for (v, token) in copy.iter_mut().zip(a) {
                    *v = r.int(token)?;
                }
                slot(copy[0])?;
                slot(copy[5])?;
                let path = self.scene.image_path(slot(copy[8])?)?;
                copy[8] = 255;
                let value = crate::selection_mask::Map::Label(r.int(&a[9])? as u8);
                return Ok(Masked(crate::SceneMaskCopy { path, value, copy }));
            }
            25 => {
                let dst = slot(r.int(&a[0])?)?;
                let src = slot(r.int(&a[1])?)?;
                let (path, size) = self.scene.source(src).context("missing EAGLS rule image")?;
                let mut copy = [0; 9];
                copy[0] = dst.into();
                for (p, token) in copy[1..5].iter_mut().zip(&a[2..6]) {
                    *p = r.int(token)?;
                }
                copy[5] = src.into();
                let bias = r.int(&a[6])?;
                let divisor = r.int(&a[7])?;
                ensure!((1..=256).contains(&divisor), "invalid EAGLS mask divisor");
                let value = crate::selection_mask::Map::Ramp {
                    bias,
                    divisor,
                    size,
                };
                return Ok(Masked(crate::SceneMaskCopy {
                    path: path.into(),
                    value,
                    copy,
                }));
            }
            2 | 9 => {
                let mut args = [0; 9];
                for (v, token) in args.iter_mut().zip(a) {
                    *v = r.int(token)?
                }
                if self.scene.copy(id == 9, args)? {
                    return Ok(Present);
                }
            }
            3 => return Ok(Present),
            6 => {
                let meta = self.scene.info(slot(r.int(&a[0])?)?);
                r.put(&a[1], meta.is_some().into())?;
                if let Some((name, [w, h])) = meta
                    && a.len() == 5
                {
                    r.write(&r.string(&a[2])?, name.to_owned())?;
                    r.put(&a[3], w as i32)?;
                    r.put(&a[4], h as i32)?;
                }
            }
            7 | 11 => {
                let rect = [r.int(&a[0])?, r.int(&a[1])?, r.int(&a[2])?, r.int(&a[3])?];
                if id == 7 {
                    self.scene.screen = rect;
                } else {
                    self.scene.window = rect;
                }
            }
            21 => self.scene.reserve(
                slot(r.int(&a[0])?)?,
                [r.int(&a[1])? as u32, r.int(&a[2])? as u32],
            )?,
            22 => self.scene.release(slot(r.int(&a[0])?)?),
            24 => {
                let name = r.int(&a[0])?;
                let message = r.int(&a[1])?;
                ensure!(
                    (0..=2).contains(&name) && (0..=2).contains(&message),
                    "invalid EAGLS message window mode"
                );
                self.scene.message_modes = [
                    name,
                    message,
                    a.get(2).map(|v| r.int(v)).transpose()?.unwrap_or(255),
                ];
                if message == 0 && name == 0 {
                    return Ok(ClearMessage);
                }
            }
            26 => {
                let mut args = [0; 5];
                for (v, token) in args.iter_mut().zip(&a[3..]) {
                    *v = r.int(token)?
                }
                for (dest, v) in a.iter().zip(crate::coordinates::line(args)) {
                    r.put(dest, v)?
                }
            }
            27 | 28 => {
                let points = a[2..]
                    .iter()
                    .map(|v| r.int(v))
                    .collect::<Result<Vec<_>>>()?;
                for (dest, v) in a.iter().zip(crate::coordinates::curve(&points)) {
                    r.put(dest, v)?
                }
            }
            23 => {
                // 4158c0: immediate scene update, two-source crossfade, or
                // 40e9d0's bright-first rule with a 64-level soft edge.
                let mode = r.int(&a[0])?;
                let dst = slot(r.int(&a[1])?)?;
                let mut left = slot(r.int(&a[2])?)?;
                let mut right = slot(r.int(&a[3])?)?;
                let mask = slot(r.int(&a[4])?)?;
                let ms = r.int(&a[5])?.max(0) as u32;
                let forward = r.int(&a[6])? != 0;
                if mode == 0 {
                    self.scene.background_to_screen()?;
                    self.layers.compose(&mut self.scene)?;
                } else {
                    ensure!(matches!(mode, 1 | 2), "invalid EAGLS blend mode");
                    if mode == 2 && !forward {
                        std::mem::swap(&mut left, &mut right);
                    }
                    let rule = (mode == 2)
                        .then(|| self.scene.image_path(mask))
                        .transpose()?;
                    if ms > 0 && input.buttons_down & buttons::CTRL == 0 {
                        self.transfer(0, left)?;
                        self.blend = Some(Blend {
                            dest: dst,
                            target: right,
                            duration: ms,
                            rule,
                        });
                    } else {
                        self.transfer(dst, right)?;
                    }
                }
                return Ok(Present);
            }
            4 => {
                let mode = r.int(&a[0])?;
                ensure!(
                    (0..=16).contains(&mode),
                    "invalid EAGLS transition mode {mode}"
                );
                let rule = r.string(&a[1])?;
                let duration = r.int(&a[2])?.max(0) as u32;
                let outgoing = r.int(&a[3])? != 0;
                if a.get(4).map(|v| r.int(v)).transpose()?.unwrap_or(0) != 0 {
                    self.scene.background_to_screen()?;
                    self.layers.compose(&mut self.scene)?;
                }
                let ms = if mode == 0
                    || input.buttons_down & buttons::CTRL != 0
                    || r.int(":SkipFlg")? != 0
                {
                    0
                } else {
                    duration
                };
                self.light = None;
                self.wait = now.saturating_add(u64::from(ms));
                if ms > 0 {
                    match mode {
                        2 | 15 if rule != "0" => {
                            crate::file_name(&rule)?;
                            return Ok(Rule(ms, rule));
                        }
                        5 => {
                            let [_, _, w, h] = self.scene.screen;
                            self.effect = Some(
                                serde_json::json!({"kind":"ordered_dither","cell":[(w/32).max(1),(h/24).max(1)],"steps":32}),
                            );
                        }
                        6 | 7 => {
                            self.light = Some(Light {
                                start: now,
                                duration: ms,
                                outgoing,
                                white: mode == 6,
                            });
                            return Ok(Present);
                        }
                        _ => {}
                    }
                }
                self.scene.transition = ms;
                return Ok(Present);
            }
            12 => {
                let dest = slot(r.int(&a[0])?)?;
                let force = r.int(&a[1])? == 1;
                if force || self.scene.background.is_some() {
                    if dest == 0 {
                        self.scene.background_to_screen()?;
                    }
                    self.layers.compose(&mut self.scene)?;
                    if dest == 0 {
                        return Ok(Present);
                    }
                }
            }
            31 => {
                let key = slot(r.int(&a[1])?)?;
                let at = [input.pointer_x, input.pointer_y];
                if let Some(path) = self.scene.mask_at(key, at)? {
                    return Ok(Sample(a[0].clone(), path, at));
                }
                r.put(&a[0], 0)?;
            }
            49 | 110 => {
                let index = r.int(&a[0])?;
                if id == 49 && index == 0 {
                    self.scene.release(120);
                    return Ok(Run);
                }
                let key = if id == 49 {
                    120
                } else {
                    ensure!(
                        (0..8).contains(&index),
                        "invalid EAGLS dialogue image index"
                    );
                    100 + index as u8
                };
                let name = r.string(&a[1])?;
                crate::file_name(&name)?;
                return Ok(Picture(key, name));
            }
            75 => {
                let on = r.int(&a[0])?;
                ensure!(matches!(on, 0 | 1), "invalid EAGLS selection save mode");
                self.set_quick(on != 0)?;
            }
            20 | 111 | 112 | 150 => {
                let values = a.iter().map(|v| r.int(v)).collect::<Result<Vec<_>>>()?;
                match id {
                    150 => {
                        ensure!((0..256).contains(&values[0]), "invalid EAGLS font slot");
                        self.scene.fonts.insert(values[0], values[1..].try_into()?);
                    }
                    111 => self.scene.dialogue = Some(values.try_into().unwrap()),
                    112 => self.scene.name_window = Some(values.try_into().unwrap()),
                    _ => self.scene.background = Some(values.try_into().unwrap()),
                }
            }
            151 => {
                let idx = slot(r.int(&a[0])?)?;
                self.scene
                    .text_items
                    .insert(idx, [r.string(&a[1])?, r.string(&a[2])?]);
            }
            141 | 171 => {
                // 141 runs the Windows performance dialog before the same
                // global-save routine used by 171. Desktop uses the host
                // graphics profile selected before the VM starts.
                return Ok(SaveGlobals);
            }
            34 => {
                let mode = r.int(&a[0])?;
                let consume = r.int(&a[4])? != 0;
                let (state, x, y) = match mode {
                    0 | 1 => {
                        let key = if mode == 0 {
                            buttons::ENTER
                        } else {
                            buttons::SPACE
                        };
                        let edge = self.mouse_edges[mode as usize].take();
                        let clicked = edge.is_some()
                            || (self.keyboard_click && self.keyboard_edges & key != 0);
                        self.keyboard_edges &= !key;
                        let [x, y] = edge.unwrap_or([input.pointer_x, input.pointer_y]);
                        (i32::from(clicked), x, y)
                    }
                    2 => {
                        // 454c70 reads one detent. The clear flag drains
                        // the rest of the accumulated wheel movement.
                        let wheel = self.wheel.signum();
                        self.wheel = if consume { 0 } else { self.wheel - wheel };
                        (wheel, 0, 0)
                    }
                    _ => bail!("unknown EAGLS mouse mode {mode}"),
                };
                r.put(&a[1], state)?;
                r.put(&a[2], x)?;
                r.put(&a[3], y)?;
            }
            37 => {
                let mut config = [0; 5];
                for (value, arg) in config.iter_mut().zip(a) {
                    *value = r.int(arg)?;
                }
                self.trail.configure(config, now, input)?;
            }
            35 => {
                let mode = r.int(&a[0])?;
                ensure!(matches!(mode, 0 | 1), "invalid EAGLS cursor mode");
                self.scene.cursor = [mode, r.int(&a[1])?];
            }
            39 => {
                return Ok(Warp(crate::pointer::Warp::new(
                    now,
                    [input.pointer_x, input.pointer_y],
                    [r.int(&a[0])?, r.int(&a[1])?, r.int(&a[2])?, r.int(&a[3])?],
                )?));
            }
            30 => {
                self.bookmark = start;
                self.click = true;
                return Ok(Input);
            }
            32 => {
                r.put(&a[0], input.pointer_x)?;
                r.put(&a[1], input.pointer_y)?;
            }
            33 => {
                let (x, y) = (input.pointer_x, input.pointer_y);
                let inside = x > r.int(&a[1])?
                    && x < r.int(&a[3])?
                    && y > r.int(&a[2])?
                    && y < r.int(&a[4])?;
                r.put(&a[0], i32::from(inside))?;
            }
            36 => {
                // 426db7's third field selects a setter for 7b0cf0.
                // The two-field form alone reads 454fc0/454fd0.
                if let Some(mode) = a.get(2) {
                    self.keyboard_click = r.int(mode)? == 0;
                } else {
                    let held = input.buttons_down & input_key(r.int(&a[1])?)? != 0;
                    r.put(&a[0], held.into())?;
                }
            }
            38 => {
                let key = match r.int(&a[0])? {
                    0 => buttons::MOUSE_LEFT,
                    1 => buttons::MOUSE_RIGHT,
                    v => bail!("unknown mouse button {v}"),
                };
                r.put(&a[1], i32::from(input.buttons_down & key != 0))?;
                r.put(&a[2], input.pointer_x)?;
                r.put(&a[3], input.pointer_y)?;
            }
            40 => self.bookmark = f.pc,
            41 | 42 => {
                let label = r.string(&a[0])?;
                let name = r.string(&a[1])?;
                let target = if name == "0" { f.name.clone() } else { name };
                crate::file_name(&target)?;
                let change = target != f.name;
                let old = std::mem::replace(
                    f,
                    Frame {
                        name: target,
                        label: Some(label),
                        ..Frame::default()
                    },
                );
                if id == 42 {
                    ensure!(self.calls.len() < 16, "EAGLS call overflow");
                    self.calls.push(old);
                }
                if change {
                    return Ok(Load);
                }
            }
            43 => {
                let old = self.calls.pop().context("EAGLS return without call")?;
                let change = old.name != f.name;
                *f = old;
                if change {
                    return Ok(Load);
                }
            }
            44 | 45 | 48 => {
                let t = self
                    .timers
                    .get_mut(r.int(&a[0])? as usize)
                    .context("EAGLS timer outside 0..9")?;
                match id {
                    44 => *t = now,
                    45 => r.put(&a[1], now.wrapping_sub(*t) as i32)?,
                    _ => {
                        self.wait = t
                            .saturating_add(r.int(&a[1])? as u32 as u64)
                            .saturating_add(1)
                    }
                }
            }
            46 => {
                self.wait = now
                    .saturating_add(r.int(&a[0])? as u32 as u64)
                    .saturating_add(1)
            }
            47 => self.subtitle = r.string(&a[0])?,
            50 => r.declare(&r.string(&a[0])?, r.int(&a[1])?)?,
            51 => r.delete(&r.string(&a[0])?)?,
            52 => r.write(&r.string(&a[0])?, r.string(&a[1])?)?,
            53 => r.put(&a[1], i32::from(r.exists(&r.string(&a[0])?)))?,
            54 => {
                let s = r.string(&a[1])?;
                let bytes = encoding_rs::SHIFT_JIS.encode(&s).0;
                let i = r.int(&a[2])? as usize;
                let j = r.int(&a[3])? as usize;
                if i >= bytes.len() {
                    r.put(&a[4], 0)?;
                } else {
                    ensure!(j >= i, "invalid EAGLS substring bounds");
                    let part = event::text(&bytes[i..=j.min(bytes.len() - 1)])?;
                    r.write(&r.string(&a[0])?, part)?;
                    r.put(&a[4], 1)?;
                }
            }
            55 => r.put(&r.string(&a[0])?, r.int(&a[1])?)?,
            56 => {
                let range = (r.int(&a[1])? as u32).wrapping_add(1);
                ensure!(range != 0, "invalid EAGLS random limit");
                self.random = self.random.wrapping_mul(214013).wrapping_add(2531011);
                let value = (now as u32).wrapping_add((self.random >> 16) & 32767) % range;
                r.put(&a[0], value as i32)?;
            }
            57 => {
                let value = r.int(&a[1])?;
                let width = r.int(&a[2])?.clamp(0, 10) as usize;
                let digits = value.unsigned_abs().to_string();
                let mut s = "　".repeat(width.saturating_sub(digits.len()));
                if value < 0 {
                    s.push('－');
                }
                s.extend(
                    digits
                        .bytes()
                        .map(|c| char::from_u32('０' as u32 + u32::from(c - b'0')).unwrap()),
                );
                r.write(&r.string(&a[0])?, s)?;
            }
            58 => r.put(&a[0], i32::from(r.string(&a[1])? == r.string(&a[2])?))?,
            59 => r.write(&r.string(&a[0])?, r.formatted(&a[1], &a[2..])?)?,
            154 => {
                for (color, args) in self.scene.colors.iter_mut().zip(a.chunks_exact(3)) {
                    *color = [
                        r.int(&args[0])? as u8,
                        r.int(&args[1])? as u8,
                        r.int(&args[2])? as u8,
                    ];
                }
            }
            63 => return Ok(ProbeDisplay(a[0].clone())),
            60..=62 | 64..=69 => return Ok(Movie(crate::movie::Movie::parse(id, a, r)?)),
            74 => self.scene.menu_cursor = [r.int(&a[0])?, r.int(&a[1])?],
            115 => {
                self.scene
                    .layer_reset
                    .insert(slot(r.int(&a[0])?)?, r.int(&a[1])?);
            }
            80..=82 => {
                let slot = r.int(&a[0])? as usize;
                ensure!(slot < 5, "invalid EAGLS thread slot");
                let running = slot == self.current || self.parked[slot].is_some();
                if id == 82 {
                    r.put(&a[1], i32::from(running))?;
                } else if id == 81 {
                    ensure!(
                        slot != 0 && slot != self.current,
                        "invalid EAGLS thread cancellation"
                    );
                    self.parked[slot] = None;
                    self.wait = now.saturating_add(100);
                    return Ok(Rotate(slot));
                } else {
                    ensure!(!running, "EAGLS thread {slot} already running");
                    let name = r.string(&a[1])?;
                    crate::file_name(&name)?;
                    self.parked[slot] = Some(ScriptThread {
                        frame: Frame {
                            name,
                            ..Frame::default()
                        },
                        ..ScriptThread::default()
                    });
                    self.suspended[slot] = false;
                    return Ok(Rotate(slot));
                }
            }
            83 => r.put(&a[0], self.current as i32)?,
            84 | 85 => {
                let before = r.int(&a[0])?;
                ensure!(matches!(before, 0 | 1), "invalid EAGLS lock value");
                let success = before == i32::from(id == 85);
                if success {
                    r.put(&a[0], 1 - before)?;
                }
                r.put(&a[1], success.into())?;
                self.bookmark = f.pc;
            }
            86 => self.wait = now.saturating_add(r.int(&a[0])? as u32 as u64),
            133 => return Ok(Exit),
            87..=89 => {
                let slot = self
                    .suspended
                    .get_mut(r.int(&a[0])? as usize)
                    .context("invalid EAGLS thread")?;
                if id == 89 {
                    r.put(&a[1], i32::from(*slot))?;
                } else {
                    *slot = id == 88;
                }
            }
            100 => {
                let ch = r.int(&a[2])? as u32;
                let channel = self
                    .channels
                    .get_mut(ch as usize)
                    .context("EAGLS wave channel")?;
                let name = r.string(&a[0])?;
                let mode = r.int(&a[1])?;
                // 429f72 forwards operand five to EGLS_Play. The fourth
                // operand selects file streaming in EGLS_Open (100011ea).
                // For resident voices 100013ce forwards only the repeat bit.
                let offset = r.int(&a[4])?;
                let stream = r.int(&a[3])?;
                ensure!(stream >= 0, "negative EAGLS wave stream interval");
                let skipping = input.buttons_down & buttons::CTRL != 0;
                self.fade_ms = stream as u32;
                if let Some(action) = channel.change(ch, name, mode, skipping)? {
                    if stream > 0 && matches!(action, Wave::Play { repeat: true, .. }) {
                        return Ok(StreamLoop(
                            action,
                            u32::try_from(offset).context("negative EAGLS stream loop offset")?,
                        ));
                    }
                    return Ok(Audio(action));
                }
            }
            101 => {
                let ch = r.int(&a[0])? as u32;
                let channel = self
                    .channels
                    .get_mut(ch as usize)
                    .context("EAGLS wave channel")?;
                *channel = Channel::default();
                return Ok(Audio(Wave::Stop(ch, false)));
            }
            120..=123 => {
                let taken = f
                    .branches
                    .get_mut(f.loops.len())
                    .context("invalid EAGLS block depth")?;
                let run = match id {
                    120 => {
                        *taken = r.eval(&a[0])? != 0;
                        *taken
                    }
                    121 => {
                        let run = !*taken;
                        *taken = true;
                        run
                    }
                    122 => {
                        let run = !*taken && r.eval(&a[0])? != 0;
                        *taken |= run;
                        run
                    }
                    // The original jumps past the matching block on nonzero.
                    _ => r.eval(&a[0])? == 0,
                };
                event.block(&mut f.pc, !run)?;
                if run {
                    self.enter((id == 123).then_some(start))?;
                }
            }
            124 | 125 => {
                let depth = f
                    .loops
                    .iter()
                    .rposition(Option::is_some)
                    .context("EAGLS loop not found")?;
                let dest = f.loops[depth].unwrap();
                f.loops.truncate(depth);
                f.pc = dest;
                if id == 124 {
                    event.next(&mut f.pc)?;
                    event.block(&mut f.pc, true)?;
                }
            }
            // Both executables parse two fields then go straight to the
            // shared scheduler without evaluating either operand.
            148 => {}
            138 => r.clear_local(),
            149 => {
                self.history.clear();
                self.system.clear_history();
            }
            153 => r.write(
                &r.string(&a[0])?,
                if self.message.is_empty() {
                    "　".to_owned()
                } else {
                    self.message.clone()
                },
            )?,
            160 => self.message.clear(),
            161 => self.message = r.string(&a[0])?,
            170 => {
                let name = r.string(&a[0])?;
                let factor = r.int(&a[1])?;
                let start = r.int(&a[2])?;
                let stride = r.int(&a[3])?;
                // The native 100-element loop can overrun its register
                // for large strides. Do not write adjacent variables.
                ensure!(
                    name.starts_with('_') && !name.contains('['),
                    "invalid EAGLS table name"
                );
                ensure!(
                    start == 0 && stride == 1,
                    "EAGLS table outside integer register"
                );
                for i in 0..100 {
                    r.put(&format!("{name}[{i}]"), (factor.wrapping_mul(i) / 1000) ^ 2)?;
                }
            }
            173 => r.put(&a[0], decimal(&r.string(&a[1])?))?,
            _ => unreachable!(),
        }
        Ok(if self.wait > now { Wait } else { Run })
    }
}

// DirectInput key state indices. 0xee is the engine's special combined Ctrl query.
fn input_key(scan: i32) -> Result<u64> {
    use buttons::*;
    Ok(match scan {
        1 => ESCAPE,
        2..=10 => KEY_1 << (scan - 2),
        11 => KEY_0,
        14 => BACKSPACE,
        15 => TAB,
        16 => KEY_Q,
        17 => KEY_W,
        18 => KEY_E,
        19 => KEY_R,
        20 => KEY_T,
        23 => KEY_I,
        28 | 156 => ENTER,
        29 | 157 | 238 => CTRL,
        30 => KEY_A,
        31 => KEY_S,
        32 => KEY_D,
        33 => KEY_F,
        35 => KEY_H,
        36 => KEY_J,
        38 => KEY_L,
        42 | 54 => SHIFT,
        44 => KEY_Z,
        46 => KEY_C,
        47 => KEY_V,
        48 => KEY_B,
        49 => KEY_N,
        50 => KEY_M,
        56 | 184 => ALT,
        57 => SPACE,
        59..=68 => F1 << (scan - 59),
        87 => F11,
        88 => F12,
        199 => HOME,
        200 => UP,
        201 => PAGE_UP,
        203 => LEFT,
        205 => RIGHT,
        207 => END,
        208 => DOWN,
        209 => PAGE_DOWN,
        210 => INSERT,
        211 => DELETE,
        _ => bail!("unmapped EAGLS DirectInput key {scan}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn encode(source: &str) -> Vec<u8> {
        let mut bytes = vec![0u8; 3600];
        let (text, _, errors) = encoding_rs::SHIFT_JIS.encode(source);
        assert!(!errors);
        bytes.extend_from_slice(&text);
        bytes
    }
    fn execute(source: &str) -> Result<State> {
        let e = Event::parse(encode(source))?;
        let mut s = State::new("sample.dat".into());
        for _ in 0..128 {
            match s.step(&e, 150, InputFrame::default())? {
                Action::Halt => return Ok(s),
                Action::Run => {}
                a => bail!("unexpected {a:?}"),
            }
        }
        bail!("test budget exhausted")
    }
    #[test]
    fn dispatch_holes_and_bounds() {
        assert_eq!((0..=173).filter(|i| event::valid(*i)).count(), 139);
        for id in 0..=174 {
            let script = encode(&format!("{id}()"));
            match id {
                5
                | 73
                | 76..=79
                | 95..=99
                | 102..=109
                | 116..=119
                | 126..=129
                | 162..=169
                | 174 => assert!(event::check_boot(script).is_err()),
                _ => assert!(event::check_boot(script).is_ok(), "{id}"),
            }
        }
        assert!(
            execute("4()")
                .err()
                .unwrap()
                .to_string()
                .contains("operand count")
        );
        assert!(execute("44(10)").is_err());
        assert!(execute("43()").is_err());
        assert!(execute("124()").is_err());
        assert!(execute("50(\"_bad\",2)").is_err());
        assert!(execute("120(0){").is_err());
        assert!(execute("50(\"_a\",0)\n_a[100]=1").is_err());
    }
    #[test]
    fn branches_and_until_loop() {
        let s=execute("50(\"_x\",0)\n_X=0\n123,(_x,3,=){\n_x=_x,1,+\n};\n120,(0){\n_x=99\n};\n122,(_x,3,=){\n_x[1]=17\n};\n121{\n_x=88\n};\n%").unwrap();
        assert_eq!(s.regs.int("_x").unwrap(), 3);
        assert_eq!(s.regs.int("_X[1]").unwrap(), 17);
        let s = execute("50(\"_n\",0)\n123,(0){\n_n=_n,1,+\n120,(_n,3,<){125()};\n124()\n};\n%")
            .unwrap();
        assert_eq!(s.regs.int("_n").unwrap(), 3);
    }
    #[test]
    fn all_postfix_operators() {
        let r = Registers::default();
        for (op, expected) in [
            ("+", 8),
            ("-", 4),
            ("*", 12),
            ("/", 3),
            ("%", 0),
            (">", 1),
            ("<", 0),
            ("=", 0),
            ("!", 1),
            ("&", 1),
            ("|", 1),
            ("^", 2),
        ] {
            assert_eq!(r.eval(&format!("6,2,{op}")).unwrap(), expected);
        }
        assert_eq!(r.eval("-5,2,%").unwrap(), -1);
        assert_eq!(r.eval("3,0,/").unwrap(), -1);
        assert_eq!(r.eval("2147483647,1,+").unwrap(), i32::MIN);
        assert!(r.eval("0,+").is_err());
    }
    #[test]
    fn cp932_and_byte_offsets() {
        let source = "42(\"sub\",0)\n&\"完了\"\n%\n$sub\n43()";
        let mut bytes = encode(source);
        let pc = bytes.iter().position(|&v| v == b'$').unwrap() - 3600;
        bytes[..3].copy_from_slice(b"sub");
        bytes[32..36].copy_from_slice(&(pc as u32).to_le_bytes());
        let e = Event::parse(bytes.clone()).unwrap();
        let mut s = State::new("boot.dat".into());
        for _ in 0..3 {
            assert_eq!(s.step(&e, 0, InputFrame::default()).unwrap(), Action::Run);
        }
        assert_eq!(
            s.step(&e, 0, InputFrame::default()).unwrap(),
            Action::Text("完了".into())
        );
        bytes[32..36].fill(255);
        assert!(Event::parse(bytes).is_err());
        assert!(event::check_boot(encode("&\"broken")).is_err());
    }
    #[test]
    fn registers_and_history() {
        let s=execute("50(\"_s\",1)\n50(\"@x\",0)\n52(\"_s\",\"12,34\")\n173(@x,_s)\n58(@x[1],_s,\"12,34\")\n54(\"_s\",\"漢字\",2,3,@x[2])\n~abc\n149()\n%").unwrap();
        assert_eq!(s.regs.string("_s").unwrap(), "字");
        assert_eq!(s.regs.int("@x").unwrap(), 12);
        assert_eq!(s.regs.int("@x[1]").unwrap(), 1);
        assert_eq!(s.regs.int("@x[2]").unwrap(), 1);
        assert_eq!(s.history.len(), 0);
    }
    #[test]
    fn timer_pointer_and_resume() {
        let e = Event::parse(encode(
            "50(\"_v\",0)\n44(3)\n45(3,_v)\n32(_v[1],_v[2])\n33(_v[3],2,3,9,10)\n48(3,25)\n%",
        ))
        .unwrap();
        let mut s = State::new("boot.dat".into());
        let input = InputFrame {
            pointer_x: 2,
            pointer_y: 7,
            ..Default::default()
        };
        for _ in 0..2 {
            s.step(&e, 80, input).unwrap();
        }
        let mut s: State = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        for _ in 0..3 {
            s.step(&e, 90, input).unwrap();
        }
        assert_eq!(s.regs.int("_v").unwrap(), 10);
        assert_eq!(s.regs.int("_v[1]").unwrap(), 2);
        assert_eq!(s.regs.int("_v[2]").unwrap(), 7);
        assert_eq!(s.regs.int("_v[3]").unwrap(), 0);
        assert_eq!(s.step(&e, 100, input).unwrap(), Action::Wait);
        assert_eq!(s.wait, 106);
    }

    #[test]
    fn skip_large_event_arm() -> Result<()> {
        let body = "50(\"_ignored\",0)\n".repeat(10_000);
        let source = format!("120,(0){{\n{body}&\"{{ }}\"\n}};\n50(\"_n\",0)\n_n=7\n%");
        assert_eq!(execute(&source)?.regs.int("_n")?, 7);
        Ok(())
    }

    #[test]
    fn local_bank_lifetime_and_messages() -> Result<()> {
        let s = execute(concat!(
            "50(\"_a\",0)\n50(\"@b\",0)\n50(\"_s\",1)\n",
            "55(\"@b\",7)\n56(@b[1],9)\n57(\"_s\",@b,3)\n161(_s)\n",
            "50(\"@t\",1)\n153(\"@t\")\n160()\n138()\n53(\"_a\",@b[2])\n",
            "53(\"_s\",@b[3])\n50(\"_s\",1)\n51(\"_s\")\n53(\"_s\",@b[4])\n%",
        ))?;
        assert_eq!(s.regs.int("@b")?, 7);
        assert!((0..=9).contains(&s.regs.int("@b[1]")?));
        assert_eq!(s.regs.int("@b[2]")?, 0);
        assert_eq!(s.regs.int("@b[3]")?, 0);
        assert_eq!(s.regs.int("@b[4]")?, 0);
        assert_eq!(s.regs.string("@t")?, "　　７");
        assert!(s.message.is_empty());
        Ok(())
    }

    #[test]
    fn scan_codes_and_mouse_buttons() -> Result<()> {
        let e = Event::parse(encode(
            "50(\"_x\",0)\n36(_x,238)\n38(1,_x[1],_x[2],_x[3])\n30(0)",
        ))?;
        let input = InputFrame {
            buttons_down: buttons::CTRL | buttons::MOUSE_RIGHT,
            pointer_x: 123,
            pointer_y: 345,
            ..Default::default()
        };
        let mut s = State::new("test.dat".into());
        for _ in 0..3 {
            assert_eq!(s.step(&e, 0, input)?, Action::Run);
        }
        for (i, v) in [1, 1, 123, 345].into_iter().enumerate() {
            assert_eq!(s.regs.int(&format!("_x[{i}]"))?, v);
        }
        assert_eq!(s.step(&e, 0, input)?, Action::Input);
        assert!(s.click);
        Ok(())
    }

    #[test]
    fn loop_offset_does_not_seek_one_shot_audio() -> Result<()> {
        let event = Event::parse(encode(
            "100(voice,0,6,0,304)\n100(voice,3,6,0,304)\n100(bgm,1,0,0,304)\n100(bgm2,1,0,200,304)\n100(bgm3,6,0,200,0)\n100(bgm4,1,0,200,-1)\n%",
        ))?;
        let mut s = State::new("sample.dat".into());
        let frame = InputFrame::default();
        assert!(matches!(
            s.step(&event, 0, frame)?,
            Action::Audio(Wave::Play { repeat: false, .. })
        ));
        assert_eq!(
            s.step(&event, 0, frame)?,
            Action::Audio(Wave::Stop(6, false))
        );
        assert!(matches!(
            s.step(&event, 0, frame)?,
            Action::Audio(Wave::Play { repeat: true, .. })
        ));
        assert!(matches!(
            s.step(&event, 0, frame)?,
            Action::StreamLoop(
                Wave::Play {
                    repeat: true,
                    fade: false,
                    ..
                },
                304
            )
        ));
        assert!(matches!(
            s.step(&event, 0, frame)?,
            Action::StreamLoop(
                Wave::Play {
                    repeat: true,
                    fade: true,
                    ..
                },
                0
            )
        ));
        assert!(s.step(&event, 0, frame).is_err());
        assert_eq!(input_key(210)?, buttons::INSERT);
        Ok(())
    }
    #[test]
    fn external_event_return_and_wave() -> Result<()> {
        let main = Event::parse(encode("42(\"sub\",\"next.dat\")\n101(6)\n%"))?;
        let mut target = encode("100(\"clip\",0,6,0,0)\n43()");
        target[..3].copy_from_slice(b"sub");
        let target = Event::parse(target)?;
        let mut s = State::new("boot.dat".into());
        let input = InputFrame::default();
        assert_eq!(s.step(&main, 0, input)?, Action::Load);
        assert_eq!(s.frame.name, "next.dat");
        assert_eq!(
            s.step(&target, 0, input)?,
            Action::Audio(Wave::Play {
                name: "clip".into(),
                channel: 6,
                repeat: false,
                fade: false,
            })
        );
        assert_eq!(s.step(&target, 0, input)?, Action::Load);
        assert_eq!(s.frame.name, "boot.dat");
        assert_eq!(
            s.step(&main, 0, input)?,
            Action::Audio(Wave::Stop(6, false))
        );
        assert_eq!(s.step(&main, 0, input)?, Action::Halt);
        assert!(execute("41(\"entry\",\"../other.dat\")").is_err());
        Ok(())
    }

    #[test]
    fn thread_flags_and_metadata() -> Result<()> {
        let s = execute(concat!(
            "50(\"_v\",0)\n88(1)\n89(1,_v)\n87(1)\n89(1,_v[1])\n",
            "40()\n47(\"chapter\")\n148(_unknown,_unknown)\n%",
        ))?;
        assert_eq!(s.regs.int("_v")?, 1);
        assert_eq!(s.regs.int("_v[1]")?, 0);
        assert!(s.bookmark > 0);
        assert_eq!(s.subtitle, "chapter");
        Ok(())
    }

    #[test]
    fn scene_cg_query_and_crop() -> Result<()> {
        let e = Event::parse(encode(concat!(
            "50(\"_r\",0)\n50(\"_s\",1)\n21(1,100,50)\n0(\"photo\",1)\n",
            "1(1,1)\n6(1,_r,\"_s\",_r[1],_r[2])\n7(3,2,800,600)\n",
            "2(0,-20,5,60,20,1,0,0,0)\n9(0,0,10,100,50,1,0,0,128)\n",
            "22(1)\n6(1,_r[3])\n3()\n0(0,0)\n%"
        )))?;
        let mut s = State::new("test.dat".into());
        let frame = InputFrame::default();
        for _ in 0..3 {
            assert_eq!(s.step(&e, 0, frame)?, Action::Run);
        }
        assert_eq!(s.step(&e, 0, frame)?, Action::Picture(1, "photo".into()));
        s.scene
            .picture(1, "photo".into(), "CG/photo.bmp".into(), [100, 50])?;
        for _ in 0..3 {
            assert_eq!(s.step(&e, 0, frame)?, Action::Run);
        }
        assert_eq!(s.regs.string("_s")?, "photo");
        assert_eq!(s.regs.int("_r")?, 1);
        assert_eq!(s.regs.int("_r[1]")?, 100);
        assert_eq!(s.regs.int("_r[2]")?, 50);
        assert_eq!(s.step(&e, 0, frame)?, Action::Present);
        assert_eq!(s.step(&e, 0, frame)?, Action::Present);
        assert_eq!(s.step(&e, 0, frame)?, Action::Run);
        assert_eq!(s.step(&e, 0, frame)?, Action::Run);
        assert_eq!(s.regs.int("_r[3]")?, 0);
        assert_eq!(s.step(&e, 0, frame)?, Action::Present);
        let (layers, count) = s.scene.layers(0)?;
        assert_eq!(count, 2);
        let layers: serde_json::Value = serde_json::from_slice(&layers)?;
        let first = &layers["layers"][0]["layer"];
        assert_eq!(first["paint"]["asset"], "CG/photo.bmp");
        assert_eq!(first["rect"], serde_json::json!([3, 7, 40.0, 20.0]));
        assert_eq!(layers["layers"][1]["layer"]["opacity"], 128);
        assert_eq!(s.step(&e, 0, frame)?, Action::Present);
        let (layers, count) = s.scene.layers(count)?;
        assert_eq!(count, 0);
        assert!(std::str::from_utf8(&layers)?.contains("remove"));
        assert!(execute("0(\"../bad\",1)").is_err());
        assert!(execute("21(0,-1,5)").is_err());
        assert!(execute("2(100,0,0,32,32,1,0,0,32)").is_err());
        Ok(())
    }

    #[test]
    fn dialogue_number_and_style_survive_while_history_and_delay_ignore_markup() -> Result<()> {
        let msg = "(C=255,0,0)red(R)(E)end";
        for (prefix, number) in [("00042", Some(42)), ("", None), ("100000", None)] {
            let e = Event::parse(encode(&format!("&{prefix}'{msg}'")))?;
            let mut s = State::new("s.dat".into());
            assert_eq!(
                s.step(&e, 100, InputFrame::default())?,
                Action::Text("red\nend".into())
            );
            assert_eq!(s.message, msg);
            let line = s.line.as_ref().unwrap();
            assert_eq!(line.number, number);
            assert_eq!(line.auto_at, 1100 + 7 * 30);
        }
        Ok(())
    }

    #[test]
    fn voice_prefix() -> Result<()> {
        let e = Event::parse(encode("#Alice=\"cue\",4,2\n&'hello'\n%"))?;
        let mut s = State::new("s.dat".into());
        assert_eq!(
            s.step(&e, 0, InputFrame::default())?,
            Action::Audio(Wave::Play {
                channel: 6,
                name: "cue".into(),
                repeat: false,
                fade: false
            })
        );
        assert_eq!(s.voice_args, [Some(4), Some(2), None, None, None]);
        assert_eq!(
            s.step(&e, 0, InputFrame::default())?,
            Action::Text("Alice\nhello".into())
        );
        Ok(())
    }

    #[test]
    fn coordinates_and_table() -> Result<()> {
        let s = execute(concat!(
            "50(\"_p\",0)\n170(\"_p\",1000,0,1)\n",
            "26(_p,_p[1],_p[2],10,20,6,22,1)\n",
            "27(_p[3],_p[4],0,0,4,10,8,0,5000)\n",
            "28(_p[5],_p[6],1,2,100,200,300,400,50,60,5000)\n",
            "26(_p[7],_p[8],_p[9],0,0,1,1,2)\n%"
        ))?;
        for (i, v) in [9, 20, 1, 4, 5, 1, 2, -1, -1, 0].into_iter().enumerate() {
            assert_eq!(s.regs.int(&format!("_p[{i}]"))?, v);
        }
        assert_eq!(s.regs.int("_p[99]")?, 99 ^ 2);
        Ok(())
    }

    #[test]
    fn restored_dialogue_releases_only_the_waiting_script() -> Result<()> {
        let event = Event::parse(encode("80(1,\"job.dat\")\n!Alice\n&\"hello\""))?;
        let mut s = State::new("main.dat".into());
        let input = InputFrame::default();
        assert_eq!(s.step(&event, 0, input)?, Action::Rotate(1));
        assert_eq!(s.step(&event, 0, input)?, Action::Run);
        assert_eq!(
            s.step(&event, 0, input)?,
            Action::Text("Alice\nhello".into())
        );
        assert!(s.rotate(false)?);
        s.click = true;
        let mut restored: State = serde_json::from_slice(&s.selection_snapshot()?)?;
        restored.validate()?;
        assert_eq!(restored.line.as_ref().unwrap().speaker, "Alice");
        assert_eq!(restored.message, "hello");
        restored.resume_dialogue()?;
        assert!(restored.click);
        assert!(restored.rotate(false)?);
        assert!(!restored.click);
        Ok(())
    }

    #[test]
    fn thread_contexts_share_registers_and_locks() -> Result<()> {
        let main = Event::parse(encode(
            "50(\"@v\",0)\n80(1,\"job.dat\")\n82(1,@v[2])\n84(@v,@v[3])\n85(@v,@v[4])\n81(1)\n82(1,@v[5])\n133()",
        ))?;
        let child = Event::parse(encode("83(@v[6])\n84(@v,@v[1])\n86(30)\n%"))?;
        let mut s = State::new("main.dat".into());
        let input = InputFrame::default();
        assert_eq!(s.step(&main, 1, input)?, Action::Run);
        assert_eq!(s.step(&main, 1, input)?, Action::Rotate(1));
        s.click = true;
        assert!(s.rotate(false)?);
        s.accept_input(InputFrame {
            buttons_pressed: buttons::ENTER,
            ..Default::default()
        });
        assert_eq!(s.frame.name, "job.dat");
        assert_eq!(s.step(&child, 1, input)?, Action::Run);
        assert_eq!(s.step(&child, 1, input)?, Action::Run);
        assert_eq!(s.step(&child, 1, input)?, Action::Wait);
        assert_eq!(s.wait, 31);
        let mut s: State = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        s.validate()?;
        assert!(s.rotate(false)?);
        assert_eq!(s.wait, 0);
        assert!(!s.click);
        for _ in 0..3 {
            assert_eq!(s.step(&main, 1, input)?, Action::Run);
        }
        assert_eq!(s.step(&main, 1, input)?, Action::Rotate(1));
        assert!(!s.concurrent());
        assert_eq!(s.wait, 101);
        assert_eq!(s.step(&main, 101, input)?, Action::Run);
        assert_eq!(s.step(&main, 101, input)?, Action::Exit);
        for (i, value) in [0, 1, 1, 0, 1, 0, 1].into_iter().enumerate() {
            assert_eq!(s.regs.int(&format!("@v[{i}]"))?, value);
        }
        Ok(())
    }

    #[test]
    fn typed_format_and_colors() -> Result<()> {
        let s = execute(concat!(
            "50(\"_s\",1)\n52(\"_s\",\"空\")\n",
            "59(\"_s\",\"%s%04d %02X %%\",_s,42,12,0,0)\n",
            "154(1,2,3,4,5,6,7,8,9,10,11,12)\n%"
        ))?;
        assert_eq!(s.regs.string("_s")?, "空0042 0C %");
        assert_eq!(s.scene.colors[0], [1, 2, 3]);
        assert_eq!(s.scene.colors[3], [10, 11, 12]);
        assert!(execute("50(\"_s\",1)\n59(\"_s\",\"%s\",1,0,0,0,0)").is_err());
        Ok(())
    }
    #[test]
    fn numbered_blocks_and_multiline_assignments() -> Result<()> {
        let s = execute("50(\"_x\",0)\r\n120,12(0){_x=1,\r\n}12;121,13{_x\r\n=9,\r\n}13;%")?;
        assert_eq!(s.regs.int("_x")?, 9);
        Ok(())
    }

    #[test]
    fn globals_and_selection_do_not_capture_previous_selection() -> Result<()> {
        let s = execute(
            "50(\"_tmp\",0)\n50(\"_caption\",1)\n50(\"@win\",0)\n55(\"@win\",7)\n:OptionNum3=17,\n75(1)\n75(1)\n138()\n%",
        )?;
        let saved: State = serde_json::from_slice(s.quick.as_deref().unwrap())?;
        assert!(saved.quick.is_none());
        assert!(saved.regs.exists("_tmp"));
        assert!(!s.regs.exists("_tmp") && !s.regs.exists("_caption"));
        let persistent = saved.regs.persistent();
        assert_eq!(persistent.int("@win")?, 7);
        assert_eq!(persistent.int(":OptionNum3")?, 17);
        assert!(!persistent.exists("_tmp"));
        Ok(())
    }

    #[test]
    fn transition_input_image_and_font_operands() -> Result<()> {
        let e = Event::parse(encode(concat!(
            "150(1,16,0,0,0,0,0,0,0)\n151(0,\"One\",\"Two\")\n",
            "20(2,0,0,800,600,0,0,800,600,0,0,0,255,0)\n4(1,0,123,0,1)\n",
            "50(\"_v\",0)\n34(0,_v,_v[1],_v[2],1)\n31(_v,2)\n",
            "8(1,0,0,800,600,3,0,0,2,42)\n25(4,2,0,0,800,600,-1,64)\n",
            "63(_v)\n141()\n171()\n100(\"WAVE\\b\",5,3,200,0,)\n%"
        )))?;
        let mut s = State::new("sample.dat".into());
        s.scene
            .picture(2, "choice".into(), "CG/choice.bmp".into(), [800, 600])?;
        let frame = InputFrame {
            buttons_pressed: buttons::MOUSE_LEFT,
            pointer_x: 23,
            pointer_y: 90,
            ..Default::default()
        };
        s.accept_input(frame);
        let next = |s: &mut State| s.step(&e, 15, frame);
        for _ in 0..3 {
            assert_eq!(next(&mut s)?, Action::Run);
        }
        assert_eq!(s.scene.fonts[&1][0], 16);
        assert_eq!(s.scene.text_items[&0], ["One", "Two"]);
        assert_eq!(next(&mut s)?, Action::Present);
        assert_eq!(s.wait, 138);
        s.wait = 0;
        for _ in 0..2 {
            assert_eq!(next(&mut s)?, Action::Run);
        }
        assert_eq!(
            [
                s.regs.int("_v")?,
                s.regs.int("_v[1]")?,
                s.regs.int("_v[2]")?
            ],
            [1, 23, 90]
        );
        assert_eq!(
            next(&mut s)?,
            Action::Sample("_v".into(), "CG/choice.bmp".into(), [23, 90])
        );
        assert!(matches!(
            next(&mut s)?,
            Action::Masked(crate::SceneMaskCopy {
                value: crate::selection_mask::Map::Label(42),
                ..
            })
        ));
        assert!(matches!(
            next(&mut s)?,
            Action::Masked(crate::SceneMaskCopy {
                value: crate::selection_mask::Map::Ramp {
                    bias: -1,
                    divisor: 64,
                    ..
                },
                ..
            })
        ));
        assert_eq!(next(&mut s)?, Action::ProbeDisplay("_v".into()));
        assert_eq!(next(&mut s)?, Action::SaveGlobals);
        assert_eq!(next(&mut s)?, Action::SaveGlobals);
        assert!(matches!(
            next(&mut s)?,
            Action::Audio(Wave::Play {
                channel: 3,
                fade: true,
                ..
            })
        ));
        assert_eq!(s.fade_ms, 200);
        Ok(())
    }
    #[test]
    fn pointer_press_survives_async_frame_and_is_read_once() -> Result<()> {
        let e = Event::parse(encode(
            "50(\"_x\",0)\n34(0,_x,_x[1],_x[2],0)\n34(0,_x[3],_x[4],_x[5],0)\n%",
        ))?;
        let mut s = State::new("sample.dat".into());
        s.capture_pointer(InputFrame {
            buttons_pressed: buttons::MOUSE_LEFT,
            pointer_x: 34,
            pointer_y: 55,
            ..Default::default()
        });
        let next = InputFrame {
            pointer_x: 45,
            pointer_y: 90,
            ..Default::default()
        };
        s.accept_input(next);
        for _ in 0..2 {
            assert_eq!(s.step(&e, 0, next)?, Action::Run);
        }
        assert_eq!(
            [
                s.regs.int("_x")?,
                s.regs.int("_x[1]")?,
                s.regs.int("_x[2]")?
            ],
            [1, 34, 55]
        );
        assert_eq!(s.step(&e, 0, next)?, Action::Run);
        assert_eq!(s.regs.int("_x[3]")?, 0);
        Ok(())
    }
    #[test]
    fn held_button_latches_once_until_release() {
        let mut s = State::new("sample.dat".into());
        let mut frame = InputFrame {
            buttons_down: buttons::MOUSE_LEFT,
            pointer_x: 753,
            pointer_y: 274,
            ..Default::default()
        };
        s.capture_pointer(frame);
        frame.pointer_x = 770;
        s.accept_input(frame);
        assert_eq!(s.mouse_edges[0].take(), Some([753, 274]));
        s.accept_input(frame);
        assert_eq!(s.mouse_edges[0], None);
        s.capture_pointer(InputFrame::default());
        s.accept_input(frame);
        assert_eq!(s.mouse_edges[0], Some([770, 274]));
    }
    #[test]
    fn gra_names_use_quoted_char_registers_only_once() -> Result<()> {
        let e = Event::parse(encode(concat!(
            "50(\"_bg\",1)\n50(\"_part\",1)\n50(\"_counter\",0)\n",
            "52(\"_part\",\"outdoor\")\n52(\"_bg\",\"_part\")\n",
            "0(\"_PART\",2)\n0(\"_bg\",3)\n0(_bg,4)\n0(\"_counter\",5)\n0(\"_literal\",6)\n%"
        )))?;
        let mut s = State::new("sample.dat".into());
        let input = InputFrame::default();
        for _ in 0..5 {
            assert_eq!(s.step(&e, 0, input)?, Action::Run);
        }
        for (slot, name) in [
            (2, "outdoor"),
            (3, "_part"),
            (4, "_part"),
            (5, "_counter"),
            (6, "_literal"),
        ] {
            assert_eq!(s.step(&e, 0, input)?, Action::Picture(slot, name.into()));
        }
        Ok(())
    }
    #[test]
    fn timer_loop_resumes_poll_at_next_tick() -> Result<()> {
        let e = Event::parse(encode("50(\"_v\",0)\n44(1)\n45(1,_v)\n%"))?;
        let mut s = State::new("sample.dat".into());
        let input = InputFrame::default();
        for _ in 0..2 {
            assert_eq!(s.step(&e, 2, input)?, Action::Run);
        }
        let read = s.frame.pc;
        assert_eq!(s.step(&e, 2, input)?, Action::Run);
        s.frame.pc = read;
        assert_eq!(s.step(&e, 2, input)?, Action::Wait);
        assert_eq!(s.wait, 3);
        s.wait = 0;
        assert_eq!(s.step(&e, 8, input)?, Action::Run);
        assert_eq!(s.regs.int("_v")?, 6);
        Ok(())
    }
    #[test]
    fn wheel_query_consumes_one_detent_or_clears_all() -> Result<()> {
        let e = Event::parse(encode(concat!(
            "50(\"_v\",0)\n34(2,_v,_v[3],_v[4],0)\n",
            "34(2,_v[1],_v[3],_v[4],1)\n34(2,_v[2],_v[3],_v[4],0)\n%"
        )))?;
        let mut s = State::new("sample.dat".into());
        for _ in 0..3 {
            s.capture_pointer(InputFrame {
                buttons_pressed: buttons::WHEEL_UP,
                ..Default::default()
            });
        }
        for _ in 0..4 {
            assert_eq!(s.step(&e, 0, InputFrame::default())?, Action::Run);
        }
        assert_eq!(
            [
                s.regs.int("_v")?,
                s.regs.int("_v[1]")?,
                s.regs.int("_v[2]")?
            ],
            [-1, -1, 0]
        );
        Ok(())
    }
    #[test]
    fn keyboard_click_setter_and_mouse_consumption() -> Result<()> {
        let e = Event::parse(encode(
            "50(\"_x\",0)\n36(0,0,0)\n34(0,_x,_x[2],_x[3],1)\n34(0,_x[1],_x[2],_x[3],1)\n%",
        ))?;
        let mut s = State::new("sample.dat".into());
        let input = InputFrame {
            buttons_pressed: buttons::ENTER,
            ..Default::default()
        };
        s.accept_input(input);
        for _ in 0..4 {
            assert_eq!(s.step(&e, 0, input)?, Action::Run);
        }
        assert_eq!(s.regs.int("_x")?, 1);
        assert_eq!(s.regs.int("_x[1]")?, 0);
        Ok(())
    }
    #[test]
    fn transition_stages_both_sources_and_resolves_time() -> Result<()> {
        let e = Event::parse(encode(
            "23(2,1,2,3,4,125,1)\n4(6,0,100,1,0)\n4(2,rule,90,0,0)\n%",
        ))?;
        let mut s = State::new("sample.dat".into());
        for i in 2..=4 {
            s.scene
                .picture(i, format!("{i}"), format!("CG/{i}.bmp"), [800, 600])?;
        }
        let input = InputFrame::default();
        assert_eq!(s.step(&e, 0, input)?, Action::Present);
        assert_eq!(s.scene.image_path(0)?, "CG/2.bmp");
        assert!(s.complete_blend(10)?);
        assert_eq!(s.scene.image_path(0)?, "CG/3.bmp");
        assert_eq!(s.wait, 135);
        assert_eq!(s.effect.take().unwrap()["vague"], 64);
        s.scene.transition = 0;
        assert_eq!(s.step(&e, 135, input)?, Action::Present);
        assert_eq!(s.light.as_ref().unwrap().position(185), (0.5, false));
        assert_eq!(s.step(&e, 235, input)?, Action::Rule(90, "rule".into()));
        Ok(())
    }
}
