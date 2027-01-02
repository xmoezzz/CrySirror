// SPDX-License-Identifier: MPL-2.0
//! LC-Script 1.0 SYS 29..44, 52, 75, 128 and 129. The original SNX
//! operands are 32-bit stack values. Cross-checked window fields against
//! Victoire_iOS 351e21a2ff22fbb849ad56d6afbbfdbac88e363f (lcse10_core
//! 0.1.0, vm.rs). Independent implementation, no upstream code or tables.
//! The shared grid, rasterizer and layer reveal clock own presentation.
use super::*;
use crate::{dispatch::submit, strings::View};
use Operand::{Bool, Int, Object, Str};
use crysirror_text::grid::{CellCursor, CellLayoutOptions, layout_cells};
use serde_json::Value;

const BASE: u32 = 0x5000;
const MAX: usize = 256;
const LINE_LIMIT: usize = 64 << 10;
// Glyph effects are repeated in every positioned glyph in schema 1.
// Bound expansion before constructing the 4 MiB host batch.
const GLYPH_LIMIT: usize = 16_384;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct TextSlots(Vec<Style>);
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Style {
    pub(super) font: Option<String>,
    pub(super) size: Option<u32>,
    pub(super) color: Option<[u8; 4]>,
    pub(super) bounds: Option<[i32; 4]>,
    pub(super) clip: Option<[i32; 4]>,
    pub(super) channel: Option<u32>,
    // Presence and the script's visibility switch are independent. Hiding
    // a window does not lose its text or remove its retained layer.
    pub(super) visible: bool,
    enabled: bool,
    weight: u32,
    italic: bool,
    underline: bool,
    strike: bool,
    smooth: bool,
    outline: bool,
    shadow: bool,
    ink: [u8; 4],
    offset: [i32; 2],
    mode: i32,
    wrap: bool,
    history: bool,
    speed: u32,
    spacing: [i32; 2],
    line: String,
    canvas: [u32; 2],
    fallback: Option<String>,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            font: None,
            size: None,
            color: None,
            bounds: None,
            clip: None,
            channel: None,
            visible: false,
            enabled: true,
            weight: 400,
            italic: false,
            underline: false,
            strike: false,
            smooth: true,
            outline: false,
            shadow: false,
            ink: [0, 0, 0, 255],
            offset: [1, 1],
            mode: 0,
            wrap: true,
            history: false,
            speed: 0,
            spacing: [0, 0],
            line: String::new(),
            canvas: [800, 600],
            fallback: None,
        }
    }
}
fn flag(v: Operand) -> Result<bool> {
    match v {
        Bool(b) => Ok(b),
        x => Ok(x.int()? != 0),
    }
}
fn rect(v: &[Operand]) -> Result<[i32; 4]> {
    let [a, b, c, d] = v else {
        bail!("invalid SNX text rect")
    };
    Ok([
        a.int()? as i32,
        b.int()? as i32,
        c.int()? as i32,
        d.int()? as i32,
    ])
}
fn check_rect([x, y, w, h]: [i32; 4]) -> Result<()> {
    ensure!(
        [x, y].iter().all(|v| (-65536..=65536).contains(v))
            && [w, h].iter().all(|v| (1..=32767).contains(v)),
        "invalid SNX text geometry"
    );
    Ok(())
}
impl Style {
    pub(super) fn validate(&self) -> Result<()> {
        for family in [&self.font, &self.fallback].into_iter().flatten() {
            ensure!(
                !family.is_empty() && family.len() <= 512 && !family.contains(['\0', '\n', '\r']),
                "invalid SNX text font"
            );
        }
        ensure!(
            self.canvas.iter().all(|v| (200..=8192).contains(v))
                && self.line.len() <= LINE_LIMIT
                && !self.line.contains('\0'),
            "invalid SNX text window"
        );
        ensure!(
            self.size.is_none_or(|n| (1..=256).contains(&n)) && self.weight <= 1000,
            "invalid SNX font metrics"
        );
        ensure!(
            self.channel.is_none_or(|n| n < 64),
            "invalid SNX voice channel"
        );
        ensure!(
            self.spacing.iter().all(|n| (-511..=4096).contains(n))
                && self.offset.iter().all(|n| (-1024..=1024).contains(n)),
            "invalid SNX text offset"
        );
        ensure!(
            self.speed <= 86_400_000 && self.mode == 0,
            "unsupported SNX text window mode or speed"
        );
        for r in [self.bounds, self.clip].into_iter().flatten() {
            check_rect(r)?;
        }
        Ok(())
    }
    fn update(&mut self, op: u32, args: &[Operand], view: View<'_>) -> Result<()> {
        match (op, args) {
            (30, [Str(name), size, weight]) => {
                self.font = Some(view.text(*name)?);
                self.size = Some(size.int()?);
                self.weight = weight.int()?;
            }
            (31, [a, b, c]) => {
                self.italic = flag(*a)?;
                self.underline = flag(*b)?;
                self.strike = flag(*c)?;
            }
            (32, [v]) => self.smooth = flag(*v)?,
            (33, [v]) => self.outline = flag(*v)?,
            (34, [v]) => self.shadow = flag(*v)?,
            (35 | 36, [r, g, b]) => {
                let part = |v: Operand| -> Result<u8> { Ok((v.int()? as i32).clamp(0, 255) as u8) };
                let color = [part(*r)?, part(*g)?, part(*b)?, 255];
                if op == 35 {
                    self.color = Some(color)
                } else {
                    self.ink = color
                }
            }
            (37, [x, y]) => self.offset = [x.int()? as i32, y.int()? as i32],
            // In both local profiles the outer rectangle allows punctuation
            // overhang beyond the narrower line width of the second one.
            (38, values) if values.len() == 8 => {
                self.clip = Some(rect(&values[..4])?);
                self.bounds = Some(rect(&values[4..])?);
            }
            (39, [v]) => self.mode = v.int()? as i32,
            (40, [v]) => self.wrap = flag(*v)?,
            (41, [v]) => self.enabled = flag(*v)?,
            (42, [v]) => self.history = flag(*v)?,
            (43, [v]) => self.speed = (v.int()? as i32).max(0) as u32,
            (52, [v]) => {
                let n = v.int()?;
                self.channel = (n != u32::MAX).then_some(n);
            }
            (75, [dx, dy]) => self.spacing = [dx.int()? as i32, dy.int()? as i32],
            (128, []) => {}
            (128, [redraw]) => {
                flag(*redraw)?;
            }
            (129, []) => {
                self.line.clear();
                self.visible = false;
            }
            _ => bail!("unsupported SNX text SYS {op} operands"),
        }
        self.validate()
    }

