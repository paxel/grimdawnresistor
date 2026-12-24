use grimdawnresistor::item::Stats;
use grimdawnresistor::resist::{Difficulty, ResistGoal, Resistance, parse_base, parse_list};

fn stats(values: &[(&str, f32)]) -> Stats {
    let mut stats = Stats::default();
    for (field, value) in values {
        stats.add(field, *value);
    }
    stats
}

fn goal(resistances: &[Resistance], difficulty: Difficulty) -> ResistGoal {
    ResistGoal {
        resistances: resistances.to_vec(),
        difficulty,
        ..ResistGoal::default()
    }
}

#[test]
fn the_default_goal_is_the_nine_damage_resistances_on_ultimate() {
    let goal = ResistGoal::default();
    assert_eq!(goal.resistances.len(), 9);
    assert_eq!(goal.difficulty, Difficulty::Ultimate);
    // Nothing worn: every resistance is at -50 and misses 130 points.
    assert_eq!(goal.missing(&Stats::default()), 9.0 * 130.0);
}

#[test]
fn missing_points_are_counted_up_to_the_cap_and_no_further() {
    let goal = goal(&[Resistance::Fire, Resistance::Cold], Difficulty::Normal);
    let set = stats(&[("defensiveFire", 60.0), ("defensiveCold", 120.0)]);
    // Fire misses 20; the 40 points of cold above the cap count for nothing.
    assert_eq!(goal.missing(&set), 20.0);
    let values = goal.values(&set);
    assert_eq!(values[1].value, 120.0);
    assert_eq!(values[1].shown(), 80.0);
}

#[test]
fn elemental_resistance_counts_for_fire_cold_and_lightning() {
    let goal = goal(
        &[
            Resistance::Fire,
            Resistance::Cold,
            Resistance::Lightning,
            Resistance::Chaos,
        ],
        Difficulty::Normal,
    );
    let set = stats(&[("defensiveElementalResistance", 30.0), ("defensiveFire", 10.0)]);
    let values: Vec<f32> = goal.values(&set).iter().map(|v| v.value).collect();
    assert_eq!(values, vec![40.0, 30.0, 30.0, 0.0]);
}

#[test]
fn the_difficulty_lowers_damage_resistances_only() {
    let set = stats(&[
        ("defensiveFire", 80.0),
        ("defensiveStun", 80.0),
        ("defensivePhysical", 80.0),
    ]);
    let list = [Resistance::Fire, Resistance::Stun, Resistance::Physical];
    assert_eq!(goal(&list, Difficulty::Normal).missing(&set), 0.0);
    assert_eq!(goal(&list, Difficulty::Elite).missing(&set), 25.0);
    assert_eq!(goal(&list, Difficulty::Ultimate).missing(&set), 50.0);
}

#[test]
fn a_raised_maximum_raises_the_cap() {
    let goal = goal(&[Resistance::Fire, Resistance::Cold], Difficulty::Normal);
    let set = stats(&[
        ("defensiveFire", 80.0),
        ("defensiveCold", 80.0),
        ("defensiveFireMaxResist", 3.0),
        ("defensiveAllMaxResist", 2.0),
    ]);
    let values = goal.values(&set);
    assert_eq!((values[0].cap, values[1].cap), (85.0, 82.0));
    assert_eq!(goal.missing(&set), 7.0);
}

#[test]
fn overcap_counts_up_to_the_buffer() {
    let mut goal = goal(&[Resistance::Fire], Difficulty::Normal);
    goal.overcap = 30.0;
    assert_eq!(goal.missing(&stats(&[("defensiveFire", 80.0)])), 30.0);
    assert_eq!(goal.missing(&stats(&[("defensiveFire", 100.0)])), 10.0);
    assert_eq!(goal.missing(&stats(&[("defensiveFire", 150.0)])), 0.0);
}

#[test]
fn a_target_below_the_cap_is_enough() {
    let mut goal = goal(&[Resistance::Fire], Difficulty::Normal);
    goal.target = Some(60.0);
    assert_eq!(goal.missing(&stats(&[("defensiveFire", 45.0)])), 15.0);
    assert_eq!(goal.missing(&stats(&[("defensiveFire", 60.0)])), 0.0);
    // A target above cap plus buffer changes nothing.
    goal.target = Some(120.0);
    goal.overcap = 10.0;
    assert_eq!(goal.missing(&stats(&[("defensiveFire", 80.0)])), 10.0);
}

#[test]
fn base_values_from_skills_and_devotions_are_added() {
    let mut goal = goal(&[Resistance::Fire, Resistance::Aether], Difficulty::Ultimate);
    goal.base = parse_base("fire=40, aether = 15.5").unwrap();
    let set = stats(&[("defensiveFire", 50.0)]);
    let values: Vec<f32> = goal.values(&set).iter().map(|v| v.value).collect();
    assert_eq!(values, vec![40.0, -34.5]);
}

#[test]
fn names_are_parsed_with_common_spellings() {
    assert_eq!(Resistance::parse("Poison & Acid").unwrap(), Resistance::Poison);
    assert_eq!(Resistance::parse("acid").unwrap(), Resistance::Poison);
    assert_eq!(Resistance::parse("bleed").unwrap(), Resistance::Bleeding);
    assert_eq!(Resistance::parse("life-leech").unwrap(), Resistance::LifeLeech);
    assert!(
        Resistance::parse("holy")
            .unwrap_err()
            .to_string()
            .contains("known:")
    );
    assert_eq!(
        parse_list("fire, stun,fire,physical").unwrap(),
        vec![Resistance::Fire, Resistance::Stun, Resistance::Physical]
    );
    assert!(parse_list(" , ").is_err());
    assert!(parse_base("fire").is_err());
    assert!(parse_base("fire=lots").is_err());
    assert_eq!(Difficulty::parse("Elite").unwrap(), Difficulty::Elite);
    assert!(Difficulty::parse("hard").is_err());
    for resistance in Resistance::ALL {
        assert_eq!(Resistance::parse(resistance.name()).unwrap(), resistance);
    }
}
