use grimdawnresistor::item::Stats;
use grimdawnresistor::plan::{
    Allocation, Attribute, Build, MAX_LEVEL, Place, SECOND_MASTERY_LEVEL, attribute_shares, attributes,
    choose, points_by,
};
use grimdawnresistor::rate::Weighting;
use grimdawnresistor::tree::{Mastery, SkillKind, SkillNode};
use grimdawnresistor::wizard::Questions;

fn stats(values: &[(&str, f32)]) -> Stats {
    let mut stats = Stats::default();
    for (field, amount) in values {
        stats.add(field, *amount);
    }
    stats
}

/// A skill of `levels` levels that gives `per_level` of a field with each.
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

/// The points of the game: 3 a level up to 50, 2 up to 90, 1 after that.
fn points() -> Vec<u32> {
    (2..=MAX_LEVEL)
        .map(|level| match level {
            ..=50 => 3,
            51..=90 => 2,
            _ => 1,
        })
        .collect()
}

fn soldier() -> Mastery {
    let mut hangs = skill(
        "Sharp Edge",
        SkillKind::Modifier,
        4,
        12,
        "offensivePhysicalModifier",
        12.0,
    );
    hangs.parent = Some(0);
    let mut shield = skill(
        "Shield Wall",
        SkillKind::Passive,
        1,
        10,
        "offensivePhysicalModifier",
        50.0,
    );
    shield.weapons = vec!["Shield"];
    mastery(
        "Soldier",
        vec![
            skill(
                "Swing",
                SkillKind::Passive,
                1,
                16,
                "offensivePhysicalModifier",
                5.0,
            ),
            hangs,
            skill(
                "Strong Arm",
                SkillKind::Passive,
                9,
                12,
                "offensivePhysicalModifier",
                20.0,
            ),
            skill(
                "Warm Hands",
                SkillKind::Passive,
                1,
                12,
                "offensiveFireModifier",
                30.0,
            ),
            shield,
        ],
    )
}

fn rogue() -> Mastery {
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
    )
}

fn weights() -> (Weighting, grimdawnresistor::wizard::Answers) {
    let answers = Questions::default().answers().unwrap();
    (Weighting::of(&answers), answers)
}

#[test]
fn the_target_spends_every_point_on_what_serves_the_answers_and_keeps_the_rules() {
    let (weights, answers) = weights();
    let (soldier, rogue) = (soldier(), rogue());
    let masteries = vec![&soldier, &rogue];
    let build = Build::new(masteries.clone(), &weights, &answers);
    let all = points_by(MAX_LEVEL, &points());
    assert_eq!(all, 237);
    // The two masteries take 150 points; no point goes where it is no use.
    let target = build.target(&Allocation::empty(&masteries), all);
    assert_eq!(target.spent(), 150);
    // Everything physical is full, with the bar as high as the best skill asks.
    assert_eq!(target.bars[0], 50);
    assert_eq!(target.skills[0][..3], [16, 12, 12]);
    // The wrong damage type and the skill for a shield get nothing.
    assert_eq!(target.skills[0][3..], [0, 0]);
    // The armor of the other mastery is worth its bar.
    assert_eq!(target.skills[1], [10]);
    assert_eq!(target.bars[1], 50);
    // With few points the skill that brings most per point comes first.
    let few = build.target(&Allocation::empty(&masteries), 4);
    assert_eq!(few.spent(), 4);
    assert_eq!(few.bars[0], 1);
    assert_eq!(few.skills[0][0], 3);
}

#[test]
fn a_skill_that_hangs_on_another_takes_a_point_in_it_first() {
    let (weights, answers) = weights();
    let mut soldier = soldier();
    // The base skill itself is worth nothing to the build.
    soldier.skills[0] = skill("Swing", SkillKind::Passive, 1, 16, "offensiveFireModifier", 5.0);
    let masteries = vec![&soldier];
    let build = Build::new(masteries.clone(), &weights, &answers);
    let target = build.target(&Allocation::empty(&masteries), 30);
    assert_eq!(target.skills[0][0], 1);
    assert_eq!(target.skills[0][1], 12);
    assert_eq!(target.bars[0], 17);
}

