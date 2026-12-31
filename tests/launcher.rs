mod common;

use std::path::Path;

use grimdawnresistor::launcher::{
    APP_ID, ICON_PNG, Outcome, desktop_entry, exec_value, register, stable_path,
};

#[test]
fn the_exec_line_is_quoted_and_escaped() {
    assert_eq!(exec_value(Path::new("/opt/gdr")), "\"/opt/gdr\"");
    assert_eq!(
        exec_value(Path::new("/home/a b/$x/gdr")),
        "\"/home/a b/\\\\$x/gdr\""
    );
}

#[test]
fn the_entry_is_named_after_the_app_id_and_uses_a_theme_icon() {
    let entry = desktop_entry(Path::new("/opt/gdr"));
    assert!(entry.contains("Exec=\"/opt/gdr\"\n"), "{entry}");
    assert!(entry.contains("Name=Grim Dawn Resistor\n"), "{entry}");
    // A theme name, never a path: the PNG lies where the theme lookup finds it.
    assert!(entry.contains("Icon=gdr\n"), "{entry}");
    assert!(entry.contains(&format!("StartupWMClass={APP_ID}\n")), "{entry}");
    assert!(entry.contains("Terminal=false\n"), "{entry}");
    // The icon is a PNG of 256 by 256 pixels.
    assert_eq!(&ICON_PNG[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&ICON_PNG[16..24], [0, 0, 1, 0, 0, 0, 1, 0]);
}

#[test]
fn the_entry_is_written_once_updated_when_the_program_moves_and_never_over_a_foreign_one() {
    let data = common::temp_dir("launcher");
    let entry = data.join(format!("applications/{APP_ID}.desktop"));
    let icon = data.join("icons/hicolor/256x256/apps/gdr.png");

    assert_eq!(
        register(&data, Path::new("/opt/gdr")).unwrap(),
        (Outcome::Written, Outcome::Written)
    );
    assert_eq!(std::fs::read(&icon).unwrap(), ICON_PNG);
    assert_eq!(
        register(&data, Path::new("/opt/gdr")).unwrap(),
        (Outcome::Unchanged, Outcome::Unchanged)
    );
    // The program was unpacked somewhere else: the entry follows.
    assert_eq!(
        register(&data, Path::new("/usr/local/bin/gdr")).unwrap(),
        (Outcome::Written, Outcome::Unchanged)
    );
    assert!(
        std::fs::read_to_string(&entry)
            .unwrap()
            .contains("Exec=\"/usr/local/bin/gdr\"")
    );

    // An entry somebody else wrote stays as it is.
    let foreign = "[Desktop Entry]\nName=gdr\nExec=/somewhere/else\n";
    std::fs::write(&entry, foreign).unwrap();
    std::fs::remove_file(&icon).unwrap();
    assert_eq!(
        register(&data, Path::new("/opt/gdr")).unwrap(),
        (Outcome::Foreign, Outcome::Foreign)
    );
    assert_eq!(std::fs::read_to_string(&entry).unwrap(), foreign);
    assert!(!icon.exists());
}

#[cfg(unix)]
#[test]
fn a_homebrew_install_is_entered_by_the_link_that_survives_an_upgrade() {
    let prefix = common::temp_dir("launcher-brew").canonicalize().unwrap();
    let kept = prefix.join("Cellar/gdr/0.7.0/libexec/gdr");
    std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
    std::fs::write(&kept, "gdr").unwrap();
    // Without the link the program itself is all there is.
    assert_eq!(stable_path(&kept), kept);
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::os::unix::fs::symlink(&kept, prefix.join("bin/gdr")).unwrap();
    assert_eq!(stable_path(&kept), prefix.join("bin/gdr"));
    // Anywhere else the path is the one the program lies at.
    let unpacked = prefix.join("gdr");
    std::fs::write(&unpacked, "gdr").unwrap();
    assert_eq!(stable_path(&unpacked), unpacked);
}
