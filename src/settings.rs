//! What the front ends remember between starts: the form of each
//! character, in `characters.toml` next to the configuration file.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::form::Form;
use crate::{Error, Result};

/// Options a form of an earlier version held.
const RETIRED: &[&str] = &["profile", "damage", "weapons", "second_set", "second_weapons"];

/// The remembered forms, by character name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub characters: BTreeMap<String, Form>,
}

impl Settings {
    /// Reads the file; a missing file is no settings.
    pub fn load(file: &Path) -> Result<Self> {
        let content = match std::fs::read_to_string(file) {
            Ok(content) => content,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(Error::io(file, e)),
        };
        let failed = |e: String| Error::format(file.display().to_string(), e);
        let mut table: toml::Table = toml::from_str(&content).map_err(|e| failed(e.to_string()))?;
        // Options of an earlier version that are gone are passed over.
        if let Some(toml::Value::Table(characters)) = table.get_mut("characters") {
            for form in characters.iter_mut().filter_map(|(_, form)| form.as_table_mut()) {
                for gone in RETIRED {
                    form.remove(*gone);
                }
            }
        }
        table
            .try_into()
            .map_err(|e: toml::de::Error| failed(e.to_string()))
    }

    /// Writes the file, with its folder when that is missing.
    pub fn save(&self, file: &Path) -> Result<()> {
        let content =
            toml::to_string(self).map_err(|e| Error::format(file.display().to_string(), e.to_string()))?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        std::fs::write(file, content).map_err(|e| Error::io(file, e))
    }

    /// The form of `character`, or the defaults when it has none yet.
    pub fn form(&self, character: &str) -> Form {
        self.characters.get(character).cloned().unwrap_or_default()
    }
}