#[test]
fn the_plan_has_a_step_for_every_level_and_ends_at_the_target() {
    let (weights, answers) = weights();
    let (soldier, rogue) = (soldier(), rogue());
    let masteries = vec![&soldier, &rogue];
    let build = Build::new(masteries.clone(), &weights, &answers);
    let points = points();
    let start = Allocation::empty(&masteries);
    let target = build.target(&start, points_by(MAX_LEVEL, &points));
    let steps = build.steps(&start, &target, 1, 0, &points);
    assert_eq!(steps.len(), 99);
    let mut now = start.clone();
    for (n, step) in steps.iter().enumerate() {
        assert_eq!(step.level, n as u32 + 2);
        // Every point is spent as it comes, until the target is reached.
        let spent: u32 = step.spend.iter().map(|spend| spend.points).sum();
        if now.spent() + points[n] <= target.spent() {
            assert_eq!(spent, points[n], "level {}", step.level);
        }
        for spend in &step.spend {
            let Place { mastery, skill } = spend.place;
            // The second mastery waits for its level.
            assert!(
                mastery == 0 || step.level >= SECOND_MASTERY_LEVEL,
                "level {}",
                step.level
            );
            let have = match skill {
                Some(skill) => &mut now.skills[mastery][skill],
                None => &mut now.bars[mastery],
            };
            *have += spend.points;
            assert_eq!(*have, spend.total);
            if let Some(skill) = skill {
                let node = &masteries[mastery].skills[skill];
                assert!(
                    now.bars[mastery] >= node.mastery_level(),
                    "{} at level {}",
                    node.name,
                    step.level
                );
                if let Some(parent) = node.parent {
                    assert!(now.skills[mastery][parent] > 0);
                }
            }
        }
    }
    assert_eq!(now, target);
    // The first point opens the mastery, the next ones go into its best skill.
    assert_eq!(build.name(steps[0].spend[0].place), "Soldier");
    assert_eq!(build.name(steps[0].spend[1].place), "Swing");
}

#[test]
fn a_character_on_its_way_gets_the_steps_from_where_it_stands() {
    let (weights, answers) = weights();
    let soldier = soldier();
    let masteries = vec![&soldier];
    let build = Build::new(masteries.clone(), &weights, &answers);
    let points = points();
    let mut start = Allocation::empty(&masteries);
    start.bars[0] = 10;
    start.skills[0][0] = 6;
    let target = build.target(&start, 5 + points_by(MAX_LEVEL, &points) - points_by(40, &points));
    let steps = build.steps(&start, &target, 40, 5, &points);
    // The points that were not spent yet go at once, in a step for the
    // level the character has; that step names no attribute.
    assert_eq!(steps.len(), 61);
    assert_eq!(steps[0].level, 40);
    assert_eq!(steps[0].attribute, None);
    let first: u32 = steps[0].spend.iter().map(|spend| spend.points).sum();
    assert_eq!(first, 5);
    assert_eq!(steps[1].level, 41);
}

fn mage() -> Mastery {
    mastery(
        "Mage",
        vec![skill(
            "Fire Hands",
            SkillKind::Passive,
            1,
            16,
            "offensiveFireModifier",
            40.0,
        )],
    )
}

#[test]
fn a_new_character_gets_the_two_masteries_that_serve_the_answers_best() {
    let (weights, answers) = weights();
    let all = vec![mage(), rogue(), soldier()];
    let names =
        |masteries: Vec<&Mastery>| -> Vec<String> { masteries.iter().map(|m| m.name.clone()).collect() };
    // Physical damage and armor: the soldier carries the build, the rogue helps.
    let chosen = choose(&all, &[], &[], &weights, &answers, 237).unwrap();
    assert_eq!(names(chosen), ["Soldier", "Rogue"]);
    // A named mastery is taken, whatever it is worth, and the other one is proposed.
    let chosen = choose(&all, &[], &["mage".to_string()], &weights, &answers, 237).unwrap();
    assert_eq!(names(chosen), ["Soldier", "Mage"]);
    // Two named ones leave nothing to propose.
    let named = ["Mage".to_string(), " rogue ".to_string()];
    let chosen = choose(&all, &[], &named, &weights, &answers, 237).unwrap();
    assert_eq!(names(chosen), ["Rogue", "Mage"]);
    // Fire damage: the mage comes first.
    let questions = Questions {
        damage: "fire".to_string(),
        ..Questions::default()
    };
    let fire = questions.answers().unwrap();
    let chosen = choose(&all, &[], &[], &Weighting::of(&fire), &fire, 237).unwrap();
    assert_eq!(names(chosen)[0], "Mage");
    let error = choose(&all, &[], &["bard".to_string()], &weights, &answers, 237).unwrap_err();
    assert_eq!(
        error.to_string(),
        "masteries: unknown mastery bard; known: Mage, Rogue, Soldier"
    );
}

