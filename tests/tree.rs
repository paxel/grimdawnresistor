mod common;

use common::game;
use grimdawnresistor::game::GameData;
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::tree::{SkillKind, SkillNode};

#[test]
fn the_masteries_are_read_with_their_skills_and_the_points_of_the_levels() {
    let mut g = game("tree-read");
    g.wizard_records();
    g.write();
    read(&g);
}

#[test]
fn pet_modifiers_are_read_and_skills_a_form_gives_are_left_out() {
    use common::{int, num, text};
    let mut g = game("tree-pets");
    let folder = "records/skills/playerclass03";
    let name = |id: &str| format!("{folder}/{id}.dbr");
    g.arz.record(
        &name("_classtree_class03"),
        &[
            ("skillName1", text(&name("_classtraining_class03"))),
            ("skillName2", text(&name("summon_raven1"))),
            ("skillName3", text(&name("summon_raven2_petmodifier"))),
            ("skillName4", text(&name("form1"))),
            ("skillName5", text(&name("form1_claws"))),
        ],
    );
    g.arz.record(
        &name("_classtraining_class03"),
        &[
            ("Class", text("Skill_Mastery")),
            ("skillDisplayName", text("tagClass03")),
            ("skillMaxLevel", int(50)),
        ],
    );
    g.arz.record(
        &name("summon_raven1"),
        &[
            ("Class", text("Skill_SpawnPet")),
            ("skillDisplayName", text("tagRaven")),
            ("skillTier", int(1)),
            ("skillMaxLevel", int(16)),
            ("petBonusName", text(&name("raven_petbonus"))),
            (
                "spawnObjects",
                common::Field::Text(vec![name("pets/raven_01"), name("pets/raven_02")]),
            ),
        ],
    );
    // The creature of each level names its own passive with that level,
    // and one that follows the level of the character.
    for (id, level) in [("pets/raven_01", "1"), ("pets/raven_02", "2")] {
        g.arz.record(
            &name(id),
            &[
                ("Class", text("Pet")),
                ("skillName1", text(&name("pets/raven_innate"))),
                ("skillLevel1", text(level)),
                ("skillName2", text(&name("pets/raven_innate"))),
                ("skillLevel2", text("charLevel*1")),
            ],
        );
    }
    g.arz.record(
        &name("pets/raven_innate"),
        &[
            ("Class", text("Skill_Passive")),
            (
                "offensiveTotalDamageModifier",
                common::Field::Float(vec![0.0, 12.0]),
            ),
        ],
    );
    g.arz.record(
        &name("raven_petbonus"),
        &[("characterLifeModifier", common::Field::Float(vec![5.0, 9.0]))],
    );
    // A modifier of a pet keeps name, tier and levels with the skill it
    // gives the pet, or with that skill's buff.
    g.arz.record(
        &name("summon_raven2_petmodifier"),
        &[
            ("Class", text("SkillSecondary_PetModifier")),
            ("petSkillName", text(&name("pets/heal1"))),
        ],
    );
    g.arz.record(
        &name("pets/heal1"),
        &[
            ("Class", text("Skill_BuffRadius")),
            ("buffSkillName", text(&name("pets/heal1_buff"))),
        ],
    );
    g.arz.record(
        &name("pets/heal1_buff"),
        &[
            ("Class", text("SkillBuff_Passive")),
            ("skillDisplayName", text("tagHeal")),
            ("skillTier", int(3)),
            ("skillMaxLevel", int(12)),
            ("characterLifeRegen", num(50.0)),
        ],
    );
    // A form brings an attack along: it takes no points of its own.
    g.arz.record(
        &name("form1"),
        &[
            ("Class", text("Skill_Shapeshift")),
            ("skillDisplayName", text("tagForm")),
            ("skillTier", int(1)),
            ("skillMaxLevel", int(16)),
            ("grantedSkills", text(&name("form1_claws"))),
        ],
    );
    g.arz.record(
        &name("form1_claws"),
        &[
            ("Class", text("Skill_AttackWeapon")),
            ("skillDisplayName", text("tagClaws")),
            ("skillMaxLevel", int(16)),
            ("weaponDamagePct", num(70.0)),
        ],
    );
    g.texts
        .push_str("tagClass03=Occultist\ntagRaven=Raven\ntagHeal=Mend Flesh\ntagForm=Form\ntagClaws=Claws\n");
    g.write();
    let data = GameData::open(&GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    })
    .unwrap();
    let masteries = data.masteries().unwrap();
    let skills = &masteries[0].skills;
    let names: Vec<&str> = skills.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(names, ["Raven", "Mend Flesh", "Form"]);
    // The attack the form gives is kept with it, at the form's levels.
    let form = &skills[2];
    assert_eq!(form.gives.len(), 1);
    assert_eq!(form.gives[0].name, "Claws");
    assert_eq!(form.gives[0].kind, SkillKind::Attack);
    assert_eq!(form.gives[0].weapon_damage, vec![70.0; 16]);
    let heal = &skills[1];
    assert_eq!(heal.kind, SkillKind::PetModifier);
    assert_eq!((heal.tier, heal.max_level, heal.parent), (3, 12, Some(0)));
    assert_eq!(
        heal.record,
        "records/skills/playerclass03/summon_raven2_petmodifier.dbr"
    );
    // What the pet's skill gives is kept with it, and that it is an aura
    // the character stands in as well.
    assert_eq!(heal.stats[0].get("characterLifeRegen"), 50.0);
    assert!(heal.shared);
    // What a skill gives all pets grows with its level.
    assert_eq!(skills[0].stats[0].get("pet:characterLifeModifier"), 5.0);
    assert_eq!(skills[0].stats[1].get("pet:characterLifeModifier"), 9.0);
    // What its own passive gives the creature is read at the level of
    // the skill, once.
    assert_eq!(skills[0].kind, SkillKind::Pet);
    assert_eq!(skills[0].creature[0].get("offensiveTotalDamageModifier"), 0.0);
    assert_eq!(skills[0].creature[1].get("offensiveTotalDamageModifier"), 12.0);
    // The raven is one pet; nothing says how many, and it stays.
    assert!(skills[0].pets.is_empty());
    assert_eq!(skills[0].lasts, 0.0);
}