    pub(super) fn command(
        &self,
        h: &mut dyn HostServices,
        id: ClientId,
        layer: u32,
        hidden: bool,
        instant: bool,
    ) -> Result<Value> {
        let [w, height] = self.canvas;
        let margin = w.min(height) / 24;
        let r = self.bounds.unwrap_or([
            margin as i32,
            margin as i32,
            (w - margin * 2) as i32,
            (height - margin * 2) as i32,
        ]);
        let font = if let Some(name) = self.font.as_deref().or(self.fallback.as_deref()) {
            h.font_library(id)?
                .resolve_alias(name)?
                .unwrap_or_else(|| "default".into())
        } else {
            "default".into()
        };
        let size = self.size.unwrap_or((height / 24).clamp(12, 256));
        let color = self.color.unwrap_or([255; 4]);
        let speed = if instant { 0 } else { self.speed };
        let paint = if self.weight < 600
            && !self.italic
            && !self.underline
            && !self.strike
            && self.smooth
            && !self.outline
            && !self.shadow
            && speed == 0
            && self.wrap
            && self.spacing == [0, 0]
        {
            json!({"kind":"text","text":self.line,"size":size,"font":font,"color":color})
        } else {
            let bounds = [if self.wrap { r[2] } else { 32767 }, r[3]];
            let options = CellLayoutOptions {
                bounds,
                size: size as i32,
                spacing: self.spacing,
                half_width: true,
                half_spacing: false,
                hanging: 0,
                forbidden_line_start: String::new(),
                indent_pairs: vec![],
                cell_widths: vec![],
            };
            let cells = layout_cells(&self.line, &options, &mut CellCursor::at_start())?;
            ensure!(cells.glyphs.len() <= GLYPH_LIMIT, "SNX glyph run too long");
            let raster = if self.smooth {
                json!({"kind":"grayscale"})
            } else {
                json!({"kind":"binary","threshold":128})
            };
            let profile = json!({"bold":self.weight>=600,"italic":self.italic,"underline":self.underline,"strikeout":self.strike,"raster":raster,
                "outline":self.outline.then(||json!({"radius":1,"color":self.ink,"kernel":"disk"})),
                "shadow":self.shadow.then(||json!({"color":self.ink,"offset":self.offset}))});
            let glyphs = cells
                .glyphs
                .into_iter()
                .map(|g| {
                    let [x, y] = g.position;
                    // A literal TAB occurs in ONE. Keep its half-cell
                    // advance without sending a control glyph to the host.
                    let character = if g.character == '\t' {
                        ' '
                    } else {
                        g.character
                    };
                    json!({"character":character,"baseline":[x,y+size as i32],"style":profile})
                })
                .collect::<Vec<_>>();
            let reveal = (speed > 0 && !glyphs.is_empty())
                .then(|| json!({"interval_ms":speed,"initial_visible":1}));
            json!({"kind":"glyph_run","font":font,"size":size,"color":color,"glyphs":glyphs,"reveal":reveal})
        };
        Ok(
            json!({"op":"put","layer":{"id":layer,"order":[1,layer],"rect":r,"viewport_clip":self.clip,
          "visible":self.enabled&&!hidden,"paint":paint}}),
        )
    }
}
impl TextSlots {
    pub(super) fn validate(&self) -> Result<()> {
        ensure!(self.0.len() <= MAX, "invalid SNX text slot count");
        let mut bytes = 0;
        for slot in &self.0 {
            slot.validate()?;
            bytes += slot.line.len();
        }
        ensure!(bytes <= 2 << 20, "SNX text slot memory limit");
        Ok(())
    }
    pub(super) fn check_slot(&self, slot: u32) -> Result<()> {
        ensure!(
            (slot as usize) < self.0.len(),
            "invalid SNX text wait target"
        );
        Ok(())
    }
    pub(super) fn voice_channel(&self, slot: u32) -> Option<u32> {
        self.0.get(slot as usize)?.channel
    }
    pub(super) fn style(&self, args: &[Operand]) -> Result<(u32, Option<&Style>)> {
        if let [Object(i) | Int(i), ..] = args
            && !self.0.is_empty()
        {
            let entry = self
                .0
                .get(*i as usize)
                .context("SNX text object outside range")?;
            return Ok((BASE + *i, Some(entry)));
        }
        Ok((1, None))
    }
    pub(super) fn layers(&self) -> Vec<u32> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, s)| s.visible)
            .map(|(i, _)| BASE + i as u32)
            .collect()
    }
    pub(super) fn clear(&mut self) {
        for entry in &mut self.0 {
            entry.visible = false;
            entry.line.clear();
        }
    }
    pub(super) fn history(
        &self,
        h: &mut dyn HostServices,
        id: ClientId,
        slot: u32,
        layer: u32,
        line: &str,
    ) -> Result<Value> {
        ensure!(line.len() <= LINE_LIMIT, "SNX backlog entry too long");
        let mut style = self
            .0
            .get(slot as usize)
            .context("SNX backlog window outside range")?
            .clone();
        style.line = line.into();
        style.enabled = true;
        style.validate()?;
        let mut cmd = style.command(h, id, layer, false, true)?;
        cmd["layer"]["order"] = json!([3, layer]);
        Ok(cmd)
    }
    pub(super) fn visibility(&self, visible: bool) -> Vec<Value> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, s)| s.visible && s.enabled)
            .map(|(i, _)| json!({"op":"set_visible","id":BASE+i as u32,"visible":visible}))
            .collect()
    }
    pub(super) fn restore(
        &self,
        h: &mut dyn HostServices,
        id: ClientId,
        hidden: bool,
    ) -> Result<()> {
        self.validate()?;
        let mut layers = vec![];
        let mut glyph_count = 0;
        for (i, s) in self.0.iter().enumerate() {
            if s.visible {
                let cmd = s.command(h, id, BASE + i as u32, hidden, true)?;
                if let Some(glyphs) = cmd["layer"]["paint"]["glyphs"].as_array() {
                    glyph_count += glyphs.len();
                    ensure!(
                        glyph_count <= GLYPH_LIMIT,
                        "SNX text restore exceeds glyph limit"
                    );
                }
                layers.push(cmd);
            }
        }
        if !layers.is_empty() {
            submit(h, id, json!({"layers":layers}))?;
        }
        Ok(())
    }
}