#[test]
fn a_character_keeps_the_masteries_it_has() {
    let (weights, answers) = weights();
    let all = vec![mage(), rogue(), soldier()];
    let names =
        |masteries: Vec<&Mastery>| -> Vec<String> { masteries.iter().map(|m| m.name.clone()).collect() };
    // One mastery taken: it stays first, and the second one is proposed.
    let chosen = choose(&all, &[&all[0]], &[], &weights, &answers, 237).unwrap();
    assert_eq!(names(chosen), ["Mage", "Soldier"]);
    // Both taken: the names in the answers change nothing.
    let named = ["soldier".to_string()];
    let chosen = choose(&all, &[&all[0], &all[1]], &named, &weights, &answers, 237).unwrap();
    assert_eq!(names(chosen), ["Mage", "Rogue"]);
}

#[test]
fn every_level_names_the_attribute_the_build_lives_on() {
    let count = |plan: &[Attribute], attribute: Attribute| plan.iter().filter(|a| **a == attribute).count();
    let plan_of = |change: fn(&mut Questions)| {
        let mut questions = Questions::default();
        change(&mut questions);
        attributes(attribute_shares(&questions.answers().unwrap()))
    };
    // Physical melee: physique first, cunning second, no spirit.
    let melee = plan_of(|_| {});
    assert_eq!(melee.len(), 99);
    assert!(count(&melee, Attribute::Physique) > count(&melee, Attribute::Cunning));
    assert!(count(&melee, Attribute::Cunning) > 30);
    assert_eq!(count(&melee, Attribute::Spirit), 0);
    // The points are spread over the levels, not one attribute after the other.
    assert!(count(&melee[..20], Attribute::Cunning) >= 6);
    // A caster of fire spells takes spirit and no cunning.
    let caster = plan_of(|q| {
        q.source = "spells".to_string();
        q.damage = "fire".to_string();
    });
    assert!(count(&caster, Attribute::Spirit) > 30);
    assert_eq!(count(&caster, Attribute::Cunning), 0);
    // The pets fight: more physique than for any other build.
    let master = plan_of(|q| q.source = "pets".to_string());
    assert!(count(&master, Attribute::Physique) > count(&melee, Attribute::Physique));
    // The steps of a plan carry the attribute of their level.
    let (weights, answers) = weights();
    let soldier = soldier();
    let masteries = vec![&soldier];
    let build = Build::new(masteries.clone(), &weights, &answers);
    let start = Allocation::empty(&masteries);
    let target = build.target(&start, 237);
    let steps = build.steps(&start, &target, 1, 0, &points());
    let named: Vec<Attribute> = steps.iter().filter_map(|step| step.attribute).collect();
    assert_eq!(named, melee);
}

/// A mastery whose best skill waits at the end of the bar, with a cheap
/// skill at its start, and one point a level for it.
fn late() -> (Mastery, Vec<u32>) {
    let late = mastery(
        "Soldier",
        vec![
            skill(
                "Jab",
                SkillKind::Passive,
                1,
                10,
                "offensivePhysicalModifier",
                15.0,
            ),
            skill(
                "Strong Arm",
                SkillKind::Passive,
                9,
                12,
                "offensivePhysicalModifier",
                40.0,
            ),
        ],
    );
    (late, vec![1; 99])
}

