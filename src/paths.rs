//! Where the game and the savegames are: found automatically, or given.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Steam's id of Grim Dawn.
const APP_ID: &str = "219990";
const GAME_FOLDER: &str = "Grim Dawn";

/// The operating system whose folder layout is searched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
}

/// The parts of the machine the search looks at; tests point it at made-up trees.
#[derive(Debug, Clone)]
pub struct Environment {
    pub os: Os,
    /// The user's home directory.
    pub home: Option<PathBuf>,
    /// Where configuration files live (`~/.config`, `%APPDATA%`).
    pub config_dir: Option<PathBuf>,
    /// Windows only: the folders programs are installed into, and drive roots.
    pub program_dirs: Vec<PathBuf>,
}

impl Environment {
    /// The machine this program runs on.
    pub fn current() -> Self {
        let var = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
        };
        if cfg!(windows) {
            let mut program_dirs: Vec<PathBuf> = ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"]
                .iter()
                .filter_map(|n| var(n))
                .collect();
            program_dirs.push(PathBuf::from("C:\\"));
            program_dirs.dedup();
            Self {
                os: Os::Windows,
                home: var("USERPROFILE"),
                config_dir: var("APPDATA"),
                program_dirs,
            }
        } else {
            let home = var("HOME");
            let config_dir = var("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|h| h.join(".config")));
            Self {
                os: Os::Linux,
                home,
                config_dir,
                program_dirs: Vec::new(),
            }
        }
    }

    /// The file with what the front ends remember for each character.
    pub fn characters_file(&self) -> Option<PathBuf> {
        self.config_dir
            .as_ref()
            .map(|dir| dir.join("gdr").join("characters.toml"))
    }

    /// The configuration file of this tool.
    pub fn config_file(&self) -> Option<PathBuf> {
        self.config_dir
            .as_ref()
            .map(|dir| dir.join("gdr").join("config.toml"))
    }
}

/// Paths the user gave, as options or in the configuration file.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PathSettings {
    /// The game installation, the folder that holds `database` and `resources`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_dir: Option<PathBuf>,
    /// The savegame folder, the one that holds `main` and `transfer.gst`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_dir: Option<PathBuf>,
}

impl PathSettings {
    /// Reads the configuration file; a missing file is no settings.
    pub fn load(file: &Path) -> Result<Self> {
        let content = match std::fs::read_to_string(file) {
            Ok(content) => content,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(Error::io(file, e)),
        };
        toml::from_str(&content).map_err(|e| Error::format(file.display().to_string(), e.to_string()))
    }

    /// Writes the configuration file, with its folder when that is missing.
    pub fn save(&self, file: &Path) -> Result<()> {
        let content =
            toml::to_string(self).map_err(|e| Error::format(file.display().to_string(), e.to_string()))?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        std::fs::write(file, content).map_err(|e| Error::io(file, e))
    }

    /// These settings, filled up from `fallback` where they say nothing.
    pub fn or(self, fallback: Self) -> Self {
        Self {
            game_dir: self.game_dir.or(fallback.game_dir),
            save_dir: self.save_dir.or(fallback.save_dir),
        }
    }
}

/// The game installation and the savegame folder in use.
#[derive(Debug, Clone, PartialEq)]
pub struct GamePaths {
    pub game_dir: PathBuf,
    pub save_dir: PathBuf,
}

impl GamePaths {
    /// Given paths win; what is not given is searched for.
    pub fn locate(settings: &PathSettings, env: &Environment) -> Result<Self> {
        let game_dir = match &settings.game_dir {
            Some(dir) if is_game_dir(dir) => dir.clone(),
            Some(dir) => {
                return Err(Error::Input(format!(
                    "{} is not a Grim Dawn installation (no database/database.arz)",
                    dir.display()
                )));
            }
            None => game_dirs(env).into_iter().next().ok_or_else(|| {
                Error::Input("Grim Dawn installation not found; give it with --game-dir".to_string())
            })?,
        };
        let save_dir = match &settings.save_dir {
            Some(dir) if is_save_dir(dir) => dir.clone(),
            Some(dir) => {
                return Err(Error::Input(format!(
                    "{} is not a savegame folder (no main folder with characters)",
                    dir.display()
                )));
            }
            None => newest_save_dir(save_dirs(env)).ok_or_else(|| {
                Error::Input("Grim Dawn savegames not found; give the folder with --save-dir".to_string())
            })?,
        };
        Ok(Self { game_dir, save_dir })
    }

    /// The database files, base game first, then the expansions in order.
    pub fn databases(&self) -> Vec<PathBuf> {
        self.content_files("database", "database.arz", |n| format!("gdx{n}.arz"))
    }

    /// The level archives, base game first, then the expansions in order.
    pub fn level_archives(&self) -> Vec<PathBuf> {
        self.content_files("resources", "levels.arc", |_| "levels.arc".to_string())
    }

    /// The quest archives, base game first, then the expansions in order.
    pub fn quest_archives(&self) -> Vec<PathBuf> {
        self.content_files("resources", "quests.arc", |_| "quests.arc".to_string())
    }

    /// The script archives, base game first, then the expansions in order.
    pub fn script_archives(&self) -> Vec<PathBuf> {
        self.content_files("resources", "scripts.arc", |_| "scripts.arc".to_string())
    }

    /// The English text archives, base game first, then the expansions in order.
    pub fn text_archives(&self) -> Vec<PathBuf> {
        self.content_files("resources", "text_en.arc", |_| "text_en.arc".to_string())
    }

