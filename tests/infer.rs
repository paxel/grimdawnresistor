mod common;

use grimdawnresistor::form::FieldId;
use grimdawnresistor::guide::Tables;
use grimdawnresistor::infer::described;
use grimdawnresistor::infer::{Evidence, Reading, readings};
use grimdawnresistor::item::{ItemKind, Stats};
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::tree::{Mastery, SkillKind, SkillNode};
use grimdawnresistor::wizard::Questions;

fn stats(values: &[(&str, f32)]) -> Stats {
    let mut stats = Stats::default();
    for (field, amount) in values {
        stats.add(field, *amount);
    }
    stats
}

/// A skill of ten levels that gives `per_level` of `field` a level.
fn skill(name: &str, kind: SkillKind, weapon: f32, field: &str, per_level: f32) -> SkillNode {
    SkillNode {
        record: format!("records/skills/{}.dbr", name.to_lowercase()),
        name: name.to_string(),
        kind,
        tier: 1,
        max_level: 10,
        stats: (1..=10)
            .map(|level| stats(&[(field, per_level * level as f32)]))
            .collect(),
        weapon_damage: vec![weapon; 10],
        ..SkillNode::default()
    }
}

fn tables() -> Tables {
    let swing = skill("Swing", SkillKind::Attack, 100.0, "offensivePhysicalMin", 2.0);
    let cleave = SkillNode {
        parent: Some(0),
        ..skill("Cleave", SkillKind::Modifier, 0.0, "offensivePhysicalMin", 1.0)
    };
    let bolt = skill("Bolt", SkillKind::Attack, 0.0, "offensiveFireMin", 5.0);
    let fury = skill("Fury", SkillKind::Passive, 0.0, "offensivePhysicalModifier", 10.0);
    let wolf = skill("Wolf", SkillKind::Pet, 0.0, "petBonusLife", 1.0);
    let beast = SkillNode {
        gives: vec![skill(
            "Claws",
            SkillKind::Attack,
            120.0,
            "offensivePhysicalMin",
            1.0,
        )],
        ..skill("Beast", SkillKind::Buff, 0.0, "characterLife", 10.0)
    };
    Tables {
        masteries: vec![Mastery {
            record: "records/skills/soldier.dbr".to_string(),
            name: "Soldier".to_string(),
            max_level: 50,
            bar: (1..=50)
                .map(|level| stats(&[("characterLife", 20.0 * level as f32)]))
                .collect(),
            skills: vec![swing, cleave, bolt, fury, wolf, beast],
        }],
        constellations: Vec::new(),
        skill_points: Vec::new(),
        devotion_points: 0,
    }
}

fn points(list: &[(&str, u32)]) -> Vec<(String, u32)> {
    list.iter()
        .map(|(name, points)| (format!("records/skills/{name}.dbr"), *points))
        .collect()
}

fn hand(name: &str, kind: ItemKind) -> Option<(String, ItemKind)> {
    Some((name.to_string(), kind))
}

fn of(readings: &[Reading], id: FieldId) -> (&str, &str) {
    let reading = readings
        .iter()
        .find(|reading| reading.id == id)
        .unwrap_or_else(|| panic!("nothing read for {id:?}"));
    (&reading.value, &reading.reason)
}

