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
    // A type that is not named counts half.
    assert_eq!(bare.stats(&physical), bare.stats(&own) / 2.0);
    assert_eq!(worn.stats(&physical), bare.stats(&own));
    // Half of it became pierce, the other half is still vitality.
    assert_eq!(worn.stats(&vitality), bare.stats(&own) * 0.75);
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
    assert!(worn.parts(&swing, 1).pressed > bare.parts(&swing, 1).pressed);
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

#[test]
fn a_build_is_made_around_the_items_and_sets_the_player_names() {
    let mut g = game("gear-around");
    let legendary = ("itemClassification", text("Legendary"));
    let sword = |level: i32| {
        vec![
            legendary.clone(),
            ("levelRequirement", int(level)),
            ("conversionInType", text("Physical")),
            ("conversionOutType", text("Pierce")),
            ("conversionPercentage", num(50.0)),
        ]
    };
    // The same name twice: the one of the higher level counts.
    g.gear("carver_low", "WeaponMelee_Sword", "Carver", &sword(50));
    let carver = g.gear("carver", "WeaponMelee_Sword", "Carver", &sword(94));
    g.gear(
        "maul",
        "WeaponMelee_Mace2h",
        "Maul",
        &[legendary.clone(), ("levelRequirement", int(75))],
    );
    // A name with a comma of its own.
    g.gear(
        "band",
        "ArmorJewelry_Ring",
        "Band, Reforged",
        &[legendary.clone(), ("levelRequirement", int(10))],
    );
    let set = "records/items/lootsets/wolf.dbr";
    let piece = |level: i32| {
        vec![
            ("itemClassification", text("Epic")),
            ("levelRequirement", int(level)),
            ("itemSetName", text(set)),
        ]
    };
    g.gear("wolf_head", "ArmorProtective_Head", "Wolf Head", &piece(40));
    g.gear("wolf_ring", "ArmorJewelry_Ring", "Wolf Ring", &piece(60));
    g.arz.record(
        set,
        &[
            ("setName", text("tag_wolf")),
            (
                "setMembers",
                common::Field::Text(vec![
                    "records/items/wolf_head.dbr".to_string(),
                    "records/items/wolf_ring.dbr".to_string(),
                ]),
            ),
            ("characterLife", common::Field::Float(vec![0.0, 500.0])),
        ],
    );
    g.texts.push_str("tag_wolf=Wolf Pack\n");
    // What is neither epic nor legendary has no name to build around.
    let helm = g.gear("helm", "ArmorProtective_Head", "Helm", &[]);
    let shield = g.gear("shield", "WeaponArmor_Shield", "Board", &[]);
    let blade = g.gear("blade", "WeaponMelee_Sword", "Blade", &[]);
    g.write();
    let mut hero = character("Hero");
    hero.gear[0] = item(&helm);
    hero.weapons[0] = [item(&blade), item(&shield)];
    hero.bags[0].push(item(&carver));
    let file = hero.write(&g.save_dir());
    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };
    let data = GameData::open(&paths).unwrap();
    let names: Vec<String> = data
        .catalogue()
        .unwrap()
        .into_iter()
        .map(|named| named.name)
        .collect();
    assert_eq!(
        names,
        [
            "Band, Reforged",
            "Carver",
            "Maul",
            "Wolf Head",
            "Wolf Pack",
            "Wolf Ring"
        ]
    );
    // The menu has what the player owns first, marked.
    let menu = grimdawnresistor::guide::item_names(&paths).unwrap();
    assert_eq!(
        menu,
        [
            "* Carver",
            "Band Reforged",
            "Maul",
            "Wolf Head",
            "Wolf Pack",
            "Wolf Ring"
        ]
    );

    let hero = Character::open(&file).unwrap();
    let around = |names: &[&str], dual: bool| {
        let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
        data.outfit(Some(&hero), &names, dual)
    };
    // Nothing named: what is worn.
    let plain = around(&[], false).unwrap();
    assert_eq!(
        data.gear_at(&plain, 100).unwrap().names,
        ["Helm", "Blade", "Board"]
    );
    assert_eq!(plain.weapons(), None);

    // A sword named alone takes the main hand; with two weapons it fills
    // both hands. It counts from the level it can be worn.
    let one = around(&["carver"], false).unwrap();
    assert_eq!(
        data.gear_at(&one, 100).unwrap().names,
        ["Carver", "Helm", "Board"]
    );
    let two = around(&["Carver"], true).unwrap();
    assert_eq!(two.weapons(), Some(grimdawnresistor::optimize::WeaponSetup::Dual));
    let late = data.gear_at(&two, 100).unwrap();
    assert_eq!(late.names, ["Carver", "Carver", "Helm"]);
    assert_eq!(late.becomes(DamageType::Physical, DamageType::Pierce), 1.0);
    let early = data.gear_at(&two, 93).unwrap();
    assert_eq!(early.names, ["Helm", "Blade", "Board"]);
    assert_eq!(two.turns(50), [94]);
    assert_eq!(two.arriving(94), ["Carver", "Carver"]);
    assert!(two.turns(94).is_empty());

    // A weapon for two hands leaves nothing in the other hand, and a set
    // stands for its pieces, each from its own level, with the set bonus.
    let set = around(&["Maul", "wolf pack"], false).unwrap();
    assert_eq!(
        set.weapons(),
        Some(grimdawnresistor::optimize::WeaponSetup::TwoHand)
    );
    assert_eq!(set.turns(1), [40, 60, 75]);
    assert_eq!(
        data.gear_at(&set, 45).unwrap().names,
        ["Wolf Head", "Blade", "Board"]
    );
    let full = data.gear_at(&set, 80).unwrap();
    assert_eq!(full.names, ["Maul", "Wolf Head", "Wolf Ring"]);
    assert_eq!(full.stats.get("characterLife"), 500.0);

    // A name with a comma is found as typed, split at its comma, and as
    // the menu shows it, without.
    for typed in [
        &["Band", "Reforged", "carver"][..],
        &["Band Reforged", "Carver"][..],
    ] {
        let both = around(typed, false).unwrap();
        assert_eq!(
            data.gear_at(&both, 100).unwrap().names,
            ["Band, Reforged", "Carver", "Helm", "Board"]
        );
    }

    // A name the game does not have is said, with what comes close.
    let error = around(&["wolf"], false).unwrap_err().to_string();
    assert_eq!(
        error,
        "build around: no item or set is named wolf; did you mean: Wolf Head, Wolf Pack, Wolf Ring"
    );
    let error = around(&["Helm"], false).unwrap_err().to_string();
    assert_eq!(
        error,
        "build around: no epic or legendary item or set is named Helm"
    );
}