struct Message {
    text: String,
    wait: bool,
    clear: bool,
    clear_after_wait: bool,
}
pub(super) fn dialog(script: &Script, state: &State, offset: u32) -> Result<String> {
    let msg = message(script, state, offset)?;
    ensure!(
        !msg.wait && !msg.clear && msg.text.len() <= 16384,
        "invalid SNX dialog text"
    );
    Ok(msg.text)
}
fn message(script: &Script, state: &State, offset: u32) -> Result<Message> {
    let view = state.strings.view(script);
    let mut bytes = if offset >= 1 << 30 {
        view.raw_string(offset)?
    } else {
        script.message_bytes(offset)?
    };
    let mut out = Message {
        text: String::new(),
        wait: false,
        clear: false,
        clear_after_wait: false,
    };
    while let Some((&code, rest)) = bytes.split_first() {
        let start = bytes;
        bytes = rest;
        match code {
            0 => break,
            1 | 10 => out.text.push('\n'),
            13 if rest.starts_with(&[10]) => {}
            13 => out.text.push('\n'),
            9 => out.text.push('\t'),
            2 => out.wait = true,
            3 if out.wait => out.clear_after_wait = true,
            3 => out.clear = true,
            4..=6 => {
                let word = bytes
                    .first_chunk::<4>()
                    .context("truncated SNX text interpolation")?;
                let index = u32::from_le_bytes(*word);
                bytes = &bytes[4..];
                let addr = cpu::Address {
                    bank: match code {
                        4 => 3,
                        5 => 5,
                        _ => 9,
                    },
                    index,
                };
                addr.check()?;
                if let Some(memory) = &script.memory {
                    memory.check(addr)?;
                }
                if code == 5 {
                    let Str(handle) = state.strings.get(index)? else {
                        bail!("invalid SNX text variable")
                    };
                    out.text.push_str(&view.text(handle)?);
                } else {
                    let n = state.regs.get(addr)?.int()? as i32;
                    out.text.push_str(&n.to_string());
                }
            }
            7..=31 => bail!("unsupported SNX text control {code}"),
            _ => {
                let n = bytes.iter().position(|&ch| ch < 32).unwrap_or(bytes.len());
                let value = encoding_rs::SHIFT_JIS
                    .decode_without_bom_handling_and_without_replacement(&start[..=n])
                    .context("invalid SNX message Shift-JIS")?;
                out.text.push_str(&value);
                bytes = &bytes[n..];
            }
        }
        ensure!(
            out.text.len() <= LINE_LIMIT,
            "SNX interpolated message too long"
        );
    }
    Ok(out)
}

