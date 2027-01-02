mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use common::{machine, settle, started};
use grimdawnresistor::form::{Form, WIZARD_FIELDS};
use grimdawnresistor::item::Slot;
use grimdawnresistor::paths::PathSettings;
use grimdawnresistor::session::Session;
use grimdawnresistor::settings::Settings;

/// Waits for the running search and takes its result in.
/// The form of a character that was only read: the defaults with the
/// description as it was read.
fn fresh(session: &Session) -> Form {
    Form {
        build: session.form.build.clone(),
        ..Form::default()
    }
}

fn finish(session: &mut Session) {
    let started = Instant::now();
    while session.searching().is_some() {
        session.poll();
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the search does not end"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn head(session: &Session) -> String {
    let proposal = session.proposal.as_ref().expect("a proposal");
    let row = proposal
        .main
        .rows
        .iter()
        .find(|row| row.slot == Slot::Head)
        .expect("a row for the head");
    format!("{} {}", row.action, row.item)
}

#[test]
fn a_session_lists_the_characters_and_searches_in_the_background() {
    let (folders, env) = machine("session-search");
    let mut session = started(env, folders);
    assert_eq!(session.message, None);
    assert_eq!(session.characters, vec!["Hero", "Second Hero"]);
    assert_eq!(session.character(), Some("Hero"));
    // A character that is seen for the first time has its build read.
    assert!(session.form.build.described);
    assert_eq!(session.form, fresh(&session));
    assert!(session.proposal.is_none());

    session.form.resistances = "fire".to_string();
    session.form.build.damage = "fire".to_string();
    session.search();
    assert!(session.searching().is_some());
    // A second search does not start while one runs.
    session.search();
    finish(&mut session);
    assert_eq!(session.message, None);
    assert_eq!(head(&session), "swap Fire Helm (instead of Old Helm)");
    let proposal = session.proposal.clone().expect("a proposal");
    assert!(proposal.proven);
    assert!(
        proposal.text().starts_with("Hero, level 30: "),
        "{}",
        proposal.text()
    );
}

#[test]
fn a_form_that_makes_no_sense_gives_a_message_and_no_search() {
    let (folders, env) = machine("session-invalid");
    let mut session = started(env, folders);
    session.form.build.damage = "fire".to_string();
    session.form.mode = "fast".to_string();
    session.search();
    assert!(session.searching().is_none());
    assert_eq!(
        session.message.as_deref(),
        Some("unknown mode fast; known: damage, skills, tank")
    );
    // The next good search clears the message.
    session.form.mode = "tank".to_string();
    session.search();
    finish(&mut session);
    assert_eq!(session.message, None);
}

#[test]
fn rows_can_be_ruled_out_and_locked_for_the_next_search() {
    let (folders, env) = machine("session-rows");
    let mut session = started(env, folders);
    session.form.resistances = "fire".to_string();
    session.form.build.damage = "fire".to_string();
    session.search();
    finish(&mut session);
    assert_eq!(head(&session), "swap Fire Helm (instead of Old Helm)");

    // Rule out the proposed helm: the next best one comes.
    let (name, key) = session.proposal.as_ref().unwrap().main.rows[0]
        .proposed
        .clone()
        .expect("an item for the head");
    assert_eq!(name, "Fire Helm");
    session.rule_out(&name, &key);
    session.rule_out(&name, &key);
    assert_eq!(session.form.ruled_out.len(), 1);
    session.search();
    finish(&mut session);
    assert_eq!(head(&session), "swap Warm Helm (instead of Old Helm)");

    // Lock the slot: the worn helm stays.
    session.toggle_lock(Slot::Head);
    assert_eq!(session.form.lock, "head");
    assert_eq!(session.locked(), vec![Slot::Head]);
    session.search();
    finish(&mut session);
    assert_eq!(head(&session), "keep (locked) Old Helm");

    // Free the slot and take the helm off the list: back to the start.
    session.toggle_lock(Slot::Head);
    assert_eq!(session.form.lock, "");
    session.restore(0);
    session.restore(0);
    assert!(session.form.ruled_out.is_empty());
    session.search();
    finish(&mut session);
    assert_eq!(head(&session), "swap Fire Helm (instead of Old Helm)");
}

#[test]
fn each_character_keeps_its_own_form_across_sessions() {
    let (folders, env) = machine("session-remember");
    {
        let mut session = started(env.clone(), folders.clone());
        session.form.resistances = "fire".to_string();
        session.form.build.damage = "fire".to_string();
        session.form.replace_components = true;
        session.search();
        finish(&mut session);
        let (name, key) = session.proposal.as_ref().unwrap().main.rows[0]
            .proposed
            .clone()
            .unwrap();
        session.rule_out(&name, &key);
        // The other character starts with the defaults and gets its own.
        session.select(1);
        settle(&mut session);
        assert_eq!(session.character(), Some("Second Hero"));
        assert_eq!(session.form, fresh(&session));
        assert!(session.proposal.is_none());
        session.form.mode = "tank".to_string();
        // A change is in the file as soon as the front end ticks again.
        session.form.build.survive = "leech".to_string();
        session.poll();
        let stored = Settings::load(&env.characters_file().unwrap()).unwrap();
        assert_eq!(stored.form("Second Hero").build.survive, "leech");
    }
    let file = env.characters_file().unwrap();
    let stored = Settings::load(&file).unwrap();
    assert_eq!(stored.characters.len(), 2);

    let mut session = started(env, folders);
    assert_eq!(session.character(), Some("Hero"));
    assert_eq!(session.form.resistances, "fire");
    assert!(session.form.replace_components);
    assert_eq!(session.form.ruled_out.len(), 1);
    assert_eq!(session.form.ruled_out[0].name, "Fire Helm");
    session.select(1);
    settle(&mut session);
    assert_eq!(session.form.mode, "tank");
    assert!(session.form.ruled_out.is_empty());
    // A ruled-out item stays ruled out in the next session.
    session.select(0);
    settle(&mut session);
    session.search();
    finish(&mut session);
    assert_eq!(head(&session), "swap Warm Helm (instead of Old Helm)");
}

#[test]
fn a_changed_savegame_is_noted_and_starts_no_search() {
    let (folders, env) = machine("session-saves");
    let save_dir = folders.save_dir.clone().unwrap();
    let mut session = started(env, folders);
    // Nothing to compare with before the first search.
    assert!(!session.check_saves());
    session.form.resistances = "fire".to_string();
    session.form.build.damage = "fire".to_string();
    session.search();
    finish(&mut session);
    assert!(!session.check_saves());
    assert!(!session.saves_changed);

    // The game writes a savegame.
    let later = SystemTime::now() + Duration::from_secs(60);
    let file: PathBuf = grimdawnresistor::paths::GamePaths {
        game_dir: PathBuf::new(),
        save_dir: save_dir.clone(),
    }
    .character_files()
    .remove(0);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(later)
        .unwrap();
    assert!(session.check_saves());
    assert!(session.saves_changed);
    // It is news only once, and no search starts by itself.
    assert!(!session.check_saves());
    assert!(session.searching().is_none());
    // The next search reads the new saves.
    session.search();
    finish(&mut session);
    assert!(!session.saves_changed);
    assert!(!session.check_saves());
}

#[test]
fn folders_that_are_wrong_give_a_message_and_right_ones_are_kept() {
    let (folders, env) = machine("session-folders");
    let wrong = PathSettings {
        game_dir: Some(PathBuf::from("/nowhere/at/all")),
        save_dir: folders.save_dir.clone(),
    };
    let mut session = started(env.clone(), wrong);
    assert!(session.characters.is_empty());
    assert_eq!(
        session.message.as_deref(),
        Some("/nowhere/at/all is not a Grim Dawn installation (no database/database.arz)")
    );
    session.search();
    assert_eq!(session.message.as_deref(), Some("no character to equip"));

    session.game_dir = folders.game_dir.clone().unwrap().display().to_string();
    session.apply_folders();
    assert_eq!(session.message, None);
    assert_eq!(session.characters.len(), 2);
    drop(session);
    // The next start finds them in the configuration file.
    let stored = PathSettings::load(&env.config_file().unwrap()).unwrap();
    assert_eq!(stored, folders);
    let session = started(env, PathSettings::default());
    assert_eq!(session.characters.len(), 2);
    assert_eq!(session.game_dir, folders.game_dir.unwrap().display().to_string());
}

#[test]
fn a_settings_file_that_cannot_be_read_is_left_as_it_is() {
    let (folders, env) = machine("session-broken");
    let file = env.characters_file().unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let broken = "[characters.Hero]\nfrom_a_newer_version = 1\n";
    std::fs::write(&file, broken).unwrap();
    {
        let mut session = started(env.clone(), folders);
        let message = session.message.clone().expect("a message");
        assert!(message.contains("characters.toml"), "{message}");
        // The session works, with the defaults.
        assert_eq!(session.characters.len(), 2);
        session.form.build.damage = "fire".to_string();
        session.search();
        finish(&mut session);
        assert!(session.proposal.is_some());
        session.select(1);
        settle(&mut session);
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), broken);
}

