// SPDX-License-Identifier: MPL-2.0
//! TForm+418..44f. The native profile uses ten 30-bit words, not a
//! contiguous array of 32-bit masks (4432A8, 443340).
use super::*;
use crysirror_core::service::ClientStorage;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Progress {
    #[serde(default)]
    pub(super) options: popup::Options,
    scene: i32,
    unlocked: [u32; 2],
    bank: [u32; 10],
    #[serde(default)]
    pub(super) seen: std::collections::BTreeSet<String>,
}
impl Progress {
    pub(super) fn bit(&self, n: usize) -> bool {
        self.bank
            .get(n / 30)
            .is_some_and(|w| w & (1 << (n % 30)) != 0)
    }
    pub(super) fn valid(&self) -> bool {
        self.options.speed < 4
            && self.scene >= 0
            && self.seen.len() <= 1024
            && self.seen.iter().all(|name| gallery::valid_name(name))
            && self.unlocked.iter().all(|&x| x < 1 << 31)
            && self.bank.iter().all(|&x| x < 1 << 30)
    }
    pub(super) fn path() -> Result<VfsPath> {
        Ok(VfsPath::new(Mount::Save, "saisys-progress-v1.json")?)
    }
    pub(super) fn load(storage: &dyn ClientStorage) -> Result<Self> {
        let path = Self::path()?;
        let Some(info) = storage.metadata(Mount::Save, path.relative())? else {
            return Ok(Self::default());
        };
        ensure!(
            !info.is_directory && info.size.is_some_and(|size| size <= 80 * 1024),
            "invalid SaiSys progress file"
        );
        let saved: Self = serde_json::from_slice(&storage.read(&path)?)?;
        ensure!(saved.valid(), "invalid SaiSys progress");
        Ok(saved)
    }
    pub(super) fn initialize(&self, regs: &mut registers::Registers) -> Result<()> {
        regs.store("%Ｈシーン%", self.unlocked[0] as i32)?;
        regs.store("%メイド称号%", self.unlocked[1] as i32)
    }
    pub(super) fn op(
        &mut self,
        regs: &mut registers::Registers,
        id: u8,
        a: &[&str],
    ) -> Result<bool> {
        let n = a.first().context("expected index")?.parse::<usize>()?;
        let arg = a.get(1).copied().unwrap_or("");
        match id {
            100 => {
                let next = i32::try_from(n)?;
                if self.scene >= next {
                    return Ok(false);
                }
                self.scene = next;
                Ok(true)
            }
            101 | 102 => {
                let dst = &mut self.unlocked[usize::from(id - 101)];
                if n < 31 {
                    *dst |= 1 << n;
                }
                let key = if id == 101 {
                    "%Ｈシーン%"
                } else {
                    "%メイド称号%"
                };
                regs.store(key, *dst as i32)?;
                Ok(n < 31)
            }
            103 => {
                let Some(word) = self.bank.get_mut(n / 30) else {
                    return Ok(false);
                };
                let mask = 1 << (n % 30);
                if arg.is_empty() || arg.parse::<i32>()? != 0 {
                    *word |= mask;
                } else {
                    *word &= !mask;
                }
                // 0x4432a8 updates memory. The next profile commit flushes it.
                Ok(false)
            }
            104 => {
                let value = i32::from(
                    self.bank
                        .get(n / 30)
                        .is_some_and(|w| w & (1 << (n % 30)) != 0),
                );
                if !arg.is_empty() {
                    regs.store(arg, value)?;
                }
                regs.compare(value, value);
                Ok(false)
            }
            _ => bail!("invalid progress selector {id}"),
        }
    }
}

#[test]
fn progress_flags() -> Result<()> {
    let mut p = Progress::default();
    let mut r = registers::Registers::default();
    for n in ["0", "29", "30", "299", "300"] {
        p.op(&mut r, 103, &[n])?;
        p.op(&mut r, 104, &[n, "result"])?;
        assert_eq!(r.get("result")?, i32::from(n != "300"));
    }
    assert_eq!(p.bank[0], 1 | (1 << 29));
    assert_eq!(p.bank[1], 1);
    p.op(&mut r, 103, &["30", "0"])?;
    assert_eq!(p.bank[1], 0);
    assert!(p.op(&mut r, 100, &["10"])?);
    assert!(!p.op(&mut r, 100, &["8"])?);
    p.op(&mut r, 101, &["3"])?;
    p.op(&mut r, 102, &["30"])?;
    p.op(&mut r, 102, &["31"])?;
    assert_eq!(r.get("%Ｈシーン%")?, 8);
    assert_eq!(r.get("%メイド称号%")?, 1 << 30);
    assert!(p.valid());
    Ok(())
}
