mod common;

use common::{character, game, int, item, num, shared_stash_bytes, text};
use grimdawnresistor::character::Character;
use grimdawnresistor::game::GameData;
use grimdawnresistor::item::Rarity;
use grimdawnresistor::itemdb::{Entry, Feature, Filter, Sort, card, entries, report, row};
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::stash::SharedStash;

/// A game with a fire ring, a pet ring, a helm, a green helm and a set of
/// two; the hero wears the fire ring and the stash holds both set pieces.
fn setup(name: &str) -> Vec<Entry> {
    let mut g = game(name);
    let epic = ("itemClassification", text("Epic"));
    let legendary = ("itemClassification", text("Legendary"));
    let fire_ring = g.gear(
        "firering",
        "ArmorJewelry_Ring",
        "Ember Band",
        &[
            epic.clone(),
            ("levelRequirement", int(30)),
            ("defensiveFire", num(20.0)),
            ("characterLife", num(100.0)),
        ],
    );
    g.gear(
        "petring",
        "ArmorJewelry_Ring",
        "Pack Band",
        &[
            legendary.clone(),
            ("levelRequirement", int(50)),
            ("offensiveFireModifier", num(40.0)),
        ],
    );
    g.gear(
        "helm",
        "ArmorProtective_Head",
        "Ember Helm",
        &[
            legendary,
            ("levelRequirement", int(75)),
            ("defensiveFire", num(35.0)),
            ("defensiveProtection", num(900.0)),
        ],
    );
    g.gear(
        "green",
        "ArmorProtective_Head",
        "Green Helm",
        &[("itemClassification", text("Rare")), ("defensiveFire", num(50.0))],
    );
    let set = "records/items/lootsets/wolf.dbr";
    let piece = |level: i32| {
        vec![
            epic.clone(),
            ("levelRequirement", int(level)),
            ("itemSetName", text(set)),
            ("defensiveCold", num(10.0)),
        ]
    };
    let head = g.gear("wolf_head", "ArmorProtective_Head", "Wolf Head", &piece(40));
    let feet = g.gear("wolf_feet", "ArmorProtective_Feet", "Wolf Paws", &piece(60));
    g.arz.record(
        set,
        &[
            ("setName", text("tag_wolf")),
            (
                "setMembers",
                common::Field::Text(vec![head.clone(), feet.clone()]),
            ),
            ("characterLife", common::Field::Float(vec![0.0, 500.0])),
        ],
    );
    g.texts.push_str("tag_wolf=Wolf Pack\n");
    g.write();

    let mut hero = character("Hero");
    hero.gear[6] = item(&fire_ring);
    hero.bags = vec![vec![item(&fire_ring)]];
    let file = hero.write(&g.save_dir());
    let shared = shared_stash_bytes(&[vec![item(&head), item(&feet).at(2, 0)]], 6);
    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };
    let data = GameData::open(&paths).unwrap();
    let stash = SharedStash::parse(&shared, "transfer.gst").unwrap();
    entries(&data, &[Character::open(&file).unwrap()], &[stash]).unwrap()
}

fn names(found: &[&Entry]) -> Vec<String> {
    found.iter().map(|entry| entry.name.clone()).collect()
}

#[test]
fn the_database_holds_every_epic_and_legendary_item_and_set_with_what_is_owned() {
    let all = setup("itemdb-all");
    let found = Filter::default().find(&all);
    // By name; the green helm is neither epic nor legendary.
    assert_eq!(
        names(&found),
        [
            "Ember Band",
            "Ember Helm",
            "Pack Band",
            "Wolf Head",
            "Wolf Pack",
            "Wolf Paws"
        ]
    );
    let band = found[0];
    assert_eq!(band.rarity, Rarity::Epic);
    assert_eq!(band.kind_name(), "ring");
    assert_eq!(band.level, 30);
    assert_eq!(band.owned, ["worn by Hero", "Hero, bag 1"]);
    assert_eq!(band.set, None);
    // A set: its pieces, the whole bonus on top of them, the highest level.
    let pack = found[4];
    assert!(pack.is_set());
    assert_eq!(pack.kind_name(), "set");
    assert_eq!(pack.level, 60);
    // In the order of their records.
    assert_eq!(pack.pieces, ["Wolf Paws", "Wolf Head"]);
    assert_eq!(pack.stats.get("defensiveCold"), 20.0);
    assert_eq!(pack.stats.get("characterLife"), 500.0);
    // Owned when every piece is there.
    assert_eq!(
        pack.owned,
        ["Wolf Paws: shared stash, tab 1", "Wolf Head: shared stash, tab 1"]
    );
    assert_eq!(found[3].set.as_deref(), Some("Wolf Pack"));
    assert!(found[2].owned.is_empty());
}