#[test]
fn a_summon_with_the_characters_damage_is_read_as_what_it_does_itself() {
    use common::{Field, int, text};
    let mut g = game("tree-summon");
    let folder = "records/skills/playerclass06";
    let name = |id: &str| format!("{folder}/{id}.dbr");
    let levels = |values: &[f32]| Field::Float(values.to_vec());
    g.arz.record(
        &name("_classtree_class06"),
        &[
            ("skillName1", text(&name("_classtraining_class06"))),
            ("skillName2", text(&name("totem1"))),
            ("skillName3", text(&name("totem2_petmodifier"))),
        ],
    );
    g.arz.record(
        &name("_classtraining_class06"),
        &[
            ("Class", text("Skill_Mastery")),
            ("skillDisplayName", text("tagClass06")),
            ("skillMaxLevel", int(50)),
        ],
    );
    // The skill only places the totem: an object for each of its levels.
    g.arz.record(
        &name("totem1"),
        &[
            ("Class", text("Skill_TargetedSpawnPet")),
            ("skillDisplayName", text("tagTotem")),
            ("skillTier", int(5)),
            ("skillMaxLevel", int(2)),
            ("skillCooldownTime", levels(&[4.0])),
            (
                "spawnObjects",
                Field::Text(vec![name("pets/totem01"), name("pets/totem02")]),
            ),
        ],
    );
    // The object names its skills and their levels; the skill of the
    // modifier is there with no level.
    for (object, level) in [("pets/totem01", "1"), ("pets/totem02", "2")] {
        g.arz.record(
            &name(object),
            &[
                ("Class", text("PetPlayerScaling")),
                ("skillName1", text(&name("pets/aura"))),
                ("skillLevel1", text(level)),
                ("skillName2", text(&name("pets/heal"))),
                ("skillLevel2", text(level)),
                ("skillName3", text(&name("pets/pact"))),
                ("skillLevel3", text("0")),
                ("skillName4", text(&name("pets/immune"))),
                ("skillLevel4", text("1")),
            ],
        );
    }
    // What makes the totem immune is the totem's own.
    g.arz.record(
        &name("pets/immune"),
        &[
            ("Class", text("Skill_Passive")),
            ("defensiveFire", levels(&[100.0])),
        ],
    );
    g.arz.record(
        &name("pets/aura"),
        &[
            ("Class", text("Skill_BuffAttackRadiusToggled")),
            ("offensiveLifeMin", levels(&[25.0, 38.0])),
            ("skillTargetRadius", levels(&[5.0])),
        ],
    );
    g.arz.record(
        &name("pets/heal"),
        &[
            ("Class", text("Skill_BuffRadius")),
            ("buffSkillName", text(&name("pets/heal_buff"))),
        ],
    );
    g.arz.record(
        &name("pets/heal_buff"),
        &[
            ("Class", text("SkillBuff_Passive")),
            ("skillLifePercent", levels(&[3.0, 4.0])),
        ],
    );
    g.arz.record(
        &name("totem2_petmodifier"),
        &[
            ("Class", text("SkillSecondary_PetModifier")),
            ("petSkillName", text(&name("pets/pact"))),
        ],
    );
    g.arz.record(
        &name("pets/pact"),
        &[
            ("Class", text("Skill_BuffRadius")),
            ("buffSkillName", text(&name("pets/pact_buff"))),
        ],
    );
    g.arz.record(
        &name("pets/pact_buff"),
        &[
            ("Class", text("SkillBuff_Passive")),
            ("skillDisplayName", text("tagPact")),
            ("skillTier", int(8)),
            ("skillMaxLevel", int(2)),
            ("offensiveLifeLeechMin", levels(&[4.0, 5.0])),
            ("damageAbsorptionPercent", levels(&[6.0, 9.0])),
        ],
    );
    g.texts
        .push_str("tagClass06=Shaman\ntagTotem=Totem\ntagPact=Blood Pact\n");
    g.write();
    let data = GameData::open(&GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    })
    .unwrap();
    let masteries = data.masteries().unwrap();
    let skills = &masteries[0].skills;
    // No pet: a skill pressed now and then, with the damage and the heal
    // of the totem at each level, and its reach.
    let totem = &skills[0];
    assert_eq!((totem.name.as_str(), totem.kind), ("Totem", SkillKind::Buff));
    assert_eq!(totem.stats.len(), 2);
    assert_eq!(totem.stats[0].get("offensiveLifeMin"), 25.0);
    assert_eq!(totem.stats[1].get("offensiveLifeMin"), 38.0);
    assert_eq!(totem.stats[1].get("skillLifePercent"), 4.0);
    assert_eq!(totem.stats[1].get("offensiveLifeLeechMin"), 0.0);
    assert_eq!(totem.stats[1].get("defensiveFire"), 0.0);
    assert_eq!((totem.radius, totem.cooldown), (5.0, 4.0));
    // What its modifier gives counts for the character too.
    let pact = &skills[1];
    assert_eq!(
        (pact.name.as_str(), pact.kind, pact.parent),
        ("Blood Pact", SkillKind::Modifier, Some(0))
    );
    assert_eq!(pact.stats[1].get("offensiveLifeLeechMin"), 5.0);
    // The share of every hit a skill absorbs is read at its level.
    assert_eq!(pact.stats[1].get("damageAbsorptionPercent"), 9.0);
    // A build without pets counts both: the totem for a build about its
    // damage, the heal for one that stays alive by regeneration.
    use grimdawnresistor::rate::Weighting;
    use grimdawnresistor::wizard::Questions;
    let weights = |change: fn(&mut Questions)| {
        let mut questions = Questions::default();
        change(&mut questions);
        Weighting::of(&questions.answers().unwrap())
    };
    let vitality = weights(|q| q.damage = "vitality".to_string());
    // What the totem deals, it deals itself: that is no bonus to the hits
    // of the character.
    assert!(totem.summon);
    let parts = vitality.parts(totem, 2);
    assert!(
        parts.pressed > 0.0 && parts.bonus == 0.0 && parts.alive > 0.0 && parts.pets == 0.0,
        "{parts:?}"
    );
    // A spell that rains for some seconds is an attack, not a buff.
    assert_eq!(SkillKind::of("Skill_BuffAttackRadiusDrop"), SkillKind::Attack);
    assert_eq!(SkillKind::of("Skill_BuffSelfDuration"), SkillKind::Buff);
    let regeneration = weights(|q| q.survive = "regeneration".to_string());
    assert!(regeneration.parts(totem, 2).alive > weights(|_| {}).parts(totem, 2).alive);
    assert!(vitality.skill(pact, 2) > 0.0);
}

