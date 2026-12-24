//! The shared stash (`transfer.gst`, hardcore `transfer.gsh`) and the shared
//! material storage (`reagents.gst`, hardcore `reagents.gsh`).

use std::path::Path;

use crate::character::{PlacedItem, read_stash_tabs};
use crate::save::SaveReader;
use crate::{Error, Result};

const STASH_BLOCK: u32 = 18;
const MATERIALS_BLOCK: u32 = 20;

/// The tabs of the shared stash with their items.
#[derive(Debug, Clone, Default)]
pub struct SharedStash {
    pub tabs: Vec<Vec<PlacedItem>>,
}

impl SharedStash {
    /// Name of the shared stash file for softcore or hardcore characters.
    pub fn file_name(hardcore: bool) -> &'static str {
        if hardcore { "transfer.gsh" } else { "transfer.gst" }
    }

    /// Reads a shared stash file.
    pub fn open(path: &Path) -> Result<Self> {
        let data = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        Self::parse(&data, &path.display().to_string())
    }

    /// Reads the content of a shared stash file.
    pub fn parse(data: &[u8], file: &str) -> Result<Self> {
        let mut reader = SaveReader::new(data, file)?;
        if reader.u32()? != 2 {
            return Err(Error::format(file, "not a shared stash"));
        }
        let (id, end) = reader.block_start()?;
        if id != STASH_BLOCK {
            return Err(Error::format(
                file,
                format!("unexpected block {id} in a shared stash"),
            ));
        }
        let version = reader.u32()?;
        reader.plain_u32()?;
        let _mod_name = reader.string()?;
        let _expansions = reader.u8()?;
        let tabs = reader.either_layout(version, read_stash_tabs)?;
        reader.block_end(end)?;
        Ok(Self { tabs })
    }
}

/// The shared material storage: components and crafting materials, each
/// with the number stored.
#[derive(Debug, Clone, Default)]
pub struct Materials {
    /// Database record and count.
    pub entries: Vec<(String, u32)>,
}

impl Materials {
    /// Name of the material storage file for softcore or hardcore characters.
    pub fn file_name(hardcore: bool) -> &'static str {
        if hardcore { "reagents.gsh" } else { "reagents.gst" }
    }

    /// Reads a material storage file.
    pub fn open(path: &Path) -> Result<Self> {
        let data = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        Self::parse(&data, &path.display().to_string())
    }

    /// Reads the content of a material storage file.
    pub fn parse(data: &[u8], file: &str) -> Result<Self> {
        let mut reader = SaveReader::new(data, file)?;
        if reader.u32()? != 1 {
            return Err(Error::format(file, "not a material storage"));
        }
        let (id, end) = reader.block_start()?;
        if id != MATERIALS_BLOCK {
            return Err(Error::format(
                file,
                format!("unexpected block {id} in a material storage"),
            ));
        }
        let _version = reader.u32()?;
        reader.plain_u32()?;
        let _mod_name = reader.string()?;
        let count = reader.u32()?;
        let mut entries = Vec::new();
        for _ in 0..count {
            let (_, entry_end) = reader.block_start()?;
            let record = reader.string()?;
            let stored = reader.u32()?;
            reader.block_end(entry_end)?;
            entries.push((record, stored));
        }
        reader.block_end(end)?;
        Ok(Self { entries })
    }
}