#[test]
fn a_helper_skill_carries_the_build_until_the_points_do_more_elsewhere() {
    let (weights, answers) = weights();
    let (soldier, points) = late();
    let masteries = vec![&soldier];
    let build = Build::new(masteries.clone(), &weights, &answers);
    let start = Allocation::empty(&masteries);
    // 62 points: the bar and the strong arm, nothing for the jab.
    let target = build.target(&start, 62);
    assert_eq!(target.bars, [50]);
    assert_eq!(target.skills[0], [0, 12]);
    let steps = build.steps(&start, &target, 1, 0, &points[..62]);
    // The jab is taken early all the same: it is what the character has
    // while the bar grows.
    assert_eq!(build.name(steps[0].spend[0].place), "Soldier");
    assert_eq!(build.name(steps[1].spend[0].place), "Jab");
    // One turning point: the jab's points go on to the strong arm, all in
    // one step.
    let turning: Vec<&grimdawnresistor::plan::LevelStep> =
        steps.iter().filter(|step| !step.take_out.is_empty()).collect();
    assert_eq!(turning.len(), 1);
    let turn = turning[0];
    assert_eq!(turn.take_out.len(), 1);
    assert_eq!(build.name(turn.take_out[0].place), "Jab");
    assert_eq!((turn.take_out[0].points, turn.take_out[0].total), (10, 0));
    // It comes as soon as it pays: the jab's ten points and the step's
    // own fill the bar and start the strong arm.
    assert_eq!(build.name(turn.spend[0].place), "Soldier");
    assert_eq!(turn.spend[0].total, 50);
    assert_eq!(build.name(turn.spend[1].place), "Strong Arm");
    let moved: u32 = turn.spend.iter().map(|spend| spend.points).sum();
    assert_eq!(moved, 10 + 1);
    // Before the turn the jab is full and nothing else was taken out.
    let mut now = start.clone();
    for step in &steps {
        for out in &step.take_out {
            now.skills[0][0] -= out.points;
        }
        for spend in &step.spend {
            match spend.place.skill {
                Some(skill) => now.skills[0][skill] += spend.points,
                None => now.bars[0] += spend.points,
            }
        }
        assert!(now.bars[0] >= 50 || now.skills[0][1] == 0, "level {}", step.level);
    }
    assert_eq!(now, target);
}

#[test]
fn points_in_the_wrong_place_come_out_at_a_turning_point() {
    let (weights, answers) = weights();
    let soldier = soldier();
    let masteries = vec![&soldier];
    let build = Build::new(masteries.clone(), &weights, &answers);
    // A character of level 100 with points in the skill for the wrong
    // damage type, and the bar at 10.
    let mut start = Allocation::empty(&masteries);
    start.bars[0] = 10;
    start.skills[0][3] = 12;
    let mut target = start.clone();
    target.skills[0][3] = 0;
    target.skills[0][0] = 12;
    let steps = build.steps(&start, &target, 100, 0, &points());
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].level, 100);
    assert_eq!(build.name(steps[0].take_out[0].place), "Warm Hands");
    assert_eq!(build.name(steps[0].spend[0].place), "Swing");
    assert_eq!(steps[0].spend[0].total, 12);
}

#[test]
fn no_level_takes_out_a_point_it_puts_in() {
    // The points of all levels are more than the target takes: the last
    // ones have nowhere to go but the jab, which is no part of the build.
    let (weights, answers) = weights();
    let (soldier, points) = late();
    let masteries = vec![&soldier];
    let build = Build::new(masteries.clone(), &weights, &answers);
    let start = Allocation::empty(&masteries);
    let target = build.target(&start, 62);
    let steps = build.steps(&start, &target, 1, 0, &points);
    let mut held = std::collections::BTreeMap::new();
    for step in &steps {
        for out in &step.take_out {
            assert!(
                !step.spend.iter().any(|put| put.place == out.place),
                "level {} moves a point out of and into one place",
                step.level
            );
            let have = held.entry(out.place).or_insert(0u32);
            assert!(
                *have >= out.points,
                "level {} takes out more than there is",
                step.level
            );
            *have -= out.points;
            assert_eq!(*have, out.total, "level {}", step.level);
        }
        for put in &step.spend {
            let have = held.entry(put.place).or_insert(0u32);
            *have += put.points;
            assert_eq!(*have, put.total, "level {}", step.level);
        }
    }
    assert!(held.values().sum::<u32>() <= 99);
}