impl Vm {
    pub(super) fn configure_text(&mut self, op: u32, h: &mut dyn HostServices) -> Result<()> {
        let args = self.state.stack.as_slice();
        let [first, tail @ ..] = args else {
            bail!("missing SNX text object")
        };
        let index = first.int()?;
        let id = self.id;
        if op == 29 {
            ensure!(
                tail.is_empty() && index <= MAX as u32,
                "invalid SNX text allocation"
            );
            let remove = self
                .state
                .text_slots
                .layers()
                .into_iter()
                .map(|layer| json!({"op":"remove","id":layer}))
                .collect::<Vec<_>>();
            if !remove.is_empty() {
                submit(h, id, json!({"layers":remove}))?;
            }
            self.state.text_slots.0 = vec![Style::default(); index as usize];
            return Ok(());
        }
        let s = self
            .state
            .strings
            .view(self.script.as_ref().context("SNX not ready")?);
        let slot = self
            .state
            .text_slots
            .0
            .get_mut(index as usize)
            .context("unallocated SNX text object")?;
        let mut next = slot.clone();
        next.update(op, tail, s)?;
        next.canvas = self.config.canvas;
        next.fallback = self.state.font.clone();
        let layer = BASE + index;
        if slot.visible {
            let command = match op {
                41 => Some(
                    json!({"op":"set_visible","id":layer,"visible":next.enabled&&!self.state.dialogue.hidden}),
                ),
                128 => Some(next.command(h, id, layer, self.state.dialogue.hidden, true)?),
                129 => Some(json!({"op":"remove","id":layer})),
                _ => None,
            };
            if let Some(cmd) = command {
                submit(h, id, json!({"layers":[cmd]}))?;
            }
        }
        *slot = next;
        Ok(())
    }

