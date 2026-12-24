mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use common::{character, game, int, item, num, text};
use grimdawnresistor::damage::{DamageGoal, DamageType, Weights};
use grimdawnresistor::item::Slot;
use grimdawnresistor::optimize::Mode;
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::report::{self, Options};
use grimdawnresistor::resist::{Difficulty, ResistGoal, Resistance};

fn options(character: &str) -> Options {
    Options {
        character: character.to_string(),
        mode: Mode::Damage,
        resist: ResistGoal {
            resistances: vec![Resistance::Fire, Resistance::Cold],
            difficulty: Difficulty::Normal,
            overcap: 0.0,
            target: None,
            base: BTreeMap::new(),
        },
        damage: DamageGoal {
            types: vec![DamageType::Fire],
            weights: Weights::default(),
        },
        weapons: None,
        locked: Vec::new(),
        replace_components: false,
        time_limit: Duration::from_secs(10),
    }
}

/// A hero with a weak helm and good boots, a better helm in the shared
/// stash, a ring in the bag of a mule and a loose component.
fn installation(name: &str) -> GamePaths {
    let mut g = game(name);
    let old_helm = g.gear(
        "oldhelm",
        "ArmorProtective_Head",
        "Old Helm",
        &[("defensiveFire", num(5.0))],
    );
    let fire_helm = g.gear(
        "firehelm",
        "ArmorProtective_Head",
        "Fire Helm",
        &[("defensiveFire", num(40.0))],
    );
    let boots = g.gear(
        "boots",
        "ArmorProtective_Feet",
        "Good Boots",
        &[("defensiveCold", num(30.0))],
    );
    let ring = g.gear(
        "ring",
        "ArmorJewelry_Ring",
        "Hot Ring",
        &[("defensiveFire", num(10.0)), ("offensiveFireModifier", num(25.0))],
    );
    let ember = g.attachment(
        "ember",
        "ItemRelic",
        "Ember",
        &[
            ("completedRelicLevel", int(1)),
            ("feet", int(1)),
            ("defensiveFire", num(8.0)),
        ],
    );
    g.write();

    let mut hero = character("Hero");
    hero.level = 30;
    hero.gear[0] = item(&old_helm);
    hero.gear[4] = item(&boots);
    hero.write(&g.save_dir());
    let mut mule = character("Mule");
    let mut stored = item(&ring);
    stored.x = 2;
    stored.y = 3;
    mule.bags[0].push(stored);
    mule.write(&g.save_dir());
    let mut hardcore = character("Daredevil");
    hardcore.hardcore = true;
    hardcore.bags[0].push(item(&fire_helm));
    hardcore.write(&g.save_dir());
    common::write_shared_stash(&g.save_dir(), &[vec![], vec![item(&fire_helm), item(&ember)]]);

    GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    }
}