#[test]
fn a_skill_the_player_wants_kept_is_filled_first_and_never_taken_out() {
    let (soldier, rogue) = (soldier(), rogue());
    let masteries = vec![&soldier, &rogue];
    let all = points_by(MAX_LEVEL, &points());
    let empty = Allocation::empty(&masteries);
    // The fire skill is no use to a physical build: it gets nothing.
    let (weights, answers) = weights();
    let plain = Build::new(masteries.clone(), &weights, &answers);
    assert_eq!(plain.target(&empty, all).skills[0][3], 0);
    // Named, it is full, and the rest is planned around it.
    let questions = Questions {
        keep: "warm hands".to_string(),
        ..Questions::default()
    };
    let answers = questions.answers().unwrap();
    let build = Build::new(masteries.clone(), &Weighting::of(&answers), &answers);
    let warm = soldier.skills[3].max_level;
    let target = build.target(&empty, all);
    assert_eq!(target.skills[0][3], warm);
    assert_eq!(target.skills[0][..3], [16, 12, 12]);
    // With few points it comes before everything else.
    let few = build.target(&empty, 4);
    assert_eq!(few.skills[0][3], 4 - few.bars[0]);
    // The plan fills it as soon as its bar is there, and no step takes it out.
    let steps = build.steps(&empty, &target, 1, 0, &points());
    let mut have = 0;
    let mut others = 0;
    for step in &steps {
        for out in &step.take_out {
            assert_ne!(build.name(out.place), "Warm Hands", "level {}", step.level);
        }
        for spend in &step.spend {
            match build.name(spend.place) {
                "Warm Hands" => have = spend.total,
                "Soldier" => {}
                _ if have < warm => others += 1,
                _ => {}
            }
        }
    }
    assert_eq!(have, warm);
    assert_eq!(others, 0, "other skills were taken before the kept one was full");
    // A character that has the points keeps them.
    let mut start = empty.clone();
    start.bars[0] = 10;
    start.skills[0][3] = 5;
    let kept = build.target(&start, 20);
    assert_eq!(kept.skills[0][3], warm);
}

/// A mastery of things to press: two main attacks, two cries that weaken,
/// a charge, a form with claws and a modifier that hangs on either form.
fn beast() -> Mastery {
    let attack = |name: &str, weapon: f32| {
        let mut node = skill(name, SkillKind::Attack, 1, 10, "offensivePhysicalMin", 10.0);
        node.weapon_damage = vec![weapon; 10];
        node
    };
    let cry = |name: &str, lost: f32| skill(name, SkillKind::Attack, 1, 10, "enemy:defensivePhysical", -lost);
    let mut charge = attack("Charge", 150.0);
    charge.moves = true;
    let form = |name: &str, weapon: f32| {
        let mut node = skill(name, SkillKind::Buff, 1, 10, "characterLife", 1.0);
        node.gives = vec![attack("Claws", weapon)];
        node
    };
    let mut fury = skill(
        "Fury",
        SkillKind::Modifier,
        1,
        10,
        "offensivePhysicalModifier",
        20.0,
    );
    fury.parent = Some(5);
    fury.also = vec![6];
    mastery(
        "Beast",
        vec![
            attack("Strike", 200.0),
            attack("Slash", 120.0),
            cry("Howl", 4.0),
            cry("Growl", 2.0),
            charge,
            form("Raven", 100.0),
            form("Wolf", 300.0),
            fury,
        ],
    )
}