#[test]
fn an_option_of_an_earlier_version_is_passed_over() {
    let (_, env) = machine("session-retired");
    let file = env.characters_file().unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        "[characters.Hero]\nmode = \"damage\"\ndamage = \"fire\"\nprofile = \"fire.toml\"\nweapons = \"\"\n\
         second_set = \"tank\"\nsecond_weapons = \"shield\"\nlock = \"relic\"\n\
         [characters.Hero.build]\ndamage = \"vitality\"\nplanned = true\n",
    )
    .unwrap();
    let stored = Settings::load(&file).unwrap();
    assert_eq!(stored.form("Hero").lock, "relic");
    assert_eq!(stored.form("Hero").build.damage, "vitality");
}

#[test]
fn a_build_that_was_planned_is_not_read_until_the_player_asks_for_it() {
    let (folders, env) = machine("session-read");
    let file = env.characters_file().unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    // What 0.5.0 kept for a character with a plan.
    std::fs::write(
        &file,
        "[characters.Hero.build]\ndamage = \"fire\"\nsecond_weapons = \"shield\"\nplanned = true\n",
    )
    .unwrap();
    let mut session = started(env, folders);
    assert_eq!(session.message, None);
    // Only the stance, which 0.5.0 did not know, is read once.
    assert_eq!(
        session.form.build.read.keys().collect::<Vec<_>>(),
        ["main_attack", "stance"]
    );
    assert!(session.form.build.stance_known && session.form.build.main_attack_known);
    assert!(!session.form.build.described);
    assert_eq!(session.form.build.second_weapons, "shield");
    // "Read from character" overwrites what the savegame shows.
    session.read_build();
    settle(&mut session);
    assert_eq!(session.message, None);
    assert!(session.form.build.described);
    assert_eq!(session.form.build.second_weapons, "");
    assert_eq!(
        session
            .form
            .build
            .reason(grimdawnresistor::form::FieldId::BuildSecondWeapons),
        Some("the other weapon set holds nothing")
    );
    // What it does not show stays.
    assert_eq!(session.form.build.damage, "fire");
    // A field the player changes is no longer one that was read.
    session.form.build.second_weapons = "dual".to_string();
    session.poll();
    assert!(!session.form.build.read.contains_key("second_weapons"));
    // The other character is seen for the first time.
    session.select(1);
    settle(&mut session);
    assert!(session.form.build.described);
}

