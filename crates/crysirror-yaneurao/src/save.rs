// SPDX-License-Identifier: MPL-2.0
//! ITUFURUDATA checkpoints (0x409010, 0x409260, 0x409370). SCR PCs are
//! deliberately absent: loading a slot starts the recorded day.
use super::*;
use crysirror_core::service::{CivilTimeQuery, CivilTimeState, StorageWrite, StorageWriteState};

const SIZE: usize = 4416;
const MAGIC: &[u8] = b"ITUFURUDATA\0\0\0";
const SLOT: usize = 428;

#[derive(Clone)]
pub(super) struct File(Vec<u8>);
fn checksum(bytes: &[u8]) -> [u8; 2] {
    (!bytes[16..]
        .iter()
        .fold(0u16, |n, &b| n.wrapping_add(b as u16)))
    .to_le_bytes()
}
impl Default for File {
    fn default() -> Self {
        let mut data = vec![0; SIZE];
        data[..14].copy_from_slice(MAGIC);
        data[112..117].copy_from_slice(&[1, 1, 1, 0, 1]);
        data[120] = 80;
        data[124] = 100;
        data[128] = 100;
        let mut f = Self(data);
        f.seal();
        f
    }
}
impl File {
    pub fn read(bytes: Vec<u8>) -> Result<Self> {
        ensure!(
            bytes.len() == SIZE && bytes.starts_with(MAGIC) && bytes[14..16] == checksum(&bytes),
            "invalid Yaneurao user.dat header, size or checksum"
        );
        Ok(Self(bytes))
    }
    pub fn mode(&self) -> u8 {
        self.0[115].min(2)
    }
    pub fn set_mode(&mut self, mode: u8) {
        self.0[115] = mode;
    }
    pub fn has_cg(&self) -> bool {
        self.0[16..80].iter().any(|&b| b != 0)
    }
    pub fn finished(&self) -> bool {
        self.0[80] != 0
    }
    pub fn unlocked(&self, replay: bool, id: usize) -> bool {
        let base = if replay { 81 } else { 16 };
        self.0[base + id / 8] & (1 << (id % 8)) != 0
    }
    pub fn mark(&mut self, replay: bool, id: usize) {
        let base = if replay { 81 } else { 16 };
        self.0[base + id / 8] |= 1 << (id % 8);
    }
    fn seal(&mut self) {
        let sum = checksum(&self.0);
        self.0[14..16].copy_from_slice(&sum);
    }
    fn slot(&self, n: usize) -> &[u8] {
        &self.0[136 + n * SLOT..][..SLOT]
    }
    pub fn occupied(&self, n: usize) -> bool {
        n < 10 && self.slot(n)[..2] != [0, 0]
    }
    pub fn describe(&self, n: usize) -> String {
        let data = self.slot(n);
        let year = u16::from_le_bytes([data[0], data[1]]);
        if year == 0 {
            return format!("{:02}    ---", n + 1);
        }
        format!(
            "{:02}    {year}/{:02}/{:02}  {:02}:{:02}    Day {}",
            n + 1,
            data[2],
            data[3],
            data[4],
            data[5],
            day(data)
        )
    }
    fn replace(&mut self, n: usize, slot: &[u8]) -> Result<()> {
        ensure!(
            n < 10 && slot.len() == SLOT && (3..=28).contains(&day(slot)),
            "invalid SCR checkpoint"
        );
        self.0[136 + n * SLOT..][..SLOT].copy_from_slice(slot);
        self.seal();
        Ok(())
    }
}
fn day(slot: &[u8]) -> i32 {
    i32::from_le_bytes(slot[40..44].try_into().unwrap())
}
fn record(global: &BTreeMap<i32, i32>, counters: [u32; 12], name: [u8; 8]) -> Vec<u8> {
    let mut data = vec![0; SLOT];
    // Offsets 168..368 hold process-local schedule references and a
    // derived room index. The native day initializer reconstructs both.
    for n in 0..32 {
        let value = global.get(&(n as i32)).copied().unwrap_or_default();
        data[40 + n * 4..][..4].copy_from_slice(&value.to_le_bytes());
    }
    for (dst, counter) in data[368..416].chunks_exact_mut(4).zip(counters) {
        dst.copy_from_slice(&counter.to_le_bytes());
    }
    data[416..420].copy_from_slice(&global.get(&94).copied().unwrap_or_default().to_le_bytes());
    data[420..].copy_from_slice(&name);
    data
}
pub(super) enum Pending {
    Stamp(usize, Box<dyn CivilTimeQuery>),
    Write(File, Box<dyn StorageWrite>),
}
impl Player {
    pub(super) fn finish(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let mut file = self.file.clone();
        file.0[80] = 1;
        file.seal();
        let path = VfsPath::new(Mount::Save, "user.dat")?;
        let write = h
            .storage(self.id)?
            .begin_write_atomic(&path, Arc::from(file.0.as_slice()))?;
        self.pending = Some(Pending::Write(file, write));
        Ok(())
    }
    pub(super) fn checkpoint(&mut self) {
        self.state.checkpoint = record(
            &self.state.cpu.global,
            self.state.calendar.counters,
            self.state.name,
        );
    }
    pub(super) fn poll_save(&mut self, h: &mut dyn HostServices) -> Result<bool> {
        match &mut self.pending {
            None => return Ok(true),
            Some(Pending::Stamp(n, query)) => match query.poll()? {
                CivilTimeState::Pending => return Ok(false),
                CivilTimeState::Failed(e) => bail!("SCR timestamp: {e}"),
                CivilTimeState::Ready(t) => {
                    let mut slot = self.state.checkpoint.clone();
                    ensure!(slot.len() == SLOT, "missing SCR checkpoint");
                    slot[..2].copy_from_slice(&u16::try_from(t.year)?.to_le_bytes());
                    slot[2..7].copy_from_slice(&[t.month, t.day, t.hour, t.minute, t.second]);
                    let mut file = self.file.clone();
                    file.replace(*n, &slot)?;
                    let path = VfsPath::new(Mount::Save, "user.dat")?;
                    let write = h
                        .storage(self.id)?
                        .begin_write_atomic(&path, Arc::from(file.0.as_slice()))?;
                    self.pending = Some(Pending::Write(file, write));
                }
            },
            Some(Pending::Write(file, task)) => match task.poll()? {
                StorageWriteState::Pending => return Ok(false),
                StorageWriteState::Failed(e) => bail!("SCR write: {e}"),
                StorageWriteState::Ready => {
                    self.file = std::mem::take(file);
                    self.pending = None;
                    self.state.slots = None;
                    self.dirty = true;
                }
            },
        }
        Ok(false)
    }
    fn load_slot(&mut self, h: &mut dyn HostServices, n: usize) -> Result<()> {
        let slot = self.file.slot(n);
        let day = day(slot);
        ensure!((3..=28).contains(&day), "invalid SCR checkpoint day {day}");
        let mut cpu = Cpu::default();
        for (n, bytes) in slot[40..420].chunks_exact(4).enumerate() {
            if !(32..82).contains(&n) {
                cpu.global
                    .insert(n as i32, i32::from_le_bytes(bytes.try_into()?));
            }
        }
        self.state.name.copy_from_slice(&slot[420..]);
        self.state.cpu = cpu;
        self.state.calendar = Default::default();
        for (dst, bytes) in self
            .state
            .calendar
            .counters
            .iter_mut()
            .zip(slot[368..416].chunks_exact(4))
        {
            *dst = u32::from_le_bytes(bytes.try_into()?);
        }
        self.audio.shutdown(h)?;
        self.state.music = None;
        self.state.slots = None;
        self.state.menu = None;
        self.areas = None;
        self.mask_task = None;
        self.state.lines = 0;
        self.state.choices = 0;
        if day == 3 {
            self.checkpoint();
            self.label("PR00")
        } else {
            self.start_day(day)
        }
    }
    pub(super) fn slots_input(
        &mut self,
        h: &mut dyn HostServices,
        keys: u64,
        [x, y]: [i32; 2],
        moved: bool,
    ) -> Result<()> {
        let Some((save, mut n)) = self.state.slots else {
            return Ok(());
        };
        self.dirty = true;
        if keys & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0 {
            self.state.slots = None;
            return Ok(());
        }
        if moved || keys & buttons::MOUSE_LEFT != 0 {
            if (100..540).contains(&x) && (60..440).contains(&y) {
                n = ((y - 60) / 38) as usize;
            } else if keys & buttons::MOUSE_LEFT != 0 {
                return Ok(());
            }
        }
        if keys & buttons::DOWN != 0 {
            n = (n + 1) % 10;
        }
        if keys & buttons::UP != 0 {
            n = (n + 9) % 10;
        }
        self.state.slots = Some((save, n));
        if keys & ADVANCE != 0 {
            if save {
                self.pending = Some(Pending::Stamp(n, h.begin_civil_time(self.id)?));
            } else if self.file.occupied(n) {
                self.load_slot(h, n)?;
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_slot_boundaries_and_checksum() -> Result<()> {
        let mut f = File::default();
        assert_eq!(f.0[14..16], [0xe3, 0xfe]);
        let mut slot = record(
            &BTreeMap::from([(0, 18), (7, -8), (94, 12)]),
            [5; 12],
            *b"test\0\0\0\0",
        );
        slot[0..2].copy_from_slice(&2026u16.to_le_bytes());
        assert!(f.replace(10, &slot).is_err());
        f.replace(9, &slot)?;
        let mut f = File::read(f.0)?;
        assert!(!f.occupied(8) && f.occupied(9));
        assert_eq!(day(f.slot(9)), 18);
        assert_eq!(f.slot(9)[368], 5);
        assert_eq!(f.slot(9)[416], 12);
        assert_eq!(f.slot(9)[68..72], (-8i32).to_le_bytes());
        f.0[SIZE - 1] ^= 1;
        assert!(File::read(f.0).is_err());
        Ok(())
    }
}