#[test]
fn a_build_has_one_skill_for_a_job_and_one_form() {
    let beast = beast();
    let masteries = vec![&beast];
    // The build fights in the form of the wolf.
    let answers = Questions {
        stance: "Wolf".to_string(),
        ..Questions::default()
    }
    .answers()
    .unwrap();
    let weights = Weighting::of(&answers);
    use grimdawnresistor::rate::Job;
    let jobs: Vec<Option<Job>> = beast.skills.iter().map(|node| weights.job(node)).collect();
    assert_eq!(
        jobs,
        [
            Some(Job::Main),
            Some(Job::Main),
            Some(Job::Debuff),
            Some(Job::Debuff),
            Some(Job::Movement),
            None,
            None,
            None
        ]
    );
    let build = Build::new(masteries.clone(), &weights, &answers);
    let target = build.target(&Allocation::empty(&masteries), 200);
    let taken = |name: &str| {
        let at = beast.skills.iter().position(|node| node.name == name).unwrap();
        target.skills[0][at]
    };
    // The better form is on and its claws are the main attack: no other
    // main attack, no second form. The modifier hangs on the form taken.
    assert_eq!((taken("Wolf"), taken("Raven")), (10, 0));
    assert_eq!((taken("Strike"), taken("Slash")), (0, 0));
    assert_eq!(taken("Fury"), 10);
    // One debuff, the better one; the charge has a job of its own.
    assert_eq!((taken("Howl"), taken("Growl")), (10, 0));
    assert_eq!(taken("Charge"), 10);
    // What is left out says which job is taken, and by whom.
    let place = |name: &str| Place {
        mastery: 0,
        skill: beast.skills.iter().position(|node| node.name == name),
    };
    assert_eq!(
        build.odds(&target, place("Strike")),
        [
            "it would be a main attack of the build, and that is Wolf",
            "it stands in for the default weapon attack, and the build is in the form of Wolf, which has none"
        ]
    );
    assert_eq!(
        build.odds(&target, place("Growl")),
        ["it would be a debuff of the build, and that is Howl"]
    );
    assert!(
        build
            .odds(&target, place("Raven"))
            .contains(&"the stance of the build is Wolf".to_string())
    );

    // Without a stance the build fights with its weapons: no form, and
    // the better attack is the main one.
    let open = Questions::default().answers().unwrap();
    let build = Build::new(masteries.clone(), &Weighting::of(&open), &open);
    let target = build.target(&Allocation::empty(&masteries), 200);
    let at = |name: &str| beast.skills.iter().position(|node| node.name == name).unwrap();
    assert_eq!(
        (target.skills[0][at("Wolf")], target.skills[0][at("Raven")]),
        (0, 0)
    );
    assert_eq!(target.skills[0][at("Strike")], 10);
    assert!(
        build
            .odds(&target, place("Wolf"))
            .contains(&"the stance of the build is none: it fights with its weapons".to_string())
    );
    // The stance has its point also when the other form is worth more.
    let raven = Questions {
        stance: "Raven".to_string(),
        ..Questions::default()
    }
    .answers()
    .unwrap();
    let build = Build::new(masteries.clone(), &Weighting::of(&raven), &raven);
    let target = build.target(&Allocation::empty(&masteries), 200);
    assert!(target.skills[0][at("Raven")] >= 1);
    assert_eq!(target.skills[0][at("Wolf")], 0);

    // A skill the player names has the job, whatever else could do it.
    let named = Questions {
        keep: "Growl".to_string(),
        ..Questions::default()
    }
    .answers()
    .unwrap();
    let build = Build::new(masteries.clone(), &Weighting::of(&named), &named);
    let target = build.target(&Allocation::empty(&masteries), 200);
    assert_eq!((target.skills[0][2], target.skills[0][3]), (0, 10));

    // Two buttons: the form's attack and one more.
    let two = Questions {
        buttons: "2".to_string(),
        ..Questions::default()
    }
    .answers()
    .unwrap();
    let build = Build::new(masteries.clone(), &Weighting::of(&two), &two);
    let target = build.target(&Allocation::empty(&masteries), 200);
    let pressed = [2, 3, 4].iter().filter(|at| target.skills[0][**at] > 0).count();
    assert_eq!(pressed, 1);
}

#[test]
fn late_skills_share_the_way_up_the_bar() {
    // A bar that gives nothing, so that only the skills count.
    let bare = |name: &str, skills: Vec<SkillNode>| Mastery {
        bar: vec![Stats::default(); 50],
        ..mastery(name, skills)
    };
    let field = "offensivePhysicalModifier";
    let deep = bare(
        "Deep",
        vec![
            skill("Late One", SkillKind::Passive, 9, 5, field, 40.0),
            skill("Late Two", SkillKind::Passive, 9, 5, field, 40.0),
        ],
    );
    let wide = bare(
        "Wide",
        vec![
            skill("Early One", SkillKind::Passive, 1, 16, field, 4.0),
            skill("Early Two", SkillKind::Passive, 1, 16, field, 4.0),
            skill("Early Three", SkillKind::Passive, 1, 16, field, 4.0),
            skill("Early Four", SkillKind::Passive, 1, 16, field, 4.0),
        ],
    );
    let masteries = vec![&deep, &wide];
    let answers = Questions::default().answers().unwrap();
    let build = Build::new(masteries.clone(), &Weighting::of(&answers), &answers);
    // One late skill alone does not pay for 50 points of bar against the
    // early ones; both together do.
    let target = build.target(&Allocation::empty(&masteries), 60);
    assert_eq!(target.bars[0], 50);
    assert_eq!(target.skills[0], vec![5, 5]);
    // With too few points for both, the early skills stay the better plan.
    let small = build.target(&Allocation::empty(&masteries), 40);
    assert_eq!(small.skills[0], vec![0, 0]);
}