#[test]
fn what_an_item_does_to_one_skill_is_read_and_counts_for_that_skill_alone() {
    let mut g = game("gear-skill-change");
    let blast = "records/skills/playerclass05/blast.dbr";
    let change = "records/skills/itemskills/skillmodifiers/amulet_blast.dbr";
    g.arz.record(
        change,
        &[
            ("Class", text("Skill_Modifier")),
            ("offensiveFireMin", num(100.0)),
            ("skillCooldownTime", num(-2.0)),
            ("conversionInType", text("Aether")),
            ("conversionOutType", text("Fire")),
            ("conversionPercentage", num(100.0)),
        ],
    );
    let amulet = g.gear(
        "amulet",
        "ArmorJewelry_Amulet",
        "Herald",
        &[
            ("modifiedSkillName1", text(blast)),
            ("modifierSkillName1", text(change)),
        ],
    );
    g.write();
    let mut hero = character("Hero");
    hero.gear[0] = item(&amulet);
    let file = hero.write(&g.save_dir());
    let data = GameData::open(&GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    })
    .unwrap();
    let gear = data.worn(&Character::open(&file).unwrap()).unwrap();
    assert_eq!(gear.changes.len(), 1);
    assert_eq!(gear.changes[0].record, blast);
    assert_eq!(gear.changes[0].stats.get("offensiveFireMin"), 100.0);
    assert_eq!(gear.changes[0].cooldown, -2.0);
    assert_eq!(
        gear.changes[0].conversions,
        [(DamageType::Aether, DamageType::Fire, 100.0)]
    );
    // Nothing of it is a conversion of the whole build.
    assert_eq!(gear.leaves(DamageType::Aether), 0.0);

    let questions = Questions {
        damage: "fire".to_string(),
        source: "spells".to_string(),
        ..Questions::default()
    };
    let plain = Weighting::of(&questions.answers().unwrap());
    let worn = plain.clone().with(&gear);
    let skill = |record: &str, field: &str| SkillNode {
        record: record.to_string(),
        kind: SkillKind::Attack,
        max_level: 1,
        stats: vec![stats(&[(field, 50.0)])],
        weapon_damage: vec![0.0],
        cooldown: 6.0,
        ..SkillNode::default()
    };
    // The skill deals aether: little for a build of fire, until the item
    // turns it into fire, adds its own and shortens the wait.
    let aether = skill(blast, "offensiveAetherMin");
    assert!(plain.skill(&aether, 1) < worn.skill(&aether, 1) / 2.0);
    let fire = SkillNode {
        cooldown: 4.0,
        stats: vec![stats(&[("offensiveFireMin", 150.0)])],
        ..skill("records/skills/playerclass05/same.dbr", "offensiveFireMin")
    };
    assert!((worn.skill(&aether, 1) - plain.skill(&fire, 1)).abs() < 1e-3);
    // What hangs on the skill is turned as well; another skill is not.
    let hangs = SkillNode {
        kind: SkillKind::Modifier,
        ..skill("records/skills/playerclass05/blast2.dbr", "offensiveAetherMin")
    };
    assert!(worn.parts_on(&hangs, Some(&aether), 1).total() > 0.0);
    assert_eq!(
        worn.parts_on(&hangs, None, 1).total(),
        plain.parts_on(&hangs, None, 1).total()
    );
    let other = skill("records/skills/playerclass05/other.dbr", "offensiveAetherMin");
    assert_eq!(worn.skill(&other, 1), plain.skill(&aether, 1));
}