#[test]
fn a_character_that_is_played_shows_its_build() {
    let evidence = Evidence {
        skills: points(&[
            ("soldier", 20),
            ("swing", 10),
            ("cleave", 6),
            ("bolt", 3),
            ("fury", 5),
        ]),
        gear: stats(&[
            ("offensiveSlowBleedingModifier", 60.0),
            ("offensiveFireModifier", 10.0),
            ("offensiveTotalDamageModifier", 30.0),
            ("characterLifeRegen", 20.0),
        ]),
        hands: [hand("Axe", ItemKind::OneHand), hand("Board", ItemKind::Shield)],
        other_hands: [hand("Maul", ItemKind::TwoHand), None],
    };
    let read = readings(&tables(), &evidence);
    assert_eq!(
        of(&read, FieldId::BuildMasteries),
        (
            "soldier",
            "the masteries the character has taken: Soldier with 20 points"
        )
    );
    assert_eq!(
        of(&read, FieldId::BuildWeapons),
        ("shield", "the weapon set in hand holds Axe and Board")
    );
    assert_eq!(
        of(&read, FieldId::BuildSecondWeapons),
        ("two-hand", "the other weapon set holds Maul")
    );
    // A modifier counts for the skill it hangs on; a passive is no source.
    assert_eq!(
        of(&read, FieldId::BuildSource),
        (
            "melee",
            "most skill points for dealing damage are in attacks with a melee weapon: 16 (Swing 16)"
        )
    );
    assert_eq!(
        of(&read, FieldId::BuildSecondSource),
        (
            "",
            "no other source has a third of the points of the main one; spells come next with 3"
        )
    );
    // What counts for every damage type alike says nothing about the
    // type. The skills deal 26 physical and 15 fire: a type they deal
    // counts for more, and a type they do not deal is no main one.
    assert_eq!(
        of(&read, FieldId::BuildDamage),
        (
            "physical",
            "the types with the largest bonus of skills, devotion and gear among those the skills deal: \
             physical +50 % and 63 % of what the skills deal"
        )
    );
    assert_eq!(
        of(&read, FieldId::BuildSecondDamage),
        (
            "bleeding",
            "the types that come next: bleeding +60 %; next is fire +10 % and 37 % of what the skills deal"
        )
    );
    // What is read are answers, with one mastery too.
    let mut questions = Questions::default();
    questions.take(&read);
    questions.answers().unwrap();
    // The bar gives 400 life, the gear 20 regeneration a second.
    let (way, reason) = of(&read, FieldId::BuildSurvive);
    assert_eq!(way, "life");
    assert!(
        reason.ends_with("counts most for life; rated: life 20, regeneration 20"),
        "{reason}"
    );
    assert_eq!(of(&read, FieldId::BuildSecondSurvive).0, "regeneration");
    // What a savegame does not show is not read.
    assert!(read.iter().all(|reading| !matches!(
        reading.id,
        FieldId::BuildStyle | FieldId::BuildFocus | FieldId::BuildContent | FieldId::BuildKeep
    )));
}

#[test]
fn the_source_is_where_the_points_are_and_a_form_fights_up_close() {
    let pistol = [hand("Pistol", ItemKind::Ranged1h), None];
    // An attack with the weapon is ranged with a gun in the main hand,
    // and the pets come second with a third of its points.
    let evidence = Evidence {
        skills: points(&[("swing", 10), ("wolf", 4)]),
        hands: pistol.clone(),
        ..Evidence::default()
    };
    let read = readings(&tables(), &evidence);
    assert_eq!(of(&read, FieldId::BuildSource).0, "ranged");
    assert_eq!(
        of(&read, FieldId::BuildSecondSource),
        ("pets", "pets come next with 4 skill points (Wolf 4)")
    );
    // One hand alone names no setup.
    assert!(read.iter().all(|reading| reading.id != FieldId::BuildWeapons));
    // A form fights with the attacks it gives, whatever the hands hold.
    let evidence = Evidence {
        skills: points(&[("beast", 8), ("bolt", 2)]),
        hands: pistol,
        ..Evidence::default()
    };
    let read = readings(&tables(), &evidence);
    assert_eq!(
        of(&read, FieldId::BuildSource),
        (
            "melee",
            "most skill points for dealing damage are in attacks with a melee weapon: 8 (Beast 8)"
        )
    );
    // The attack the form gives is the one that is held down.
    assert_eq!(
        of(&read, FieldId::BuildMainAttack),
        ("Claws", "the attack the stance gives: Claws of Beast")
    );
    // And the form it has points in is its stance.
    assert_eq!(
        of(&read, FieldId::BuildStance),
        (
            "Beast",
            "the form the character has points in: Beast with 8 points"
        )
    );
}

#[test]
fn a_character_that_shows_nothing_keeps_the_answers_it_has() {
    let read = readings(&tables(), &Evidence::default());
    assert_eq!(
        of(&read, FieldId::BuildMasteries),
        ("propose", "the character has taken no mastery yet")
    );
    assert_eq!(
        of(&read, FieldId::BuildSecondWeapons),
        ("", "the other weapon set holds nothing")
    );
    assert_eq!(
        of(&read, FieldId::BuildStance),
        ("", "the character has no point in a form")
    );
    assert_eq!(
        of(&read, FieldId::BuildMainAttack),
        ("", "the character has no point in an attack that is held down")
    );
    assert_eq!(read.len(), 4);
}

