// SPDX-License-Identifier: MPL-2.0
//! An SNX change is committed only when the bounded worker read and parse
//! complete. Suspended scripts retain a cursor and fingerprint, never a reader.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Frame {
    name: String,
    pc: usize,
    fingerprint: [u8; 32],
    #[serde(default)]
    suspended: Option<Wait>,
}

pub(super) enum Transfer {
    Enter { name: String, call: bool },
    Interrupt { name: String, rclick: bool },
    Leave,
}

pub(super) fn name(value: String) -> Result<String> {
    let mut path = value.replace('\\', "/");
    ensure!(
        !path.is_empty() && !path.contains('\n'),
        "invalid callback name"
    );
    if !path.to_ascii_lowercase().ends_with(".snx") {
        path.push_str(".SNX");
    }
    checked(&path)?;
    Ok(path)
}
pub(super) fn checked(name: &str) -> Result<()> {
    ensure!(
        name.len() <= 1024
            && name.to_ascii_lowercase().ends_with(".snx")
            && VfsPath::new(Mount::Asset, name)?.relative() == name,
        "invalid SNX script name"
    );
    Ok(())
}

impl State {
    pub(super) fn check_limits(&self) -> Result<()> {
        ensure!(
            self.callers.len() <= 64 && self.menu.len() <= 256,
            "invalid SNX frame/menu count"
        );
        if let Some(path) = &self.active {
            checked(path)?;
        }
        for f in &self.callers {
            checked(&f.name)?;
            ensure!(
                f.pc > 0 && f.pc <= snx::MAX_SCRIPT / 12,
                "invalid SNX caller cursor"
            );
        }
        for (group, item) in &self.menu {
            ensure!(
                !item.is_empty() && group.len() + item.len() < 2048,
                "invalid saved SNX menu entry"
            );
        }
        if let Some(title) = &self.title {
            ensure!(
                !title.is_empty() && title.len() <= 1024 && !title.contains('\n'),
                "invalid saved title"
            );
        }
        if let Some(font) = &self.font {
            ensure!(
                !font.is_empty() && font.len() <= 512 && !font.contains('\n'),
                "invalid saved SNX font"
            );
        }
        self.regs.validate()?;
        self.progress.validate()?;
        self.hud.validate()?;
        self.movie.validate()?;
        self.dialogue.validate()?;
        self.strings.validate(None)?;
        self.graphics.validate()?;
        self.sound.validate()?;
        self.text_slots.validate()?;
        if let Some(line) = &self.loose_line {
            ensure!(self.text_visible && line.visible, "invalid loose SNX line");
            line.validate()?;
        }
        Ok(())
    }
}

impl Vm {
    pub(super) fn entry(&self) -> &str {
        self.state.active.as_deref().unwrap_or(&self.config.entry)
    }

    pub(super) fn enter(&mut self, call: bool) -> Result<()> {
        let [Operand::Str(offset)] = self.state.stack.as_slice() else {
            bail!("expected SNX script name")
        };
        ensure!(
            !call || self.state.callers.len() < 64,
            "SNX call depth exceeded"
        );
        let mut name = self
            .state
            .strings
            .view(self.script.as_ref().unwrap())
            .text(*offset)?
            .replace('\\', "/");
        ensure!(
            !name.is_empty() && !name.contains('\n'),
            "invalid SNX script name"
        );
        if !name.to_ascii_lowercase().ends_with(".snx") {
            name.push_str(".SNX");
        }
        checked(&name)?;
        self.transfer = Some(Transfer::Enter { name, call });
        Ok(())
    }

    pub(super) fn interrupt(&mut self, name: String, rclick: bool) -> Result<()> {
        checked(&name)?;
        ensure!(
            self.transfer.is_none() && self.state.callers.len() < 64,
            "SNX callback nesting"
        );
        ensure!(
            matches!(self.state.stack.as_slice(), [] | [Operand::Discard])
                && matches!(
                    self.state.wait,
                    Wait::Text | Wait::TextClear { .. } | Wait::Grid { .. } | Wait::Backlog
                ),
            "invalid SNX callback continuation"
        );
        ensure!(!rclick || self.rclick.is_none(), "nested SNX system menu");
        self.transfer = Some(Transfer::Interrupt { name, rclick });
        Ok(())
    }

