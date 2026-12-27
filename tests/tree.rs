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
