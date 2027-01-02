// SPDX-License-Identifier: MPL-2.0
//! Both scenario controllers have a second prefix table for the text scanner.
//! Marble64: 0052ec20 / 0043c959, Marble65: 00530398 / 0043f696.
//! The row cursor already points at the next command while the inline
//! byte cursor remains in the current CP932 line. Keep its decoded suffix
//! separate so restoring text beginning with '@' cannot dispatch a command.
use super::*;

// Timer1Timer (004032f8) decrements the shared percent/wait counter.
// The form resource in both profiles sets the main timer interval to 55 ms.
pub(super) const TICK_MS: u64 = 55;
const PREFIXES: [&str; 10] = [
    "gra", "1", "2", "col", "wait", "cv ", "clrb", "delay", "?", "$",
];

// Native settings reads 41a8a0/41aa15 and 41b707/41b87c. The host
// supplies the values without granting access to Windows profile files.
#[derive(Deserialize)]
#[serde(default)]
pub(super) struct Settings {
    #[serde(rename = "FONTSIZE")]
    pub normal: u16,
    #[serde(rename = "Delay")]
    delay: i32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            normal: 19,
            delay: 0,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Dialogue {
    pub tail: String,
    pub large: bool,
    // The controller copies this value to its save area (0042fa5b) and
    // resets it on a page break. The glyph routine reads the size flag only.
    pub color_index: i32,
    pub delay: u32,
    pub retain: bool,
    // UTF-8 boundaries in State::text, excluding the speaker.
    pub sizes: Vec<(usize, bool)>,
    pub reveal: bool,
    // Some(true) is a pending glyph, Some(false) an explicit inline wait.
    pub timer: Option<bool>,
    pub(super) ctrl: bool,
    pub auto: u8,
    pub fast: bool,
    pub auto_until: Option<u64>,
}

impl Dialogue {
    pub fn valid(&self, text: &str) -> bool {
        self.auto <= 16
            && self.sizes.len() <= text.len() + 1
            && self.sizes.windows(2).all(|w| w[0].0 < w[1].0)
            && self
                .sizes
                .iter()
                .all(|&(pos, _)| text.is_char_boundary(pos))
    }
    fn size(&mut self, pos: usize, large: bool) {
        if self.large == large {
            return;
        }
        if self.sizes.is_empty() && pos > 0 {
            self.sizes.push((0, self.large));
        }
        if self.sizes.last().is_some_and(|v| v.0 == pos) {
            self.sizes.pop();
        }
        if self.sizes.last().is_none_or(|v| v.1 != large) {
            self.sizes.push((pos, large));
        }
        self.large = large;
    }
    pub fn skipping(&self) -> bool {
        self.ctrl || self.fast
    }
    pub fn input(&mut self, profile: crate::Profile, down: u64, edges: u64) {
        self.ctrl = (down | edges) & buttons::CTRL != 0;
        if self.ctrl || (self.auto != 0 && edges & buttons::SHIFT != 0) {
            self.auto = 0;
            self.auto_until = None;
        } else if edges & buttons::SHIFT != 0 {
            self.auto = if profile == crate::Profile::Marble64 {
                5
            } else {
                4
            };
        }
    }
    // Main timers 43bc14 / 43e8b4 use the glyph count, not CP932 bytes.
    pub fn arm_auto(&mut self, profile: crate::Profile, text: &str, now: u64) {
        if self.auto == 0 || self.auto_until.is_some() {
            return;
        }
        let divisor = if profile == crate::Profile::Marble64 {
            25
        } else {
            28
        };
        let n = text.chars().filter(|&c| c != '\n').count() as u64;
        let speed = u64::from(self.auto);
        let ticks = n / (divisor - speed) + speed * 2 + 2;
        self.auto_until = Some(now.saturating_add(ticks * TICK_MS));
    }
    pub fn clear_page(&mut self) {
        self.sizes.clear();
        self.reveal = false;
        self.large = false;
        self.color_index = 0;
        self.retain = false;
    }
}

impl Player {
    pub(crate) fn configure_text(&mut self, value: &serde_json::Value) -> Result<()> {
        let settings: Settings = serde_json::from_value(value.clone())?;
        ensure!(
            (1..=512).contains(&settings.normal),
            "invalid Marble FONTSIZE"
        );
        self.text_settings = settings;
        Ok(())
    }
    pub(super) fn text_click(&mut self, now: u64) -> VmYield {
        let state = &mut self.state;
        state.click = true;
        self.ui.checkpoint = true;
        state.dialogue.reveal = false;
        state
            .dialogue
            .arm_auto(self.config.profile, &state.text, now);
        if state.dialogue.skipping() {
            VmYield::BudgetExhausted
        } else {
            state
                .dialogue
                .auto_until
                .map_or(VmYield::WaitForInput, VmYield::WaitUntil)
        }
    }
    fn suspend_text(&mut self, tail: &str, ticks: u32, now: u64, glyph: bool) -> VmYield {
        self.state.dialogue.timer = Some(glyph);
        self.state.dialogue.tail = tail.to_owned();
        self.state.deadline = now.saturating_add(u64::from(ticks) * TICK_MS);
        if ticks == 0 {
            VmYield::BudgetExhausted
        } else {
            VmYield::WaitUntil(self.state.deadline)
        }
    }

