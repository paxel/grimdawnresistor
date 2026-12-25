mod common;

use grimdawnresistor::damage::{DamageType, Profile, Weights, parse_types};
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
    assert_eq!(profile(&["fire", "burn"]).goal().unwrap().score(&set), 85.0);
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
    assert!(profile(&[]).goal().unwrap_err().to_string().contains("--damage"));
    assert!(profile(&["holy"]).goal().is_err());
    assert_eq!(parse_types("fire, Burn").unwrap(), vec!["fire", "Burn"]);
    assert!(parse_types("fire,holy").is_err());
    for damage_type in DamageType::ALL {
        assert_eq!(DamageType::parse(damage_type.name()).unwrap(), vec![damage_type]);
    }
}

#[test]
fn a_profile_file_round_trips_and_missing_weights_keep_their_default() {
    let dir = common::temp_dir("damage-profile");
    let path = dir.join("fire.toml");
    let mut p = Profile {
        damage_types: vec!["fire".to_string(), "burn".to_string()],
        ..Profile::default()
    };
    p.weights.attack_speed = 7.5;
    std::fs::write(&path, p.to_toml().unwrap()).unwrap();
    assert_eq!(Profile::load(&path).unwrap(), p);

    std::fs::write(
        &path,
        "damage_types = [\"aether\"]\n[weights]\nflat_damage = 0.25\n",
    )
    .unwrap();
    let loaded = Profile::load(&path).unwrap();
    assert_eq!(loaded.weights.flat_damage, 0.25);
    assert_eq!(loaded.weights.percent_damage, Weights::default().percent_damage);

    std::fs::write(&path, "[weights]\ncrit = 1.0\n").unwrap();
    assert!(Profile::load(&path).is_err());
    assert!(Profile::load(&dir.join("missing.toml")).is_err());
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

#[test]
fn a_profile_without_toughness_weights_loads_and_given_ones_are_read() {
    let dir = common::temp_dir("damage-profile-toughness");
    let path = dir.join("old.toml");
    std::fs::write(
        &path,
        "damage_types = [\"fire\"]\n[weights]\nflat_damage = 0.25\n",
    )
    .unwrap();
    let loaded = Profile::load(&path).unwrap();
    assert_eq!(loaded.toughness, Default::default());

    std::fs::write(
        &path,
        "damage_types = [\"fire\"]\n[toughness]\nhealth = 1.0\narmor = 0.0\n",
    )
    .unwrap();
    let loaded = Profile::load(&path).unwrap();
    assert_eq!(loaded.toughness.health, 1.0);
    assert_eq!(loaded.toughness.armor, 0.0);
    // The weights that are not named keep their default.
    assert_eq!(loaded.toughness.block_chance, 1.0);
    let mut stats = Stats::default();
    stats.add("characterLife", 30.0);
    stats.add("defensiveProtection", 500.0);
    stats.add("defensiveBlockChance", 20.0);
    assert_eq!(loaded.toughness.score(&stats), 50.0);
}