    pub(super) fn clear_waited_line(
        &mut self,
        h: &mut dyn HostServices,
        slot: Option<u32>,
    ) -> Result<()> {
        let (layer, visible, line) = if let Some(index) = slot {
            let style = self
                .state
                .text_slots
                .0
                .get_mut(index as usize)
                .context("invalid SNX text wait target")?;
            (BASE + index, &mut style.visible, Some(&mut style.line))
        } else {
            (1, &mut self.state.text_visible, None)
        };
        if *visible {
            submit(h, self.id, json!({"layers":[{"op":"remove","id":layer}]}))?;
            *visible = false;
        }
        if let Some(line) = line {
            line.clear();
        } else {
            self.state.loose_line = None;
        }
        Ok(())
    }

    pub(super) fn write_message(&mut self, h: &mut dyn HostServices) -> Result<usize> {
        let script = self.script.as_ref().context("SNX not ready")?;
        let s = self.state.strings.view(script);
        let args = self.state.stack.as_slice();
        let (slot, offset, voice, msg_id, used) = match args {
            [Object(win) | Int(win), Str(text), Int(2), Int(id)] => {
                (*win, *text, None, Some(*id), 4)
            }
            [
                Object(win) | Int(win),
                Str(voice),
                Str(text),
                Int(3),
                Int(id),
            ] => (*win, *text, Some(*voice), Some(*id), 5),
            [Str(a), Str(b)] if let Some((line, v)) = s.voiced_pair(*a, *b)? => {
                (0, line, Some(v), None, 2)
            }
            [.., Str(text)] => (0, *text, None, None, 1),
            _ => bail!("invalid SNX message tuple"),
        };
        let msg = message(script, &self.state, offset)?;
        let (layer, style) = self.state.text_slots.style(&args[args.len() - used..])?;
        let continuation = if msg.clear_after_wait {
            Wait::TextClear {
                slot: style.map(|_| slot),
            }
        } else {
            Wait::Text
        };
        // A control-only wait must leave the previous line up until input.
        if msg.wait && !msg.clear && msg.text.is_empty() && voice.is_none() {
            self.state.wait = continuation;
            if let Some(id) = msg_id {
                self.state.progress.mark_read(id);
            }
            return Ok(used);
        }
        let present = style.map_or(self.state.text_visible, |v| v.visible);
        let mut next = style.cloned().unwrap_or_default();
        next.canvas = self.config.canvas;
        next.fallback = self.state.font.clone();
        let clear = msg.clear && msg.text.trim().is_empty();
        next.visible = !clear;
        // SYS 41 controls the retained line, not future writes. ONE sets
        // false for every window at init and never toggles it back. The
        // dialogue overlay (SYS 60) separately masks incoming lines.
        next.enabled = true;
        next.line = if clear { String::new() } else { msg.text };
        next.validate()?;
        let total = self
            .state
            .text_slots
            .0
            .iter()
            .enumerate()
            .filter(|(i, _)| BASE + *i as u32 != layer)
            .map(|(_, v)| v.line.len())
            .sum::<usize>();
        ensure!(
            total + next.line.len() <= 2 << 20,
            "SNX text slot memory limit"
        );
        let command = if clear {
            present.then(|| json!({"op":"remove","id":layer}))
        } else {
            let instant = self.state.sound.setting(64, &self.state.regs)?.unwrap_or(0) != 0;
            Some(next.command(h, self.id, layer, self.state.dialogue.hidden, instant)?)
        };
        let voice = if let Some(v) = voice
            && !matches!(s.raw_string(v)?, b"" | b"0")
        {
            Some(dispatch::asset(s, v)?)
        } else {
            None
        };
        // Legacy loose messages have no explicit wait control. Compiled
        // scripts with NECEMEM use byte 2, allowing HUD text to run through.
        let wait = msg.wait || (!clear && (msg_id.is_none() || script.memory.is_none()));
        if let Some(path) = voice.as_ref() {
            self.playback(h, next.channel, path.clone(), false, true)?;
        }
        if let Some(cmd) = command {
            submit(h, self.id, json!({"layers":[cmd]}))?;
        }
        if !clear {
            let id = msg_id.unwrap_or(0);
            self.state.dialogue.line(
                slot,
                id,
                &next.line,
                voice.as_ref().map(|v| v.relative()),
                next.history,
                self.state.progress.read(id),
                h.now_ms(),
            );
        }
        if let Some(id) = msg_id {
            self.state.progress.mark_read(id);
        }
        if layer == 1 {
            self.state.text_visible = !clear;
            self.state.loose_line = (!clear).then(|| Box::new(next));
        } else {
            self.state.text_slots.0[slot as usize] = next;
        }
        if wait {
            self.state.wait = continuation;
        }
        Ok(used)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Host, program};