/// Makes the savegames look written `seconds` from now.
fn touch_saves(save_dir: &std::path::Path, seconds: u64) {
    let file: PathBuf = grimdawnresistor::paths::GamePaths {
        game_dir: PathBuf::new(),
        save_dir: save_dir.to_path_buf(),
    }
    .character_files()
    .remove(0);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(SystemTime::now() + Duration::from_secs(seconds))
        .unwrap();
}

#[test]
fn auto_mode_searches_when_the_saves_change_and_beeps_at_a_new_outfit() {
    let (folders, env) = machine("session-auto");
    let save_dir = folders.save_dir.clone().unwrap();
    let mut session = started(env, folders);
    session.form.resistances = "fire".to_string();
    session.form.build.damage = "fire".to_string();
    session.form.auto = true;
    // Nothing changed yet: nothing starts.
    assert!(!session.check_saves());
    assert!(session.searching().is_none());

    // New loot before any search: auto mode looks at it at once.
    touch_saves(&save_dir, 60);
    assert!(session.check_saves());
    assert!(session.searching().is_some());
    finish(&mut session);
    assert_eq!(head(&session), "swap Fire Helm (instead of Old Helm)");
    assert!(session.take_beep());
    assert!(!session.take_beep());
    assert!(!session.saves_changed);

    // The saves change again and the proposal stays the same: no beep.
    touch_saves(&save_dir, 120);
    assert!(session.check_saves());
    finish(&mut session);
    assert!(!session.take_beep());

    // A search asked for by hand never beeps.
    session.rule_out(
        "Fire Helm",
        &session.proposal.clone().unwrap().main.rows[0]
            .proposed
            .clone()
            .unwrap()
            .1,
    );
    session.search();
    finish(&mut session);
    assert_eq!(head(&session), "swap Warm Helm (instead of Old Helm)");
    assert!(!session.take_beep());

    // Auto mode off: a change is noted and nothing starts.
    session.form.auto = false;
    touch_saves(&save_dir, 180);
    assert!(session.check_saves());
    assert!(session.saves_changed);
    assert!(session.searching().is_none());

    // A form that makes no sense is tried once, not again and again.
    session.form.auto = true;
    session.form.mode = "fast".to_string();
    assert!(!session.check_saves());
    assert!(session.message.is_some());
    session.message = None;
    assert!(!session.check_saves());
    assert_eq!(session.message, None);
}

