mod common;

use common::game;
use grimdawnresistor::game::GameData;
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::tree::SkillKind;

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
        ],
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
    // What the pet's skill gives is the pet's, not the character's.
    assert_eq!(heal.stats[0].get("characterLifeRegen"), 0.0);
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