#[test]
fn the_report_says_what_to_move_from_where_and_what_it_brings() {
    let paths = installation("report-swap");
    let text = report::run(&paths, &options("hero")).unwrap();
    println!("{text}");
    let line = |start: &str| {
        text.lines()
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no line starting with {start}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert!(
        text.starts_with(
            "Hero, level 30: resistances first, damage second, skills third; difficulty normal\n"
        )
    );
    assert_eq!(
        line("head"),
        "head swap Fire Helm (instead of Old Helm) shared stash tab 2, column 1 row 1"
    );
    assert_eq!(line("feet"), "feet keep Good Boots");
    assert_eq!(line("ring1"), "ring1 swap Hot Ring Mule, bag 1, column 3 row 4");
    assert_eq!(line("amulet"), "amulet - empty");
    assert_eq!(line("  feet"), "feet Ember shared stash tab 2, column 1 row 1");
    assert_eq!(line("fire"), "fire 5 58 80");
    assert_eq!(line("cold"), "cold 30 30 80");
    assert_eq!(
        line("Resistance points"),
        "Resistance points missing to cap: 125 before, 72 after"
    );
    assert_eq!(line("Damage score"), "Damage score: 0 before, 25 after");
    assert!(text.contains("No better set exists among these items."));
    // The hardcore character's helm is out of reach: only one Fire Helm exists.
    assert!(text.starts_with("Hero") && text.contains("Chosen from 4 items and 1 loose components."));
}

#[test]
fn locked_slots_and_the_mode_show_in_the_report() {
    let paths = installation("report-locked");
    let mut options = options("Hero");
    options.locked = vec![Slot::Head];
    options.mode = Mode::Skills;
    let text = report::run(&paths, &options).unwrap();
    assert!(text.contains("resistances first, skills second, damage third"));
    assert!(
        text.lines()
            .any(|l| l.starts_with("head") && l.contains("keep (locked)") && l.contains("Old Helm"))
    );
}

#[test]
fn a_set_that_is_already_the_best_says_so() {
    let paths = installation("report-best");
    let mut options = options("Mule");
    options.resist.resistances = vec![Resistance::Stun];
    options.damage.types = vec![DamageType::Cold];
    let text = report::run(&paths, &options).unwrap();
    assert!(text.contains("Nothing to change: the character already wears the best set."));
}

#[test]
fn an_unknown_character_is_an_error_that_names_the_known_ones() {
    let paths = installation("report-unknown");
    let error = report::run(&paths, &options("Nobody")).unwrap_err().to_string();
    assert!(error.contains("no character named Nobody"));
    assert!(error.contains("Hero") && error.contains("Mule"));
    let mut names = report::character_names(&paths).unwrap();
    names.sort();
    assert_eq!(names, vec!["Daredevil", "Hero", "Mule"]);
}

#[test]
fn every_installed_character_gets_a_report() {
    let (Some(game_dir), Some(save_dir)) = (common::real_game_dir(), common::real_save_dir()) else {
        return;
    };
    let paths = GamePaths { game_dir, save_dir };
    for name in report::character_names(&paths).unwrap() {
        let mut options = options(&name);
        options.resist = ResistGoal::default();
        options.time_limit = Duration::from_secs(5);
        let text = report::run(&paths, &options).unwrap();
        assert!(text.starts_with(&name), "{text}");
        assert!(text.contains("Resistance points missing to cap:"), "{text}");
    }
}

/// A hero with points in a pet skill, a buff and a mastery; helms that raise
/// the pet skill, the whole mastery, and a skill without points.
fn skilled_installation(name: &str) -> GamePaths {
    let mut g = game(name);
    let mastery = "records/skills/playerclass03/_classtraining_class03.dbr";
    let hound = "records/skills/playerclass03/summon_hound1.dbr";
    let blood = "records/skills/playerclass03/blood1.dbr";
    let curse = "records/skills/playerclass03/curse1.dbr";
    g.arz.record(
        mastery,
        &[("Class", text("Skill_Mastery")), ("skillMaxLevel", int(50))],
    );
    g.arz.record(
        hound,
        &[
            ("Class", text("Skill_TargetedSpawnPet")),
            ("skillDisplayName", text("tag_hound")),
            ("skillMaxLevel", int(16)),
            ("skillUltimateLevel", int(26)),
        ],
    );
    // A buff keeps its name and levels in the record it points to.
    g.arz.record(
        blood,
        &[
            ("Class", text("Skill_BuffRadius")),
            (
                "buffSkillName",
                text("records/skills/playerclass03/blood1_buff.dbr"),
            ),
        ],
    );
    g.arz.record(
        "records/skills/playerclass03/blood1_buff.dbr",
        &[
            ("Class", text("SkillBuff_Passive")),
            ("skillDisplayName", text("tag_blood")),
            ("skillMaxLevel", int(16)),
            ("skillUltimateLevel", int(17)),
        ],
    );
    g.arz.record(
        curse,
        &[
            ("Class", text("Skill_AttackBuffRadius")),
            ("skillDisplayName", text("tag_curse")),
            ("skillUltimateLevel", int(22)),
        ],
    );
    g.texts
        .push_str("tag_hound=Summon Hound\ntag_blood=Blood Rite\ntag_curse=Curse\n");
    let plain = g.gear(
        "plain",
        "ArmorProtective_Head",
        "Plain Helm",
        &[("offensiveFireModifier", num(40.0))],
    );
    let hound_helm = g.gear(
        "houndhelm",
        "ArmorProtective_Head",
        "Hound Helm",
        &[
            ("augmentSkillName1", text(hound)),
            ("augmentSkillLevel1", int(2)),
            ("modifiedSkillName1", text(blood)),
        ],
    );
    // +3 to a skill without points is worth nothing.
    let curse_helm = g.gear(
        "cursehelm",
        "ArmorProtective_Head",
        "Curse Helm",
        &[
            ("augmentSkillName1", text(curse)),
            ("augmentSkillLevel1", int(3)),
            ("offensiveFireModifier", num(30.0)),
        ],
    );
    let boots = g.gear(
        "boots",
        "ArmorProtective_Feet",
        "Boots",
        &[("defensiveFire", num(10.0))],
    );
    let of_the_pack = g.affix(
        "pack",
        "of the Pack",
        &[
            ("augmentMasteryName1", text(mastery)),
            ("augmentMasteryLevel1", int(2)),
        ],
    );
    g.write();

    let mut hero = character("Hero");
    hero.gear[0] = item(&plain);
    hero.skills = vec![
        (mastery.to_string(), 20, true),
        (hound.to_string(), 10, true),
        (blood.to_string(), 16, true),
    ];
    hero.write(&g.save_dir());
    common::write_shared_stash(
        &g.save_dir(),
        &[vec![
            item(&hound_helm),
            item(&curse_helm),
            item(&boots).suffix(&of_the_pack),
        ]],
    );
    GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    }
}