#[test]
fn the_main_page_lists_the_character_the_build_and_the_folders_and_an_entry_its_own_options() {
    use grimdawnresistor::session::Entry;
    let (folders, env) = machine("session-entries");
    let mut session = started(env, folders);
    // The main page: the character, the description of its build, the folders.
    assert!(session.start_screen);
    let entries = session.entries();
    assert_eq!(entries[0], Entry::Character);
    assert_eq!(entries[1], Entry::ReadBuild);
    assert_eq!(entries.len(), 2 + WIZARD_FIELDS.len() + 2);
    assert_eq!(entries[entries.len() - 2..], [Entry::GameDir, Entry::SaveDir]);
    // The gear search: what steers its run, and nothing of the character.
    session.open(false);
    let entries = session.entries();
    assert_eq!(entries.len(), grimdawnresistor::form::FIELDS.len());
    assert!(entries.iter().all(|entry| matches!(entry, Entry::Field(_))));
    // The other entries ask for nothing, or for their own filters.
    session.open(true);
    assert!(session.entries().is_empty());
    session.open_quests();
    settle(&mut session);
    assert_eq!(
        session.entries().len(),
        grimdawnresistor::form::QUEST_FIELDS.len()
    );
    session.open(false);
    session.form.build.damage = "fire".to_string();
    session.search();
    finish(&mut session);
    let (name, key) = session.proposal.as_ref().unwrap().main.rows[0]
        .proposed
        .clone()
        .unwrap();
    session.rule_out(&name, &key);
    let entries = session.entries();
    assert_eq!(entries[entries.len() - 1], Entry::RuledOut(0));
}

