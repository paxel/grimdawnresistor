mod common;

use std::time::{Duration, Instant};

use common::machine;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use grimdawnresistor::session::Session;
use grimdawnresistor::ui;

fn window(name: &str) -> Harness<'static, Session> {
    let (folders, env) = machine(name);
    let mut session = Session::start(env, folders);
    session.form.damage = "fire".to_string();
    session.form.resistances = "fire".to_string();
    // The start screen has a test of its own.
    session.open(false);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_ui_state(
            |ui, session: &mut Session| {
                ui::tick(session, ui.ctx());
                ui::show(session, ui);
            },
            session,
        );
    // The window asks for a repaint all the time, so it never settles.
    harness.run_steps(3);
    harness
}

fn finish(harness: &mut Harness<'static, Session>) {
    let started = Instant::now();
    harness.run_steps(2);
    while harness.state().searching().is_some() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the search does not end"
        );
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
    harness.run_steps(3);
}

fn click(harness: &mut Harness<'static, Session>, label: &str, number: usize) {
    harness
        .get_all_by_label(label)
        .nth(number)
        .unwrap_or_else(|| panic!("no {label} number {number}"))
        .click();
    harness.run_steps(3);
}

#[test]
fn the_window_shows_the_form_and_the_proposal_after_a_search() {
    let mut harness = window("ui-search");
    for label in [
        "Character",
        "Mode",
        "Damage types",
        "Resistance goal",
        "Difficulty",
        "Target",
        "Overcap",
        "Sacrifice",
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
        assert!(
            harness.get_all_by_label(label).count() > 0,
            "no {label} in the window"
        );
    }
    harness.get_by_label("Choose a character, set the options and search.");

    click(&mut harness, "Search", 0);
    finish(&mut harness);
    harness.get_by_label("Fire Helm (instead of Old Helm)");
    harness.get_by_label("shared stash tab 1, column 1 row 1");
    harness.get_by_label_contains("Proven: no better set exists among these items. Searched for ");
    harness.get_by_label_contains("Resistance points missing to cap");

    // The tasks, or all of it, go to the clipboard with a button.
    click(&mut harness, "Copy tasks", 0);
    harness.get_by_label("Copied the tasks to the clipboard.");
    click(&mut harness, "Copy all", 0);
    harness.get_by_label("Copied all of it to the clipboard.");
}

#[test]
fn a_row_is_ruled_out_and_locked_with_its_buttons() {
    let mut harness = window("ui-rows");
    click(&mut harness, "Search", 0);
    finish(&mut harness);

    // Only the head has an item, so only one row can be ruled out.
    assert_eq!(harness.get_all_by_label("Rule out").count(), 1);
    click(&mut harness, "Rule out", 0);
    assert_eq!(harness.state().form.ruled_out.len(), 1);
    harness.get_by_label("Restore");
    click(&mut harness, "Search", 0);
    finish(&mut harness);
    harness.get_by_label("Warm Helm (instead of Old Helm)");

    // The first row is the head.
    click(&mut harness, "Lock", 0);
    assert_eq!(harness.state().form.lock, "head");
    harness.get_by_label("Unlock");
    click(&mut harness, "Search", 0);
    finish(&mut harness);
    harness.get_by_label("keep (locked)");
    click(&mut harness, "Unlock", 0);
    assert_eq!(harness.state().form.lock, "");

    click(&mut harness, "Restore", 0);
    assert!(harness.state().form.ruled_out.is_empty());
    assert!(harness.query_by_label("Restore").is_none());
}

#[test]
fn a_message_and_changed_saves_are_shown() {
    let mut harness = window("ui-status");
    harness.state_mut().form.mode = "fast".to_string();
    click(&mut harness, "Search", 0);
    harness.get_by_label("unknown mode fast; known: damage, skills, tank");
    harness.state_mut().form.mode = "damage".to_string();
    click(&mut harness, "Search", 0);
    finish(&mut harness);
    harness.state_mut().saves_changed = true;
    harness.run_steps(2);
    harness.get_by_label("The savegames changed since this search. Search again to take them in.");
}

#[test]
fn known_names_are_ticked_in_a_menu() {
    let mut harness = window("ui-menu");
    harness.state_mut().form.damage = String::new();
    harness.run_steps(2);
    // The button of a pick field is named after the field.
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Damage types")
        .click();
    harness.run_steps(3);
    click(&mut harness, "burn", 0);
    click(&mut harness, "cold", 0);
    assert_eq!(harness.state().form.damage, "burn,cold");
    // The menu is still open: ticking again takes the name off.
    click(&mut harness, "burn", 0);
    assert_eq!(harness.state().form.damage, "cold");
}