#[test]
fn the_skills_mode_puts_the_skills_with_points_before_damage() {
    let paths = skilled_installation("report-skills");
    let mut options = options("Hero");
    options.mode = Mode::Skills;
    let text = report::run(&paths, &options).unwrap();
    println!("{text}");
    let line = |start: &str| {
        text.lines()
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no line starting with {start}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert!(text.starts_with("Hero, level 50: resistances first, skills second, damage third;"));
    assert_eq!(
        line("head"),
        "head swap Hound Helm (instead of Plain Helm) shared stash tab 1, column 1 row 1"
    );
    assert_eq!(
        line("feet"),
        "feet swap Boots of the Pack shared stash tab 1, column 1 row 1"
    );
    // Hound: 10 points, +2 from the helm and +2 from the mastery.
    assert_eq!(line("Summon Hound"), "Summon Hound 10 +0 +4 +16");
    // Blood Rite: 16 points, +2 from the mastery, of which 1 counts.
    assert_eq!(line("Blood Rite"), "Blood Rite 16 +0 +2 +1");
    assert_eq!(
        line("Skill score"),
        "Skill score (bonus levels times points in the skill): 0 before, 56 after"
    );
    assert_eq!(line("  Blood Rite"), "Blood Rite Hound Helm");
    assert!(!text.contains("Curse  "));
}

#[test]
fn the_damage_mode_puts_damage_before_skills() {
    let paths = skilled_installation("report-no-skills");
    let text = report::run(&paths, &options("Hero")).unwrap();
    assert!(text.contains("head       keep  Plain Helm"), "{text}");
    assert!(!text.contains("Skill score"));
}

#[test]
fn bonuses_to_pets_count_as_damage_when_asked_for() {
    let mut g = game("report-pets");
    g.arz.record(
        "records/items/petbonus.dbr",
        &[("offensiveTotalDamageModifier", num(40.0))],
    );
    let own = g.gear(
        "own",
        "ArmorProtective_Head",
        "Fire Helm",
        &[("offensiveFireModifier", num(90.0))],
    );
    let pack = g.gear(
        "pack",
        "ArmorProtective_Head",
        "Pack Helm",
        &[("petBonusName", text("records/items/petbonus.dbr"))],
    );
    g.write();
    let mut hero = character("Hero");
    hero.gear[0] = item(&own);
    hero.write(&g.save_dir());
    common::write_shared_stash(&g.save_dir(), &[vec![item(&pack)]]);
    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };
    let mut options = options("Hero");
    options.mode = Mode::Damage;
    let text = report::run(&paths, &options).unwrap();
    assert!(text.contains("keep  Fire Helm"), "{text}");
    options.damage.types = vec![DamageType::Pets];
    let text = report::run(&paths, &options).unwrap();
    assert!(text.contains("swap  Pack Helm (instead of Fire Helm)"), "{text}");
    assert!(text.contains("Damage score: 0 before, 40 after"), "{text}");
}
