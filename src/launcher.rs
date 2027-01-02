//! Menu entry and icon in the user's XDG data directory, written by the
//! window itself on every start, so that it shows up in the application
//! menu and has its icon on Wayland wherever the program was unpacked.

use std::io;
use std::path::{Path, PathBuf};

/// The app id of the window; the desktop file carries the same name,
/// which is how a Wayland compositor finds it.
pub const APP_ID: &str = "io.github.paxel.gdr";
/// The theme name that `Icon=` uses.
pub const ICON_NAME: &str = "gdr";
/// The 256 px icon.
pub const ICON_PNG: &[u8] = include_bytes!("../assets/icon_256.png");

const DESKTOP_TEMPLATE: &str = include_str!("../packaging/linux/io.github.paxel.gdr.desktop");
/// An entry with this line was written by gdr and may be updated.
const MARKER: &str = "X-Gdr-Managed=true";

/// What happened to one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Written,
    Unchanged,
    /// An entry without the marker is there; it is left alone.
    Foreign,
}

/// The value of `Exec=`: the path quoted and escaped as the Desktop Entry
/// specification asks.
pub fn exec_value(path: &Path) -> String {
    let mut quoted = String::from("\"");
    for c in path.to_string_lossy().chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push_str("\\\\");
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted
}

/// The desktop entry with `Exec` pointing at `exec`.
pub fn desktop_entry(exec: &Path) -> String {
    DESKTOP_TEMPLATE
        .lines()
        .map(|line| {
            if line.starts_with("Exec=") {
                format!("Exec={}", exec_value(exec))
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// `$XDG_DATA_HOME`, or `~/.local/share`.
pub fn data_home() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
}

fn write_if_changed(path: &Path, content: &[u8]) -> io::Result<Outcome> {
    if std::fs::read(path).is_ok_and(|old| old == content) {
        return Ok(Outcome::Unchanged);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)?;
    Ok(Outcome::Written)
}

/// Writes the desktop entry and the icon below `data_home`. An entry that
/// does not carry the marker belongs to someone else and is left alone,
/// icon included.
pub fn register(data_home: &Path, exec: &Path) -> io::Result<(Outcome, Outcome)> {
    let entry_path = data_home.join(format!("applications/{APP_ID}.desktop"));
    let icon_path = data_home.join(format!("icons/hicolor/256x256/apps/{ICON_NAME}.png"));
    if let Ok(existing) = std::fs::read_to_string(&entry_path)
        && !existing.lines().any(|line| line.trim() == MARKER)
    {
        return Ok((Outcome::Foreign, Outcome::Foreign));
    }
    let entry = write_if_changed(&entry_path, desktop_entry(exec).as_bytes())?;
    let icon = write_if_changed(&icon_path, ICON_PNG)?;
    Ok((entry, icon))
}

/// The path that starts this program tomorrow as well. Homebrew keeps every
/// version in a folder of its own, `<prefix>/Cellar/gdr/<version>`, and the
/// next upgrade deletes it; the link in `<prefix>/bin` stays.
pub fn stable_path(exec: &Path) -> PathBuf {
    let cellar = exec
        .ancestors()
        .find(|folder| folder.file_name().is_some_and(|name| name == "Cellar"));
    let link = cellar
        .and_then(Path::parent)
        .zip(exec.file_name())
        .map(|(prefix, name)| prefix.join("bin").join(name));
    match link {
        Some(link) if link.canonicalize().is_ok_and(|end| end == exec) => link,
        _ => exec.to_path_buf(),
    }
}

/// Registers the running program in a background thread. A failure is no
/// reason to keep the window from opening, so it is dropped.
pub fn register_in_background() {
    std::thread::spawn(|| {
        let exec = std::env::current_exe().and_then(|path| path.canonicalize());
        if let (Some(data_home), Ok(exec)) = (data_home(), exec) {
            let _ = register(&data_home, &stable_path(&exec));
        }
    });
}
