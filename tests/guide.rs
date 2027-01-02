use grimdawnresistor::character::{Character, Skill};
use grimdawnresistor::devotion::{Constellation, Power, Star, Trigger};
use grimdawnresistor::guide::{Guide, LineKind, Standing, Tables, guide};
use grimdawnresistor::item::Stats;
use grimdawnresistor::tree::{Mastery, SkillKind, SkillNode};
use grimdawnresistor::wizard::Questions;

fn stats(values: &[(&str, f32)]) -> Stats {
    let mut stats = Stats::default();
    for (field, amount) in values {
        stats.add(field, *amount);
    }
    stats
}

fn skill(name: &str, kind: SkillKind, tier: u32, levels: u32, field: &str, per_level: f32) -> SkillNode {
    SkillNode {
        record: format!("records/skills/{}.dbr", name.to_lowercase().replace(' ', "")),
        name: name.to_string(),
        kind,
        tier,
        max_level: levels,
        parent: None,
        stats: (1..=levels)
            .map(|level| stats(&[(field, per_level * level as f32)]))
            .collect(),
        weapon_damage: vec![0.0; levels as usize],
        cooldown: 0.0,
        radius: 0.0,
        weapons: Vec::new(),
        dual_only: false,
        exclusive: false,
        ..SkillNode::default()
    }
}

fn mastery(name: &str, skills: Vec<SkillNode>) -> Mastery {
    Mastery {
        record: format!("records/skills/{}/_classtraining.dbr", name.to_lowercase()),
        name: name.to_string(),
        max_level: 50,
        bar: (1..=50)
            .map(|level| stats(&[("characterLife", 20.0 * level as f32)]))
            .collect(),
        skills,
    }
}

fn star(name: &str, number: usize, power: Option<Power>) -> Star {
    Star {
        record: format!("records/skills/devotion/{}_{number}.dbr", name.to_lowercase()),
        stats: match power {
            Some(_) => Stats::default(),
            None => stats(&[("offensivePhysicalModifier", 10.0)]),
        },
        power,
        link: number.checked_sub(1),
    }
}

fn power(name: &str, trigger: Trigger, field: &str) -> Option<Power> {
    Some(Power {
        name: name.to_string(),
        trigger,
        stats: stats(&[(field, 100.0)]),
        weapon_damage: 0.0,
    })
}

/// A soldier with a swing from the start, a whirl that comes late and an
/// aura; a rogue; and two constellations that end in a power.
fn tables() -> Tables {
    let mut swing = skill("Swing", SkillKind::Attack, 1, 10, "offensivePhysicalMin", 10.0);
    swing.weapon_damage = (1..=10).map(|level| 100.0 + 10.0 * level as f32).collect();
    let mut whirl = skill("Whirl", SkillKind::Attack, 5, 12, "offensivePhysicalMin", 20.0);
    whirl.weapon_damage = (1..=12).map(|level| 150.0 + 20.0 * level as f32).collect();
    whirl.radius = 6.0;
    let guard = skill(
        "Guard",
        SkillKind::Aura,
        1,
        12,
        "defensiveProtectionModifier",
        4.0,
    );
    let constellation = |name: &str, last: Option<Power>| Constellation {
        record: format!(
            "records/ui/skills/devotion/constellations/{}.dbr",
            name.to_lowercase()
        ),
        name: name.to_string(),
        requires: [0; 5],
        gives: [0; 5],
        stars: vec![star(name, 0, None), star(name, 1, last)],
    };
    Tables {
        masteries: vec![
            mastery("Soldier", vec![swing, whirl, guard]),
            mastery(
                "Rogue",
                vec![skill(
                    "Thick Skin",
                    SkillKind::Passive,
                    2,
                    10,
                    "defensiveProtectionModifier",
                    6.0,
                )],
            ),
        ],
        constellations: vec![
            constellation(
                "Bat",
                power("Twin Fangs", Trigger::Attack, "offensivePhysicalMin"),
            ),
            constellation("Turtle", power("Thorns", Trigger::Hit, "defensiveProtection")),
        ],
        skill_points: vec![3; 99],
        devotion_points: 55,
    }
}

