mod common;

use common::{character, game, item, num, text};
use grimdawnresistor::character::Character;
use grimdawnresistor::game::GameData;
use grimdawnresistor::item::{ItemKind, Slot};
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::pool::{Location, Pool};
use grimdawnresistor::stash::SharedStash;

fn open(game: &common::TestGame) -> GameData {
    game.write();
    let paths = GamePaths {
        game_dir: game.game_dir(),
        save_dir: game.save_dir(),
    };
    GameData::open(&paths).unwrap()
}

fn parse(c: &common::TestCharacter) -> Character {
    Character::parse(&c.bytes(), "test").unwrap()
}

#[test]
fn an_item_is_the_sum_of_base_affixes_component_and_augment() {
    let mut g = game("pool-sum");
    let helm = g.gear(
        "helm",
        "ArmorProtective_Head",
        "Iron Helm",
        &[
            ("defensiveFire", num(10.0)),
            ("levelRequirement", num(20.0)),
            ("itemSetName", text("Records/Sets/Iron.dbr")),
        ],
    );
    let prefix = g.affix(
        "prefix",
        "Sturdy",
        &[("defensiveFire", num(5.0)), ("levelRequirement", num(35.0))],
    );
    let suffix = g.affix("suffix", "of Frost", &[("defensiveCold", num(12.0))]);
    let shell = g.attachment(
        "shell",
        "ItemRelic",
        "Rigid Shell",
        &[("defensiveLightning", num(20.0))],
    );
    let powder = g.attachment(
        "powder",
        "ItemEnchantment",
        "Powder",
        &[("offensiveFireModifier", num(8.0))],
    );
    let data = open(&g);

    let saved = parse(&{
        let mut c = character("Hero");
        c.gear[0] = item(&helm)
            .prefix(&prefix)
            .suffix(&suffix)
            .component(&shell)
            .augment(&powder);
        c
    })
    .gear[0]
        .clone();
    let resolved = data.resolve(&saved).unwrap().unwrap();
    assert_eq!(resolved.name, "Sturdy Iron Helm of Frost");
    assert_eq!(resolved.kind, ItemKind::Head);
    assert_eq!(resolved.stats.get("defensiveFire"), 15.0);
    assert_eq!(resolved.stats.get("defensiveCold"), 12.0);
    assert_eq!(resolved.stats.get("defensiveLightning"), 20.0);
    assert_eq!(resolved.stats.get("offensiveFireModifier"), 8.0);
    assert_eq!(resolved.level_requirement, 35);
    assert_eq!(resolved.set.as_deref(), Some("records/sets/iron.dbr"));
    assert_eq!(resolved.component.as_deref(), Some("Rigid Shell"));
    assert_eq!(resolved.augment.as_deref(), Some("Powder"));
}

#[test]
fn the_pool_takes_mule_bags_but_not_what_mules_wear() {
    let mut g = game("pool-mules");
    let helm = g.gear("helm", "ArmorProtective_Head", "Helm", &[]);
    let ring = g.gear("ring", "ArmorJewelry_Ring", "Ring", &[]);
    let sword = g.gear("sword", "WeaponMelee_Sword", "Sword", &[]);
    let shield = g.gear("shield", "WeaponArmor_Shield", "Shield", &[]);
    let boots = g.gear("boots", "ArmorProtective_Feet", "Boots", &[]);
    let belt = g.gear("belt", "ArmorProtective_Waist", "Belt", &[]);
    let potion = "records/items/potion.dbr";
    g.arz.record(potion, &[("Class", text("OneShot_PotionHealth"))]);
    let data = open(&g);

    let mut hero = character("Hero");
    hero.gear[0] = item(&helm);
    hero.weapons[0] = [item(&sword), item(&shield)];
    hero.weapons[1] = [item(&sword), item("")];
    hero.bags = vec![vec![item(&ring).at(2, 3), item(potion).stack(5)]];
    hero.stash = vec![vec![], vec![item(&boots).at(0, 1)]];
    let mut mule = character("Mule");
    mule.gear[0] = item(&helm);
    mule.weapons[0] = [item(&sword), item("")];
    mule.bags = vec![vec![], vec![item(&belt).at(4, 5)]];
    mule.stash = vec![vec![item(&ring)]];
    let shared = SharedStash::parse(
        &common::shared_stash_bytes(
            &[vec![], vec![item(&helm).at(7, 8), item("records/items/gone.dbr")]],
            11,
        ),
        "test",
    )
    .unwrap();

    let pool = Pool::build(&data, &[parse(&mule), parse(&hero)], &shared, "hero").unwrap();
    let found: Vec<(String, String)> = pool
        .items
        .iter()
        .map(|i| (i.item.name.clone(), i.location.to_string()))
        .collect();
    let expected = [
        ("Helm", "equipped (head)"),
        ("Sword", "equipped (mainhand)"),
        ("Shield", "equipped (offhand)"),
        ("Sword", "second weapon set"),
        ("Ring", "Hero, bag 1, column 3 row 4"),
        ("Boots", "Hero, personal stash tab 2, column 1 row 2"),
        ("Belt", "Mule, bag 2, column 5 row 6"),
        ("Ring", "Mule, personal stash tab 1, column 1 row 1"),
        ("Helm", "shared stash tab 2, column 8 row 9"),
    ];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    assert_eq!(found, expected);
    assert_eq!(pool.unknown, 1);
    assert_eq!(pool.equipped(Slot::Head).unwrap().item.name, "Helm");
    assert!(pool.equipped(Slot::Ring1).is_none());
    assert!(matches!(pool.items[4].location, Location::Bag { .. }));
}

#[test]
fn an_unknown_character_is_an_error() {
    let g = game("pool-unknown");
    let data = open(&g);
    let hero = parse(&character("Hero"));
    assert!(Pool::build(&data, &[hero], &SharedStash::default(), "Nobody").is_err());
}

#[test]
fn builds_a_pool_from_the_installed_game() {
    let (Some(game_dir), Some(save_dir)) = (common::real_game_dir(), common::real_save_dir()) else {
        return;
    };
    let paths = GamePaths { game_dir, save_dir };
    let data = GameData::open(&paths).unwrap();
    let characters: Vec<Character> = paths
        .character_files()
        .iter()
        .map(|f| Character::open(f).unwrap())
        .collect();
    let shared = SharedStash::open(&paths.save_dir.join(SharedStash::file_name(false))).unwrap();
    let pool = Pool::build(&data, &characters, &shared, &characters[0].name).unwrap();
    assert!(pool.items.len() > 20);
    assert_eq!(pool.unknown, 0);
    for entry in &pool.items {
        assert!(!entry.item.name.starts_with("tag"), "{}", entry.item.name);
        assert!(!entry.item.name.starts_with("records/"), "{}", entry.item.name);
    }
}