fn read(g: &common::TestGame) {
    let data = GameData::open(&GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    })
    .unwrap();
    let masteries = data.masteries().unwrap();
    let names: Vec<&str> = masteries.iter().map(|mastery| mastery.name.as_str()).collect();
    assert_eq!(names, ["Soldier", "Rogue"]);
    let soldier = &masteries[0];
    assert_eq!(soldier.max_level, 50);
    assert_eq!(soldier.bar.len(), 50);
    assert_eq!(soldier.bar[0].get("characterLife"), 20.0);
    // A record the tree names twice is one skill.
    assert_eq!(soldier.skills.len(), 1);
    let swing = &soldier.skills[0];
    assert_eq!(swing.name, "Swing");
    assert_eq!(swing.kind, SkillKind::Attack);
    assert_eq!((swing.tier, swing.max_level, swing.mastery_level()), (1, 10, 1));
    assert_eq!(swing.stats.len(), 10);
    assert_eq!(swing.stats[9].get("offensivePhysicalMin"), 100.0);
    assert_eq!(swing.weapon_damage[0], 120.0);
    assert_eq!(masteries[1].skills[0].kind, SkillKind::Passive);

    assert_eq!(data.skill_points().unwrap(), vec![3; 99]);
    assert_eq!(data.devotion_points().unwrap(), 55);
    let constellations = data.constellations().unwrap();
    assert_eq!(constellations.len(), 1);
    let bat = &constellations[0];
    assert_eq!(bat.name, "Bat");
    assert_eq!(bat.stars.len(), 2);
    assert_eq!(bat.stars[0].link, None);
    assert_eq!(bat.stars[1].link, Some(0));
    assert_eq!(bat.stars[0].stats.get("offensivePhysicalModifier"), 20.0);
    let power = bat.stars[1].power.as_ref().expect("a power");
    assert_eq!(power.name, "Twin Fangs");
    assert_eq!(power.trigger, grimdawnresistor::devotion::Trigger::Attack);
    assert_eq!(power.stats.get("offensivePhysicalMin"), 100.0);
}