    fn window() -> Result<(Vm, Host)> {
        let mut vm = program(&[[14, 0, 0]], &[b"Test\0", b"AB\x02\x03\0", b"0\0"])?;
        let mut h = Host::default();
        vm.state.stack = vec![Object(2)];
        vm.configure_text(29, &mut h)?;
        Ok((vm, h))
    }
    fn set(vm: &mut Vm, h: &mut Host, op: u32, values: &[Operand]) -> Result<()> {
        vm.state.stack = vec![Object(1)];
        vm.state.stack.extend_from_slice(values);
        vm.configure_text(op, h)
    }
    fn show(vm: &mut Vm, h: &mut Host) -> Result<()> {
        vm.state.stack = vec![Object(1), Str(18), Str(9), Int(3), Int(15)];
        assert_eq!(vm.write_message(h)?, 5);
        Ok(())
    }

    #[test]
    fn window_raster_effects_spacing_and_reveal() -> Result<()> {
        let (mut vm, mut h) = window()?;
        for (op, args) in [
            (30, vec![Str(0), Int(24), Int(700)]),
            (31, vec![Bool(true); 3]),
            (32, vec![Bool(false)]),
            (33, vec![Bool(true)]),
            (34, vec![Bool(true)]),
            (35, vec![Int(1), Int(2), Int(3)]),
            (36, vec![Int(4), Int(5), Int(6)]),
            (37, vec![Int(u32::MAX), Int(2)]),
            (38, [0, 0, 100, 80, 4, 4, 90, 70].map(Int).to_vec()),
            (39, vec![Int(0)]),
            (40, vec![Bool(true)]),
            (41, vec![Bool(true)]),
            (42, vec![Bool(true)]),
            (43, vec![Int(25)]),
            (52, vec![Object(2)]),
            (75, vec![Int(u32::MAX), Int(3)]),
        ] {
            set(&mut vm, &mut h, op, &args)?;
        }
        show(&mut vm, &mut h)?;
        assert!(vm.state.progress.read(15));
        assert_eq!(vm.state.wait, Wait::TextClear { slot: Some(1) });
        assert_eq!(vm.state.text_slots.voice_channel(1), Some(2));
        let layer = &h.calls[0]["layers"][0]["layer"];
        let p = &layer["paint"];
        assert_eq!(p["kind"], "glyph_run");
        assert_eq!(p["font"], "test-face");
        assert_eq!(p["reveal"]["interval_ms"], 25);
        assert_eq!(p["color"], json!([1, 2, 3, 255]));
        assert_eq!(p["glyphs"][1]["baseline"], json!([11, 24]));
        let st = &p["glyphs"][0]["style"];
        for key in ["italic", "bold", "strikeout", "underline"] {
            assert_eq!(st[key], true);
        }
        assert_eq!(st["raster"]["kind"], "binary");
        assert_eq!(st["shadow"]["offset"], json!([-1, 2]));
        assert_eq!(st["outline"]["color"], json!([4, 5, 6, 255]));
        Ok(())
    }

