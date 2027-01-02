mod common;

use std::time::{Duration, Instant};

use common::{machine, settle, started};
use grimdawnresistor::tui::{Pane, Tui};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

fn tui(name: &str) -> Tui {
    let (folders, env) = machine(name);
    let mut tui = Tui::new(started(env, folders));
    // The start screen has a test of its own.
    tui.session.open(false);
    tui
}

/// Presses a key and waits for what the page then reads.
fn press(tui: &mut Tui, code: KeyCode) {
    tui.key(KeyEvent::new(code, KeyModifiers::NONE));
    settle(&mut tui.session);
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
    let mut terminal = Terminal::new(TestBackend::new(160, 50)).unwrap();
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
    let mut terminal = Terminal::new(TestBackend::new(160, 50)).unwrap();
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
        .chain(&grimdawnresistor::form::WIZARD_FIELDS)
        .chain(&grimdawnresistor::form::SHOP_FIELDS)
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
    tui.session.form.build.damage = "fire".to_string();
    tick(tui, "Counted resistances", "fire");
    press(tui, KeyCode::Char('s'));
    finish(tui);
}

#[test]
fn the_form_shows_every_option_and_the_proposal_after_a_search() {
    let mut tui = tui("tui-search");
    let text = screen(&mut tui);
    for label in [
        " Form: Hero ",
        "Mode",
        "Second set mode",
        "Resistance goal",
        "Difficulty",
        "Target",
        "Overcap",
        "Sacrifice",
        "Base resistances",
        "Counted resistances",
        "Mules",
        "All mules",
        "Locked slots",
        "Replace components",
        "Respec",
        "Time limit",
        "Auto mode",
    ] {
        assert!(text.contains(label), "no {label} on screen:\n{text}");
    }
    // The character and the folders are on the main page.
    assert!(!text.contains("Game folder"), "{text}");
    assert!(text.contains("Set the options and search."), "{text}");
    assert!(chosen_line(&mut tui).starts_with("Mode"));

    search(&mut tui);
    let text = screen(&mut tui);
    assert!(
        text.contains("Hero, level 30: resistances first, damage second"),
        "{text}"
    );
    assert!(text.contains("swap  Fire Helm (instead of Old Helm)"), "{text}");
    assert!(text.contains("shared stash tab 1, column 1 row 1"), "{text}");
    assert!(text.contains("Resistance points missing to cap"), "{text}");
    assert!(
        text.contains("Proven: no better set exists among these items. Searched for "),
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

    // The other character has a form of its own; it is chosen on the
    // main page.
    press(&mut tui, KeyCode::Esc);
    assert!(tui.session.start_screen);
    press(&mut tui, KeyCode::Tab);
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
    assert!(screen(&mut tui).contains("[L] [o] head"));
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
    tui.session.form.overcap = "-1".to_string();
    press(&mut tui, KeyCode::Char('s'));
    let text = screen(&mut tui);
    assert!(text.contains("--overcap cannot be negative"), "{text}");
    tui.session.form.overcap = "0".to_string();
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
    go_to(&mut tui, "Counted resistances");
    press(&mut tui, KeyCode::Enter);
    let text = screen(&mut tui);
    assert!(text.contains("[ ] fire"), "{text}");
    assert!(text.contains("[ ] stun"), "{text}");
    // Letters do nothing in a menu, and q closes it instead of quitting.
    press(&mut tui, KeyCode::Char('s'));
    assert!(tui.session.searching().is_none());
    press(&mut tui, KeyCode::Down);
    press(&mut tui, KeyCode::Char(' '));
    press(&mut tui, KeyCode::Down);
    press(&mut tui, KeyCode::Enter);
    assert_eq!(tui.session.form.resistances, "cold,lightning");
    let text = screen(&mut tui);
    assert!(text.contains("[x] cold"), "{text}");
    assert!(text.contains("[x] lightning"), "{text}");
    // Ticking again takes the name off.
    press(&mut tui, KeyCode::Enter);
    assert_eq!(tui.session.form.resistances, "cold");
    press(&mut tui, KeyCode::Char('q'));
    assert!(tui.menu.is_none());
    assert!(!tui.quit);
    assert!(chosen_line(&mut tui).starts_with("Counted resistances  cold"));

    // The mules are the other characters; the slots have a menu too.
    tick(&mut tui, "Mules", "Second Hero");
    assert_eq!(tui.session.form.mules, "Second Hero");
    tick(&mut tui, "Locked slots", "ring1");
    assert_eq!(tui.session.form.lock, "ring1");
    tick(&mut tui, "Counted resistances", "stun");
    assert_eq!(tui.session.form.resistances, "cold,stun");
}

#[test]
fn tab_completes_a_path_that_is_typed() {
    let dir = common::temp_dir("tui-complete");
    for sub in ["Grim Dawn", "Grim Dusk"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let dir = dir.display().to_string();
    let mut tui = tui("tui-complete-game");
    // The folders are on the main page.
    press(&mut tui, KeyCode::Esc);
    press(&mut tui, KeyCode::Tab);

    // A folder field takes folders, and says what it found.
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
    go_to(&mut tui, "Masteries");
    press(&mut tui, KeyCode::Enter);
    press(&mut tui, KeyCode::Tab);
    assert!(!tui.editing);
}

/// Where `text` starts on the screen, column and line.
fn find(tui: &mut Tui, text: &str) -> (u16, u16) {
    let shown = screen(tui);
    for (y, line) in shown.lines().enumerate() {
        if let Some(at) = line.find(text) {
            return (line[..at].chars().count() as u16, y as u16);
        }
    }
    panic!("no {text} on screen:\n{shown}");
}

fn mouse(tui: &mut Tui, kind: MouseEventKind, (column, row): (u16, u16)) {
    tui.mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

/// Clicks on the first character of `text`, plus `right` columns.
fn click(tui: &mut Tui, text: &str, right: u16) {
    let (x, y) = find(tui, text);
    mouse(tui, MouseEventKind::Down(MouseButton::Left), (x + right, y));
}

#[test]
fn the_mouse_fills_in_the_form_and_searches() {
    let mut tui = tui("tui-mouse-form");
    // A click chooses a line; a second click acts like Enter.
    click(&mut tui, "Respec", 2);
    assert!(chosen_line(&mut tui).starts_with("Respec"));
    assert!(!tui.session.form.respec);
    click(&mut tui, "Respec", 30);
    assert!(tui.session.form.respec);
    click(&mut tui, "Mode", 0);
    click(&mut tui, "Mode", 0);
    assert_eq!(tui.session.form.mode, "skills");
    click(&mut tui, "Target", 0);
    click(&mut tui, "Target", 0);
    assert!(tui.editing);
    type_text(&mut tui, "70");
    // A click somewhere else ends the typing.
    click(&mut tui, "Overcap", 0);
    assert!(!tui.editing);
    assert_eq!(tui.session.form.target, "70");
    click(&mut tui, "Mode", 0);
    click(&mut tui, "Mode", 0);
    click(&mut tui, "Mode", 0);
    assert_eq!(tui.session.form.mode, "damage");

    click(&mut tui, "Respec", 0);
    click(&mut tui, "Respec", 0);
    assert!(!tui.session.form.respec);

    // A menu opens on the second click; clicks tick its names and a click
    // beside it closes it.
    tui.session.form.build.damage = "fire".to_string();
    click(&mut tui, "Locked slots", 0);
    click(&mut tui, "Locked slots", 0);
    assert!(tui.menu.is_some());
    click(&mut tui, "[ ] relic", 1);
    click(&mut tui, "[ ] medal", 5);
    assert_eq!(tui.session.form.lock, "relic,medal");
    click(&mut tui, "[x] medal", 0);
    assert_eq!(tui.session.form.lock, "relic");
    // The wheel moves through the names.
    let over_menu = find(&mut tui, "[x] relic");
    mouse(&mut tui, MouseEventKind::ScrollDown, over_menu);
    assert_eq!(tui.menu, Some(tui.menu.unwrap()));
    let before = tui.menu.unwrap();
    mouse(&mut tui, MouseEventKind::ScrollUp, over_menu);
    assert_eq!(tui.menu, Some(before - 1));
    click(&mut tui, "Tab other half", 0);
    assert!(tui.menu.is_none());
    assert_eq!(tui.pane, Pane::Form);
    click(&mut tui, "Counted resistances", 0);
    click(&mut tui, "Counted resistances", 0);
    click(&mut tui, "[ ] fire", 0);
    click(&mut tui, "Set the options", 0);
    assert!(tui.menu.is_none());

    // The wheel over the form moves the chosen line.
    let over_form = find(&mut tui, "Counted resistances");
    mouse(&mut tui, MouseEventKind::ScrollDown, over_form);
    assert!(chosen_line(&mut tui).starts_with("Mules"));

    // The bottom line: search, the other half, quit.
    click(&mut tui, "s search", 3);
    assert!(tui.session.searching().is_some());
    finish(&mut tui);
    assert!(screen(&mut tui).contains("Fire Helm (instead of Old Helm)"));
    click(&mut tui, "Tab other half", 4);
    assert_eq!(tui.pane, Pane::Proposal);
    click(&mut tui, "q quit", 0);
    assert!(tui.quit);
}

#[test]
fn the_mouse_locks_rules_out_and_scrolls_the_proposal() {
    let mut tui = tui("tui-mouse-rows");
    search(&mut tui);
    // A click on a row chooses it, wherever the keys were.
    click(&mut tui, "chest", 0);
    assert_eq!(tui.pane, Pane::Proposal);
    assert_eq!(tui.row, 2);
    assert_eq!(tui.session.form.lock, "");

    // The marks in front of a row: rule out, then lock.
    click(&mut tui, "[o] head", 1);
    assert_eq!(tui.row, 0);
    assert_eq!(tui.session.form.ruled_out.len(), 1);
    click(&mut tui, "[ ] [o] head", 1);
    assert_eq!(tui.session.form.lock, "head");
    click(&mut tui, "[L] [o] head", 0);
    assert_eq!(tui.session.form.lock, "");
    // A slot without an item has nothing to rule out.
    click(&mut tui, "[ ]     chest", 5);
    assert_eq!(tui.session.form.ruled_out.len(), 1);

    // The ruled-out item is taken off the list with two clicks in the form.
    click(&mut tui, "Ruled out", 0);
    click(&mut tui, "Ruled out", 0);
    assert!(tui.session.form.ruled_out.is_empty());

    // The wheel scrolls the proposal, and the rows are still hit where
    // they are drawn.
    let over = find(&mut tui, "chest");
    mouse(&mut tui, MouseEventKind::ScrollDown, over);
    assert!(!screen(&mut tui).contains("Hero, level 30"));
    click(&mut tui, "[ ]     feet", 0);
    assert_eq!(tui.session.form.lock, "feet");
    mouse(&mut tui, MouseEventKind::ScrollUp, over);
    assert!(screen(&mut tui).contains("Hero, level 30"));
}

#[test]
fn rows_with_something_to_do_stand_out() {
    let mut tui = tui("tui-tasks");
    search(&mut tui);
    let mut terminal = Terminal::new(TestBackend::new(160, 50)).unwrap();
    terminal.draw(|frame| tui.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let mut style = |text: &str| {
        let (x, y) = find(&mut tui, text);
        buffer[(x, y)].style()
    };
    // The helm is swapped: its action word is yellow on black.
    let swap = style("swap");
    assert_eq!(swap.fg, Some(ratatui::style::Color::Yellow));
    assert_eq!(swap.bg, Some(ratatui::style::Color::Black));
    // Nothing happens to the empty amulet slot: the row is faint.
    assert_eq!(style("amulet").fg, Some(ratatui::style::Color::DarkGray));
}

#[test]
fn the_main_page_holds_the_character_and_the_build_and_opens_what_gdr_does() {
    let (folders, env) = machine("tui-wizard");
    let mut tui = Tui::new(started(env, folders));
    // The main page: the character and its build on the left, what gdr
    // does on the right.
    let text = screen(&mut tui);
    for words in [
        " Character and build ",
        "Character            Hero",
        "Read from character",
        "Masteries",
        "Main damage source",
        "Second damage source",
        "Build weapons",
        "Second weapons",
        "Main damage types",
        "Second damage types",
        "Staying alive",
        "Staying alive, second",
        "Buttons",
        "Area or single target",
        "Content",
        "Skills to keep",
        "Build around",
        "Game folder",
        "Save folder",
        "what do you want to do?",
        "GEAR SEARCH",
        "Propose the best equipment for a character",
        "BUILD WIZARD",
        "Plan skills and devotion for a character",
        "ITEM DATABASE",
        "Tab other half",
    ] {
        assert!(text.contains(words), "no {words} on the main page:\n{text}");
    }
    assert!(!text.contains(" Form"), "{text}");
    assert!(!text.contains("Resistance goal"), "{text}");
    // The keys start on the left: no entry is marked yet.
    assert!(!text.contains("> GEAR SEARCH <"), "{text}");
    assert!(chosen_line(&mut tui).starts_with("Character            Hero"));
    // Keys of the entries do nothing here.
    press(&mut tui, KeyCode::Char('s'));
    assert!(tui.session.start_screen && tui.session.searching().is_none());

    // A choice steps.
    go_to(&mut tui, "Main damage source");
    press(&mut tui, KeyCode::Right);
    assert_eq!(tui.session.form.build.source, "ranged");
    press(&mut tui, KeyCode::Left);

    // A field that was read says under it what it was read from, until
    // the player changes it.
    let text = screen(&mut tui);
    assert!(
        text.contains("read: the character has taken no mastery"),
        "{text}"
    );
    assert!(
        text.contains("read: the other weapon set holds nothing"),
        "{text}"
    );
    go_to(&mut tui, "Second weapons");
    press(&mut tui, KeyCode::Right);
    tui.tick();
    let text = screen(&mut tui);
    assert!(!text.contains("read: the other weapon set"), "{text}");
    assert!(
        text.contains("read: the character has taken no mastery"),
        "{text}"
    );
    // A click on a line of reason chooses its field.
    click(&mut tui, "read: the character has taken", 3);
    assert!(chosen_line(&mut tui).starts_with("Masteries"));

    // Enter on its line reads the build from the character again.
    tui.session.form.build.second_weapons = "dual".to_string();
    go_to(&mut tui, "Read from character");
    press(&mut tui, KeyCode::Enter);
    assert_eq!(tui.session.message, None);
    assert_eq!(tui.session.form.build.second_weapons, "");
    assert!(screen(&mut tui).contains("read: the other weapon set holds nothing"));

    // The skills to keep are ticked in a menu of the skills by name.
    tick(&mut tui, "Skills to keep", "Swing");
    assert_eq!(tui.session.form.build.keep, "Swing");

    // Tab goes to the entries, Enter opens the chosen one: the gear
    // search first. It names the character and asks for no build.
    press(&mut tui, KeyCode::Tab);
    assert!(screen(&mut tui).contains("> GEAR SEARCH <"));
    press(&mut tui, KeyCode::Enter);
    assert!(!tui.session.start_screen && !tui.session.wizard);
    let text = screen(&mut tui);
    assert!(text.contains(" Form: Hero "), "{text}");
    assert!(text.contains("Esc start screen"), "{text}");
    assert!(!text.contains("Main damage source"), "{text}");

    // The third entry lists the shrines of the chosen character at once.
    press(&mut tui, KeyCode::Esc);
    press(&mut tui, KeyCode::Right);
    press(&mut tui, KeyCode::Right);
    let text = screen(&mut tui);
    assert!(text.contains("> SHRINES <"), "{text}");
    press(&mut tui, KeyCode::Enter);
    assert!(tui.session.shrines);
    let text = screen(&mut tui);
    for part in [
        " Shrines: Hero ",
        "Shrines of Hero",
        "Burial Hill",
        "s read again",
    ] {
        assert!(text.contains(part), "{part} is missing in\n{text}");
    }
    assert!(!text.contains("Masteries"), "{text}");
    // A page without options of its own is all content: no left pane.
    let top = text.lines().nth(2).unwrap_or_default();
    assert!(top.starts_with("┌ Shrines: Hero "), "{top}");
    assert_eq!(top.matches('┌').count(), 1, "{top}");
    // It has nothing to set: the keys stay with the list.
    press(&mut tui, KeyCode::Tab);
    assert_eq!(tui.pane, Pane::Proposal);

    // The fourth entry lists the duplicates of blue items; it is about
    // no character.
    press(&mut tui, KeyCode::Esc);
    press(&mut tui, KeyCode::Right);
    let text = screen(&mut tui);
    assert!(text.contains("> DUPLICATES <"), "{text}");
    press(&mut tui, KeyCode::Enter);
    assert!(tui.session.duplicates);
    let text = screen(&mut tui);
    for part in [" Duplicates ", "Duplicates of blue items", "s read again"] {
        assert!(text.contains(part), "{part} is missing in\n{text}");
    }
    assert!(!text.contains("Hero "), "{text}");
    // The entries stand in two columns: Down and Up go a row further,
    // and stop at the last and the first row.
    press(&mut tui, KeyCode::Esc);
    press(&mut tui, KeyCode::Down);
    press(&mut tui, KeyCode::Up);
    press(&mut tui, KeyCode::Up);
    let text = screen(&mut tui);
    assert!(text.contains("> BUILD WIZARD <"), "{text}");

    // Enter opens the wizard: it plans for the build of the main page.
    press(&mut tui, KeyCode::Enter);
    assert!(tui.session.wizard);
    let text = screen(&mut tui);
    for label in [
        " Build plan: Hero ",
        "Plan to see the skills and the devotion for the build described on the main page.",
        "s plan",
        "Esc start screen",
    ] {
        assert!(text.contains(label), "no {label} on the screen:\n{text}");
    }
    assert!(!text.contains("Masteries"), "{text}");

    // `s` plans: the plan is drawn, turning points and headings apart.
    press(&mut tui, KeyCode::Char('s'));
    assert_eq!(tui.session.message, None);
    let text = screen(&mut tui);
    assert!(text.contains("Build plan for Hero, level 30"), "{text}");
    assert!(
        text.contains("The plan is shown, nothing is written into a savegame."),
        "{text}"
    );

    // The plan scrolls.
    press(&mut tui, KeyCode::PageDown);
    let text = screen(&mut tui);
    assert!(!text.contains("Build plan for Hero, level 30"), "{text}");
    assert!(text.contains("Level "), "{text}");

    // A click on the bottom line goes back to the main page; a changed
    // description is said when the wizard is opened again, and the plan
    // is still there.
    click(&mut tui, "Esc start screen", 2);
    assert!(tui.session.start_screen);
    press(&mut tui, KeyCode::Tab);
    go_to(&mut tui, "Buttons");
    press(&mut tui, KeyCode::Right);
    screen(&mut tui);
    click(&mut tui, "BUILD WIZARD", 2);
    assert!(tui.session.wizard && !tui.session.start_screen);
    let text = screen(&mut tui);
    assert!(
        text.contains("The description of the build changed since this plan."),
        "{text}"
    );
    press(&mut tui, KeyCode::PageUp);
    assert!(screen(&mut tui).contains("Build plan for Hero, level 30"));
    // A click on an entry opens it.
    press(&mut tui, KeyCode::Esc);
    screen(&mut tui);
    click(&mut tui, "GEAR SEARCH", 2);
    assert!(!tui.session.start_screen && !tui.session.wizard);
    let text = screen(&mut tui);
    assert!(text.contains("Resistance goal"), "{text}");
}

#[test]
fn the_tasks_or_all_of_a_proposal_are_copied_with_a_key_or_a_click() {
    let mut tui = tui("tui-copy");
    // Nothing shown: no buttons, nothing to copy.
    assert!(!screen(&mut tui).contains("Copy tasks"));
    search(&mut tui);
    assert!(screen(&mut tui).contains("c Copy tasks  C Copy all"));
    click(&mut tui, "Copy tasks", 0);
    let tasks = tui.take_clip().unwrap();
    assert!(tasks.starts_with("Hero\n"), "{tasks}");
    assert!(screen(&mut tui).contains("Copied the tasks to the clipboard."));
    // Taken once.
    assert_eq!(tui.take_clip(), None);
    click(&mut tui, "Copy all", 0);
    let all = tui.take_clip().unwrap();
    assert!(all.contains("Hero, level 30"), "{all}");
    assert!(all.len() > tasks.len());
    // The keys, with the proposal chosen.
    tui.pane = Pane::Proposal;
    press(&mut tui, KeyCode::Char('c'));
    assert_eq!(tui.take_clip(), Some(tasks));
    press(&mut tui, KeyCode::Char('C'));
    assert_eq!(tui.take_clip(), Some(all));
}

#[test]
fn the_clipboard_sequence_carries_the_text_in_base64() {
    use grimdawnresistor::tui::clipboard_sequence;
    assert_eq!(clipboard_sequence("Hi!"), "\x1b]52;c;SGkh\x07");
    assert_eq!(clipboard_sequence("a"), "\x1b]52;c;YQ==\x07");
    assert_eq!(clipboard_sequence("ab"), "\x1b]52;c;YWI=\x07");
    assert_eq!(clipboard_sequence(""), "\x1b]52;c;\x07");
}

#[test]
fn the_item_database_is_searched_and_an_item_is_remembered() {
    let (folders, env) = machine("tui-items");
    let mut tui = Tui::new(started(env, folders));
    // The entries are the right half of the main page.
    press(&mut tui, KeyCode::Tab);
    // The fifth entry of the start screen.
    for _ in 0..4 {
        press(&mut tui, KeyCode::Right);
    }
    let text = screen(&mut tui);
    assert!(text.contains("> ITEM DATABASE <"), "{text}");
    press(&mut tui, KeyCode::Enter);
    assert!(tui.session.items);
    // The hero is level 30: the ring for level 60 is not shown.
    let text = screen(&mut tui);
    for part in [
        " Filters: Hero ",
        " Item database ",
        "1 items and sets found.",
        "Ember Band  (legendary ring, level 20)",
        "Wearable up to level",
        "s read again",
    ] {
        assert!(text.contains(part), "{part} is missing in\n{text}");
    }
    assert!(!text.contains("Storm Band"), "{text}");
    // Words in the search line: a level there counts in place of the hero's.
    go_to(&mut tui, "Search");
    press(&mut tui, KeyCode::Enter);
    type_text(&mut tui, "band level<=60 sort:level");
    press(&mut tui, KeyCode::Enter);
    let text = screen(&mut tui);
    assert!(text.contains("2 items and sets found."), "{text}");
    assert!(
        text.find("Ember Band").unwrap() < text.find("Storm Band").unwrap(),
        "{text}"
    );
    // A feature is ticked in a menu: only the ring that has it stays.
    tick(&mut tui, "Features", "lightning-resistance");
    assert_eq!(tui.session.form.shop.features, "lightning-resistance");
    let text = screen(&mut tui);
    assert!(text.contains("1 items and sets found."), "{text}");
    assert!(!text.contains("Ember Band"), "{text}");
    tick(&mut tui, "Features", "lightning-resistance");
    assert_eq!(tui.session.form.shop.features, "");
    // In the list, Down chooses the second row and Enter opens its card.
    press(&mut tui, KeyCode::Tab);
    press(&mut tui, KeyCode::Down);
    press(&mut tui, KeyCode::Enter);
    let text = screen(&mut tui);
    for part in [
        " Item ",
        "Requires level 60",
        "Not owned.",
        "r remember or forget",
    ] {
        assert!(text.contains(part), "{part} is missing in\n{text}");
    }
    assert!(!text.contains("Ember Band"), "{text}");
    // r remembers it for the hero; Enter goes back to the list.
    press(&mut tui, KeyCode::Char('r'));
    assert_eq!(tui.session.form.shop.remembered, ["Storm Band"]);
    press(&mut tui, KeyCode::Enter);
    let text = screen(&mut tui);
    assert!(text.contains("Remembered for Hero: Storm Band"), "{text}");
    assert!(text.contains("[r] Storm Band"), "{text}");
    // A click on a row chooses it, a click on the chosen row opens its card.
    click(&mut tui, "Ember Band", 0);
    click(&mut tui, "Ember Band", 0);
    assert_eq!(tui.session.card.as_deref(), Some("Ember Band"));
    // A word that is no filter is told.
    press(&mut tui, KeyCode::Enter);
    press(&mut tui, KeyCode::Tab);
    go_to(&mut tui, "Search");
    press(&mut tui, KeyCode::Enter);
    type_text(&mut tui, " level<x");
    press(&mut tui, KeyCode::Enter);
    let text = screen(&mut tui);
    assert!(text.contains("level<x: no level after the <"), "{text}");
}

#[test]
fn the_quests_of_the_character_are_listed() {
    let (folders, env) = machine("tui-quests");
    let mut tui = Tui::new(started(env, folders));
    // The entries are the right half of the main page.
    press(&mut tui, KeyCode::Tab);
    // The sixth entry of the start screen.
    for _ in 0..5 {
        press(&mut tui, KeyCode::Right);
    }
    let text = screen(&mut tui);
    assert!(text.contains("> QUESTS <"), "{text}");
    press(&mut tui, KeyCode::Enter);
    assert!(tui.session.quests);
    let text = screen(&mut tui);
    for part in [
        " Quests: Hero ",
        "Quests of Hero, normal",
        "Under way: 1",
        "Old Town: The Road (main story), step 2 of 3",
        "Old Town: The Well (side quest); starts with: Clean the well",
        "Difficulty",
        "Show all",
        "s read again",
    ] {
        assert!(text.contains(part), "{part} is missing in\n{text}");
    }
    assert!(!text.contains("The Gate"), "{text}");
    // With everything, after reading again, the done quest is there too.
    go_to(&mut tui, "Show all");
    press(&mut tui, KeyCode::Enter);
    press(&mut tui, KeyCode::Char('s'));
    let text = screen(&mut tui);
    assert!(text.contains("Old Town: The Gate (main story)"), "{text}");
    assert!(text.contains("Bounties: Rats"), "{text}");
    // A difficulty without quests has nothing under way.
    go_to(&mut tui, "Difficulty");
    press(&mut tui, KeyCode::Right);
    press(&mut tui, KeyCode::Right);
    assert_eq!(tui.session.form.journal.difficulty, "elite");
    press(&mut tui, KeyCode::Char('s'));
    let text = screen(&mut tui);
    assert!(text.contains("Quests of Hero, elite"), "{text}");
    assert!(text.contains("Under way: 0"), "{text}");
}

#[test]
fn the_locked_places_are_listed() {
    let (folders, env) = machine("tui-locked");
    let mut tui = Tui::new(started(env, folders));
    // The entries are the right half of the main page.
    press(&mut tui, KeyCode::Tab);
    // The seventh entry of the start screen.
    for _ in 0..6 {
        press(&mut tui, KeyCode::Right);
    }
    let text = screen(&mut tui);
    assert!(text.contains("> LOCKED PLACES <"), "{text}");
    // The page opens at once and says what it waits for.
    tui.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(tui.session.locked);
    let text = screen(&mut tui);
    assert!(text.contains("Reading the locked places, 0 s"), "{text}");
    settle(&mut tui.session);
    let text = screen(&mut tui);
    for part in [
        " Locked places ",
        "Act 1",
        "Vault Door",
        "where: below the ground, in the area of the Town Rift",
        "on the door: Sealed (Needs a Vault Key)",
        "takes Vault Key - owned: Hero, bag 1",
        "needs Old Bone - not owned",
    ] {
        assert!(text.contains(part), "{part} is missing in\n{text}");
    }
    // Back on the start screen another entry opens as before.
    press(&mut tui, KeyCode::Esc);
    assert!(tui.session.start_screen);
}

#[test]
fn the_text_goes_to_the_first_clipboard_tool_that_starts() {
    use grimdawnresistor::tui::hand_to_tool;
    let dir = common::temp_dir("tui-clip");
    let file = dir.join("clip.txt");
    let script = format!("cat > '{}'", file.display());
    // The first tool is not installed; the second takes the text.
    let tools: [&[&str]; 2] = [&["gdr-no-such-clipboard-tool"], &["sh", "-c", &script]];
    assert!(hand_to_tool("Level 52: Oak Skin +1", &tools));
    let mut text = String::new();
    for _ in 0..100 {
        text = std::fs::read_to_string(&file).unwrap_or_default();
        if !text.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(text, "Level 52: Oak Skin +1");
    // No tool at all: nothing is handed over.
    assert!(!hand_to_tool("x", &[&["gdr-no-such-clipboard-tool"]]));
}
