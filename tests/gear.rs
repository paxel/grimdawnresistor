mod common;

use common::{character, game, int, item, num, text};
use grimdawnresistor::character::Character;
use grimdawnresistor::damage::DamageType;
use grimdawnresistor::game::GameData;
use grimdawnresistor::gear::Gear;
use grimdawnresistor::item::Stats;
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::rate::Weighting;
use grimdawnresistor::tree::{SkillKind, SkillNode};
use grimdawnresistor::wizard::Questions;

fn stats(values: &[(&str, f32)]) -> Stats {
    let mut stats = Stats::default();
    for (field, amount) in values {
        stats.add(field, *amount);
    }
    stats
}

fn pierce() -> Weighting {
    let questions = Questions {
        damage: "pierce".to_string(),
        ..Questions::default()
    };
    Weighting::of(&questions.answers().unwrap())
}

#[test]
fn the_worn_gear_is_read_with_what_it_converts_and_the_levels_it_adds() {
    let mut g = game("gear-worn");
    let skill = "records/skills/playerclass06/totem1.dbr";
    let sword = g.gear(
        "sword",
        "WeaponMelee_Sword",
        "Carver",
        &[
            ("conversionInType", text("Physical")),
            ("conversionOutType", text("Pierce")),
            ("conversionPercentage", num(50.0)),
            ("conversionInType2", text("Life")),
            ("conversionOutType2", text("Pierce")),
            ("conversionPercentage2", num(25.0)),
            ("augmentSkillName1", text(skill)),
            ("augmentSkillLevel1", int(2)),
        ],
    );
    let burning = g.affix(
        "burning",
        "Burning",
        &[
            ("conversionInType", text("Elemental")),
            ("conversionOutType", text("Chaos")),
            ("conversionPercentage", num(30.0)),
        ],
    );
    let helm = g.gear(
        "helm",
        "ArmorProtective_Head",
        "Helm",
        &[("augmentAllLevel", int(1))],
    );
    // A sword in the bag is not worn.
    let spare = g.gear(
        "spare",
        "WeaponMelee_Sword",
        "Spare",
        &[
            ("conversionInType", text("Fire")),
            ("conversionOutType", text("Cold")),
            ("conversionPercentage", num(100.0)),
        ],
    );
    g.write();
    let mut hero = character("Hero");
    hero.gear[0] = item(&helm);
    // The same sword in both hands: what it converts adds up.
    hero.weapons[0] = [item(&sword).prefix(&burning), item(&sword)];
    hero.bags[0].push(item(&spare));
    let file = hero.write(&g.save_dir());
    let data = GameData::open(&GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    })
    .unwrap();
    let gear = data.worn(&Character::open(&file).unwrap()).unwrap();
    assert_eq!(gear.names, ["Helm", "Burning Carver", "Carver"]);
    assert_eq!(gear.becomes(DamageType::Physical, DamageType::Pierce), 1.0);
    assert_eq!(gear.becomes(DamageType::Vitality, DamageType::Pierce), 0.5);
    assert_eq!(gear.leaves(DamageType::Vitality), 0.5);
    // "Elemental" stands for its three types.
    for kind in [DamageType::Fire, DamageType::Cold, DamageType::Lightning] {
        assert!((gear.becomes(kind, DamageType::Chaos) - 0.3).abs() < 1e-6);
    }
    assert_eq!(gear.becomes(DamageType::Fire, DamageType::Cold), 0.0);
    // Levels to one skill and to all skills add up.
    assert_eq!(gear.levels(skill), 2 * 2 + 1);
    assert_eq!(gear.levels("records/skills/playerclass01/other.dbr"), 1);
    let said = gear.text().unwrap();
    assert!(
        said.starts_with("Gear counted (3 items): 100% of physical damage becomes pierce, "),
        "{said}"
    );
    assert_eq!(Gear::default().text(), None);
}

#[test]
fn converted_damage_counts_as_the_type_it_becomes() {
    let bare = pierce();
    let mut gear = Gear::default();
    gear.names.push("Carver".to_string());
    gear.convert(DamageType::Physical, DamageType::Pierce, 100.0);
    gear.convert(DamageType::Vitality, DamageType::Pierce, 50.0);
    // More than all of a type cannot be converted: the two share it.
    gear.convert(DamageType::Fire, DamageType::Pierce, 100.0);
    gear.convert(DamageType::Fire, DamageType::Cold, 100.0);
    assert_eq!(gear.becomes(DamageType::Fire, DamageType::Pierce), 0.5);
    let worn = pierce().with(&gear);

    let physical = stats(&[("offensivePhysicalMin", 100.0)]);
    let vitality = stats(&[("offensiveLifeMin", 100.0)]);
    let own = stats(&[("offensivePierceMin", 100.0)]);
    assert_eq!(bare.stats(&physical), 0.0);
    assert_eq!(worn.stats(&physical), bare.stats(&own));
    assert_eq!(worn.stats(&vitality), bare.stats(&own) / 2.0);
    assert_eq!(worn.stats(&own), bare.stats(&own));
    // A bonus in percent to the old type does nothing for what became
    // another type.
    assert_eq!(worn.stats(&stats(&[("offensivePhysicalModifier", 50.0)])), 0.0);

    // An attack of the converted type is an attack of the build, and
    // nothing is said against its damage type.
    let mut swing = SkillNode {
        name: "Swing".to_string(),
        kind: SkillKind::Attack,
        max_level: 1,
        stats: vec![physical.clone()],
        weapon_damage: vec![0.0],
        ..SkillNode::default()
    };
    swing.record = "records/skills/swing.dbr".to_string();
    assert_eq!(bare.parts(&swing, 1).pressed, 0.0);
    assert!(worn.parts(&swing, 1).pressed > 0.0);
    assert!(
        bare.odds(&swing)
            .iter()
            .any(|odd| odd.contains("it deals physical damage"))
    );
    assert!(
        !worn
            .odds(&swing)
            .iter()
            .any(|odd| odd.contains("it deals physical damage"))
    );
}

#[test]
fn the_levels_of_the_gear_come_on_top_of_the_points() {
    let record = "records/skills/playerclass06/totem1.dbr";
    // A skill of two points that items raise to its fourth level.
    let node = SkillNode {
        record: record.to_string(),
        name: "Totem".to_string(),
        kind: SkillKind::Passive,
        max_level: 2,
        stats: (1..=4)
            .map(|level| stats(&[("offensivePierceModifier", 10.0 * level as f32)]))
            .collect(),
        weapon_damage: vec![0.0; 4],
        ..SkillNode::default()
    };
    let bare = pierce();
    let mut gear = Gear::default();
    gear.names.push("Helm".to_string());
    gear.stats.add(&format!("skill:{record}"), 2.0);
    let worn = pierce().with(&gear);
    assert_eq!(worn.skill(&node, 1), 3.0 * bare.skill(&node, 1));
    assert_eq!(worn.skill(&node, 2), 2.0 * bare.skill(&node, 2));
    // No point, no skill: the levels of items raise only what is there.
    assert_eq!(worn.skill(&node, 0), 0.0);
    // Past the last level the skill has, more levels add nothing.
    gear.stats.add(&format!("skill:{record}"), 5.0);
    let more = pierce().with(&gear);
    assert_eq!(more.skill(&node, 2), worn.skill(&node, 2));
}
