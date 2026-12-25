mod common;

use std::time::{Duration, Instant};

use common::machine;
use grimdawnresistor::session::Session;
use grimdawnresistor::tui::{Pane, Tui};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn tui(name: &str) -> Tui {
    let (folders, env) = machine(name);
    Tui::new(Session::start(env, folders))
}

fn press(tui: &mut Tui, code: KeyCode) {
    tui.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn type_text(tui: &mut Tui, text: &str) {
    for c in text.chars() {
        press(tui, KeyCode::Char(c));
    }
}

/// Moves to the line of the form that starts with `label`.
fn go_to(tui: &mut Tui, label: &str) {
    press(tui, KeyCode::Home);
    for _ in 0..60 {
        if chosen_line(tui).starts_with(label) {
            return;
        }
        press(tui, KeyCode::Down);
    }
    panic!("no line {label} in the form:\n{}", screen(tui));
}

/// What the terminal shows, line by line.
fn screen(tui: &mut Tui) -> String {
    let mut terminal = Terminal::new(TestBackend::new(140, 50)).unwrap();
    terminal.draw(|frame| tui.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let mut text = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            text.push_str(buffer[(x, y)].symbol());
        }
        text.push('\n');
    }
    text
}

/// The line of the form that is chosen, as the screen shows it.
fn chosen_line(tui: &mut Tui) -> String {
    let mut terminal = Terminal::new(TestBackend::new(140, 50)).unwrap();
    terminal.draw(|frame| tui.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    for y in 0..buffer.area.height {
        let reversed = buffer[(1, y)]
            .modifier
            .contains(ratatui::style::Modifier::REVERSED);
        if reversed {
            return (1..47).map(|x| buffer[(x, y)].symbol()).collect::<String>();
        }
    }
    String::new()
}

fn finish(tui: &mut Tui) {
    let started = Instant::now();
    while tui.session.searching().is_some() {
        tui.tick();
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the search does not end"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Opens the menu of a pick field, ticks a name and closes the menu.
fn tick(tui: &mut Tui, label: &str, name: &str) {
    go_to(tui, label);
    press(tui, KeyCode::Enter);
    assert!(tui.menu.is_some(), "{label} opens no menu");
    let field = grimdawnresistor::form::FIELDS
        .iter()
        .find(|field| field.label == label)
        .unwrap();
    let at = tui
        .session
        .choices(field)
        .iter()
        .position(|have| have == name)
        .unwrap_or_else(|| panic!("no {name} in the menu of {label}"));
    for _ in 0..at {
        press(tui, KeyCode::Down);
    }
    press(tui, KeyCode::Char(' '));
    press(tui, KeyCode::Esc);
    assert!(tui.menu.is_none());
}

/// Fills in what the fixture needs and searches.
fn search(tui: &mut Tui) {
    tick(tui, "Damage types", "fire");
    tick(tui, "Counted resistances", "fire");
    press(tui, KeyCode::Char('s'));
    finish(tui);
}

#[test]
fn the_form_shows_every_option_and_the_proposal_after_a_search() {
    let mut tui = tui("tui-search");
    let text = screen(&mut tui);
    for label in [
        "Character",
        "Mode",
        "Damage types",
        "Resistance goal",
        "Difficulty",
        "Target",
        "Overcap",
        "Base resistances",
        "Counted resistances",
        "Weapons",
        "Second set",
        "Second weapons",
        "Mules",
        "All mules",
        "Locked slots",
        "Replace components",
        "Respec",
        "Time limit",
        "Auto mode",
        "Profile file",
        "Game folder",
        "Save folder",
    ] {
        assert!(text.contains(label), "no {label} on screen:\n{text}");
    }
    assert!(
        text.contains("Choose a character, set the options and search."),
        "{text}"
    );
    assert!(chosen_line(&mut tui).starts_with("Character            Hero"));

    search(&mut tui);
    assert_eq!(tui.session.form.damage, "fire");
    let text = screen(&mut tui);
    assert!(
        text.contains("Hero, level 30: resistances first, damage second"),
        "{text}"
    );
    assert!(text.contains("swap  Fire Helm (instead of Old Helm)"), "{text}");
    assert!(text.contains("shared stash tab 1, column 1 row 1"), "{text}");
    assert!(text.contains("Resistance points missing to cap"), "{text}");
    assert!(
        text.contains("Proven: no better set exists among these items."),
        "{text}"
    );
}

#[test]
fn typing_goes_into_the_chosen_text_and_choices_step() {
    let mut tui = tui("tui-form");
    go_to(&mut tui, "Mode");
    press(&mut tui, KeyCode::Right);
    assert_eq!(tui.session.form.mode, "skills");
    press(&mut tui, KeyCode::Left);
    press(&mut tui, KeyCode::Left);
    assert_eq!(tui.session.form.mode, "tank");
    go_to(&mut tui, "Respec");
    press(&mut tui, KeyCode::Char(' '));
    assert!(tui.session.form.respec);
    assert!(chosen_line(&mut tui).starts_with("Respec               yes"));

    go_to(&mut tui, "Target");
    press(&mut tui, KeyCode::Enter);
    assert!(tui.editing);
    // While typing, letters are text and not commands.
    type_text(&mut tui, "7sq0");
    press(&mut tui, KeyCode::Backspace);
    press(&mut tui, KeyCode::Backspace);
    press(&mut tui, KeyCode::Backspace);
    type_text(&mut tui, "0");
    assert!(chosen_line(&mut tui).starts_with("Target               70_"));
    press(&mut tui, KeyCode::Esc);
    assert!(!tui.editing);
    assert!(!tui.quit);
    assert!(tui.session.searching().is_none());
    assert_eq!(tui.session.form.target, "70");

    // The other character has a form of its own.
    go_to(&mut tui, "Character");
    press(&mut tui, KeyCode::Right);
    assert_eq!(tui.session.character(), Some("Second Hero"));
    assert_eq!(tui.session.form.target, "");
    press(&mut tui, KeyCode::Left);
    assert_eq!(tui.session.form.target, "70");

    press(&mut tui, KeyCode::Char('q'));
    assert!(tui.quit);
}

#[test]
fn rows_of_the_proposal_are_locked_and_ruled_out_with_a_key() {
    let mut tui = tui("tui-rows");
    search(&mut tui);
    press(&mut tui, KeyCode::Tab);
    assert_eq!(tui.pane, Pane::Proposal);
    assert_eq!(tui.row, 0);

    // Rule out the helm of the first row, then search again.
    press(&mut tui, KeyCode::Char('o'));
    assert_eq!(tui.session.form.ruled_out.len(), 1);
    press(&mut tui, KeyCode::Char('s'));
    finish(&mut tui);
    let text = screen(&mut tui);
    assert!(text.contains("swap  Warm Helm (instead of Old Helm)"), "{text}");
    assert!(text.contains("Ruled out            Fire Helm"), "{text}");

    // Lock the slot: the row is marked, and the next search keeps the helm.
    press(&mut tui, KeyCode::Char('l'));
    assert_eq!(tui.session.form.lock, "head");
    assert!(screen(&mut tui).contains("L head"));
    press(&mut tui, KeyCode::Char('s'));
    finish(&mut tui);
    assert!(screen(&mut tui).contains("keep (locked)  Old Helm"));
    press(&mut tui, KeyCode::Char('l'));
    assert_eq!(tui.session.form.lock, "");

    // Take the helm off the list in the form.
    press(&mut tui, KeyCode::Tab);
    go_to(&mut tui, "Ruled out");
    press(&mut tui, KeyCode::Delete);
    assert!(tui.session.form.ruled_out.is_empty());
    assert!(!screen(&mut tui).contains("Ruled out"));

    // The chosen row moves and stays inside the rows.
    press(&mut tui, KeyCode::Tab);
    for _ in 0..40 {
        press(&mut tui, KeyCode::Down);
    }
    assert_eq!(tui.row, 13);
    press(&mut tui, KeyCode::Up);
    assert_eq!(tui.row, 12);
}

#[test]
fn a_message_and_the_changed_saves_show_in_the_status_lines() {
    let mut tui = tui("tui-status");
    press(&mut tui, KeyCode::Char('s'));
    let text = screen(&mut tui);
    assert!(text.contains("no damage type given"), "{text}");
    search(&mut tui);
    tui.session.saves_changed = true;
    let text = screen(&mut tui);
    assert!(
        text.contains("The savegames changed since this search."),
        "{text}"
    );
}

#[test]
fn known_names_are_ticked_in_a_menu() {
    let mut tui = tui("tui-menu");
    go_to(&mut tui, "Damage types");
    press(&mut tui, KeyCode::Enter);
    let text = screen(&mut tui);
    assert!(text.contains("[ ] elemental"), "{text}");
    assert!(text.contains("[ ] vitality-decay"), "{text}");
    // Letters do nothing in a menu, and q closes it instead of quitting.
    press(&mut tui, KeyCode::Char('s'));
    assert!(tui.session.searching().is_none());
    press(&mut tui, KeyCode::Down);
    press(&mut tui, KeyCode::Char(' '));
    press(&mut tui, KeyCode::Down);
    press(&mut tui, KeyCode::Enter);
    assert_eq!(tui.session.form.damage, "physical,pierce");
    let text = screen(&mut tui);
    assert!(text.contains("[x] physical"), "{text}");
    assert!(text.contains("[x] pierce"), "{text}");
    // Ticking again takes the name off.
    press(&mut tui, KeyCode::Enter);
    assert_eq!(tui.session.form.damage, "physical");
    press(&mut tui, KeyCode::Char('q'));
    assert!(tui.menu.is_none());
    assert!(!tui.quit);
    assert!(chosen_line(&mut tui).starts_with("Damage types         physical"));

    // The mules are the other characters; slots and resistances have menus too.
    tick(&mut tui, "Mules", "Second Hero");
    assert_eq!(tui.session.form.mules, "Second Hero");
    tick(&mut tui, "Locked slots", "ring1");
    assert_eq!(tui.session.form.lock, "ring1");
    tick(&mut tui, "Counted resistances", "stun");
    assert_eq!(tui.session.form.resistances, "stun");
}

#[test]
fn tab_completes_a_path_that_is_typed() {
    let dir = common::temp_dir("tui-complete");
    for sub in ["Grim Dawn", "Grim Dusk"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("fire.toml"), "").unwrap();
    let dir = dir.display().to_string();
    let mut tui = tui("tui-complete-game");

    go_to(&mut tui, "Profile file");
    press(&mut tui, KeyCode::Enter);
    type_text(&mut tui, &format!("{dir}/f"));
    press(&mut tui, KeyCode::Tab);
    assert!(tui.editing);
    assert_eq!(tui.session.form.profile, format!("{dir}/fire.toml"));
    press(&mut tui, KeyCode::Enter);

    // A folder field takes folders only, and says what it found.
    go_to(&mut tui, "Game folder");
    press(&mut tui, KeyCode::Enter);
    tui.session.game_dir = format!("{dir}/");
    press(&mut tui, KeyCode::Tab);
    assert_eq!(tui.session.game_dir, format!("{dir}/Grim D"));
    assert!(screen(&mut tui).contains("Grim Dawn/  Grim Dusk/"));
    type_text(&mut tui, "a");
    assert!(!screen(&mut tui).contains("Grim Dusk/"));
    press(&mut tui, KeyCode::Tab);
    assert_eq!(tui.session.game_dir, format!("{dir}/Grim Dawn/"));
    type_text(&mut tui, "x");
    press(&mut tui, KeyCode::Tab);
    assert!(screen(&mut tui).contains("no match"));
    press(&mut tui, KeyCode::Esc);

    // In a field that holds no path Tab ends the typing, as before.
    go_to(&mut tui, "Target");
    press(&mut tui, KeyCode::Enter);
    press(&mut tui, KeyCode::Tab);
    assert!(!tui.editing);
}