#[test]
fn auto_mode_beeps_at_a_better_item_and_not_at_useless_loot() {
    use common::{item, write_shared_stash};
    let (folders, env) = machine("session-loot");
    let save_dir = folders.save_dir.clone().unwrap();
    let helm = |id: &str| item(&format!("records/items/{id}.dbr"));
    let mut session = started(env, folders);
    session.form.resistances = "fire".to_string();
    session.form.build.damage = "fire".to_string();
    session.form.auto = true;
    touch_saves(&save_dir, 60);
    assert!(session.check_saves());
    finish(&mut session);
    assert!(session.take_beep());
    let before = session.proposal.clone().unwrap();

    // Loot that changes nothing: the report counts one item more, the
    // outfit is the same, and nothing beeps.
    write_shared_stash(
        &save_dir,
        &[vec![
            helm("firehelm"),
            helm("warmhelm").at(3, 0),
            helm("oldhelm").at(6, 0),
        ]],
    );
    touch_saves(&save_dir, 120);
    assert!(session.check_saves());
    finish(&mut session);
    let after = session.proposal.clone().unwrap();
    assert_ne!(before.main.header, after.main.header);
    assert_eq!(head(&session), "swap Fire Helm (instead of Old Helm)");
    assert!(!session.take_beep());

    // Loot that is better: a new outfit, and a beep.
    write_shared_stash(
        &save_dir,
        &[vec![
            helm("firehelm"),
            helm("warmhelm").at(3, 0),
            helm("greathelm").at(6, 0),
        ]],
    );
    touch_saves(&save_dir, 180);
    assert!(session.check_saves());
    finish(&mut session);
    assert_eq!(head(&session), "swap Great Helm (instead of Old Helm)");
    assert!(session.take_beep());

    // The better item is gone again: another outfit, proven and worse. No beep.
    write_shared_stash(&save_dir, &[vec![helm("firehelm"), helm("warmhelm").at(3, 0)]]);
    touch_saves(&save_dir, 240);
    assert!(session.check_saves());
    finish(&mut session);
    assert_eq!(head(&session), "swap Fire Helm (instead of Old Helm)");
    assert!(!session.take_beep());

    // It comes back: better than the proven best of now, and a beep.
    write_shared_stash(
        &save_dir,
        &[vec![
            helm("firehelm"),
            helm("warmhelm").at(3, 0),
            helm("greathelm").at(6, 0),
        ]],
    );
    touch_saves(&save_dir, 300);
    assert!(session.check_saves());
    finish(&mut session);
    assert!(session.take_beep());
}

/// A proposal without proof that puts `component` into the head, with the
/// scores `scores`.
fn unproven(component: &str, scores: [f32; 6]) -> grimdawnresistor::report::Proposal {
    use grimdawnresistor::report::{Part, Proposal};
    Proposal {
        main: Part {
            header: String::new(),
            rows: Vec::new(),
            details: String::new(),
            changes: 1,
            components: vec![(Slot::Head, component.to_string())],
            tasks: Vec::new(),
        },
        second: None,
        proven: false,
        stopped: false,
        scores: vec![scores],
    }
}

#[test]
fn auto_mode_does_not_beep_at_another_outfit_that_is_no_better() {
    let (folders, env) = machine("session-no-better");
    let mut session = started(env, folders);
    // The first proposal of auto mode asks for a change: a beep.
    session.show(unproven("Amber", [5.0, 380.0, 100.0, 0.0, 0.0, 0.0]), true);
    assert!(session.take_beep());
    // Another outfit of the same worth: no beep.
    session.show(unproven("Quartz", [5.0, 380.0, 100.0, 0.0, 0.0, 0.0]), true);
    assert!(!session.take_beep());
    // A worse one, and then one as good as the best before: no beep.
    session.show(unproven("Flint", [5.0, 380.0, 90.0, 0.0, 0.0, 0.0]), true);
    assert!(!session.take_beep());
    session.show(unproven("Amber", [5.0, 380.0, 100.0, 0.0, 0.0, 0.0]), true);
    assert!(!session.take_beep());
    // More damage with the same resistances: a beep.
    session.show(unproven("Ruby", [5.0, 380.0, 101.0, 0.0, 0.0, 0.0]), true);
    assert!(session.take_beep());
    // A search by hand never beeps, and auto mode has to beat what it showed.
    session.show(unproven("Opal", [6.0, 300.0, 50.0, 0.0, 0.0, 0.0]), false);
    assert!(!session.take_beep());
    session.show(unproven("Ruby", [5.0, 380.0, 101.0, 0.0, 0.0, 0.0]), true);
    assert!(!session.take_beep());
    // Another character starts anew, also with the same form.
    session.select(1);
    settle(&mut session);
    session.show(unproven("Flint", [5.0, 380.0, 90.0, 0.0, 0.0, 0.0]), true);
    assert!(session.take_beep());
}