#[test]
fn a_skill_with_its_modifier_takes_the_job_from_the_skill_that_came_first() {
    let bare = |name: &str, skills: Vec<SkillNode>| Mastery {
        bar: vec![Stats::default(); 50],
        ..mastery(name, skills)
    };
    // Two attacks that wait between two uses: both would be the second
    // attack, and the build presses one.
    let attack = |name: &str, tier: u32| {
        let mut node = skill(name, SkillKind::Attack, tier, 1, "offensivePhysicalMin", 10.0);
        node.cooldown = 3.0;
        node
    };
    let hangs = |name: &str, base: usize, tier: u32, levels: u32, each: f32| {
        let mut node = skill(
            name,
            SkillKind::Modifier,
            tier,
            levels,
            "characterOffensiveAbility",
            each,
        );
        node.parent = Some(base);
        node
    };
    let one = bare(
        "One",
        vec![
            attack("Early", 1),
            hangs("Early More", 0, 1, 1, 100.0),
            attack("Late", 1),
            hangs("Late More", 2, 9, 12, 100.0),
        ],
    );
    let masteries = vec![&one];
    let answers = Questions::default().answers().unwrap();
    let build = Build::new(masteries.clone(), &Weighting::of(&answers), &answers);
    // The early attack and its modifier are the best first steps and hold
    // the job; the late one with twelve times the modifier is worth more.
    let target = build.target(&Allocation::empty(&masteries), 70);
    assert_eq!(target.skills[0], vec![0, 0, 1, 12]);
    // Without the points for the way up, the early one stays.
    let small = build.target(&Allocation::empty(&masteries), 30);
    assert_eq!(small.skills[0], vec![1, 1, 0, 0]);
}

#[test]
fn two_one_handed_weapons_keep_a_point_in_the_skill_that_lets_hold_them() {
    // Worth nothing to the answers: by its stats alone it would get no point.
    let mut grip = skill("Twin Grip", SkillKind::Passive, 2, 10, "characterManaRegen", 0.1);
    grip.dual_only = true;
    grip.lets_dual = true;
    let mut held = rogue();
    held.skills.push(grip);
    let at = held.skills.len() - 1;
    let masteries = vec![&held];
    let plan = |weapons: &str| {
        let questions = Questions {
            weapons: weapons.to_string(),
            ..Questions::default()
        };
        let answers = questions.answers().unwrap();
        let build = Build::new(masteries.clone(), &Weighting::of(&answers), &answers);
        let target = build.target(&Allocation::empty(&masteries), 60);
        let place = Place {
            mastery: 0,
            skill: Some(at),
        };
        (target.skills[0][at], build.holds(place))
    };
    assert_eq!(plan("dual"), (1, true));
    assert_eq!(plan("two-hand"), (0, false));
}

#[test]
fn the_build_screen_calls_two_one_handed_weapons_dual_wield() {
    let shown = grimdawnresistor::wizard::BUILD_WEAPONS
        .iter()
        .find(|(value, _)| *value == "dual")
        .map(|(_, shown)| *shown);
    assert_eq!(shown, Some("dual wield"));
}

#[test]
fn a_build_in_a_form_takes_no_skill_that_fires_with_a_default_weapon_attack() {
    // The beasts, and a skill that takes the place of a weapon hit now
    // and then.
    let mut beast = beast();
    let mut bite = skill("Bite", SkillKind::Passive, 1, 10, "offensivePhysicalMin", 30.0);
    bite.weapon_damage = vec![200.0; 10];
    bite.share_of_hits = vec![0.3; 10];
    beast.skills.push(bite);
    // And an attack that stands in for the default weapon attack.
    let mut slash = skill("Slash", SkillKind::Attack, 1, 10, "offensivePhysicalMin", 30.0);
    slash.weapon_damage = vec![150.0; 10];
    beast.skills.push(slash);
    let masteries = vec![&beast];
    let named = Questions {
        keep: "Wolf".to_string(),
        ..Questions::default()
    }
    .answers()
    .unwrap();
    let build = Build::new(masteries.clone(), &Weighting::of(&named), &named);
    let target = build.target(&Allocation::empty(&masteries), 200);
    let at = |name: &str| beast.skills.iter().position(|node| node.name == name).unwrap();
    assert_eq!(target.skills[0][at("Wolf")], 10);
    assert_eq!(target.skills[0][at("Bite")], 0);
    assert_eq!(target.skills[0][at("Slash")], 0);
    assert!(
        build
            .odds(
                &target,
                Place {
                    mastery: 0,
                    skill: Some(at("Slash"))
                }
            )
            .contains(
                &"it stands in for the default weapon attack, and the build is in the form of Wolf, which has none"
                    .to_string()
            )
    );
    assert!(
        build
            .odds(
                &target,
                Place {
                    mastery: 0,
                    skill: Some(at("Bite"))
                }
            )
            .contains(
                &"it fires with a default weapon attack, and the build is in the form of Wolf, which has none"
                    .to_string()
            )
    );
    // No allocation holds both, whichever the plan starts from.
    let open = Questions::default().answers().unwrap();
    let build = Build::new(masteries.clone(), &Weighting::of(&open), &open);
    let target = build.target(&Allocation::empty(&masteries), 200);
    let forms = target.skills[0][at("Wolf")] + target.skills[0][at("Raven")];
    assert!(forms == 0 || target.skills[0][at("Bite")] == 0);
}