#[test]
fn the_window_has_the_build_wizard_as_a_second_mode() {
    let mut harness = window("ui-wizard");
    // The window starts with the start screen: two large buttons, each
    // with what it does, and nothing of the form.
    harness.state_mut().start_screen = true;
    harness.run_steps(3);
    harness.get_by_label("What do you want to do?");
    harness.get_by_label("Gear search");
    harness.get_by_label(
        "Propose the best equipment for a character from everything it owns, in bags, stash and on mules.",
    );
    harness.get_by_label("Duplicates");
    harness.get_by_label("List the blue items you own more than once, with where each copy lies.");
    harness.get_by_label("Item database");
    assert_eq!(harness.query_all_by_label("Character").count(), 0);
    click(&mut harness, "Build wizard", 0);
    assert!(harness.state().wizard && !harness.state().start_screen);
    for label in [
        "Character",
        "New character",
        "Masteries",
        "Main damage source",
        "Second damage source",
        "Build weapons",
        "Main damage type",
        "Second damage type",
        "Staying alive",
        "Staying alive, second",
        "Buttons",
        "Area or single target",
        "Content",
        "Skills to keep",
        "Build around",
        "Game folder",
        "Save folder",
    ] {
        assert!(
            harness.get_all_by_label(label).count() > 0,
            "no {label} in the window"
        );
    }
    assert_eq!(harness.query_all_by_label("Resistance goal").count(), 0);
    harness.get_by_label("Answer the questions and plan.");

    // The plan for the chosen character.
    click(&mut harness, "Plan", 0);
    assert_eq!(harness.state().message, None);
    harness.get_by_label("Build plan for Hero, level 30");
    harness.get_by_label_contains("Masteries: ");
    harness.get_by_label_contains("Level 31: ");
    harness.get_by_label("The plan is shown, nothing is written into a savegame.");
    assert!(harness.state().form.build.planned);

    // Back in the gear search the answers have set its options.
    click(&mut harness, "Start screen", 0);
    assert!(harness.state().start_screen);
    click(&mut harness, "Gear search", 0);
    assert!(!harness.state().wizard && !harness.state().start_screen);
    // Esc goes back to the start screen too.
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert!(harness.state().start_screen);
    click(&mut harness, "Gear search", 0);
    assert!(harness.get_all_by_label("Resistance goal").count() > 0);
    assert_eq!(harness.state().form.damage, "physical");
    assert_eq!(harness.state().form.weapons, "two-hand");
}

#[test]
fn the_item_database_lists_what_the_filters_find_and_remembers_an_item() {
    let mut harness = window("ui-items");
    harness.state_mut().start_screen = true;
    harness.run_steps(3);
    click(&mut harness, "Item database", 0);
    assert!(harness.state().items);
    // The hero is level 30: the ring for level 60 is not shown.
    harness.get_by_label("1 items and sets found.");
    assert_eq!(harness.query_all_by_label_contains("Storm Band").count(), 0);
    harness.get_by_label("Choose an item or a set on the left to see what it gives.");
    // A click on the name opens its card, with a button to remember it.
    click(&mut harness, "Ember Band  (legendary ring, level 20)", 0);
    harness.get_by_label("Requires level 20");
    harness.get_by_label("Not owned.");
    click(&mut harness, "Remember", 0);
    assert_eq!(harness.state().form.shop.remembered, ["Ember Band"]);
    harness.get_by_label("Remembered for Hero: Ember Band");
    harness.get_by_label("[r] Ember Band  (legendary ring, level 20)");
    click(&mut harness, "Forget", 0);
    assert!(harness.state().form.shop.remembered.is_empty());
}

#[test]
fn the_shrines_have_their_ways_and_a_sketch() {
    let mut harness = window("ui-shrines");
    harness.state_mut().start_screen = true;
    harness.run_steps(3);
    click(&mut harness, "Shrines", 0);
    assert!(harness.state().shrines);
    harness.get_by_label("Ways to the open shrines, by riftgate");
    harness.get_by_label("Hill Rift");
    harness.get_by_label("Sketch of Act 1");
    assert_eq!(harness.state().sketches().len(), 1);
    // The duplicates have no sketch.
    harness.state_mut().open_duplicates();
    assert!(harness.state().sketches().is_empty());
}

#[test]
fn the_window_lists_the_quests_of_the_character() {
    let mut harness = window("ui-quests");
    harness.state_mut().start_screen = true;
    harness.run_steps(3);
    click(&mut harness, "Quests", 0);
    assert!(harness.state().quests);
    harness.get_by_label("Quests of Hero, normal");
    harness.get_by_label("Under way: 1");
    harness.get_by_label("  Old Town: The Road (main story), step 2 of 3: Cross the river");
    harness.get_by_label("      - Mend the bridge");
    harness.get_by_label("Show all");
    // No sketch of shrines under the quests.
    assert!(harness.state().sketches().is_empty());
}

#[test]
fn the_window_lists_the_locked_places() {
    let mut harness = window("ui-locked");
    harness.state_mut().start_screen = true;
    harness.run_steps(3);
    click(&mut harness, "Locked places", 0);
    assert!(harness.state().locked);
    harness.get_by_label("Locked places: what asks for an item");
    harness.get_by_label("     where: below the ground, in the area of the Town Rift");
    harness.get_by_label("     needs Old Bone - not owned");
    assert!(harness.state().sketches().is_empty());
}