#[test]
fn the_duplicates_are_listed_at_once_and_ask_for_no_character() {
    let (folders, env) = machine("session-duplicates");
    let mut session = started(env, folders);
    session.open_duplicates();
    settle(&mut session);
    assert!(session.duplicates && !session.start_screen);
    assert!(session.entries().is_empty());
    let text: Vec<String> = session
        .shown()
        .into_iter()
        .flat_map(|guide| &guide.lines)
        .map(|line| line.text.clone())
        .collect();
    assert!(text[0].starts_with("Duplicates of blue items: "), "{text:?}");
    // The other entries of the start screen show their own again.
    session.open_shrines();
    settle(&mut session);
    assert!(session.shrines && !session.duplicates);
    session.open(false);
    assert!(!session.shrines && !session.duplicates);
}

#[test]
fn the_shrines_of_the_chosen_character_are_listed_at_once() {
    let (folders, env) = machine("session-shrines");
    let mut session = started(env, folders);
    session.open_shrines();
    settle(&mut session);
    assert!(session.shrines && !session.start_screen);
    // Nothing is asked for: the character is chosen on the main page.
    assert!(session.entries().is_empty());
    let lines = |session: &Session| -> Vec<String> {
        session
            .shown()
            .into_iter()
            .flat_map(|guide| &guide.lines)
            .map(|line| line.text.clone())
            .collect()
    };
    let text = lines(&session).join("\n");
    assert!(text.starts_with("Shrines of Hero"), "{text}");
    assert!(text.contains("Normal: 2 of 4 restored"), "{text}");
    // Another character: its own list, without a key.
    session.select(1);
    settle(&mut session);
    let text = lines(&session).join("\n");
    assert!(text.contains("Normal: 0 of 4 restored"), "{text}");
    // The list is not the wizard's plan: that one is still empty.
    session.open(true);
    assert!(!session.shrines && session.shown().is_none());
}

#[test]
fn the_wizard_plans_for_the_chosen_character_or_a_new_one() {
    let (folders, env) = machine("session-wizard");
    let mut session = started(env, folders);
    // A session starts on the start screen and leaves it for a mode.
    assert!(session.start_screen);
    session.open(true);
    assert!(session.wizard && !session.start_screen);
    session.open(false);
    assert!(!session.wizard);
    // The questions of the wizard describe the build on the main page.
    session.start_screen = true;
    let labels: Vec<&str> = session
        .entries()
        .into_iter()
        .filter_map(|entry| match entry {
            grimdawnresistor::session::Entry::Field(field) => Some(field.label),
            _ => None,
        })
        .collect();
    assert_eq!(labels.len(), 16);
    assert_eq!(labels[0], "Masteries");
    session.open(true);
    assert!(session.guide.is_none());
    assert!(!session.plan_changed());

    // The skills to keep are offered by name.
    let keep = WIZARD_FIELDS
        .iter()
        .find(|field| field.label == "Skills to keep")
        .unwrap();
    assert_eq!(session.choices(keep), ["Swing", "Thick Skin"]);

    // A changed answer wants a new plan.
    session.plan();
    settle(&mut session);
    assert!(!session.plan_changed());
    session.form.build.damage = "fire".to_string();
    assert!(session.plan_changed());

    // The chosen character: its level.
    session.plan();
    settle(&mut session);
    assert_eq!(session.message, None);
    let text = session.guide.as_ref().expect("a plan").text();
    assert!(text.starts_with("Build plan for Hero, level 30\n"), "{text}");
    assert!(text.contains("\nLevel 31: "), "{text}");
    assert!(!text.contains("\nLevel 2: "), "{text}");
    assert!(session.form.build.planned);

    // An answer that is none is said, and the plan stays.
    session.form.build.source = "luck".to_string();
    session.plan();
    settle(&mut session);
    assert_eq!(
        session.message.as_deref(),
        Some("main damage source: unknown answer luck; known: melee, ranged, spells, pets")
    );
    assert!(session.guide.is_some());
}