    fn destination(&self) -> &str {
        match &self.transfer {
            Some(Transfer::Enter { name, .. }) | Some(Transfer::Interrupt { name, .. }) => name,
            Some(Transfer::Leave) => &self.state.callers.last().unwrap().name,
            None => self.entry(),
        }
    }
    pub(super) fn prepare(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        if self.script.is_some() && self.transfer.is_none() {
            return Ok(true);
        }
        if self.boot.is_none() {
            let storage = h.storage(self.id)?;
            let name = self.destination().to_string();
            let pool = TaskPool::new(ENGINE_ID, 1, 1)?;
            let task = pool.spawn(move |cancel| load(storage.as_ref(), name, &cancel))?;
            self.boot = Some((task, pool));
        }
        let pending = self.boot.as_mut().unwrap().0.poll_owner();
        if matches!(pending, Ok(None)) {
            return Ok(false);
        }
        self.boot = None;
        let script = pending?.unwrap();
        self.state.strings.validate(script.memory.as_ref())?;
        if let Some(expected) = self.restored {
            ensure!(
                script.fingerprint == expected,
                "SNX entry changed since save"
            );
            self.state.validate(&script)?;
        }
        match &self.transfer {
            Some(Transfer::Interrupt { name, rclick }) => {
                if *rclick {
                    self.clear_stage(h)?;
                    self.rclick_fingerprint = Some(self.script.as_ref().unwrap().fingerprint);
                    self.rclick = Some(Box::new(self.state.clone()));
                    self.state.callers.clear();
                    self.state.graphics = Default::default();
                    self.state.text_slots.clear();
                    self.state.text_visible = false;
                    self.state.loose_line = None;
                    self.state.hud.reset();
                    self.state.dialogue.clear_cursor();
                } else {
                    self.state.callers.push(Frame {
                        name: self.entry().to_owned(),
                        pc: self.state.pc,
                        fingerprint: self.script.as_ref().unwrap().fingerprint,
                        suspended: Some(self.state.wait),
                    });
                }
                self.state.stack.clear();
                self.state.wait = Wait::None;
                self.state.active = Some(name.clone());
                self.state.pc = 0;
                self.state.marker = None;
                self.state.label = None;
            }
            Some(Transfer::Enter { name, call }) => {
                if *call {
                    self.state.callers.push(Frame {
                        name: self.entry().to_owned(),
                        pc: self.state.pc + 1,
                        suspended: None,
                        fingerprint: self.script.as_ref().unwrap().fingerprint,
                    });
                } else {
                    self.state.callers.clear();
                }
                self.state.stack.clear();
                self.state.active = Some(name.clone());
                self.state.pc = 0;
                self.state.marker = None;
                self.state.label = None;
            }
            Some(Transfer::Leave) => {
                let caller = self.state.callers.last().context("missing SNX caller")?;
                ensure!(
                    caller.fingerprint == script.fingerprint
                        && caller.pc > 0
                        && caller.pc <= script.len()
                        && matches!(
                            (script.instruction(caller.pc - 1), caller.suspended),
                            (Instruction::Load { call: true }, None)
                                | (Instruction::Text, Some(Wait::Text | Wait::TextClear { .. }))
                                | (Instruction::Grid(70 | 109), Some(Wait::Grid { .. }))
                                | (Instruction::Dialogue(82), Some(Wait::Backlog))
                        ),
                    "SNX caller changed"
                );
                let caller = self.state.callers.pop().unwrap();
                self.state.pc = caller.pc;
                self.state.wait = caller.suspended.unwrap_or_default();
                self.state.active = Some(caller.name);
                self.state.marker = None;
                self.state.label = None;
                self.state.discard_result(&script);
                if caller.suspended.is_some() {
                    self.state.validate(&script)?;
                }
            }
            None => {}
        }
        self.transfer = None;
        self.script = Some(script);
        self.restored = None;
        Ok(true)
    }
}

pub(super) fn load(
    storage: &dyn crysirror_core::service::ClientStorage,
    mut name: String,
    cancel: &crysirror_tasks::Cancellation,
) -> Result<Script> {
    checked(&name)?;
    cancel.check()?;
    let mut path = VfsPath::new(Mount::Asset, &name)?;
    if storage.metadata(Mount::Asset, &name)?.is_none() {
        let (folder, leaf) = name.rsplit_once('/').unwrap_or(("", &name));
        let list = storage.list(Mount::Asset, folder)?;
        let mut matches = list.iter().filter(|n| n.eq_ignore_ascii_case(leaf));
        let actual = matches
            .next()
            .with_context(|| format!("missing SNX script {name}"))?;
        ensure!(matches.next().is_none(), "ambiguous SNX script {name}");
        name = if folder.is_empty() {
            actual.clone()
        } else {
            format!("{folder}/{actual}")
        };
        checked(&name)?;
        path = VfsPath::new(Mount::Asset, &name)?;
    }
    let reader = storage.open_asset(&path)?;
    let data =
        crysirror_resource::io::read_all_checked(reader.as_ref(), snx::MAX_SCRIPT as u64, &|| {
            cancel.check()
        })?;
    let mut script = Script::read(data, cancel).with_context(|| format!("read script {name}"))?;
    if storage.metadata(Mount::Asset, "NECEMEM.SNX")?.is_some() {
        let reader = storage.open_asset(&VfsPath::new(Mount::Asset, "NECEMEM.SNX")?)?;
        let bytes = crysirror_resource::io::read_all_checked(
            reader.as_ref(),
            snx::MAX_SCRIPT as u64,
            &|| cancel.check(),
        )?;
        script.bind_memory(&bytes)?;
    }
    Ok(script)
}