#[test]
fn an_exclusive_skill_stays_until_the_one_that_replaces_it_has_a_point() {
    let (weights, answers) = weights();
    let passive = |name: &str, tier: u32, levels: u32, per_level: f32| {
        let field = "offensivePhysicalModifier";
        skill(name, SkillKind::Passive, tier, levels, field, per_level)
    };
    let mut old = passive("Old Bond", 1, 10, 2.0);
    old.exclusive = true;
    let mut new = passive("New Bond", 9, 10, 40.0);
    new.exclusive = true;
    // The points of the old bond would do more in the strong arm at once.
    let soldier = mastery("Soldier", vec![old, new, passive("Strong Arm", 1, 16, 30.0)]);
    let masteries = vec![&soldier];
    let build = Build::new(masteries.clone(), &weights, &answers);
    let mut start = Allocation::empty(&masteries);
    start.bars[0] = 1;
    start.skills[0][0] = 10;
    let mut target = start.clone();
    target.bars[0] = 50;
    target.skills[0] = vec![0, 10, 16];
    let steps = build.steps(&start, &target, 20, 0, &vec![1; 99]);
    let level = |list: fn(&grimdawnresistor::plan::LevelStep) -> &Vec<grimdawnresistor::plan::Spend>,
                 name: &str| {
        steps
            .iter()
            .find(|step| list(step).iter().any(|spend| build.name(spend.place) == name))
            .map(|step| step.level)
    };
    let out = level(|step| &step.take_out, "Old Bond");
    assert!(
        out.is_some_and(|level| level > 20 && level < MAX_LEVEL),
        "{out:?}"
    );
    assert_eq!(out, level(|step| &step.spend, "New Bond"));

    // With no other such skill at the end, its points move at once.
    target.skills[0] = vec![0, 0, 16];
    let steps = build.steps(&start, &target, 20, 0, &vec![1; 99]);
    assert_eq!(steps[0].level, 20);
    assert_eq!(build.name(steps[0].take_out[0].place), "Old Bond");
}

#[test]
fn an_exclusive_skill_makes_way_when_the_new_one_gets_its_point_in_the_same_step() {
    let (weights, answers) = weights();
    let passive = |name: &str, tier: u32, levels: u32, per_level: f32| {
        let field = "offensivePhysicalModifier";
        skill(name, SkillKind::Passive, tier, levels, field, per_level)
    };
    let mut old = passive("Old Bond", 9, 10, 0.01);
    old.exclusive = true;
    let mut new = passive("New Bond", 9, 10, 40.0);
    new.exclusive = true;
    let soldier = mastery("Soldier", vec![new]);
    let rogue = mastery("Rogue", vec![old]);
    let masteries = vec![&soldier, &rogue];
    let build = Build::new(masteries.clone(), &weights, &answers);
    // The bar the old bond needs holds the points the new one waits for.
    let mut start = Allocation::empty(&masteries);
    start.bars = vec![20, 50];
    start.skills[1][0] = 10;
    let mut target = Allocation::empty(&masteries);
    target.bars = vec![50, 1];
    target.skills[0][0] = 10;
    let steps = build.steps(&start, &target, 60, 0, &vec![1; 99]);
    assert_eq!(steps[0].level, 60);
    let names = |list: &[grimdawnresistor::plan::Spend]| -> Vec<String> {
        list.iter()
            .map(|spend| build.name(spend.place).to_string())
            .collect()
    };
    assert!(names(&steps[0].take_out).contains(&"Old Bond".to_string()));
    assert!(names(&steps[0].spend).contains(&"New Bond".to_string()));
}