fn lines<'a>(guide: &'a Guide, part: &str) -> Vec<&'a str> {
    guide
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .filter(|text| text.contains(part))
        .collect()
}

#[test]
fn the_plan_names_masteries_where_the_points_end_and_every_step() {
    let answers = Questions::default().answers().unwrap();
    let guide = guide(&tables(), &answers, &Standing::default()).unwrap();
    assert_eq!(guide.lines[0].kind, LineKind::Title);
    assert_eq!(
        guide.lines[0].text,
        "Masteries: Soldier (proposed) + Rogue (proposed)"
    );
    let titles: Vec<&str> = guide
        .lines
        .iter()
        .filter(|line| line.kind == LineKind::Title)
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        titles[1..],
        [
            "Main attack: Swing (proposed)",
            "Skills at level 100: the points spent, without the levels of items",
            "Devotion at 55 points",
            "Skill points, level by level",
            "Devotion points, point by point"
        ]
    );
    assert_eq!(lines(&guide, "Whirl 12/12").len(), 1);
    assert_eq!(lines(&guide, "Bat 2/2").len(), 1);
    // One line for every level from 2 on, each with its attribute.
    let levels = lines(&guide, "Level ");
    assert!(levels[0].starts_with("Level 2: Soldier +"), "{}", levels[0]);
    assert!(levels[0].ends_with("; physique +1"), "{}", levels[0]);
    assert_eq!(levels.len(), 99);
    // The first point of a skill and the first star of a constellation
    // come with a reason, on a line of its own: words, then the worth and
    // its parts.
    let why = lines(&guide, "    why Whirl: ");
    assert_eq!(why.len(), 1);
    assert!(
        why[0].starts_with("    why Whirl: for its damage when pressed. At 12 points it is worth "),
        "{}",
        why[0]
    );
    assert!(why[0].contains(" (damage when pressed "), "{}", why[0]);
    assert!(why[0].ends_with(" a point."), "{}", why[0]);
    let why = lines(&guide, "    why Bat: ");
    assert_eq!(why.len(), 1);
    assert!(
        why[0].starts_with("    why Bat: the plan ends with 2 of its stars, worth "),
        "{}",
        why[0]
    );
    assert!(why[0].contains("its power "), "{}", why[0]);
    let reasons = guide
        .lines
        .iter()
        .filter(|line| line.text.starts_with("    why "));
    assert!(reasons.clone().count() > 2);
    assert!(reasons.clone().all(|line| line.kind == LineKind::Note));
    // A named mastery is not marked as proposed.
    let named = Questions {
        masteries: "soldier".to_string(),
        ..Questions::default()
    };
    let guide = guide_of(&named);
    assert_eq!(guide.lines[0].text, "Masteries: Soldier + Rogue (proposed)");
}

#[test]
fn a_skill_the_player_named_says_so_as_its_reason() {
    let questions = Questions {
        keep: "guard".to_string(),
        ..Questions::default()
    };
    let guide = guide_of(&questions);
    let why = lines(&guide, "    why Guard: ");
    assert_eq!(why.len(), 1);
    assert!(
        why[0].starts_with("    why Guard: you named it under \"Skills to keep\". At 12 points it is worth "),
        "{}",
        why[0]
    );
}

#[test]
fn a_skill_to_keep_that_the_masteries_do_not_have_is_said() {
    let questions = Questions {
        keep: "Fireball".to_string(),
        ..Questions::default()
    };
    let error = guide(&tables(), &questions.answers().unwrap(), &Standing::default()).unwrap_err();
    let text = error.to_string();
    assert!(text.starts_with("skills to keep: "), "{text}");
    assert!(text.contains(" has no skill Fireball; its skills: "), "{text}");
    assert!(text.contains("Swing"), "{text}");
}

