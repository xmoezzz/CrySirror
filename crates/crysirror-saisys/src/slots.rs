// SPDX-License-Identifier: MPL-2.0
//! TForm 0x42194C..0x421C19 and 0x440864..0x442FFF: eight slots,
//! profile flags separate from scenario state, with the return stack and
//! current music restored together. Portable slots use a distinct namespace
//! so a write can never truncate the original webN.dat and webN.stk pair.
use super::*;

const MAX: usize = 4 << 20;
pub(super) fn path(n: u8) -> Result<VfsPath> {
    ensure!(n < 8, "invalid save slot {n}");
    Ok(VfsPath::new(Mount::Save, &format!("saisys-slot-{n}.json"))?)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Slot<C = Config, S = script::State> {
    version: u8,
    cfg: C,
    clock: u64,
    script: S,
}
impl Slot {
    pub(super) fn encode(cfg: &Config, clock: u64, script: &script::State) -> Result<Vec<u8>> {
        ensure!(
            script.can_resume() && script.valid(&cfg.graphics),
            "unsavable SaiSys state"
        );
        let bytes = serde_json::to_vec(&Slot {
            version: 1,
            cfg,
            clock,
            script,
        })?;
        ensure!(bytes.len() <= MAX, "oversized SaiSys slot");
        Ok(bytes)
    }

    pub(super) fn read(bytes: &[u8], cfg: &Config) -> Result<Self> {
        ensure!(bytes.len() <= MAX, "oversized SaiSys slot");
        let saved: Self = serde_json::from_slice(bytes)?;
        ensure!(
            saved.version == 1 && &saved.cfg == cfg,
            "incompatible SaiSys save"
        );
        ensure!(
            saved.script.valid(&cfg.graphics) && saved.script.can_resume(),
            "corrupt SaiSys slot"
        );
        Ok(saved)
    }

    pub(super) fn resume(mut self, now: u64) -> script::State {
        self.script.rebase(self.clock, now);
        self.script
    }
}

impl Player {
    pub(super) fn save_slot(&mut self, h: &mut dyn HostServices, n: u8) -> Result<()> {
        let file = path(n)?;
        ensure!(
            self.saving.is_none() && self.restoring.is_none(),
            "save already pending"
        );
        let bytes = Slot::encode(&self.cfg, h.now_ms(), &self.state.script)?;
        self.saving = Some(
            h.storage(self.id)?
                .begin_write_atomic(&file, bytes.into())?,
        );
        Ok(())
    }

    pub(super) fn load_slot(&mut self, h: &mut dyn HostServices, n: u8) -> Result<()> {
        let file = path(n)?;
        ensure!(
            self.saving.is_none() && self.restoring.is_none(),
            "save already pending"
        );
        let storage = h.storage(self.id)?;
        let cfg = self.cfg.clone();
        if self.pool.is_none() {
            self.pool = Some(TaskPool::new("saisys", 1, 2)?)
        }
        self.restoring = Some(self.pool.as_ref().unwrap().spawn(move |cancel| {
            cancel.check()?;
            let Some(meta) = storage.metadata(Mount::Save, file.relative())? else {
                if storage
                    .metadata(Mount::Save, &format!("web{n}.dat"))?
                    .is_some()
                {
                    bail!("native web{n}.dat import unavailable")
                }
                bail!("empty SaiSys slot {n}")
            };
            ensure!(
                !meta.is_directory && meta.size.is_some_and(|s| s <= MAX as u64),
                "invalid slot file"
            );
            let data = storage.read(&file)?;
            cancel.check()?;
            Slot::read(&data, &cfg)
        })?);
        Ok(())
    }

    pub(super) fn poll_slot(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let Some(task) = &mut self.restoring else {
            return Ok(());
        };
        let Some(saved) = task.poll_owner()? else {
            return Ok(());
        };
        self.restoring = None;
        self.audio.shutdown(h)?;
        self.layers(h, vec![])?;
        self.program = None;
        self.shown = None;
        self.state.menu = Default::default();
        self.state.page = Page::Play;
        self.state.hover = None;
        self.state.clock = None;
        self.state.script = saved.resume(h.now_ms());
        if let Some((path, looping)) = self.state.script.music.clone() {
            self.sound(h, true, &path, looping)?
        }
        Ok(())
    }
}

#[test]
fn validate_slot_boundaries() {
    assert!(path(0).is_ok() && path(7).is_ok() && path(8).is_err());
    assert_eq!(path(7).unwrap().relative(), "saisys-slot-7.json");
    assert_ne!(path(0).unwrap().relative(), "web0.dat");
}
