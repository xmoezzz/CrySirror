// SPDX-License-Identifier: MPL-2.0
//! Caller-owned archive material. Profiles carry scoped filenames/aliases;
//! game permutations and data words never enter project or snapshot JSON.
use crate::npa_tables::{PROGRAM_LIMIT, Samples, Tables};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::ClientStorage,
    state::ClientId,
};
use crysirror_resource::{KeyProvider, MemoryKeyProvider};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

const PERMUTATION: &str = "n2-permutation";
const DATA_KEY: &str = "n2-data-key";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchiveMaterial {
    pub permutation: String,
    pub data_key: String,
    /// Optional NPSF inverse table. Without it, only a unique algebraic root
    /// of the admitted effective NPA permutation may be used for this profile.
    #[serde(default)]
    pub npf_permutation: Option<String>,
    /// The game's own program, searched for its tables when the two files
    /// above do not exist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// Worked out once for all clones of a configuration.
    #[serde(skip)]
    tables: Arc<OnceLock<Arc<Tables>>>,
}
impl Default for ArchiveMaterial {
    fn default() -> Self {
        Self {
            permutation: ".crysirror/private-npa-permutation.bin".into(),
            data_key: ".crysirror/private-npa-data-key.bin".into(),
            npf_permutation: None,
            program: None,
            tables: Arc::default(),
        }
    }
}
impl ArchiveMaterial {
    pub fn validate(&self) -> Result<()> {
        let optional = self.npf_permutation.iter().chain(&self.program);
        for path in [&self.permutation, &self.data_key].into_iter().chain(optional) {
            VfsPath::new(Mount::Asset, path)?;
        }
        Ok(())
    }
    /// Works the tables out now, so that missing material fails at the start.
    pub fn provider(
        &self,
        client: ClientId,
        storage: Arc<dyn ClientStorage>,
    ) -> Result<Arc<dyn KeyProvider>> {
        keys(client, self.tables(storage.as_ref())?.as_ref())
    }
    pub(crate) fn tables(&self, storage: &dyn ClientStorage) -> Result<Arc<Tables>> {
        if let Some(tables) = self.tables.get() {
            return Ok(tables.clone());
        }
        self.validate()?;
        let mut tables = match &self.program {
            Some(program) if !self.installed(storage)? => search(storage, program)?,
            _ => Tables {
                archive: permutation(&asset(storage, &self.permutation, 256)?)?,
                word: data_word(&asset(storage, &self.data_key, 4)?)?,
                packet: None,
            },
        };
        if let Some(path) = &self.npf_permutation {
            tables.packet = Some(permutation(&asset(storage, path, 256)?)?);
        }
        Ok(self.tables.get_or_init(|| Arc::new(tables)).clone())
    }
    fn installed(&self, storage: &dyn ClientStorage) -> Result<bool> {
        for path in [&self.permutation, &self.data_key] {
            if storage.metadata(Mount::Asset, path)?.is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Client keys for the profile of the shared archive format.
pub fn keys(client: ClientId, tables: &Tables) -> Result<Arc<dyn KeyProvider>> {
    let keys = MemoryKeyProvider::default();
    keys.insert(client, PERMUTATION, tables.archive.to_vec())?;
    keys.insert(client, DATA_KEY, tables.word.to_le_bytes().to_vec())?;
    Ok(Arc::new(keys))
}
/// The names of the archives, those with the smallest scripts first.
pub fn sample_archives(names: &[String]) -> Vec<&String> {
    let rank = |name: &str| ["system.npa", "nss.npa"].iter().position(|n| name.eq_ignore_ascii_case(n)).unwrap_or(2);
    let mut archives: Vec<_> = names
        .iter()
        .filter(|name| name.to_ascii_lowercase().ends_with(".npa"))
        .collect();
    archives.sort_by_key(|name| rank(name));
    archives
}
pub fn permutation(bytes: &[u8]) -> Result<[u8; 256]> {
    let table: [u8; 256] = bytes.try_into().context("N2System archive material length")?;
    let mut seen = [false; 256];
    for b in table {
        ensure!(!seen[b as usize], "N2System invalid archive permutation");
        seen[b as usize] = true;
    }
    Ok(table)
}
pub fn data_word(bytes: &[u8]) -> Result<u32> {
    let word = bytes.try_into().context("N2System archive material length")?;
    Ok(u32::from_le_bytes(word))
}
fn asset(storage: &dyn ClientStorage, path: &str, limit: u64) -> Result<Vec<u8>> {
    let source = storage
        .open_read(&VfsPath::new(Mount::Asset, path)?)
        .with_context(|| format!("N2System archive material: {path}"))?;
    crysirror_resource::read_all(source.as_ref(), limit)
}
fn search(storage: &dyn ClientStorage, program: &str) -> Result<Tables> {
    let names = storage.list(Mount::Asset, "")?;
    let archives = sample_archives(&names)
        .into_iter()
        .map(|name| Ok(storage.open_read(&VfsPath::new(Mount::Asset, name)?)?))
        .collect::<Result<Vec<_>>>()?;
    Samples::read(&archives)?
        .context("N2System game has no encrypted archive")?
        .find(&asset(storage, program, PROGRAM_LIMIT)?)?
        .with_context(|| format!("{program} holds no table that reads the N2System archives"))
}
pub fn profile() -> serde_json::Value {
    serde_json::json!({"limits":{"max_entry_size":128u64*1024*1024,"max_resident_bytes":128u64*1024*1024},
        "parameters":{"nitroplus/npa":{"file_name_key_source":"header_product","key_id":PERMUTATION,"data_key_id":DATA_KEY}}})
}