#[test]
fn a_modifier_of_a_debuff_is_on_the_enemy_and_a_weapon_proc_knows_its_share() {
    use common::{Field, int, text};
    use grimdawnresistor::rate::Weighting;
    use grimdawnresistor::wizard::Questions;
    let mut g = game("tree-debuff");
    let folder = "records/skills/playerclass03";
    let name = |id: &str| format!("{folder}/{id}.dbr");
    g.arz.record(
        &name("_classtree_class03"),
        &[
            ("skillName1", text(&name("_classtraining_class03"))),
            ("skillName2", text(&name("curse1"))),
            ("skillName3", text(&name("curse2"))),
            ("skillName4", text(&name("strike1"))),
        ],
    );
    g.arz.record(
        &name("_classtraining_class03"),
        &[
            ("Class", text("Skill_Mastery")),
            ("skillDisplayName", text("tagClass03")),
            ("skillMaxLevel", int(50)),
        ],
    );
    g.arz.record(
        &name("curse1"),
        &[
            ("Class", text("Skill_AttackBuffRadius")),
            ("buffSkillName", text(&name("curse1_buff"))),
        ],
    );
    g.arz.record(
        &name("curse1_buff"),
        &[
            ("Class", text("SkillBuff_Debuf")),
            ("skillDisplayName", text("tagCurse")),
            ("skillTier", int(1)),
            ("skillMaxLevel", int(2)),
            ("defensivePhysical", Field::Float(vec![-5.0, -8.0])),
        ],
    );
    g.arz.record(
        &name("curse2"),
        &[
            ("Class", text("Skill_Modifier")),
            ("skillDisplayName", text("tagWeak")),
            ("skillTier", int(2)),
            ("skillMaxLevel", int(2)),
            ("defensiveChaos", Field::Float(vec![-3.0, -6.0])),
            ("characterDefensiveAbility", Field::Float(vec![-15.0, -30.0])),
        ],
    );
    g.arz.record(
        &name("strike1"),
        &[
            ("Class", text("Skill_WPAttack_BasicAttack")),
            ("skillDisplayName", text("tagStrike")),
            ("skillTier", int(1)),
            ("skillMaxLevel", int(2)),
            ("skillChanceWeight", Field::Float(vec![10.0, 20.0])),
            ("characterLifeModifier", Field::Float(vec![10.0, 20.0])),
        ],
    );
    g.texts
        .push_str("tagClass03=Occultist\ntagCurse=Curse\ntagWeak=Weakness\ntagStrike=Strike\n");
    g.write();
    let data = GameData::open(&GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    })
    .unwrap();
    let masteries = data.masteries().unwrap();
    let skills = &masteries[0].skills;
    let (curse, weak, strike) = (&skills[0], &skills[1], &skills[2]);
    assert_eq!((curse.name.as_str(), weak.name.as_str()), ("Curse", "Weakness"));
    // The modifier's values are the enemy's, not the character's.
    assert_eq!(weak.parent, Some(0));
    assert_eq!(weak.stats[1].get("characterDefensiveAbility"), 0.0);
    assert_eq!(weak.stats[1].get("enemy:characterDefensiveAbility"), -30.0);
    assert_eq!(weak.stats[1].get("enemy:defensiveChaos"), -6.0);
    assert!(curse.share_of_hits.is_empty());
    assert_eq!(strike.share_of_hits, [0.1, 0.2]);

    let weights = |change: fn(&mut Questions)| {
        let mut questions = Questions::default();
        change(&mut questions);
        Weighting::of(&questions.answers().unwrap())
    };
    // The resistance the enemy loses counts for the build's damage type,
    // for a build of pets as much as for one that hits by itself.
    let chaos = weights(|q| q.damage = "chaos".to_string());
    let pets = weights(|q| {
        q.damage = "chaos".to_string();
        q.source = "pets".to_string();
    });
    let fire = weights(|q| q.damage = "fire".to_string());
    assert!(chaos.parts(weak, 2).bonus > fire.parts(weak, 2).bonus);
    assert!(
        fire.parts(weak, 2).bonus > 0.0,
        "the defence the enemy loses counts"
    );
    assert_eq!(pets.parts(weak, 2).bonus, chaos.parts(weak, 2).bonus);
    // What comes with a weapon proc is there for its share of the hits,
    // and for a build without weapon hits not at all.
    let life = weights(|q| q.survive = "life".to_string());
    let always = SkillNode {
        share_of_hits: Vec::new(),
        ..strike.clone()
    };
    let part = life.parts(strike, 2).alive;
    assert!(part > 0.0);
    assert!((part - 0.2 * life.parts(&always, 2).alive).abs() < 1e-3);
    assert_eq!(pets.parts(strike, 2).alive, 0.0);
}

