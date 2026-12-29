mod common;

use common::{character, game, item, num, shared_stash_bytes, text};
use grimdawnresistor::character::Character;
use grimdawnresistor::copies::{find, report, run};
use grimdawnresistor::game::GameData;
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::stash::SharedStash;

/// Blue boots four times, a blue ring twice with the same roll, a blue
/// helm once and green boots twice.
fn setup(name: &str) -> (GamePaths, GameData, Vec<Character>, SharedStash) {
    let mut g = game(name);
    let epic = ("itemClassification", text("Epic"));
    let stats = [("characterLife", num(100.0)), ("defensiveFire", num(20.0))];
    let boots = g.gear(
        "blueboots",
        "ArmorProtective_Feet",
        "Blue Boots",
        &[epic.clone(), stats[0].clone(), stats[1].clone()],
    );
    let ring = g.gear(
        "bluering",
        "ArmorJewelry_Ring",
        "Blue Ring",
        &[epic.clone(), stats[0].clone()],
    );
    let helm = g.gear(
        "bluehelm",
        "ArmorProtective_Head",
        "Blue Helm",
        &[epic, stats[0].clone()],
    );
    let green = g.gear(
        "greenboots",
        "ArmorProtective_Feet",
        "Green Boots",
        &[("itemClassification", text("Rare")), stats[0].clone()],
    );
    let mark = g.attachment("mark", "ItemRelic", "Mark", &[("characterLife", num(10.0))]);
    g.write();

    let mut hero = character("Hero");
    // Life 83 and fire 19: the worst roll, but worn.
    hero.gear[4] = item(&boots).seed(79);
    // Life 101 and fire 18, with a component in it.
    hero.stash = vec![vec![item(&boots).seed(81).component(&mark), item(&helm)]];
    hero.bags = vec![vec![item(&green), item(&green).at(2, 0), item(&ring).at(4, 0)]];
    let mut mule = character("Mule");
    // Life 119 and fire 18: the most life of all.
    mule.bags = vec![vec![item(&boots).seed(83), item(&ring).at(2, 0)]];
    let files = [hero.write(&g.save_dir()), mule.write(&g.save_dir())];
    // Life 115 and fire 24: the best roll.
    let shared = shared_stash_bytes(&[vec![], vec![item(&boots).seed(78)]], 6);
    std::fs::write(g.save_dir().join("transfer.gst"), &shared).unwrap();

    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };
    let data = GameData::open(&paths).unwrap();
    let characters = files.iter().map(|file| Character::open(file).unwrap()).collect();
    let stash = SharedStash::parse(&shared, "transfer.gst").unwrap();
    (paths, data, characters, stash)
}

#[test]
fn blue_items_that_are_there_more_than_once_are_listed_with_every_copy() {
    let (_, data, characters, stash) = setup("copies-found");
    let list = find(&data, &characters, Some(&stash), true).unwrap();
    // The helm is there once and the green boots are not blue.
    let names: Vec<(&str, usize)> = list.iter().map(|g| (g.name.as_str(), g.copies.len())).collect();
    assert_eq!(names, vec![("Blue Boots", 4), ("Blue Ring", 2)]);
}

#[test]
fn the_copies_are_ranked_by_their_rolls_and_a_copy_that_is_nowhere_better_is_marked() {
    let (_, data, characters, stash) = setup("copies-rolls");
    let list = find(&data, &characters, Some(&stash), true).unwrap();
    let boots: Vec<(&str, Option<usize>)> = list[0]
        .copies
        .iter()
        .map(|c| (c.place.as_str(), c.beaten_by))
        .collect();
    assert_eq!(
        boots,
        vec![
            ("shared stash, tab 2", None),
            // Less fire than the first, but more life: not marked.
            ("Mule, bag 1", None),
            ("Hero, own stash tab 1", Some(1)),
            ("worn by Hero", Some(1)),
        ]
    );
    assert_eq!(list[0].copies[2].holds, vec!["Mark".to_string()]);
    // Two copies with the same roll: the second is no better than the first.
    let ring: Vec<Option<usize>> = list[1].copies.iter().map(|c| c.beaten_by).collect();
    assert_eq!(ring, vec![None, Some(1)]);

    let text = report(&list, true);
    assert!(text.contains("Blue Boots: 4 copies"), "{text}");
    assert!(text.contains("  1.  94 %  shared stash, tab 2\n"), "{text}");
    assert!(
        text.contains("  3.  39 %  Hero, own stash tab 1; holds Mark; no better in any stat than copy 1\n"),
        "{text}"
    );
    // The values of the copies, in the order of the list.
    assert!(text.contains("character life: 115 / 119 / 101 / 83\n"), "{text}");
    assert!(text.contains("defensive fire: 24 / 18 / 18 / 19\n"), "{text}");
}

#[test]
fn without_rolls_worn_copies_come_first_then_those_that_hold_something_then_the_shared_stash() {
    let (_, data, characters, stash) = setup("copies-plain");
    let list = find(&data, &characters, Some(&stash), false).unwrap();
    let boots: Vec<&str> = list[0].copies.iter().map(|c| c.place.as_str()).collect();
    assert_eq!(
        boots,
        vec![
            "worn by Hero",
            "Hero, own stash tab 1",
            "shared stash, tab 2",
            "Mule, bag 1"
        ]
    );
    assert!(list[0].copies.iter().all(|c| c.beaten_by.is_none()));
    let text = report(&list, false);
    assert!(text.contains("The rolls are not compared"), "{text}");
    assert!(text.contains("  1. worn by Hero\n"), "{text}");
    assert!(!text.contains('%'), "{text}");
}

#[test]
fn the_list_is_read_from_the_savegames() {
    let (paths, ..) = setup("copies-run");
    let text = run(&paths).unwrap();
    assert!(
        text.starts_with("Duplicates of blue items: 2 with more than one copy\n"),
        "{text}"
    );
    assert!(text.contains("Blue Ring: 2 copies"), "{text}");
    // The rolls decide the order.
    assert!(text.contains("  1.  94 %  shared stash, tab 2\n"), "{text}");
}
