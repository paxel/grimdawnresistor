mod common;

use grimdawnresistor::arc::Texts;

#[test]
fn reads_tags_from_compressed_and_stored_files() {
    let dir = common::temp_dir("arc-tags");
    let long = format!(
        "tagHelm=Iron Helm\n# comment\n{}",
        "tagFiller=aaaaaaaaaaaaaaaa\n".repeat(20)
    );
    for compress in [true, false] {
        let path = dir.join(format!("Text_EN-{compress}.arc"));
        common::write_arc(
            &path,
            &[("tags_items.txt", &long), ("tags_more.txt", "tagRing=Band\n")],
            compress,
        );
        let texts = Texts::open(&[&path]).unwrap();
        assert_eq!(texts.get("tagHelm"), Some("Iron Helm"));
        assert_eq!(texts.get("tagRing"), Some("Band"));
        assert_eq!(texts.get("tagMissing"), None);
    }
}

#[test]
fn a_later_archive_replaces_a_tag() {
    let dir = common::temp_dir("arc-override");
    let base = dir.join("base.arc");
    let expansion = dir.join("gdx1.arc");
    common::write_arc(&base, &[("a.txt", "tagA=Old\ntagB=Stays\n")], false);
    common::write_arc(&expansion, &[("a.txt", "tagA=New\n")], false);
    let texts = Texts::open(&[&base, &expansion]).unwrap();
    assert_eq!(texts.get("tagA"), Some("New"));
    assert_eq!(texts.get("tagB"), Some("Stays"));
}

#[test]
fn markup_is_removed_from_names() {
    let dir = common::temp_dir("arc-markup");
    let path = dir.join("t.arc");
    common::write_arc(
        &path,
        &[(
            "a.txt",
            "tagA=^kDark Blade\ntagB=[ms]Stonehide\ntagC={^E}Mythical {^W}Helm\ntagD=Ring [of Steel]\n",
        )],
        false,
    );
    let texts = Texts::open(&[&path]).unwrap();
    assert_eq!(texts.get("tagA"), Some("Dark Blade"));
    assert_eq!(texts.get("tagB"), Some("Stonehide"));
    assert_eq!(texts.get("tagC"), Some("Mythical Helm"));
    assert_eq!(texts.get("tagD"), Some("Ring [of Steel]"));
}

#[test]
fn a_file_that_is_no_archive_is_an_error() {
    let dir = common::temp_dir("arc-bad");
    let path = dir.join("t.arc");
    std::fs::write(&path, b"not an archive at all, just some text").unwrap();
    assert!(Texts::open(&[&path]).is_err());
}

#[test]
fn reads_the_installed_text_archive() {
    let Some(game) = common::real_game_dir() else {
        return;
    };
    let texts = Texts::open(&[game.join("resources/Text_EN.arc")]).unwrap();
    assert!(texts.len() > 1000);
}