    pub(super) fn dialogue(
        &mut self,
        h: &mut dyn HostServices,
        line: &str,
    ) -> Result<Option<VmYield>> {
        let mut input = line;
        while !input.is_empty() {
            let mut chars = input.chars();
            let ch = chars.next().unwrap();
            input = chars.as_str();
            let state = &mut self.state;
            state.hidden = false;
            self.dirty = true;
            let mut glyph = false;
            match ch {
                '＄' => {
                    let slot = chars.next().context("missing Marble name slot")?;
                    ensure!(('０'..='９').contains(&slot), "invalid Marble name slot");
                    input = chars.as_str();
                    state
                        .text
                        .push_str(&state.strings[(slot as u32 - '０' as u32) as usize]);
                }
                '<' => {
                    let (ruby, rest) = input.split_once('>').context("unterminated Marble ruby")?;
                    input = rest;
                    state.text.push('（');
                    state.text.push_str(ruby);
                    state.text.push('）');
                }
                '▼' | '〓' => {
                    state.dialogue.retain = ch == '〓';
                    // 81ac resumes at the next byte pair. 81a5 ends the row.
                    if ch == '〓' {
                        state.dialogue.tail = input.to_owned();
                    }
                    return Ok(Some(self.text_click(h.now_ms())));
                }
                '▽' => {
                    state.text.clear();
                    state.speaker.clear();
                    state.dialogue.clear_page();
                    return Ok(Some(VmYield::BudgetExhausted));
                }
                '%' => {
                    let n = input.bytes().take_while(u8::is_ascii_digit).count();
                    let ticks = if n == 0 { 0 } else { input[..n].parse()? };
                    input = &input[n..];
                    if state.dialogue.skipping() {
                        continue;
                    }
                    return Ok(Some(self.suspend_text(
                        input,
                        if ticks == 0 { 10 } else { ticks },
                        h.now_ms(),
                        false,
                    )));
                }
                '[' => {
                    let (op, rest) = input
                        .split_once(']')
                        .context("unterminated Marble inline command")?;
                    input = rest;
                    let prefix = PREFIXES
                        .into_iter()
                        .find(|p| op.starts_with(p))
                        .with_context(|| format!("unknown Marble inline command {op:?}"))?;
                    let arg = op[prefix.len()..].trim();
                    match prefix {
                        "1" | "2" => {
                            ensure!(arg.is_empty(), "unexpected Marble type-size argument");
                            state.dialogue.size(state.text.len(), prefix == "2");
                        }
                        "col" => state.dialogue.color_index = arg.parse()?,
                        "delay" => state.dialogue.delay = arg.parse()?,
                        "wait" => {
                            let ticks = arg.parse()?;
                            if !state.dialogue.skipping() {
                                return Ok(Some(self.suspend_text(
                                    input,
                                    ticks,
                                    h.now_ms(),
                                    false,
                                )));
                            }
                        }
                        "?" => state.text.push_str(&state.vars.eval(arg)?.to_string()),
                        "$" => {
                            let slot = arg.parse::<usize>()?;
                            state.text.push_str(
                                state
                                    .strings
                                    .get(slot)
                                    .context("invalid Marble string slot")?,
                            );
                        }
                        "gra" | "clrb" | "cv " => {
                            // Reuse only the three corresponding native operations.
                            // A worker or scene transition must finish before resuming.
                            state.dialogue.tail = input.to_owned();
                            let cmd = format!("@{} {arg}", prefix.trim_end());
                            let status = self.execute(h, &cmd)?;
                            return Ok(Some(status.unwrap_or(VmYield::BudgetExhausted)));
                        }
                        _ => unreachable!(),
                    }
                }
                _ => {
                    state.text.push(ch);
                    glyph = true;
                }
            }
            ensure!(state.text.len() <= 16384, "text limit");
            // 43d37d / 4400ba. Only Marble65 forces paced glyphs in
            // automatic mode when the ordinary Delay preference is off.
            if glyph
                && self.ui.prefs.pace.unwrap_or(state.dialogue.delay) != 0
                && !state.dialogue.reveal
                && !state.dialogue.skipping()
                && (self.ui.prefs.pace.is_some()
                    || self.text_settings.delay == 0
                    || (self.config.profile == crate::Profile::Marble65
                        && state.dialogue.auto != 0))
            {
                let ticks = self.ui.prefs.pace.unwrap_or(state.dialogue.delay);
                return Ok(Some(self.suspend_text(input, ticks, h.now_ms(), true)));
            }
        }
        Ok(None)
    }
}
