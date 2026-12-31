mod common;

use common::{character, item};
use grimdawnresistor::character::Character;

#[test]
fn reads_name_level_and_attributes() {
    let mut c = character("Zoë");
    c.level = 57;
    c.hardcore = true;
    c.physique = 242.0;
    c.cunning = 282.0;
    c.spirit = 82.0;
    c.attribute_points = 3;
    let parsed = Character::parse(&c.bytes(), "test").unwrap();
    assert_eq!(parsed.name, "Zoë");
    assert_eq!(parsed.level, 57);
    assert!(parsed.hardcore);
    assert_eq!(
        (parsed.physique, parsed.cunning, parsed.spirit),
        (242.0, 282.0, 82.0)
    );
    assert_eq!(parsed.attribute_points, 3);
}

#[test]
fn reads_gear_weapons_bags_and_stash() {
    let mut c = character("Mule");
    c.gear[0] = item("records/items/head.dbr")
        .prefix("records/prefix.dbr")
        .suffix("records/suffix.dbr")
        .component("records/comp.dbr")
        .augment("records/augment.dbr");
    c.weapons[1] = [item("records/items/sword.dbr"), item("records/items/shield.dbr")];
    c.alternate_active = true;
    c.bags = vec![vec![item("records/items/ring.dbr").at(3, 4)], vec![]];
    c.stash = vec![vec![], vec![item("records/items/belt.dbr").at(5, 6).stack(2)]];

    let parsed = Character::parse(&c.bytes(), "test").unwrap();
    assert_eq!(parsed.gear.len(), 12);
    let head = &parsed.gear[0];
    assert_eq!(head.base, "records/items/head.dbr");
    assert_eq!(head.prefix, "records/prefix.dbr");
    assert_eq!(head.suffix, "records/suffix.dbr");
    assert_eq!(head.component, "records/comp.dbr");
    assert_eq!(head.augment, "records/augment.dbr");
    assert!(parsed.gear[1].is_empty());

    assert_eq!(parsed.active_weapon_set, 1);
    assert_eq!(parsed.weapons().main_hand.base, "records/items/sword.dbr");
    assert_eq!(parsed.weapons().off_hand.base, "records/items/shield.dbr");
    assert!(parsed.weapon_sets[0].main_hand.is_empty());

    assert_eq!(parsed.bags.len(), 2);
    assert_eq!(parsed.bags[0][0].item.base, "records/items/ring.dbr");
    assert_eq!((parsed.bags[0][0].x, parsed.bags[0][0].y), (3, 4));
    assert_eq!(parsed.stash.len(), 2);
    let belt = &parsed.stash[1][0];
    assert_eq!(belt.item.base, "records/items/belt.dbr");
    assert_eq!((belt.x, belt.y, belt.item.stack), (5, 6, 2));
}

#[test]
fn a_damaged_savegame_is_an_error() {
    let mut bytes = character("Broken").bytes();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x40;
    assert!(Character::parse(&bytes, "test").is_err());
    assert!(Character::parse(&bytes[..40], "test").is_err());
    assert!(Character::parse(b"", "test").is_err());
}

#[test]
fn reads_every_installed_character() {
    let Some(saves) = common::real_save_dir() else {
        return;
    };
    let mut count = 0;
    for entry in std::fs::read_dir(saves.join("main")).unwrap() {
        let file = entry.unwrap().path().join("player.gdc");
        if file.is_file() {
            let character = Character::open(&file).unwrap();
            assert!(!character.name.is_empty());
            assert!(character.level >= 1);
            assert_eq!(character.gear.len(), 12);
            count += 1;
        }
    }
    assert!(count > 0);
}

#[test]
fn a_devotion_star_whose_power_is_bound_to_no_skill_is_held() {
    let mut c = character("Hero");
    c.skills = vec![
        ("records/skills/devotion/tier1_01a.dbr".to_string(), 1, true),
        // Its power is bound to no skill: the game keeps it switched off.
        (
            "records/skills/devotion/tier1_01b_skill.dbr".to_string(),
            1,
            false,
        ),
        // No point in it.
        ("records/skills/devotion/tier1_01c.dbr".to_string(), 0, false),
        // Another skill that is switched off stays out.
        ("records/skills/aura.dbr".to_string(), 2, false),
    ];
    let parsed = Character::parse(&c.bytes(), "test").unwrap();
    let held: Vec<&str> = parsed
        .skills
        .iter()
        .flatten()
        .map(|skill| skill.record.as_str())
        .collect();
    assert_eq!(
        held,
        [
            "records/skills/devotion/tier1_01a.dbr",
            "records/skills/devotion/tier1_01b_skill.dbr"
        ]
    );
}