#[test]
fn a_modifier_of_two_forms_knows_the_one_that_comes_after_it_in_the_tree() {
    use common::{Field, int, text};
    let mut g = game("tree-hangs");
    let folder = "records/skills/playerclass03";
    let name = |id: &str| format!("{folder}/{id}.dbr");
    g.arz.record(
        &name("_classtree_class03"),
        &[
            ("skillName1", text(&name("_classtraining_class03"))),
            ("skillName2", text(&name("raven1"))),
            ("skillName3", text(&name("fury"))),
            ("skillName4", text(&name("wolf1"))),
        ],
    );
    g.arz.record(
        &name("_classtraining_class03"),
        &[
            ("Class", text("Skill_Mastery")),
            ("skillDisplayName", text("tagClass03")),
            ("skillMaxLevel", int(50)),
        ],
    );
    for (id, tag) in [("raven1", "tagRaven"), ("wolf1", "tagWolf")] {
        g.arz.record(
            &name(id),
            &[
                ("Class", text("Skill_Shapeshift")),
                ("skillDisplayName", text(tag)),
                ("skillMaxLevel", int(16)),
            ],
        );
    }
    g.arz.record(
        &name("fury"),
        &[
            ("Class", text("Skill_Modifier")),
            ("skillDisplayName", text("tagFury")),
            ("skillMaxLevel", int(12)),
            (
                "skillDependancy",
                Field::Text(vec![name("raven1"), name("wolf1")]),
            ),
        ],
    );
    g.texts
        .push_str("tagClass03=Berserker\ntagRaven=Raven\ntagWolf=Wolf\ntagFury=Fury\n");
    g.write();
    let data = GameData::open(&GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    })
    .unwrap();
    let masteries = data.masteries().unwrap();
    let fury = &masteries[0].skills[1];
    assert_eq!(fury.name, "Fury");
    // It hangs on the first form, and can hang on the second, which the
    // tree names after it.
    assert_eq!((fury.parent, fury.also.as_slice()), (Some(0), &[2][..]));
}