    fn content_files(&self, folder: &str, base: &str, expansion: impl Fn(u32) -> String) -> Vec<PathBuf> {
        let mut files = Vec::new();
        if let Some(file) = child(&self.game_dir, folder).and_then(|dir| child(&dir, base)) {
            files.push(file);
        }
        for n in 1..=9 {
            let found = child(&self.game_dir, &format!("gdx{n}"))
                .and_then(|dir| child(&dir, folder))
                .and_then(|dir| child(&dir, &expansion(n)));
            if let Some(file) = found {
                files.push(file);
            }
        }
        files
    }

    /// When the savegames were last written: the newest change of a
    /// character file or of a file in the savegame folder itself.
    pub fn saves_changed_at(&self) -> Option<SystemTime> {
        let top = std::fs::read_dir(&self.save_dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file());
        self.character_files()
            .into_iter()
            .chain(top)
            .filter_map(|file| std::fs::metadata(file).ok()?.modified().ok())
            .max()
    }

    /// The savegame files of all characters, sorted by path.
    pub fn character_files(&self) -> Vec<PathBuf> {
        character_files(&self.save_dir)
    }
}

/// The entry of `dir` with that name, whatever its case.
fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.exists() {
        return Some(exact);
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|entry| entry.path())
}

fn is_game_dir(dir: &Path) -> bool {
    child(dir, "database")
        .and_then(|d| child(&d, "database.arz"))
        .is_some_and(|f| f.is_file())
}

fn is_save_dir(dir: &Path) -> bool {
    dir.join("main").is_dir()
}

fn character_files(save_dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(save_dir.join("main"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("player.gdc"))
        .filter(|file| file.is_file())
        .collect();
    files.sort();
    files
}

/// The Steam installations of this machine.
fn steam_roots(env: &Environment) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    match env.os {
        Os::Linux => {
            if let Some(home) = &env.home {
                for relative in [
                    ".local/share/Steam",
                    ".steam/steam",
                    ".steam/root",
                    ".var/app/com.valvesoftware.Steam/.local/share/Steam",
                    "snap/steam/common/.local/share/Steam",
                ] {
                    roots.push(home.join(relative));
                }
            }
        }
        Os::Windows => {
            for dir in &env.program_dirs {
                roots.push(dir.join("Steam"));
            }
        }
    }
    existing(roots)
}

/// The Steam library folders: every Steam root plus what its library list names.
fn steam_libraries(env: &Environment) -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    for root in steam_roots(env) {
        let list = root.join("steamapps").join("libraryfolders.vdf");
        libraries.push(root);
        if let Ok(content) = std::fs::read_to_string(&list) {
            libraries.extend(library_paths(&content));
        }
    }
    existing(libraries)
}

/// The `"path"` values of a `libraryfolders.vdf`.
fn library_paths(content: &str) -> Vec<PathBuf> {
    content
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('"').skip(1).step_by(2);
            match (parts.next(), parts.next()) {
                (Some("path"), Some(value)) => Some(PathBuf::from(value.replace("\\\\", "\\"))),
                _ => None,
            }
        })
        .collect()
}

/// Existing directories, each once, links resolved.
fn existing(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        let real = dir.canonicalize().unwrap_or_else(|_| dir.clone());
        if !seen.contains(&real) {
            seen.push(real);
            out.push(dir);
        }
    }
    out
}

/// Every Grim Dawn installation found, Steam before GOG.
pub fn game_dirs(env: &Environment) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = steam_libraries(env)
        .into_iter()
        .map(|library| library.join("steamapps").join("common").join(GAME_FOLDER))
        .collect();
    if env.os == Os::Windows {
        for dir in &env.program_dirs {
            dirs.push(dir.join("GOG Games").join(GAME_FOLDER));
            dirs.push(dir.join("GOG Galaxy").join("Games").join(GAME_FOLDER));
            dirs.push(dir.join("GOG.com").join(GAME_FOLDER));
        }
    }
    existing(dirs)
        .into_iter()
        .filter(|dir| is_game_dir(dir))
        .collect()
}

/// Every savegame folder found: Steam cloud folders and local ones.
pub fn save_dirs(env: &Environment) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for root in steam_roots(env) {
        let users = std::fs::read_dir(root.join("userdata"))
            .into_iter()
            .flatten()
            .flatten();
        for user in users {
            dirs.push(user.path().join(APP_ID).join("remote").join("save"));
        }
    }
    let local = Path::new("My Games").join(GAME_FOLDER).join("save");
    match env.os {
        Os::Linux => {
            for library in steam_libraries(env) {
                let user = library
                    .join("steamapps")
                    .join("compatdata")
                    .join(APP_ID)
                    .join("pfx")
                    .join("drive_c")
                    .join("users")
                    .join("steamuser");
                dirs.push(user.join("Documents").join(&local));
                dirs.push(user.join("My Documents").join(&local));
            }
        }
        Os::Windows => {
            if let Some(home) = &env.home {
                dirs.push(home.join("Documents").join(&local));
                dirs.push(home.join("OneDrive").join("Documents").join(&local));
            }
        }
    }
    existing(dirs)
        .into_iter()
        .filter(|dir| is_save_dir(dir))
        .collect()
}

/// The folder whose characters were played last.
fn newest_save_dir(dirs: Vec<PathBuf>) -> Option<PathBuf> {
    dirs.into_iter()
        .map(|dir| {
            let newest = character_files(&dir)
                .iter()
                .filter_map(|file| file.metadata().and_then(|m| m.modified()).ok())
                .max()
                .unwrap_or(SystemTime::UNIX_EPOCH);
            (newest, dir)
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, dir)| dir)
}
