//! The shell scripts of the release: they run in temporary folders only, and
//! only on Unix, as the release runs them on Linux.
#![cfg(unix)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ENTRY: &str = "io.github.paxel.gdr.desktop";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn script(path: &Path, arguments: &[&str], data_home: &Path) -> Output {
    Command::new("sh")
        .arg(path)
        .args(arguments)
        .env("XDG_DATA_HOME", data_home)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap()
}

#[test]
fn the_icon_script_puts_the_entry_and_the_icon_in_place_and_takes_them_out() {
    let dir = common::temp_dir("packaging-icon");
    let (libexec, data) = (dir.join("lib exec"), dir.join("data home"));
    fs::create_dir_all(&libexec).unwrap();
    let copy = |from: &str, name: &str| fs::copy(root().join(from), libexec.join(name)).unwrap();
    copy("packaging/linux/install-icon.sh", "install-icon.sh");
    copy(&format!("packaging/linux/{ENTRY}"), ENTRY);
    copy("assets/icon_256.png", "icon_256.png");
    let helper = libexec.join("install-icon.sh");
    let entry = data.join("applications").join(ENTRY);
    let icon = data.join("icons/hicolor/256x256/apps/gdr.png");

    // A second run changes nothing.
    for _ in 0..2 {
        assert!(script(&helper, &[], &data).status.success());
    }
    assert_eq!(fs::read(&entry).unwrap(), fs::read(libexec.join(ENTRY)).unwrap());
    assert_eq!(
        fs::read(&icon).unwrap(),
        fs::read(root().join("assets/icon_256.png")).unwrap()
    );
    assert!(script(&helper, &["--uninstall"], &data).status.success());
    assert!(!entry.exists() && !icon.exists());
    assert_eq!(script(&helper, &["--bogus"], &data).status.code(), Some(2));
}

#[test]
fn the_formula_and_the_manifest_get_the_version_and_the_checksums() {
    let dir = common::temp_dir("packaging-channels");
    let (dist, out) = (dir.join("dist"), dir.join("out"));
    fs::create_dir_all(&dist).unwrap();
    let render = |version: &str| {
        script(
            &root().join("packaging/render-channels.sh"),
            &[version, dist.to_str().unwrap(), out.to_str().unwrap()],
            &dir,
        )
    };
    fs::write(dist.join("gdr-1.2.3-x86_64-linux.tar.gz"), "linux").unwrap();
    // Both files have to be there.
    assert!(!render("1.2.3").status.success());
    fs::write(dist.join("gdr-1.2.3-x86_64-windows.zip"), "windows").unwrap();
    let done = render("1.2.3");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));

    let formula = fs::read_to_string(out.join("gdr-formula.rb")).unwrap();
    let manifest = fs::read_to_string(out.join("gdr-scoop.json")).unwrap();
    for text in [&formula, &manifest] {
        assert!(!text.contains("{{"), "{text}");
        assert!(text.contains("paxel/grimdawnresistor/releases/download/v1.2.3/gdr-1.2.3-x86_64-"));
    }
    // The sha256 of "linux" and of "windows".
    assert!(
        formula.contains("caf90169eefa5f807d577486b9f795ab86ae2983c5c20806cff959117e90af18"),
        "{formula}"
    );
    assert!(
        manifest.contains("340d600392818df2413382dc7d8325c360d83ea49a262d31760348484bbc10b5"),
        "{manifest}"
    );
    // The formula rewrites this line of the entry, the manifest names the
    // program without a console.
    let entry = fs::read_to_string(root().join("packaging/linux").join(ENTRY)).unwrap();
    assert!(entry.contains("\nExec=gdr\n") && formula.contains("\"Exec=gdr\""));
    assert!(manifest.contains("\"gdr-window.exe\","));

    assert!(!render("1.2.3; rm").status.success());
}

#[test]
fn the_changelog_has_notes_for_the_version_of_the_program() {
    let notes = Command::new("sh")
        .arg(root().join("packaging/release-notes.sh"))
        .arg(env!("CARGO_PKG_VERSION"))
        .arg(root().join("CHANGELOG.md"))
        .output()
        .unwrap();
    assert!(
        notes.status.success(),
        "{}",
        String::from_utf8_lossy(&notes.stderr)
    );
}
