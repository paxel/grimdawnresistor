mod common;

use common::{ArzBuilder, Field, num, text};
use grimdawnresistor::arz::{Database, Record};
use grimdawnresistor::roll::Roll;

fn record(name: &str, fields: &[(&str, Field)]) -> Record {
    let path = common::temp_dir(name).join("database.arz");
    ArzBuilder::new()
        .record("records/items/boots.dbr", fields)
        .write(&path);
    let db = Database::open(&[&path]).unwrap();
    db.record("records/items/boots.dbr").unwrap().unwrap()
}

fn boots(name: &str) -> Record {
    record(
        name,
        &[
            ("Class", text("ArmorProtective_Feet")),
            ("attributeScalePercent", num(30.0)),
            ("characterLife", num(100.0)),
            ("offensiveFireMin", num(10.0)),
            ("offensiveFireMax", num(14.0)),
            ("offensiveFireModifier", num(50.0)),
            ("defensiveFire", num(20.0)),
            // Not rolled: the armour of the item itself.
            ("defensiveProtection", num(300.0)),
        ],
    )
}

fn values(roll: &Roll) -> Vec<(&str, f64)> {
    roll.stats
        .iter()
        .map(|stat| (stat.field.as_str(), stat.value))
        .collect()
}

#[test]
fn the_values_are_drawn_from_the_seed_in_the_order_of_the_game() {
    let boots = boots("roll-order");
    let roll = Roll::of(&boots, None, 77);
    // Life first, then the flat damage as low end and way up, then the
    // damage in percent, then the resistance; damage takes the scale of
    // the item, life and resistance do not.
    assert_eq!(
        values(&roll),
        vec![
            ("characterLife", 106.0),
            ("offensiveFireMin", 10.0),
            ("offensiveFireMax", 15.0),
            ("offensiveFireModifier", 71.0),
            ("defensiveFire", 22.0),
        ]
    );
    let shares: Vec<f64> = roll.stats.iter().filter_map(|stat| stat.share).collect();
    assert_eq!(shares, vec![0.65, 0.0, 1.0, 0.75, 0.75]);
    assert!((roll.quality().unwrap() - 0.63).abs() < 1e-9);
    assert!(roll.unknown.is_empty());
    assert_eq!(roll.value("defensiveFire"), Some(22.0));
    assert_eq!(roll.value("defensiveProtection"), None);
}

#[test]
fn another_seed_gives_other_values_and_a_seed_above_half_the_range_counts_as_it_is() {
    let boots = boots("roll-seed");
    let roll = Roll::of(&boots, None, 3_000_000_000);
    assert_eq!(
        values(&roll),
        vec![
            ("characterLife", 119.0),
            ("offensiveFireMin", 14.0),
            ("offensiveFireMax", 18.0),
            ("offensiveFireModifier", 74.0),
            ("defensiveFire", 19.0),
        ]
    );
    // The same seed gives the same values again.
    assert_eq!(roll, Roll::of(&boots, None, 3_000_000_000));
}

#[test]
fn the_bonus_to_all_pets_is_drawn_on_its_own_from_the_same_seed() {
    let boots = boots("roll-pets-item");
    let pets = record("roll-pets", &[("petcharacterLife", num(100.0))]);
    let roll = Roll::of(&boots, Some(&pets), 77);
    // The pets' life is the first draw of its own stream, as the item's
    // life is of the item's: the same value, and the item's are untouched.
    assert_eq!(roll.value("petcharacterLife"), Some(106.0));
    // The record of the bonus can name its fields like an item does.
    let plain = record("roll-pets-plain", &[("characterLife", num(100.0))]);
    assert_eq!(Roll::of(&boots, Some(&plain), 77), roll);
    assert_eq!(roll.stats.len(), 6);
    assert_eq!(roll.value("defensiveFire"), Some(22.0));
}

#[test]
fn damage_over_time_counts_for_all_its_seconds() {
    let torch = record(
        "roll-lasting",
        &[
            ("offensiveSlowFireMin", num(20.0)),
            ("offensiveSlowFireMax", num(30.0)),
            ("offensiveSlowFireDurationMin", num(2.0)),
        ],
    );
    // Drawn as 23 to 31 a second, shown for two seconds.
    assert_eq!(
        values(&Roll::of(&torch, None, 77)),
        vec![("offensiveSlowFireMin", 46.0), ("offensiveSlowFireMax", 62.0)]
    );
}

#[test]
fn the_damage_of_a_weapon_is_not_rolled() {
    let sword = record(
        "roll-weapon",
        &[
            ("Class", text("WeaponMelee_Sword")),
            ("offensivePhysicalMin", num(40.0)),
            ("offensivePhysicalMax", num(60.0)),
            ("characterLife", num(100.0)),
        ],
    );
    assert_eq!(
        values(&Roll::of(&sword, None, 77)),
        vec![("characterLife", 106.0)]
    );
}

#[test]
fn an_item_with_a_stat_that_is_not_known_has_no_quality() {
    let odd = record(
        "roll-unknown",
        &[("characterLife", num(100.0)), ("offensiveMadeUp", num(5.0))],
    );
    let roll = Roll::of(&odd, None, 77);
    assert_eq!(roll.unknown, vec!["offensiveMadeUp".to_string()]);
    assert_eq!(roll.quality(), None);
}