    #[test]
    fn advance_clears_only_the_waiting_window_and_cannot_redraw_it() -> Result<()> {
        let (mut vm, mut h) = window()?;
        vm.state.stack = vec![Object(0), Str(0), Int(2), Int(10)];
        vm.write_message(&mut h)?;
        vm.poll_dialogue(&mut h, buttons::ENTER)?;
        show(&mut vm, &mut h)?;
        vm.poll_dialogue(&mut h, 0)?;
        assert_eq!(vm.state.text_slots.layers(), [BASE, BASE + 1]);
        vm.poll_dialogue(&mut h, buttons::MOUSE_LEFT)?;
        assert_eq!(h.calls[2]["layers"], json!([{"op":"remove","id":BASE+1}]));
        assert_eq!(vm.state.text_slots.layers(), [BASE]);
        assert_eq!(vm.state.text_slots.0[0].line, "Test");
        assert!(vm.state.text_slots.0[1].line.is_empty());
        set(&mut vm, &mut h, 128, &[])?;
        set(&mut vm, &mut h, 129, &[])?;
        assert_eq!(h.calls.len(), 3);
        Ok(())
    }

    #[test]
    fn clear_before_the_line_is_distinct_from_clear_after_the_wait() -> Result<()> {
        let mut vm = program(&[[14, 0, 0]], &[b"\x03A\x02\0", b"\x02\x03\0"])?;
        let mut h = Host::default();
        for offset in [0, 8] {
            vm.state.stack = vec![Str(offset)];
            vm.write_message(&mut h)?;
            assert!(vm.state.text_visible);
            assert_eq!(h.calls.len(), 1);
            vm.poll_dialogue(&mut h, buttons::ENTER)?;
        }
        assert_eq!(h.calls[0]["layers"][0]["layer"]["paint"]["text"], "A");
        assert_eq!(h.calls[1]["layers"][0], json!({"op":"remove","id":1}));
        assert!(!vm.state.text_visible);
        Ok(())
    }

    #[test]
    fn auto_and_read_skip_finish_deferred_clear() -> Result<()> {
        for mode in [121, 76] {
            let (mut vm, mut h) = window()?;
            vm.state.progress.mark_read(15);
            show(&mut vm, &mut h)?;
            vm.state.stack.clear();
            vm.dialogue_call(&mut h, mode)?;
            if mode == 121 {
                vm.poll_dialogue(&mut h, 0)?;
                assert_eq!(vm.state.text_slots.layers(), [BASE + 1]);
                h.clock = 65000;
            }
            vm.poll_dialogue(&mut h, 0)?;
            assert_eq!(vm.state.wait, Wait::None);
            assert_eq!(h.calls[1]["layers"], json!([{"op":"remove","id":BASE+1}]));
            assert!(vm.state.text_slots.layers().is_empty());
        }
        Ok(())
    }

    #[test]
    fn redraw_preserves_the_line_and_hide_is_not_clear() -> Result<()> {
        let (mut vm, mut h) = window()?;
        show(&mut vm, &mut h)?;
        set(&mut vm, &mut h, 41, &[Bool(false)])?;
        assert_eq!(
            h.calls[1]["layers"][0],
            json!({"op":"set_visible","id":BASE+1,"visible":false})
        );
        assert!(vm.state.text_slots.visibility(true).is_empty());
        assert_eq!(vm.state.text_slots.layers(), vec![BASE + 1]);
        set(&mut vm, &mut h, 128, &[Bool(true)])?;
        assert_eq!(h.calls[2]["layers"][0]["layer"]["paint"]["text"], "AB");
        assert_eq!(h.calls[2]["layers"][0]["layer"]["visible"], false);
        set(&mut vm, &mut h, 41, &[Bool(true)])?;
        let saved: TextSlots = serde_json::from_slice(&serde_json::to_vec(&vm.state.text_slots)?)?;
        saved.restore(&mut h, vm.id, true)?;
        assert_eq!(h.calls[4]["layers"][0]["layer"]["visible"], false);
        set(&mut vm, &mut h, 129, &[])?;
        set(&mut vm, &mut h, 129, &[])?;
        set(&mut vm, &mut h, 128, &[])?;
        assert_eq!(h.calls.len(), 6);
        assert!(vm.state.text_slots.layers().is_empty());
        Ok(())
    }