#[test]
fn the_fixed_filters_narrow_the_list_and_sort_it() {
    let all = setup("itemdb-filters");
    let find = |filter: Filter| names(&filter.find(&all));
    assert_eq!(
        find(Filter {
            kinds: vec!["ring".to_string()],
            ..Filter::default()
        }),
        ["Ember Band", "Pack Band"]
    );
    assert_eq!(
        find(Filter {
            rarity: Some(Rarity::Legendary),
            ..Filter::default()
        }),
        ["Ember Helm", "Pack Band"]
    );
    assert_eq!(
        find(Filter {
            level: Some(40),
            ..Filter::default()
        }),
        ["Ember Band", "Wolf Head"]
    );
    assert_eq!(
        find(Filter {
            owned: true,
            ..Filter::default()
        }),
        ["Ember Band", "Wolf Head", "Wolf Pack", "Wolf Paws"]
    );
    // Every ticked feature must be there.
    let fire = Feature::parse("fire-resistance").unwrap();
    assert_eq!(
        find(Filter {
            features: vec![fire],
            ..Filter::default()
        }),
        ["Ember Band", "Ember Helm"]
    );
    assert_eq!(
        find(Filter {
            features: vec![fire, Feature::Armor],
            ..Filter::default()
        }),
        ["Ember Helm"]
    );
    // The most of the first feature first, or the lowest level first.
    assert_eq!(
        find(Filter {
            features: vec![fire],
            sort: Sort::Feature,
            ..Filter::default()
        }),
        ["Ember Helm", "Ember Band"]
    );
    assert_eq!(
        find(Filter {
            sort: Sort::Level,
            ..Filter::default()
        })[..3],
        ["Ember Band", "Wolf Head", "Pack Band"]
    );
}

#[test]
fn a_line_of_words_does_what_the_fixed_filters_do() {
    let all = setup("itemdb-words");
    let find = |line: &str| names(&Filter::parse(line).unwrap().find(&all));
    // A damage type or resistance alone stands for either of the two.
    assert_eq!(find("fire"), ["Ember Band", "Ember Helm", "Pack Band"]);
    assert_eq!(find("ring fire"), ["Ember Band", "Pack Band"]);
    assert_eq!(find("ring fire level<50"), ["Ember Band"]);
    assert_eq!(find("ring fire level<=50"), ["Ember Band", "Pack Band"]);
    assert_eq!(find("fire-res"), ["Ember Band", "Ember Helm"]);
    assert_eq!(find("fire-damage"), ["Pack Band"]);
    assert_eq!(find("legendary armor"), ["Ember Helm"]);
    assert_eq!(find("set"), ["Wolf Pack"]);
    assert_eq!(find("owned life"), ["Ember Band", "Wolf Pack"]);
    assert_eq!(find("fire sort:level"), ["Ember Band", "Pack Band", "Ember Helm"]);
    // Any other word is a part of the name.
    assert_eq!(find("wolf"), ["Wolf Head", "Wolf Pack", "Wolf Paws"]);
    assert_eq!(find("EMBER helm"), ["Ember Helm"]);
    assert!(Filter::parse("level<x").is_err());
    assert!(Filter::parse("sort:size").is_err());
    // Both at once: what each of them asks for.
    let both = Filter::parse("ring")
        .unwrap()
        .and(Filter::parse("fire-res").unwrap());
    assert_eq!(names(&both.find(&all)), ["Ember Band"]);
}

#[test]
fn a_card_tells_what_an_item_takes_and_gives_and_where_it_lies() {
    let all = setup("itemdb-card");
    let found = Filter::parse("pack").unwrap().find(&all);
    assert_eq!(row(found[0]), "Pack Band  (legendary ring, level 50)");
    assert_eq!(
        card(found[0]),
        [
            "Pack Band  (legendary ring, level 50)",
            "Requires level 50",
            "  offensive fire modifier: 40",
            "Not owned.",
        ]
    );
    assert_eq!(
        card(found[1]),
        [
            "Wolf Pack  (epic set, level 60)  * owned",
            "Requires level 60",
            "Pieces: Wolf Paws, Wolf Head",
            "With 2 pieces: character life: 500",
            "All pieces and the whole bonus together:",
            "  character life: 500",
            "  defensive cold: 20",
            "Owned:",
            "  Wolf Paws: shared stash, tab 1",
            "  Wolf Head: shared stash, tab 1",
        ]
    );
    // One hit on the command line is shown as its card, more as a list.
    assert!(
        report(&all, "pack band")
            .unwrap()
            .starts_with("Items and sets: 1 found\nPack Band  (legendary ring, level 50)\nRequires level 50")
    );
    assert_eq!(
        report(&all, "ring").unwrap(),
        "Items and sets: 2 found\nEmber Band  (epic ring, level 30)  * owned\nPack Band  (legendary ring, level 50)\n"
    );
}
