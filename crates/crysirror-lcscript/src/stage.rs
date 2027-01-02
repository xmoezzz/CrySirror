// SPDX-License-Identifier: MPL-2.0
//! The modal script has an independent stage. Registers and service settings
//! survive the return, but each stage owns its own native wait and call stack.
use super::*;
use crate::dispatch::submit;

impl Vm {
    pub(super) fn clear_stage(&self, h: &mut dyn HostServices) -> Result<()> {
        let mut layers = Vec::new();
        let mut ui = Vec::new();
        self.state.graphics.clear(&mut layers, &mut ui);
        if !self.state.dialogue.hidden {
            self.state.hud.clear(&mut layers, &mut ui);
        }
        if self.state.text_visible {
            layers.push(json!({"op":"remove","id":1}));
        }
        layers.extend(
            self.state
                .text_slots
                .layers()
                .iter()
                .map(|id| json!({"op":"remove","id":id})),
        );
        self.state.dialogue.clear(&mut layers);
        if !layers.is_empty() || !ui.is_empty() {
            submit(h, self.id, json!({"layers":layers,"ui":ui}))?;
        }
        Ok(())
    }
    pub(super) fn restore_stage(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let mut layers = Vec::new();
        let mut ui = Vec::new();
        self.state
            .graphics
            .restore(self.config.canvas, &mut layers, &mut ui)?;
        if !self.state.dialogue.hidden {
            self.state.hud.restore(
                &self.state.graphics,
                self.config.canvas,
                &mut layers,
                &mut ui,
            )?;
        }
        if let Some(title) = &self.state.title {
            ui.push(json!({"op":"set_title","text":title}));
        }
        if !layers.is_empty() || !ui.is_empty() {
            submit(h, self.id, json!({"layers":layers,"ui":ui}))?;
        }
        self.state
            .text_slots
            .restore(h, self.id, self.state.dialogue.hidden)?;
        if let Some(line) = &self.state.loose_line {
            let cmd = line.command(h, self.id, 1, self.state.dialogue.hidden, true)?;
            submit(h, self.id, json!({"layers":[cmd]}))?;
        } else {
            // A legacy save may have no text to rebuild on a fresh stage.
            self.state.text_visible = false;
        }
        self.state.dialogue.clear_cursor();
        if self.state.dialogue.in_history() {
            self.show_history(h)?;
        }
        Ok(())
    }
    pub(super) fn reset_title(&mut self, h: &mut dyn HostServices) -> Result<()> {
        if self.rclick.is_some() {
            self.leave_rclick(h)?;
            self.restored = None;
        }
        self.reset_route(h, true)
    }
    // SYS 114 also opens a scenario after the caller has already enabled
    // its message frame and controls. Preserve those native controls.
    pub(super) fn reset_route(&mut self, h: &mut dyn HostServices, title: bool) -> Result<()> {
        let clear_hud = title || !self.state.graphics.message_shown();
        self.state.hud_reset(h, self.id, clear_hud)?;
        self.state.dialogue.reset();
        self.state.graphics.set_hidden(false);
        self.stop_effects(h)
    }
    pub(super) fn leave_rclick(&mut self, h: &mut dyn HostServices) -> Result<()> {
        ensure!(self.rclick.is_some(), "SNX system return outside RCLICK");
        self.clear_stage(h)?;
        let mut saved = *self.rclick.take().unwrap();
        saved.regs = std::mem::take(&mut self.state.regs);
        saved.strings = std::mem::take(&mut self.state.strings);
        saved.progress = std::mem::take(&mut self.state.progress);
        saved.sound = std::mem::take(&mut self.state.sound);
        saved.held = self.state.held;
        self.state = saved;
        self.restored = self.rclick_fingerprint.take();
        self.script = None;
        self.transfer = None;
        self.restore_stage(h)
    }
}
impl State {
    fn hud_reset(&mut self, h: &mut dyn HostServices, id: ClientId, clear_hud: bool) -> Result<()> {
        let mut layers = Vec::new();
        let mut ui = Vec::new();
        if clear_hud && !self.dialogue.hidden {
            self.hud.clear(&mut layers, &mut ui);
        }
        layers.extend(
            self.text_slots
                .layers()
                .iter()
                .map(|id| json!({"op":"remove","id":id})),
        );
        if self.text_visible {
            layers.push(json!({"op":"remove","id":1}));
        }
        self.dialogue.clear(&mut layers);
        if !layers.is_empty() || !ui.is_empty() {
            submit(h, id, json!({"layers":layers,"ui":ui}))?;
        }
        self.text_slots.clear();
        self.text_visible = false;
        self.loose_line = None;
        if clear_hud {
            self.hud.reset();
        }
        Ok(())
    }
}
