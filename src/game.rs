//! The game data in one place: database records and display texts.

use crate::arc::Texts;
use crate::arz::Database;
use crate::paths::GamePaths;
use crate::{Error, Result};

/// Database and texts of the base game and its installed expansions.
#[derive(Debug)]
pub struct GameData {
    pub db: Database,
    pub texts: Texts,
}

impl GameData {
    /// Opens the database files and text archives of an installation.
    pub fn open(paths: &GamePaths) -> Result<Self> {
        let databases = paths.databases();
        if databases.is_empty() {
            return Err(Error::Input(format!(
                "no game database in {}",
                paths.game_dir.display()
            )));
        }
        Ok(Self {
            db: Database::open(&databases)?,
            texts: Texts::open(&paths.text_archives())?,
        })
    }

    /// The display text of a tag; the tag itself when no archive knows it.
    pub fn text(&self, tag: &str) -> String {
        self.texts
            .get(tag)
            .map(str::to_string)
            .unwrap_or_else(|| tag.to_string())
    }
}
