mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use common::{character, game, int, item, num};
use grimdawnresistor::damage::{DamageGoal, DamageType, Weights};
use grimdawnresistor::item::Slot;
use grimdawnresistor::optimize::Mode;
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::report::{self, Options};
use grimdawnresistor::resist::{Difficulty, ResistGoal, Resistance};

fn options(character: &str) -> Options {
    Options {
        character: character.to_string(),
        mode: Mode::ResistFirst,
        resist: ResistGoal {
            resistances: vec![Resistance::Fire, Resistance::Cold],
            difficulty: Difficulty::Normal,
            overcap: 0.0,
            base: BTreeMap::new(),
        },
        damage: DamageGoal {
            types: vec![DamageType::Fire],
            weights: Weights::default(),
        },
        weapons: None,
        locked: Vec::new(),
        replace_components: false,
        time_limit: Duration::from_secs(10),
    }
}

/// A hero with a weak helm and good boots, a better helm in the shared
/// stash, a ring in the bag of a mule and a loose component.
fn installation(name: &str) -> GamePaths {
    let mut g = game(name);
    let old_helm = g.gear(
        "oldhelm",
        "ArmorProtective_Head",
        "Old Helm",
        &[("defensiveFire", num(5.0))],
    );
    let fire_helm = g.gear(
        "firehelm",
        "ArmorProtective_Head",
        "Fire Helm",
        &[("defensiveFire", num(40.0))],
    );
    let boots = g.gear(
        "boots",
        "ArmorProtective_Feet",
        "Good Boots",
        &[("defensiveCold", num(30.0))],
    );
    let ring = g.gear(
        "ring",
        "ArmorJewelry_Ring",
        "Hot Ring",
        &[("defensiveFire", num(10.0)), ("offensiveFireModifier", num(25.0))],
    );
    let ember = g.attachment(
        "ember",
        "ItemRelic",
        "Ember",
        &[
            ("completedRelicLevel", int(1)),
            ("feet", int(1)),
            ("defensiveFire", num(8.0)),
        ],
    );
    g.write();

    let mut hero = character("Hero");
    hero.level = 30;
    hero.gear[0] = item(&old_helm);
    hero.gear[4] = item(&boots);
    hero.write(&g.save_dir());
    let mut mule = character("Mule");
    let mut stored = item(&ring);
    stored.x = 2;
    stored.y = 3;
    mule.bags[0].push(stored);
    mule.write(&g.save_dir());
    let mut hardcore = character("Daredevil");
    hardcore.hardcore = true;
    hardcore.bags[0].push(item(&fire_helm));
    hardcore.write(&g.save_dir());
    common::write_shared_stash(&g.save_dir(), &[vec![], vec![item(&fire_helm), item(&ember)]]);

    GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    }
}

#[test]
fn the_report_says_what_to_move_from_where_and_what_it_brings() {
    let paths = installation("report-swap");
    let text = report::run(&paths, &options("hero")).unwrap();
    println!("{text}");
    let line = |start: &str| {
        text.lines()
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no line starting with {start}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert!(text.starts_with("Hero, level 30: resistances first, damage second; difficulty normal\n"));
    assert_eq!(
        line("head"),
        "head swap Fire Helm (instead of Old Helm) shared stash tab 2, column 1 row 1"
    );
    assert_eq!(line("feet"), "feet keep Good Boots");
    assert_eq!(line("ring1"), "ring1 swap Hot Ring Mule, bag 1, column 3 row 4");
    assert_eq!(line("amulet"), "amulet - empty");
    assert_eq!(line("  feet"), "feet Ember shared stash tab 2, column 1 row 1");
    assert_eq!(line("fire"), "fire 5 58 80");
    assert_eq!(line("cold"), "cold 30 30 80");
    assert_eq!(
        line("Resistance points"),
        "Resistance points missing to cap: 125 before, 72 after"
    );
    assert_eq!(line("Damage score"), "Damage score: 0 before, 25 after");
    assert!(text.contains("No better set exists among these items."));
    // The hardcore character's helm is out of reach: only one Fire Helm exists.
    assert!(text.starts_with("Hero") && text.contains("Chosen from 4 items and 1 loose components."));
}

#[test]
fn locked_slots_and_the_mode_show_in_the_report() {
    let paths = installation("report-locked");
    let mut options = options("Hero");
    options.locked = vec![Slot::Head];
    options.mode = Mode::DamageFirst;
    let text = report::run(&paths, &options).unwrap();
    assert!(text.contains("damage first, resistances second"));
    assert!(
        text.lines()
            .any(|l| l.starts_with("head") && l.contains("keep (locked)") && l.contains("Old Helm"))
    );
}

#[test]
fn a_set_that_is_already_the_best_says_so() {
    let paths = installation("report-best");
    let mut options = options("Mule");
    options.resist.resistances = vec![Resistance::Stun];
    options.damage.types = vec![DamageType::Cold];
    let text = report::run(&paths, &options).unwrap();
    assert!(text.contains("Nothing to change: the character already wears the best set."));
}

#[test]
fn an_unknown_character_is_an_error_that_names_the_known_ones() {
    let paths = installation("report-unknown");
    let error = report::run(&paths, &options("Nobody")).unwrap_err().to_string();
    assert!(error.contains("no character named Nobody"));
    assert!(error.contains("Hero") && error.contains("Mule"));
    let mut names = report::character_names(&paths).unwrap();
    names.sort();
    assert_eq!(names, vec!["Daredevil", "Hero", "Mule"]);
}

#[test]
fn every_installed_character_gets_a_report() {
    let (Some(game_dir), Some(save_dir)) = (common::real_game_dir(), common::real_save_dir()) else {
        return;
    };
    let paths = GamePaths { game_dir, save_dir };
    for name in report::character_names(&paths).unwrap() {
        let mut options = options(&name);
        options.resist = ResistGoal::default();
        options.time_limit = Duration::from_secs(5);
        let text = report::run(&paths, &options).unwrap();
        assert!(text.starts_with(&name), "{text}");
        assert!(text.contains("Resistance points missing to cap:"), "{text}");
    }
}