fn guide_of(questions: &Questions) -> Guide {
    guide(&tables(), &questions.answers().unwrap(), &Standing::default()).unwrap()
}

#[test]
fn every_power_is_bound_to_a_skill_and_stays_on_the_attack_that_is_held_down() {
    let guide = guide_of(&Questions::default());
    // The power comes early, when the swing is the only attack.
    let first = lines(&guide, "bind Twin Fangs to Swing");
    assert_eq!(first.len(), 1);
    assert!(first[0].starts_with("Point "), "{}", first[0]);
    assert!(first[0].contains("Bat 2 (Twin Fangs)"), "{}", first[0]);
    // The swing is held down and hits all the time: the power stays on
    // it when the whirl, which waits between two uses, gets its points.
    assert!(lines(&guide, "bind Twin Fangs to Whirl").is_empty());
    // What fires when the character is hit goes to the aura, which has
    // its point before the star comes.
    let hit = lines(&guide, "bind Thorns to ");
    assert_eq!(hit.len(), 1, "{hit:?}");
    assert!(
        hit[0].starts_with("Point ") && hit[0].ends_with("bind Thorns to Guard"),
        "{}",
        hit[0]
    );
    // The points the plan has no star for get no line.
    assert_eq!(lines(&guide, "Point ").len(), 4);
}

#[test]
fn a_character_gets_the_steps_from_where_it_stands() {
    let answers = Questions::default().answers().unwrap();
    // Level 40, the rogue's bar at 10, the soldier's at 20 with some of
    // the swing, five skill points and one devotion point not spent, and
    // the first star of the bat.
    let character = Character {
        level: 40,
        skill_points: 5,
        devotion_points: 1,
        skills: Some(vec![
            Skill {
                record: "Records/Skills/Rogue/_ClassTraining.dbr".to_string(),
                level: 10,
                power: String::new(),
            },
            Skill {
                record: "records/skills/soldier/_classtraining.dbr".to_string(),
                level: 20,
                power: String::new(),
            },
            Skill {
                record: "records/skills/swing.dbr".to_string(),
                level: 6,
                power: String::new(),
            },
            Skill {
                record: "records/skills/devotion/bat_0.dbr".to_string(),
                level: 1,
                power: String::new(),
            },
        ]),
        ..Character::default()
    };
    let standing = Standing::of(&character).unwrap();
    assert_eq!(
        (standing.level, standing.skill_points, standing.devotion_points),
        (40, 5, 1)
    );
    let guide = guide(&tables(), &answers, &standing).unwrap();
    // It keeps its masteries, whatever the answers would propose.
    assert_eq!(guide.lines[0].text, "Masteries: Soldier + Rogue");
    // The first step is for now: the points that are not spent.
    let levels = lines(&guide, "Level ");
    assert!(levels[0].starts_with("Level 40: "), "{}", levels[0]);
    assert!(
        !levels[0].contains(" +1;"),
        "no attribute for the level it has: {}",
        levels[0]
    );
    assert!(levels[1].starts_with("Level 41: "), "{}", levels[1]);
    assert_eq!(levels.len(), 61);
    // Its points stay: nothing is taken out.
    assert!(lines(&guide, "respec now").is_empty());
    // The devotion plan goes on from the star it has.
    let points = lines(&guide, "Point ");
    assert!(
        points[0].starts_with("Point 2 (around level 40): Bat 2 (Twin Fangs)"),
        "{}",
        points[0]
    );
    assert_eq!(points.len(), 3);
    // A savegame whose skills cannot be read gets no plan.
    let unknown = Character::default();
    assert_eq!(
        Standing::of(&unknown).unwrap_err().to_string(),
        "the savegame keeps its skills in a layout this tool does not know"
    );
}

