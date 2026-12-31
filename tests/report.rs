mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use common::{character, game, int, item, num, text};
use grimdawnresistor::damage::{DamageGoal, DamageType, Weights};
use grimdawnresistor::item::{Rarity, Slot};
use grimdawnresistor::optimize::Mode;
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::pool::Mules;
use grimdawnresistor::report::{self, Options, Paint};
use grimdawnresistor::resist::{Difficulty, ResistGoal, Resistance};

fn options(character: &str) -> Options {
    Options {
        character: character.to_string(),
        mode: Mode::Damage,
        resist: ResistGoal {
            resistances: vec![Resistance::Fire, Resistance::Cold],
            prefer: grimdawnresistor::resist::Prefer::Capped,
            difficulty: Difficulty::Normal,
            overcap: 0.0,
            target: None,
            base: BTreeMap::new(),
            keep: BTreeMap::new(),
            sacrifice: None,
            floor: None,
        },
        damage: DamageGoal {
            types: vec![DamageType::Fire],
            second: Vec::new(),
            dealt: Default::default(),
            weights: Weights::default(),
        },
        toughness: grimdawnresistor::tough::Toughness::default(),
        weapons: None,
        locked: Vec::new(),
        replace_components: false,
        respec: false,
        plan: None,
        mules: Default::default(),
        excluded: Vec::new(),
        second_set: None,
        second_weapons: None,
        stance: None,
        main_attack: None,
        time_limit: Duration::from_secs(10),
        threads: 1,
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
    // The boots stay and get a component: that is the work of the row.
    assert_eq!(line("feet"), "feet socket Good Boots");
    assert_eq!(line("ring1"), "ring1 swap Hot Ring Mule, bag 1, column 3 row 4");
    assert_eq!(line("amulet"), "amulet - empty");
    assert_eq!(line("  feet"), "feet Ember shared stash tab 2, column 1 row 1");
    assert_eq!(line("fire"), "fire 5 58 80");
    assert_eq!(line("cold"), "cold 30 30 80");
    assert_eq!(line("Resistances at"), "Resistances at 80: 0 before, 0 after");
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
fn item_names_carry_the_colour_of_their_rarity() {
    let mut g = game("report-rarity");
    let old = g.gear(
        "bluehelm",
        "ArmorProtective_Head",
        "Old Helm",
        &[("defensiveFire", num(5.0)), ("itemClassification", text("Epic"))],
    );
    let plain = g.gear(
        "plainhelm",
        "ArmorProtective_Head",
        "Helm",
        &[("defensiveFire", num(20.0))],
    );
    // A rare affix makes a common item rare.
    let fiery = g.affix(
        "fiery",
        "Fiery",
        &[("defensiveFire", num(20.0)), ("itemClassification", text("Rare"))],
    );
    g.write();
    let mut hero = character("Hero");
    hero.level = 30;
    hero.gear[0] = item(&old);
    hero.write(&g.save_dir());
    common::write_shared_stash(&g.save_dir(), &[vec![item(&plain).prefix(&fiery)]]);
    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };

    let proposal = report::propose(&paths, &options("hero"), None).unwrap();
    let head = &proposal.main.rows[0];
    assert_eq!(head.named, Some(("Fiery Helm".to_string(), Rarity::Rare)));
    assert_eq!(head.replaced, Some(("Old Helm".to_string(), Rarity::Epic)));
    let amulet = proposal.main.rows.iter().find(|row| row.action == "-").unwrap();
    assert_eq!(amulet.named, None);

    let painted = proposal.painted();
    assert!(painted.contains("\x1b[32mFiery Helm\x1b[0m (instead of \x1b[94mOld Helm\x1b[0m)"));
    // The colours are all that the painted report adds.
    assert_eq!(uncoloured(&painted), proposal.text());
}

/// Text without the escape sequences that colour it.
fn uncoloured(painted: &str) -> String {
    let mut out = String::new();
    let mut rest = painted;
    while let Some(at) = rest.find('\x1b') {
        out.push_str(&rest[..at]);
        let end = rest[at..].find('m').expect("an escape sequence ends with m");
        rest = &rest[at + end + 1..];
    }
    out.push_str(rest);
    out
}

#[test]
fn what_the_player_has_to_do_is_marked_and_the_rest_is_faint() {
    let paths = installation("report-tasks");
    let proposal = report::propose(&paths, &options("hero"), None).unwrap();
    let row = |slot: Slot| proposal.main.rows.iter().find(|row| row.slot == slot).unwrap();
    // A swap, a kept item that gets a component, and nothing to do.
    assert!(row(Slot::Head).task);
    assert!(row(Slot::Feet).task);
    assert!(!row(Slot::Amulet).task);
    assert_eq!(row(Slot::Feet).action_paint(), Paint::Task);
    assert_eq!(
        row(Slot::Amulet).item_pieces(),
        vec![("empty".to_string(), Paint::Dim)]
    );

    // The one component to insert is the one line to act on below the rows.
    let marked: Vec<String> = proposal
        .main
        .detail_pieces()
        .into_iter()
        .filter(|line| line.iter().any(|(_, paint)| *paint == Paint::Task))
        .map(|line| line.into_iter().map(|(text, _)| text).collect())
        .collect();
    assert_eq!(marked.len(), 1);
    assert!(marked[0].trim_start().starts_with("feet") && marked[0].contains("Ember"));

    let painted = proposal.painted();
    assert!(painted.contains("\x1b[1;33;40mswap\x1b[0m"));
    assert!(painted.contains("\x1b[1;33;40msocket\x1b[0m"));
    assert!(!painted.contains("mkeep"));
    assert!(painted.contains("  \x1b[1;33;40mfeet\x1b[0m"));
    let amulet = painted.lines().find(|line| line.contains("amulet")).unwrap();
    assert!(amulet.starts_with("\x1b[2mamulet") && amulet.ends_with("empty\x1b[0m"));
    assert_eq!(uncoloured(&painted), proposal.text());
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

/// A hero with five points in physique and twenty in cunning, an old helm
/// on and a heavy helm in the bag that asks for ten points of physique.
fn respec_installation(name: &str, physique: f32) -> GamePaths {
    let mut g = game(name);
    g.arz.record(
        "records/creatures/pc/playerlevels.dbr",
        &[
            ("strengthIncrement", int(8)),
            ("dexterityIncrement", int(8)),
            ("intelligenceIncrement", int(8)),
        ],
    );
    g.arz.record(
        "records/creatures/pc/malepc01.dbr",
        &[
            ("characterStrength", num(50.0)),
            ("characterDexterity", num(50.0)),
            ("characterIntelligence", num(50.0)),
        ],
    );
    g.arz.record(
        "records/game/itemcostformulas.dbr",
        &[("headStrengthEquation", text("itemLevel*10"))],
    );
    let old_helm = g.gear(
        "oldhelm",
        "ArmorProtective_Head",
        "Old Helm",
        &[("defensiveFire", num(5.0))],
    );
    let heavy_helm = g.gear(
        "heavyhelm",
        "ArmorProtective_Head",
        "Heavy Helm",
        &[("defensiveFire", num(60.0)), ("itemLevel", num(13.0))],
    );
    g.write();
    let mut hero = character("Hero");
    hero.physique = physique;
    hero.cunning = 210.0;
    hero.spirit = 50.0;
    hero.attribute_points = 2;
    hero.gear[0] = item(&old_helm);
    hero.bags[0].push(item(&heavy_helm));
    hero.write(&g.save_dir());
    common::write_shared_stash(&g.save_dir(), &[vec![]]);
    GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    }
}

#[test]
fn respec_allows_an_item_out_of_reach_and_says_which_points_to_move() {
    let paths = respec_installation("report-respec", 90.0);
    // As the points are, the heavy helm asks for too much physique.
    let text = report::run(&paths, &options("hero")).unwrap();
    assert!(text.contains("keep  Old Helm"), "{text}");
    assert!(!text.contains("Attribute points"), "{text}");

    let text = report::run(
        &paths,
        &Options {
            respec: true,
            ..options("hero")
        },
    )
    .unwrap();
    println!("{text}");
    let line = |start: &str| {
        text.lines()
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no line starting with {start}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert!(line("head").starts_with("head swap Heavy Helm (instead of Old Helm)"));
    assert!(text.contains("Attribute points to move, so that the set can be worn:"));
    // 130 physique are ten points: the two unspent ones first, three from cunning.
    assert_eq!(line("  physique"), "physique 5 10 +5");
    assert_eq!(line("  cunning"), "cunning 20 17 -3");
    assert_eq!(line("  spirit"), "spirit 0 0 +0");
    assert_eq!(line("  not spent"), "not spent 2 0 -2");

    assert!(!text.contains("build plan"), "{text}");

    // A character with a build plan: the move is shown as a deviation.
    // The 27 points by the plan's shares are 14, 13 and none.
    let text = report::run(
        &paths,
        &Options {
            respec: true,
            plan: Some([0.5, 0.5, 0.0]),
            ..options("hero")
        },
    )
    .unwrap();
    assert!(text.contains("This deviates from the build plan:"), "{text}");
    let said = |start: &str| {
        let found = text.lines().find(|l| l.starts_with(start)).unwrap();
        found.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    assert_eq!(
        said("  the plan says"),
        "the plan says 14 physique, 13 cunning, 0 spirit"
    );
    assert_eq!(
        said("  the set needs"),
        "the set needs 10 physique, 17 cunning, 0 spirit"
    );

    // The attributes whose points move are marked, the one that stays is not.
    let proposal = report::propose(
        &paths,
        &Options {
            respec: true,
            ..options("hero")
        },
        None,
    )
    .unwrap();
    let marked: Vec<String> = proposal
        .main
        .detail_pieces()
        .into_iter()
        .filter(|line| line.len() == 3)
        .map(|line| line[1].0.clone())
        .collect();
    assert_eq!(marked, ["physique", "cunning"]);
}

#[test]
fn respec_moves_nothing_when_the_set_fits_as_it_is() {
    // Ten points of physique already: the helm fits.
    let paths = respec_installation("report-respec-fits", 130.0);
    let text = report::run(
        &paths,
        &Options {
            respec: true,
            ..options("hero")
        },
    )
    .unwrap();
    assert!(text.contains("Heavy Helm (instead of Old Helm)"), "{text}");
    assert!(
        text.contains("No attribute point has to move for this set."),
        "{text}"
    );
}

#[test]
fn respec_refuses_attributes_that_are_no_whole_points() {
    let paths = respec_installation("report-respec-odd", 93.0);
    let error = report::run(
        &paths,
        &Options {
            respec: true,
            ..options("hero")
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("physique"), "{error}");
}

#[test]
fn the_tank_mode_shows_in_the_report() {
    let paths = installation("report-tank");
    let text = report::run(
        &paths,
        &Options {
            mode: Mode::Tank,
            ..options("hero")
        },
    )
    .unwrap();
    assert!(
        text.starts_with(
            "Hero, level 30: resistances first, toughness second, damage third; difficulty normal\n"
        ),
        "{text}"
    );
    assert!(text.contains("Toughness score: 0 before, 0 after"), "{text}");
    // The other modes do not show the line.
    let text = report::run(&paths, &options("hero")).unwrap();
    assert!(!text.contains("Toughness score"), "{text}");
}

/// A hero with a sword in hand and an old shield in the second weapon set;
/// a tower shield lies in the shared stash.
fn second_set_installation(name: &str) -> GamePaths {
    let mut g = game(name);
    let sword = g.gear(
        "sword",
        "WeaponMelee_Sword",
        "Sword",
        &[("offensiveFireModifier", num(20.0))],
    );
    let old_shield = g.gear(
        "oldshield",
        "WeaponArmor_Shield",
        "Old Shield",
        &[("defensiveBlock", num(500.0))],
    );
    let tower_shield = g.gear(
        "towershield",
        "WeaponArmor_Shield",
        "Tower Shield",
        &[("defensiveBlock", num(2000.0))],
    );
    g.write();
    let mut hero = character("Hero");
    hero.weapons[0][0] = item(&sword);
    hero.weapons[1][1] = item(&old_shield);
    hero.write(&g.save_dir());
    common::write_shared_stash(&g.save_dir(), &[vec![item(&tower_shield)]]);
    GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    }
}

#[test]
fn the_second_weapon_set_gets_its_own_part_of_the_report() {
    let paths = second_set_installation("report-second-set");
    // Without the option the second set is not mentioned.
    let text = report::run(&paths, &options("hero")).unwrap();
    assert!(!text.contains("Second weapon set"), "{text}");
    assert!(text.contains("keep  Sword"), "{text}");

    let text = report::run(
        &paths,
        &Options {
            second_set: Some(Mode::Tank),
            ..options("hero")
        },
    )
    .unwrap();
    println!("{text}");
    let (main, second) = text
        .split_once("Second weapon set: resistances first, toughness second, damage third\n")
        .unwrap_or_else(|| panic!("no part for the second set:\n{text}"));
    // The main set is as without the option.
    assert!(main.contains("keep  Sword"), "{text}");
    let line = |start: &str| {
        second
            .lines()
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no line starting with {start}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(line("mainhand"), "mainhand - empty");
    assert_eq!(
        line("offhand"),
        "offhand swap Tower Shield (instead of Old Shield) shared stash tab 1, column 1 row 1"
    );
    assert_eq!(line("Toughness score"), "Toughness score: 5 before, 20 after");
    assert_eq!(
        line("With the second set"),
        "With the second set in hand, resistance points missing to cap: 160 before, 160 after"
    );
}

#[test]
fn what_a_mule_wears_is_proposed_only_when_the_mule_is_named() {
    let mut g = game("report-mules");
    let helm = g.gear(
        "mulehelm",
        "ArmorProtective_Head",
        "Mule Helm",
        &[("defensiveFire", num(30.0))],
    );
    let better = g.gear(
        "hardcorehelm",
        "ArmorProtective_Head",
        "Hardcore Helm",
        &[("defensiveFire", num(60.0))],
    );
    g.write();
    character("Hero").write(&g.save_dir());
    let mut mule = character("Bank One");
    mule.gear[0] = item(&helm);
    mule.write(&g.save_dir());
    // A hardcore character cannot hand anything to a softcore one.
    let mut hardcore = character("Hardy");
    hardcore.hardcore = true;
    hardcore.gear[0] = item(&better);
    hardcore.write(&g.save_dir());
    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };

    let text = report::run(&paths, &options("hero")).unwrap();
    assert!(!text.contains("Mule Helm"), "{text}");
    let error = report::run(
        &paths,
        &Options {
            mules: Mules::parse("Hardy").unwrap(),
            ..options("hero")
        },
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("no other character named Hardy; found: Bank One"),
        "{error}"
    );

    for mules in [Mules::All, Mules::parse(" bank one ").unwrap()] {
        let text = report::run(
            &paths,
            &Options {
                mules,
                ..options("hero")
            },
        )
        .unwrap();
        let line = text
            .lines()
            .find(|l| l.starts_with("head"))
            .unwrap_or_else(|| panic!("no line for the head:\n{text}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(line, "head swap Mule Helm Bank One, equipped (head)");
    }

    let error = report::run(
        &paths,
        &Options {
            mules: Mules::parse("Nobody").unwrap(),
            ..options("hero")
        },
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("no other character named Nobody; found: Bank One"),
        "{error}"
    );
}