#[test]
fn what_was_read_fills_the_answers_until_the_player_changes_a_field() {
    let mut questions = Questions {
        buttons: "3".to_string(),
        ..Questions::default()
    };
    assert!(!questions.described);
    let read = vec![
        Reading {
            id: FieldId::BuildDamage,
            value: "fire,burn".to_string(),
            reason: "because".to_string(),
        },
        Reading {
            id: FieldId::BuildSource,
            value: "spells".to_string(),
            reason: "the points".to_string(),
        },
    ];
    questions.take(&read);
    assert!(questions.described);
    assert_eq!(questions.damage, "fire,burn");
    assert_eq!(questions.source, "spells");
    // What was not read stays.
    assert_eq!(questions.buttons, "3");
    assert_eq!(questions.reason(FieldId::BuildDamage), Some("because"));
    assert_eq!(questions.reason(FieldId::BuildSurvive), None);
    assert_eq!(questions.reason(FieldId::BuildStyle), None);
    // A changed field is the player's: its reading goes, the other stays.
    questions.damage = "fire".to_string();
    assert_eq!(questions.reason(FieldId::BuildDamage), None);
    questions.forget_changed();
    assert_eq!(questions.read.len(), 1);
    assert_eq!(questions.reason(FieldId::BuildSource), Some("the points"));
    // The answers are still answers, and are kept as they are written.
    questions.answers().unwrap();
    let written = toml::to_string(&questions).unwrap();
    let back: Questions = toml::from_str(&written).unwrap();
    assert_eq!(back, questions);
}

#[test]
fn the_command_line_works_from_the_kept_description_and_saves_nothing() {
    let (folders, env) = common::machine("infer-described");
    let paths = GamePaths::locate(&folders, &env).unwrap();
    let file = env.characters_file().unwrap();
    // Nothing is kept: the character is read, and no file is written.
    let build = described(Some(&file), &paths, "Hero", &[]).unwrap();
    assert!(build.described);
    assert_eq!(
        build.reason(FieldId::BuildSecondWeapons),
        Some("the other weapon set holds nothing")
    );
    assert!(!file.exists());

    // What is kept is taken, whatever the case of the name.
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let kept = "[characters.Hero.build]\ndamage = \"fire,burn\"\nsurvive = \"life\"\ndescribed = true\n";
    std::fs::write(&file, kept).unwrap();
    let build = described(Some(&file), &paths, "hero", &[]).unwrap();
    assert_eq!(build.damage, "fire,burn");
    assert_eq!(build.survive, "life");
    // Answers kept from before there was a stance have only that read.
    assert_eq!(build.read.keys().collect::<Vec<_>>(), ["main_attack", "stance"]);
    assert!(build.stance_known && build.main_attack_known);
    // Answers that have their stance get only the main attack read.
    std::fs::write(&file, format!("{kept}stance_known = true\nstance = \"Bear\"\n")).unwrap();
    let build = described(Some(&file), &paths, "hero", &[]).unwrap();
    assert_eq!(build.read.keys().collect::<Vec<_>>(), ["main_attack"]);
    assert_eq!(build.stance, "Bear");
    // Once the stance is known, nothing is read.
    std::fs::write(
        &file,
        format!("{kept}stance_known = true\nmain_attack_known = true\n"),
    )
    .unwrap();
    let build = described(Some(&file), &paths, "hero", &[]).unwrap();
    assert!(build.read.is_empty());
    std::fs::write(&file, kept).unwrap();

    // The answers of the run come on top, for this run alone.
    let given = [
        (FieldId::BuildDamage, "cold".to_string()),
        (FieldId::BuildStyle, "3".to_string()),
    ];
    let build = described(Some(&file), &paths, "Hero", &given).unwrap();
    assert_eq!(build.damage, "cold");
    assert_eq!(build.buttons, "3");
    assert_eq!(build.survive, "life");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), kept);

    // A character that is not there is said to be missing.
    let error = described(Some(&file), &paths, "Nobody", &[]).unwrap_err();
    assert!(error.to_string().contains("Nobody"), "{error}");
}

