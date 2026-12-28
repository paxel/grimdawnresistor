mod common;

use grimdawnresistor::complete::complete;

/// A folder of its own for each test: they run side by side, and making
/// the folder anew empties it.
fn folder(test: &str) -> String {
    let dir = common::temp_dir(&format!("complete-{test}"));
    for sub in ["Grim Dawn", "Grim Dusk", "saves", ".hidden"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("fire.toml"), "").unwrap();
    std::fs::write(dir.join("saves/main.gdc"), "").unwrap();
    format!("{}/", dir.display())
}

#[test]
fn one_match_is_completed_and_a_folder_gets_its_slash() {
    let dir = folder("one");
    let done = complete(&format!("{dir}sa"), false).unwrap();
    assert_eq!(done.text, format!("{dir}saves/"));
    assert_eq!(done.matches, ["saves/"]);
    let done = complete(&format!("{dir}fi"), false).unwrap();
    assert_eq!(done.text, format!("{dir}fire.toml"));
    let done = complete(&format!("{dir}saves/"), false).unwrap();
    assert_eq!(done.text, format!("{dir}saves/main.gdc"));
}

#[test]
fn several_matches_are_completed_as_far_as_they_agree() {
    let dir = folder("several");
    let done = complete(&format!("{dir}G"), false).unwrap();
    assert_eq!(done.text, format!("{dir}Grim D"));
    assert_eq!(done.matches, ["Grim Dawn/", "Grim Dusk/"]);
    // Nothing typed: everything that is not hidden, and nothing to add.
    let done = complete(&dir, false).unwrap();
    assert_eq!(done.text, dir);
    assert_eq!(done.matches, ["Grim Dawn/", "Grim Dusk/", "fire.toml", "saves/"]);
}

#[test]
fn files_are_left_out_for_a_folder_and_hidden_names_need_their_dot() {
    let dir = folder("files");
    assert_eq!(complete(&format!("{dir}fi"), true), None);
    let done = complete(&dir, true).unwrap();
    assert_eq!(done.matches, ["Grim Dawn/", "Grim Dusk/", "saves/"]);
    let done = complete(&format!("{dir}."), true).unwrap();
    assert_eq!(done.text, format!("{dir}.hidden/"));
}

#[test]
fn nothing_matches_or_no_such_folder() {
    let dir = folder("nothing");
    assert_eq!(complete(&format!("{dir}x"), false), None);
    assert_eq!(complete(&format!("{dir}nowhere/x"), false), None);
}