#[test]
fn points_in_the_wrong_place_move_only_when_the_build_is_worth_clearly_more() {
    // A caster of fire spells who put everything into the swing.
    let questions = Questions {
        source: "spells".to_string(),
        damage: "fire".to_string(),
        ..Questions::default()
    };
    let mut tables = tables();
    tables.masteries[1].skills.push(skill(
        "Fire Hands",
        SkillKind::Passive,
        1,
        16,
        "offensiveFireModifier",
        40.0,
    ));
    let standing = Standing {
        level: 100,
        skill_points: 0,
        devotion_points: 0,
        skills: vec![
            ("records/skills/soldier/_classtraining.dbr".to_string(), 1),
            ("records/skills/rogue/_classtraining.dbr".to_string(), 1),
            ("records/skills/swing.dbr".to_string(), 10),
        ],
        ..Standing::default()
    };
    let guide = guide(&tables, &questions.answers().unwrap(), &standing).unwrap();
    assert_eq!(lines(&guide, "they move at the turning points").len(), 1);
    let turn: Vec<&grimdawnresistor::guide::Line> = guide
        .lines
        .iter()
        .filter(|line| line.kind == LineKind::Turn)
        .collect();
    assert_eq!(turn.len(), 1);
    assert!(
        turn[0].text.starts_with(
            "Level 100: respec now: take out Swing -10 (0); put in Guard +1 (1), Fire Hands +9 (9)"
        ),
        "{}",
        turn[0].text
    );
    // What goes says why, with the numbers of what goes and what comes.
    let at = guide
        .lines
        .iter()
        .position(|line| line.kind == LineKind::Turn)
        .unwrap();
    let after: Vec<&str> = guide.lines[at + 1..]
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        after[0].starts_with(
            "    why Swing goes: it hits with the weapon, which is no damage source of this build; \
             it deals physical damage, which counts half: the build is about fire. Its 10 points are worth "
        ),
        "{}",
        after[0]
    );
    assert!(
        after[1].starts_with("    What comes out was worth "),
        "{}",
        after[1]
    );
    // A skill that is in for its first point says so.
    assert!(
        after[2].starts_with("    why Guard: for what its first point brings. At 1 point it is worth "),
        "{}",
        after[2]
    );
    assert!(after[2].contains("being there "), "{}", after[2]);
    assert!(
        after[3].starts_with("    why Fire Hands: for its bonuses to the damage. At 9 points it is worth "),
        "{}",
        after[3]
    );
}

#[test]
fn a_constellation_that_goes_says_why() {
    // A character that holds the turtle, whose stars give armour; the
    // answers want damage and leech, and a third constellation serves them.
    let questions = Questions {
        survive: "leech".to_string(),
        second_survive: String::new(),
        ..Questions::default()
    };
    let mut tables = tables();
    tables.devotion_points = 4;
    let mut wolf = tables.constellations[0].clone();
    wolf.name = "Wolf".to_string();
    wolf.record = "records/ui/skills/devotion/constellations/wolf.dbr".to_string();
    for (n, star) in wolf.stars.iter_mut().enumerate() {
        star.record = format!("records/skills/devotion/wolf_{n}.dbr");
        star.stats = stats(&[("offensivePhysicalModifier", 60.0)]);
        star.power = None;
    }
    tables.constellations.push(wolf);
    let standing = Standing {
        level: 100,
        skill_points: 0,
        devotion_points: 0,
        skills: vec![
            ("records/skills/devotion/turtle_0.dbr".to_string(), 1),
            ("records/skills/devotion/turtle_1.dbr".to_string(), 1),
            ("records/skills/devotion/bat_0.dbr".to_string(), 1),
            ("records/skills/devotion/bat_1.dbr".to_string(), 1),
        ],
        ..Standing::default()
    };
    let guide = guide(&tables, &questions.answers().unwrap(), &standing).unwrap();
    let text = guide.text();
    let why = lines(&guide, "    why Turtle goes: ");
    assert_eq!(why.len(), 1, "{text}");
    assert!(
        why[0].starts_with("    why Turtle goes: the plan does not end with it. Its 2 stars are worth "),
        "{}",
        why[0]
    );
    assert!(
        why[0].contains(" a point; the stars the plan ends with bring "),
        "{}",
        why[0]
    );
    assert_eq!(
        lines(&guide, "    why Wolf: the plan ends with 2 of its stars").len(),
        1,
        "{text}"
    );
}

