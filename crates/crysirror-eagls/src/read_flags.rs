// SPDX-License-Identifier: MPL-2.0
//! CHANGE.exe 4204b0 clears 100000 flags. 422b4c marks a line after
//! the dialogue wait. Read progress belongs to the game, not a save slot.
use crate::Player;
use anyhow::{Result, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::HostServices,
};
use crysirror_tasks::Task;

pub(super) const COUNT: u32 = 100_000;
const BYTES: usize = COUNT as usize / 8;
#[derive(Default)]
pub(super) struct Progress {
    flags: Vec<u8>,
    pending: Option<Task<Option<Vec<u8>>>>,
    dirty: bool,
}
impl Progress {
    pub fn pending(&self) -> bool {
        self.pending.is_some() || self.dirty
    }
    pub fn enabled(&self) -> bool {
        self.flags.last() != Some(&0)
    }
    pub fn toggle(&mut self) {
        self.flags[BYTES] ^= 1;
        self.dirty = true;
    }
    pub fn seen(&self, id: Option<u32>) -> bool {
        id.is_some_and(|id| {
            id < COUNT
                && self
                    .flags
                    .get(id as usize / 8)
                    .is_some_and(|b| b & (1 << (id % 8)) != 0)
        })
    }
    pub fn mark(&mut self, id: Option<u32>) {
        if let Some(id) = id.filter(|&id| id < COUNT)
            && !self.seen(Some(id))
        {
            self.flags[id as usize / 8] |= 1 << (id % 8);
            self.dirty = true;
        }
    }
}
impl Player {
    // One outstanding write per client. New marks coalesce while the
    // worker publishes the previous snapshot of the bitset.
    pub(super) fn poll_read_flags(&mut self, host: &mut dyn HostServices) -> Result<bool> {
        let progress = &mut self.progress;
        if let Some(job) = &mut progress.pending {
            let Some(data) = job.poll_owner()? else {
                return Ok(!progress.flags.is_empty());
            };
            if let Some(data) = data {
                progress.flags = data;
            }
            progress.pending = None;
        }
        if progress.flags.is_empty() || progress.dirty {
            let storage = host.storage(self.client)?;
            let data = progress.flags.clone();
            progress.pending = Some(self.pool.spawn(move |cancel| {
                let path = VfsPath::new(Mount::Save, "eagls-read.bin")?;
                cancel.check()?;
                if data.is_empty() {
                    let flags = match storage.open_read(&path) {
                        Ok(reader) => crysirror_resource::io::read_all_checked(
                            reader.as_ref(),
                            (BYTES + 1) as u64,
                            &|| cancel.check(),
                        )?,
                        Err(Error::NotFound) => {
                            let mut flags = vec![0; BYTES + 1];
                            flags[BYTES] = 1;
                            flags
                        }
                        Err(e) => return Err(e.into()),
                    };
                    ensure!(
                        flags.len() == BYTES + 1 && flags[BYTES] <= 1,
                        "invalid EAGLS read flags"
                    );
                    return Ok(Some(flags));
                }
                storage.write_atomic(&path, &data)?;
                Ok(None)
            })?);
            progress.dirty = false;
        }
        Ok(!progress.flags.is_empty())
    }
}

#[test]
fn read_numbers_are_bounded_and_independent_of_the_color_preference() {
    let mut log = Progress {
        flags: vec![0; BYTES + 1],
        ..Default::default()
    };
    log.toggle();
    for n in [0, 7, 8, COUNT - 1] {
        assert!(!log.seen(Some(n)));
        log.mark(Some(n));
        assert!(log.seen(Some(n)));
    }
    log.mark(None);
    log.mark(Some(COUNT));
    assert!(!log.seen(None) && !log.seen(Some(COUNT)));
    assert!(log.enabled());
    log.toggle();
    assert!(!log.enabled() && log.seen(Some(7)));
}