#[test]
fn what_the_attack_of_the_stance_deals_is_a_damage_type_of_the_build() {
    // The character has gathered a bonus for fire alone; the claws of
    // its form deal physical damage.
    let evidence = Evidence {
        skills: points(&[("beast", 8), ("bolt", 2)]),
        gear: stats(&[("offensiveFireModifier", 50.0)]),
        ..Evidence::default()
    };
    let read = readings(&tables(), &evidence);
    assert_eq!(of(&read, FieldId::BuildStance).0, "Beast");
    assert_eq!(of(&read, FieldId::BuildDamage).0, "fire");
    let (second, reason) = of(&read, FieldId::BuildSecondDamage);
    assert_eq!(second, "physical");
    assert!(
        reason.ends_with("; physical: the attack of the stance, Claws deals 8 physical damage at level 8"),
        "{reason}"
    );
    // Without the form nothing of it is read.
    let evidence = Evidence {
        skills: points(&[("bolt", 2)]),
        gear: stats(&[("offensiveFireModifier", 50.0)]),
        ..Evidence::default()
    };
    assert_eq!(
        of(&readings(&tables(), &evidence), FieldId::BuildSecondDamage).0,
        ""
    );
}

#[test]
fn what_a_build_deals_is_measured_from_its_skills_and_the_weapon() {
    use grimdawnresistor::damage::DamageType;
    use grimdawnresistor::gear::Gear;
    use grimdawnresistor::infer::shares;
    let tables = tables();
    // Nothing is dealt without points.
    assert!(shares(&tables, &[], &Gear::default()).is_empty());
    // A spell alone deals its own type.
    let bolt = points(&[("bolt", 3)]);
    assert_eq!(
        shares(&tables, &bolt, &Gear::default()),
        [(DamageType::Fire, 1.0)]
    );
    // An attack with the weapon deals what the gear gives it, too.
    let both = points(&[("swing", 10), ("bolt", 3)]);
    let bare = shares(&tables, &both, &Gear::default());
    let armed = Gear {
        stats: stats(&[("offensivePhysicalMin", 300.0), ("offensiveColdMin", 30.0)]),
        ..Gear::default()
    };
    let worn = shares(&tables, &both, &armed);
    let part = |shares: &[(DamageType, f32)], kind: DamageType| {
        shares
            .iter()
            .find(|(have, _)| *have == kind)
            .map_or(0.0, |(_, share)| *share)
    };
    assert!((worn.iter().map(|(_, share)| share).sum::<f32>() - 1.0).abs() < 1e-5);
    assert!(part(&worn, DamageType::Physical) > part(&bare, DamageType::Physical));
    assert!(part(&worn, DamageType::Cold) > 0.0);
    assert_eq!(part(&bare, DamageType::Cold), 0.0);
    // What the gear converts is dealt as the type it becomes.
    let mut turned = armed.clone();
    turned.convert(DamageType::Physical, DamageType::Chaos, 100.0);
    let turned = shares(&tables, &both, &turned);
    assert_eq!(part(&turned, DamageType::Physical), 0.0);
    assert!((part(&turned, DamageType::Chaos) - part(&worn, DamageType::Physical)).abs() < 1e-5);
}

#[test]
fn the_main_attack_has_its_part_in_what_a_build_deals() {
    use grimdawnresistor::damage::DamageType;
    use grimdawnresistor::gear::Gear;
    use grimdawnresistor::infer::dealt;
    let tables = tables();
    let both = points(&[("swing", 10), ("bolt", 3)]);
    let armed = Gear {
        stats: stats(&[("offensivePhysicalMin", 300.0)]),
        ..Gear::default()
    };
    // The attack with the most points is held down: the weapon is its.
    let found = dealt(&tables, &both, &armed, None);
    assert_eq!(found.attack.as_deref(), Some("Swing"));
    let held: f32 = found.held.iter().map(|(_, part)| part).sum();
    assert!(held > 0.5 && held < 1.0, "{held}");
    assert_eq!(found.hit, held);
    assert!(found.held.iter().all(|(kind, _)| *kind == DamageType::Physical));
    // A named attack is the one; a spell does not hit with the weapon.
    let named = dealt(&tables, &both, &armed, Some("bolt"));
    assert_eq!(named.attack.as_deref(), Some("Bolt"));
    assert_eq!(named.hit, 0.0);
    // The swing still deals what it deals by itself; the bolt's part is
    // all the fire.
    assert_eq!(named.shares.len(), 2);
    let fire = named
        .shares
        .iter()
        .find(|(kind, _)| *kind == DamageType::Fire)
        .unwrap()
        .1;
    assert_eq!(named.held, [(DamageType::Fire, fire)]);
}