#[test]
fn a_named_item_counts_from_the_level_it_can_be_worn() {
    use grimdawnresistor::damage::DamageType;
    use grimdawnresistor::gear::Gear;
    // A fire build that holds nothing yet; from level 30 a weapon turns
    // the physical damage of the swing into fire.
    let questions = Questions {
        damage: "fire".to_string(),
        ..Questions::default()
    };
    let mut carver = Gear::default();
    carver.names.push("Carver".to_string());
    carver.convert(DamageType::Physical, DamageType::Fire, 100.0);
    let standing = Standing {
        later: vec![(30, carver, vec!["Carver".to_string()])],
        ..Standing::default()
    };
    let with = guide(&tables(), &questions.answers().unwrap(), &standing).unwrap();
    let without = guide_of(&questions);
    // The plan names the gear to come, and has a turning point for it.
    assert_eq!(
        lines(
            &with,
            "From level 30 with Carver: Gear counted (1 items): 100% of physical damage becomes fire"
        )
        .len(),
        1
    );
    let turn = with
        .lines
        .iter()
        .position(|line| line.text.starts_with("From level 30: wear Carver; "))
        .unwrap();
    assert_eq!(with.lines[turn].kind, LineKind::Turn);
    assert!(
        with.lines[turn + 1].text.starts_with("Level 30: "),
        "{}",
        with.lines[turn + 1].text
    );
    assert!(lines(&without, "From level ").is_empty());
    // Every level has its line once, with its attribute, in both plans.
    for plan in [&with, &without] {
        let levels = lines(plan, "Level ");
        for level in 2..=100 {
            let own: Vec<&&str> = levels
                .iter()
                .filter(|line| line.starts_with(&format!("Level {level}: ")))
                .collect();
            assert_eq!(own.len(), 1, "level {level}");
            assert!(own[0].contains(" +1"), "{}", own[0]);
        }
    }
    // Before the weapon can be worn the plan starts as the one without
    // it; it is made for the points of those levels alone.
    let early = |plan: &Guide| -> Vec<String> {
        lines(plan, "Level ")
            .into_iter()
            .take_while(|line| !line.starts_with("Level 30: "))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(early(&with).len(), 28);
    assert_eq!(early(&with)[..5], early(&without)[..5]);
    let ends = |plan: &Guide| -> Vec<String> {
        let from = plan
            .lines
            .iter()
            .position(|l| l.text.starts_with("Skills at level"))
            .unwrap();
        plan.lines[from + 1..]
            .iter()
            .take_while(|l| l.kind == LineKind::Step)
            .map(|l| l.text.clone())
            .collect()
    };
    // With few points the end build is the one made for the weapon.
    let mut few = tables();
    few.skill_points = [vec![1; 40], vec![0; 59]].concat();
    // A fire attack with the weapon, weaker than the swing once the
    // swing's damage is fire too.
    let mut sparks = skill("Sparks", SkillKind::Attack, 1, 10, "offensiveFireMin", 6.0);
    sparks.weapon_damage = (1..=10).map(|level| 100.0 + 10.0 * level as f32).collect();
    few.masteries[1].skills.push(sparks);
    // The whirl waits long between two uses: the points go to what is
    // used all the time.
    few.masteries[0].skills[1].cooldown = 30.0;
    let answers = questions.answers().unwrap();
    let scarce = guide(&few, &answers, &standing).unwrap();
    let bare = guide(&few, &answers, &Standing::default()).unwrap();
    let has = |plan: &Guide, skill: &str| ends(plan).iter().any(|line| line.starts_with(skill));
    // The swing deals physical damage: it is an attack beside the sparks.
    assert!(has(&bare, "Sparks 10/10"), "{:?}", ends(&bare));
    assert!(
        has(&scarce, "Swing 10/10") && !has(&scarce, "Sparks"),
        "{:?}",
        ends(&scarce)
    );
    // Up to the weapon the plan goes with the sparks; at its level it turns.
    assert!(early(&scarce).iter().any(|line| line.contains("Sparks +")));
    let turn = lines(&scarce, "Level 30: respec now: take out Sparks ");
    assert_eq!(turn.len(), 1);
    assert!(turn[0].contains("put in Swing +"), "{}", turn[0]);
}

#[test]
fn a_power_the_savegame_has_bound_is_not_bound_again() {
    let questions = Questions::default();
    let mut standing = Standing {
        level: 100,
        skills: vec![
            ("records/skills/soldier/_classtraining.dbr".to_string(), 50),
            ("records/skills/swing.dbr".to_string(), 10),
            ("records/skills/whirl.dbr".to_string(), 12),
            ("records/skills/devotion/bat_0.dbr".to_string(), 1),
            ("records/skills/devotion/bat_1.dbr".to_string(), 1),
        ],
        ..Standing::default()
    };
    // Nothing bound yet: the plan says where the power goes.
    let unbound = guide(&tables(), &questions.answers().unwrap(), &standing).unwrap();
    assert_eq!(
        lines(&unbound, "bind Twin Fangs to Swing").len(),
        1,
        "{}",
        unbound.text()
    );
    // Bound to the swing in the savegame: nothing to say.
    standing.bound = vec![(
        "records/skills/swing.dbr".to_string(),
        "records/skills/devotion/bat_1.dbr".to_string(),
    )];
    let bound = guide(&tables(), &questions.answers().unwrap(), &standing).unwrap();
    assert!(lines(&bound, "bind Twin Fangs").is_empty(), "{}", bound.text());
    // Bound to the whirl, which hits many and nearly as often: it stays.
    standing.bound[0].0 = "records/skills/whirl.dbr".to_string();
    let stays = guide(&tables(), &questions.answers().unwrap(), &standing).unwrap();
    assert!(lines(&stays, "bind Twin Fangs").is_empty(), "{}", stays.text());
    // Bound to the aura, which carries it clearly worse: it moves.
    standing.bound[0].0 = "records/skills/guard.dbr".to_string();
    let moved = guide(&tables(), &questions.answers().unwrap(), &standing).unwrap();
    assert_eq!(
        lines(&moved, "bind Twin Fangs to Swing").len(),
        1,
        "{}",
        moved.text()
    );
}

#[test]
fn a_form_and_the_attack_it_gives_each_carry_a_power() {
    // A form with claws, beside the swing.
    let mut tables = tables();
    let mut claws = skill("Claws", SkillKind::Attack, 1, 10, "offensivePhysicalMin", 10.0);
    claws.weapon_damage = vec![300.0; 10];
    let mut wolf = skill("Wolf", SkillKind::Buff, 1, 10, "characterLife", 1.0);
    wolf.gives = vec![claws];
    tables.masteries[0].skills.push(wolf);
    let mut standing = Standing {
        level: 100,
        skills: vec![
            ("records/skills/soldier/_classtraining.dbr".to_string(), 50),
            ("records/skills/wolf.dbr".to_string(), 10),
            ("records/skills/whirl.dbr".to_string(), 12),
            ("records/skills/devotion/bat_0.dbr".to_string(), 1),
            ("records/skills/devotion/bat_1.dbr".to_string(), 1),
            ("records/skills/devotion/turtle_0.dbr".to_string(), 1),
            ("records/skills/devotion/turtle_1.dbr".to_string(), 1),
        ],
        ..Standing::default()
    };
    let answers = Questions {
        stance: "Wolf".to_string(),
        ..Questions::default()
    }
    .answers()
    .unwrap();
    // Nothing bound: the attack power goes to the claws, by their name.
    let unbound = guide(&tables, &answers, &standing).unwrap();
    assert_eq!(
        lines(&unbound, "bind Twin Fangs to Claws").len(),
        1,
        "{}",
        unbound.text()
    );
    // Bound to the claws in the savegame, and what fires when the
    // character is hit to the form, which is on all the time like an
    // aura: nothing to say.
    standing.bound = vec![
        (
            "records/skills/claws.dbr".to_string(),
            "records/skills/devotion/bat_1.dbr".to_string(),
        ),
        (
            "records/skills/wolf.dbr".to_string(),
            "records/skills/devotion/turtle_1.dbr".to_string(),
        ),
    ];
    let bound = guide(&tables, &answers, &standing).unwrap();
    assert!(lines(&bound, "bind ").is_empty(), "{}", bound.text());
}

#[test]
fn the_plan_is_measured_by_what_the_build_it_ends_with_deals() {
    // A build that names fire, in masteries whose attacks deal physical
    // damage: a bonus in percent to fire multiplies nothing of it.
    let mut tables = tables();
    let heat = skill("Heat", SkillKind::Passive, 1, 10, "offensiveFireModifier", 10.0);
    let edge = skill(
        "Edge",
        SkillKind::Passive,
        1,
        10,
        "offensivePhysicalModifier",
        10.0,
    );
    tables.masteries[1].skills.extend([heat, edge]);
    let questions = Questions {
        damage: "fire".to_string(),
        ..Questions::default()
    };
    let answers = questions.answers().unwrap();
    let plan = guide(&tables, &answers, &Standing::default()).unwrap();
    let ends = |name: &str| {
        let record = format!("records/skills/{name}.dbr");
        plan.ends
            .iter()
            .find(|(have, _)| *have == record)
            .map_or(0, |(_, points)| *points)
    };
    assert!(ends("swing") > 0 || ends("whirl") > 0, "{:?}", plan.ends);
    assert_eq!(ends("heat"), 0, "{:?}", plan.ends);
    assert!(ends("edge") > 0, "{:?}", plan.ends);
    // The same answers give the same plan.
    let again = guide(&tables, &answers, &Standing::default()).unwrap();
    assert_eq!(plan.lines, again.lines);
}

#[test]
fn the_plan_holds_down_the_attack_the_player_names() {
    let named = |attack: &str| Questions {
        main_attack: attack.to_string(),
        ..Questions::default()
    };
    let titles = |guide: &Guide| -> Vec<String> {
        guide
            .lines
            .iter()
            .filter(|line| line.kind == LineKind::Title)
            .map(|line| line.text.clone())
            .collect()
    };
    let plan = guide_of(&named("whirl"));
    assert!(
        titles(&plan).contains(&"Main attack: Whirl".to_string()),
        "{:?}",
        titles(&plan)
    );
    // An attack the masteries do not have is said, with the ones they have.
    let error = guide(&tables(), &named("Stab").answers().unwrap(), &Standing::default())
        .unwrap_err()
        .to_string();
    assert_eq!(
        error,
        "main attack: Soldier + Rogue has no attack Stab; its attacks: Swing, Whirl"
    );
    // In a form the attack is one the form gives, or one that does not
    // stand in for the default weapon attack.
    let mut wild = tables();
    let mut claws = skill("Claws", SkillKind::Attack, 1, 10, "offensivePierceMin", 5.0);
    claws.weapon_damage = vec![120.0; 10];
    let mut wolf = skill("Wolf", SkillKind::Buff, 1, 10, "characterLife", 10.0);
    wolf.gives = vec![claws];
    wild.masteries[0].skills.push(wolf);
    let in_form = |attack: &str| {
        let questions = Questions {
            stance: "Wolf".to_string(),
            ..named(attack)
        };
        guide(&wild, &questions.answers().unwrap(), &Standing::default())
    };
    assert_eq!(
        in_form("Swing").unwrap_err().to_string(),
        "main attack: Swing is or fires with a default weapon attack, and the form Wolf has none"
    );
    let plan = in_form("Claws").unwrap();
    assert!(
        titles(&plan).contains(&"Main attack: Claws".to_string()),
        "{:?}",
        titles(&plan)
    );
}