#[test]
fn an_attack_that_builds_charges_is_no_movement() {
    use common::{int, text};
    let mut g = game("tree-moves");
    let folder = "records/skills/playerclass01";
    let name = |id: &str| format!("{folder}/{id}.dbr");
    g.arz.record(
        &name("_classtree_class01"),
        &[
            ("skillName1", text(&name("_classtraining_class01"))),
            ("skillName2", text(&name("rush"))),
            ("skillName3", text(&name("fervor"))),
        ],
    );
    g.arz.record(
        &name("_classtraining_class01"),
        &[
            ("Class", text("Skill_Mastery")),
            ("skillDisplayName", text("tagClass01")),
            ("skillMaxLevel", int(50)),
        ],
    );
    for (id, class, tag) in [
        ("rush", "Skill_AttackWeaponCharge", "tagRush"),
        ("fervor", "Skill_WeaponPool_ChargedScaling", "tagFervor"),
    ] {
        g.arz.record(
            &name(id),
            &[
                ("Class", text(class)),
                ("skillDisplayName", text(tag)),
                ("skillMaxLevel", int(16)),
            ],
        );
    }
    g.texts
        .push_str("tagClass01=Soldier\ntagRush=Rush\ntagFervor=Fervor\n");
    g.write();
    let data = GameData::open(&GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    })
    .unwrap();
    let masteries = data.masteries().unwrap();
    let moves: Vec<(&str, bool)> = masteries[0]
        .skills
        .iter()
        .map(|skill| (skill.name.as_str(), skill.moves))
        .collect();
    assert_eq!(moves, [("Rush", true), ("Fervor", false)]);
}

#[test]
fn constellations_that_share_a_name_are_told_apart_by_what_they_give() {
    use common::{int, text};
    let mut g = game("tree-crossroads");
    g.wizard_records();
    for (number, affinity) in [(2, "Chaos"), (3, "Order")] {
        let button = format!("records/ui/skills/devotion/cross_{number}.dbr");
        let star = format!("records/skills/devotion/cross_{number}.dbr");
        g.arz.record(
            &format!("records/ui/skills/devotion/constellations/constellation{number:02}.dbr"),
            &[
                ("constellationDisplayTag", text("tagCross")),
                ("affinityGivenName1", text(affinity)),
                ("affinityGiven1", int(1)),
                ("devotionButton1", text(&button)),
            ],
        );
        g.arz.record(&button, &[("skillName", text(&star))]);
        g.arz.record(&star, &[("Class", text("Skill_Passive"))]);
    }
    g.texts.push_str("tagCross=Crossroads\n");
    g.write();
    let data = GameData::open(&GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    })
    .unwrap();
    let names: Vec<String> = data
        .constellations()
        .unwrap()
        .into_iter()
        .map(|constellation| constellation.name)
        .collect();
    // The one that is alone keeps its name.
    assert_eq!(names, ["Bat", "Crossroads (Chaos)", "Crossroads (Order)"]);
}