#[test]
fn the_tasks_of_a_proposal_are_its_rows_to_move_and_its_lines_to_do() {
    use grimdawnresistor::report::{Part, Proposal, Row};
    let row = |slot: Slot, action: &str, item: &str, place: &str, task: bool| Row {
        slot,
        action: action.to_string(),
        item: item.to_string(),
        place: place.to_string(),
        proposed: None,
        named: None,
        replaced: None,
        task,
    };
    let part = |rows: Vec<Row>, details: &str, tasks: Vec<usize>| Part {
        header: "Hero, level 30".to_string(),
        rows,
        details: details.to_string(),
        changes: 2,
        components: Vec::new(),
        tasks,
    };
    let proposal = Proposal {
        main: part(
            vec![
                row(
                    Slot::Head,
                    "swap",
                    "Fire Helm (instead of Old Helm)",
                    "shared stash tab 1",
                    true,
                ),
                row(Slot::Chest, "keep", "Old Coat", "", false),
            ],
            "\nComponents to insert:\n  head  Soul Shard  material storage\n\nDamage score: 1 before, 2 after\n",
            vec![2],
        ),
        second: Some(part(
            vec![row(Slot::Feet, "craft", "Adept Boots", "", true)],
            "",
            Vec::new(),
        )),
        proven: true,
        stopped: false,
        scores: Vec::new(),
    };
    assert_eq!(
        proposal.tasks(),
        "head: swap Fire Helm (instead of Old Helm) (shared stash tab 1)\n\
         head  Soul Shard  material storage\n\
         Weapon set 2:\n\
         feet: craft Adept Boots\n"
    );
}

#[test]
fn the_item_database_takes_the_level_of_the_character_and_remembers_per_character() {
    let (folders, env) = machine("session-items");
    let mut session = started(env.clone(), folders.clone());
    session.open_items();
    settle(&mut session);
    assert!(session.items && !session.wizard && !session.start_screen);
    let names = |session: &mut Session| -> Vec<String> {
        session.found().iter().map(|entry| entry.name.clone()).collect()
    };
    // The hero is level 30; 0 lets every level in, and so does a level in the words.
    assert_eq!(session.level(), Some(30));
    assert_eq!(names(&mut session), ["Ember Band"]);
    session.form.shop.level = "0".to_string();
    assert_eq!(names(&mut session), ["Ember Band", "Storm Band"]);
    session.form.shop.level.clear();
    session.form.shop.query = "level<=60".to_string();
    assert_eq!(names(&mut session), ["Ember Band", "Storm Band"]);
    session.form.shop.features = "lightning-resistance".to_string();
    assert_eq!(names(&mut session), ["Storm Band"]);
    session.form.shop.features.clear();
    session.form.shop.owned = true;
    assert!(names(&mut session).is_empty());
    // No copy buttons here.
    assert_eq!(session.copy_text(true), None);

    // "Build around" offers every item, until one is remembered.
    let around = WIZARD_FIELDS
        .iter()
        .find(|field| field.label == "Build around")
        .unwrap();
    let plain = |session: &Session| -> Vec<String> {
        session
            .choices(around)
            .iter()
            .map(|name| name.trim_start_matches("* ").to_string())
            .collect()
    };
    assert_eq!(plain(&session), ["Ember Band", "Storm Band"]);
    session.card = Some("Storm Band".to_string());
    assert_eq!(session.open_card().map(|entry| entry.level), Some(60));
    session.toggle_remembered("Storm Band");
    assert!(session.is_remembered("storm band"));
    assert_eq!(plain(&session), ["Storm Band"]);
    // What is ticked stays in the menu, so that it can be unticked.
    session.form.build.around = "Ember Band".to_string();
    assert_eq!(plain(&session), ["Ember Band", "Storm Band"]);
    session.form.build.around.clear();

    // The other character has remembered nothing; the hero's list is kept
    // for the next start.
    session.select(1);
    settle(&mut session);
    assert!(session.form.shop.remembered.is_empty());
    assert_eq!(plain(&session), ["Ember Band", "Storm Band"]);
    let again = started(env, folders);
    assert_eq!(again.form.shop.remembered, ["Storm Band"]);
    let mut again = again;
    again.toggle_remembered("Storm Band");
    assert!(again.form.shop.remembered.is_empty());

    // Without a game the database says so, and keeps saying it.
    let (_, env) = machine("session-items-nowhere");
    let mut lost = started(env, PathSettings::default());
    lost.open_items();
    settle(&mut lost);
    assert!(lost.found().is_empty());
    assert!(lost.message.is_some(), "no message without a game");
}

