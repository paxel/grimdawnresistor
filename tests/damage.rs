mod common;

use grimdawnresistor::damage::{DamageGoal, DamageType, Dealt, Profile, Weights, parse_types};
use grimdawnresistor::item::Stats;

fn stats(values: &[(&str, f32)]) -> Stats {
    let mut stats = Stats::default();
    for (field, value) in values {
        stats.add(field, *value);
    }
    stats
}

fn profile(types: &[&str]) -> Profile {
    Profile {
        damage_types: types.iter().map(|t| t.to_string()).collect(),
        weights: Weights {
            percent_damage: 1.0,
            flat_damage: 1.0,
            attack_speed: 0.0,
            cast_speed: 0.0,
            offensive_ability: 0.0,
            offensive_ability_percent: 0.0,
        },
        toughness: Default::default(),
    }
}

#[test]
fn only_bonuses_of_the_named_damage_types_count() {
    let set = stats(&[
        ("offensiveFireModifier", 40.0),
        ("offensiveColdModifier", 99.0),
        ("offensiveSlowFireModifier", 25.0),
        ("offensiveElementalModifier", 10.0),
        ("offensiveTotalDamageModifier", 5.0),
    ]);
    // Fire: 40 + elemental 10 + total 5. Burn: 25 + total 5.
    assert_eq!(profile(&["fire"]).goal().unwrap().score(&set), 55.0);
    // Two types share what the build deals, half each, and a bonus to
    // all damage counts once for each: 55 + 30.
    assert_eq!(profile(&["fire", "burn"]).goal().unwrap().score(&set), 85.0);
    // What the build is measured to deal decides, when it is known.
    let measured = DamageGoal {
        dealt: Dealt {
            shares: vec![(DamageType::Fire, 0.2), (DamageType::Cold, 0.8)],
            ..Dealt::default()
        },
        ..profile(&["fire"]).goal().unwrap()
    };
    // Fire 55 by a fifth; cold 114 by four fifths, and half as a type
    // that is not named.
    assert!((measured.score(&set) - (11.0 + 45.6)).abs() < 1e-3);
    // The main attack deals three quarters of the cold with hits of the
    // weapon: that part counts 250 % where a main type counts 200 %, and
    // so does flat damage and attack speed that goes into those hits.
    let held = DamageGoal {
        dealt: Dealt {
            held: vec![(DamageType::Cold, 0.6)],
            hit: 0.6,
            ..measured.dealt.clone()
        },
        ..measured.clone()
    };
    // Fire 55 by a fifth; cold 114: a fifth at half, three fifths at 1.25.
    assert!((held.score(&set) - (11.0 + 11.4 + 85.5)).abs() < 1e-3);
    assert_eq!(held.flat_factor(DamageType::Fire), 1.0 + 0.25 * 0.6);
    assert_eq!(held.flat_factor(DamageType::Chaos), 0.5 + 0.75 * 0.6);
    assert_eq!(profile(&["chaos"]).goal().unwrap().score(&set), 5.0);
}

#[test]
fn flat_damage_is_the_middle_of_its_range() {
    let set = stats(&[
        ("offensiveFireMin", 10.0),
        ("offensiveFireMax", 20.0),
        ("offensiveBaseFireMin", 4.0),
        ("offensiveElementalMin", 6.0),
        ("offensiveElementalMax", 12.0),
        ("offensiveSlowFireMin", 8.0),
        ("offensiveSlowFireDurationMin", 3.0),
    ]);
    assert_eq!(DamageType::Fire.flat(&set), 15.0 + 4.0 + 3.0);
    assert_eq!(DamageType::Burn.flat(&set), 24.0);
    assert_eq!(DamageType::Cold.flat(&set), 3.0);
    assert_eq!(DamageType::Aether.flat(&set), 0.0);
}

#[test]
fn speed_and_offensive_ability_use_their_weights() {
    let set = stats(&[
        ("characterAttackSpeedModifier", 10.0),
        ("characterSpellCastSpeedModifier", 6.0),
        ("characterTotalSpeedModifier", 2.0),
        ("characterOffensiveAbility", 100.0),
        ("characterOffensiveAbilityModifier", 4.0),
    ]);
    let mut p = profile(&["fire"]);
    p.weights = Weights {
        percent_damage: 0.0,
        flat_damage: 0.0,
        attack_speed: 2.0,
        cast_speed: 1.0,
        offensive_ability: 0.5,
        offensive_ability_percent: 10.0,
    };
    // 2*(10+2) + 1*(6+2) + 0.5*100 + 10*4
    assert_eq!(p.goal().unwrap().score(&set), 24.0 + 8.0 + 50.0 + 40.0);
}

#[test]
fn elemental_is_short_for_fire_cold_and_lightning() {
    let goal = profile(&["elemental", "fire"]).goal().unwrap();
    assert_eq!(
        goal.types,
        vec![DamageType::Fire, DamageType::Cold, DamageType::Lightning]
    );
    assert!(
        profile(&[])
            .goal()
            .unwrap_err()
            .to_string()
            .contains("no damage type given")
    );
    assert!(profile(&["holy"]).goal().is_err());
    assert_eq!(parse_types("fire, Burn").unwrap(), vec!["fire", "Burn"]);
    assert!(parse_types("fire,holy").is_err());
    for damage_type in DamageType::ALL {
        assert_eq!(DamageType::parse(damage_type.name()).unwrap(), vec![damage_type]);
    }
}

#[test]
fn pets_rate_the_bonuses_to_pets_and_nothing_of_the_character() {
    let set = stats(&[
        ("offensiveTotalDamageModifier", 99.0),
        ("characterAttackSpeedModifier", 99.0),
        ("pet:offensiveTotalDamageModifier", 60.0),
        ("pet:offensiveFireModifier", 80.0),
        ("pet:characterAttackSpeedModifier", 10.0),
        ("pet:characterTotalSpeedModifier", 5.0),
        ("pet:characterOffensiveAbilityModifier", 4.0),
    ]);
    let mut pets = profile(&["pets"]);
    pets.weights.attack_speed = 3.0;
    pets.weights.offensive_ability_percent = 2.0;
    // All damage 60, speed (10 + 5) times 3, offensive ability 4 times 2.
    assert_eq!(pets.goal().unwrap().score(&set), 113.0);
    assert_eq!(parse_types("pet").unwrap(), vec!["pet".to_string()]);
}

#[test]
fn pets_cannot_be_mixed_with_a_damage_type() {
    let error = profile(&["pets", "fire"]).goal().unwrap_err().to_string();
    assert!(error.contains("pets cannot be combined"), "{error}");
}