    #[test]
    fn new_line_replaces_a_hidden_line_but_respects_the_dialogue_overlay() -> Result<()> {
        let (mut vm, mut h) = window()?;
        set(&mut vm, &mut h, 41, &[Bool(false)])?;
        show(&mut vm, &mut h)?;
        assert_eq!(h.calls[0]["layers"][0]["layer"]["visible"], true);
        set(&mut vm, &mut h, 41, &[Bool(false)])?;
        vm.state.dialogue.hidden = true;
        show(&mut vm, &mut h)?;
        assert_eq!(h.calls[2]["layers"][0]["layer"]["visible"], false);
        assert_eq!(
            vm.state.text_slots.visibility(true),
            vec![json!({
                "op":"set_visible","id":BASE+1,"visible":true
            })]
        );
        Ok(())
    }

    #[test]
    fn literal_tab_preserves_spacing_without_control_glyphs() -> Result<()> {
        let (mut vm, mut h) = window()?;
        set(&mut vm, &mut h, 34, &[Bool(true)])?;
        let history = vm.state.text_slots.history(&mut h, vm.id, 1, 75, "A\tB")?;
        let glyphs = &history["layer"]["paint"]["glyphs"];
        assert_eq!(glyphs[1]["character"], " ");
        assert_eq!(glyphs[2]["character"], "B");
        Ok(())
    }

    #[test]
    fn history_reuses_window_style_without_changing_live_text() -> Result<()> {
        let (mut vm, mut h) = window()?;
        set(&mut vm, &mut h, 43, &[Int(20)])?;
        show(&mut vm, &mut h)?;
        set(&mut vm, &mut h, 41, &[Bool(false)])?;
        let slots = &mut vm.state.text_slots;
        let saved = serde_json::to_vec(slots)?;
        let history = slots.history(&mut h, vm.id, 1, 75, "Earlier")?;
        let entry = &history["layer"];
        assert_eq!(entry["order"], json!([3, 75]));
        assert_eq!(entry["visible"], true);
        assert_eq!(entry["paint"]["text"], "Earlier");
        assert!(entry["paint"]["reveal"].is_null());
        assert_eq!(saved, serde_json::to_vec(slots)?);
        slots.clear();
        assert!(slots.layers().is_empty());
        assert!(slots.0[1].line.is_empty());
        assert_eq!(slots.0[1].speed, 20);
        Ok(())
    }

    #[test]
    fn inline_variables_may_contain_zero_bytes() -> Result<()> {
        let mut vm = program(
            &[[14, 0, 0]],
            &[
                b"X\0",
                b"\x04\x03\0\0\0\x01\x05\x02\0\0\0\x06\x05\0\0\0\x02\x03\0",
            ],
        )?;
        let script = vm.script.as_ref().unwrap();
        vm.state.strings.store(2, script, 0, &[])?;
        vm.state
            .regs
            .store(cpu::Address { bank: 3, index: 3 }, Int(u32::MAX))?;
        vm.state
            .regs
            .store(cpu::Address { bank: 9, index: 5 }, Int(8))?;
        let result = message(script, &vm.state, 6)?;
        assert_eq!(result.text, "-1\nX8");
        assert!(result.wait && result.clear_after_wait);
        assert_eq!(script.raw_string(6)?, &[4, 3]);
        let bad = program(&[[14, 0, 0]], &[b"\x04\x01\0"])?;
        assert!(message(bad.script.as_ref().unwrap(), &bad.state, 0).is_err());
        Ok(())
    }

    #[test]
    fn malformed_style_is_atomic_and_reallocation_removes_only_existing_layers() -> Result<()> {
        let (mut vm, mut h) = window()?;
        show(&mut vm, &mut h)?;
        let old = serde_json::to_vec(&vm.state.text_slots)?;
        assert!(set(&mut vm, &mut h, 37, &[Int(9000), Int(1)]).is_err());
        assert!(set(&mut vm, &mut h, 31, &[]).is_err());
        assert!(set(&mut vm, &mut h, 39, &[Int(5)]).is_err());
        assert!(vm.state.text_slots.style(&[Object(u32::MAX)]).is_err());
        assert_eq!(old, serde_json::to_vec(&vm.state.text_slots)?);
        vm.state.stack = vec![Int(4)];
        vm.configure_text(29, &mut h)?;
        assert_eq!(h.calls[1]["layers"], json!([{"op":"remove","id":BASE+1}]));
        assert!(vm.state.text_slots.layers().is_empty());
        Ok(())
    }
}