#[test]
fn a_page_opens_at_once_and_what_it_waits_for_is_dropped_on_leaving() {
    let (folders, env) = machine("session-waiting");
    let mut session = started(env, folders);
    // The page is there before its content, and says what it waits for.
    session.open_locked();
    assert!(session.locked && !session.start_screen);
    assert_eq!(
        session.loading().map(|(what, _)| what),
        Some("Reading the locked places")
    );
    assert!(session.shown().is_none());
    // Going back drops the work: a late result changes nothing.
    session.leave();
    assert!(session.start_screen && session.loading().is_none());
    std::thread::sleep(Duration::from_millis(300));
    session.poll();
    assert!(session.shown().is_none() && session.message.is_none());
    // Opened again, it starts anew and gets its content.
    session.open_locked();
    settle(&mut session);
    assert!(session.shown().is_some());
    // The plan of the wizard and the item database wait the same way.
    session.open(true);
    session.plan();
    assert_eq!(session.loading().map(|(what, _)| what), Some("Making the plan"));
    settle(&mut session);
    assert!(session.guide.is_some(), "{:?}", session.message);
    session.leave();
    session.open_items();
    assert_eq!(
        session.loading().map(|(what, _)| what),
        Some("Reading the item database")
    );
    settle(&mut session);
    assert!(!session.found().is_empty());
}

#[test]
fn the_build_of_a_character_is_read_in_the_background() {
    let (folders, env) = machine("session-reading");
    let mut session = grimdawnresistor::session::Session::start(env, folders);
    // The main page is there at once and says what it waits for.
    assert_eq!(
        session.loading().map(|(what, _)| what),
        Some("Reading the build from the character")
    );
    assert!(!session.form.build.described);
    // A field the player changes meanwhile stays the player's.
    session.form.build.weapons = "ranged-two-hand".to_string();
    settle(&mut session);
    assert_eq!(session.message, None);
    assert!(session.form.build.described);
    assert_eq!(session.form.build.weapons, "ranged-two-hand");
    assert!(!session.form.build.read.contains_key("weapons"));
    assert!(!session.form.build.read.is_empty());
    // What is read of one character does not land in the form of another.
    session.read_build();
    session.select(1);
    let other = session.form.build.clone();
    std::thread::sleep(Duration::from_millis(300));
    session.poll();
    settle(&mut session);
    assert_eq!(session.character(), Some("Second Hero"));
    assert_eq!(session.form.build.masteries, other.masteries);
}
