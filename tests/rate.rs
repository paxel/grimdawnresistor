use grimdawnresistor::item::Stats;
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

fn node(kind: SkillKind, levels: &[&[(&str, f32)]]) -> SkillNode {
    SkillNode {
        record: "records/skills/test.dbr".to_string(),
        name: "Test".to_string(),
        kind,
        tier: 1,
        max_level: levels.len() as u32,
        parent: None,
        stats: levels.iter().map(|level| stats(level)).collect(),
        weapon_damage: vec![0.0; levels.len()],
        cooldown: 0.0,
        radius: 0.0,
        weapons: Vec::new(),
        dual_only: false,
        exclusive: false,
        gives: Vec::new(),
    }
}

fn weighting(change: fn(&mut Questions)) -> Weighting {
    let mut questions = Questions::default();
    change(&mut questions);
    Weighting::of(&questions.answers().unwrap())
}

#[test]
fn the_damage_type_of_the_answers_decides_what_a_bonus_is_worth() {
    let physical = weighting(|_| {});
    let bonus = stats(&[("offensivePhysicalModifier", 50.0)]);
    let other = stats(&[("offensiveFireModifier", 50.0)]);
    assert!(physical.stats(&bonus) > 0.0);
    assert_eq!(physical.stats(&other), 0.0);
    // A second damage type counts half.
    let both = weighting(|q| q.second_damage = "fire".to_string());
    assert_eq!(both.stats(&other), physical.stats(&bonus) / 2.0);
    // A bonus to all damage counts for every build.
    let all = stats(&[("offensiveTotalDamageModifier", 50.0)]);
    assert_eq!(physical.stats(&all), physical.stats(&bonus));
}

#[test]
fn the_named_ways_of_staying_alive_count_most_and_the_others_a_little() {
    let armor = weighting(|_| {});
    let life = weighting(|q| q.survive = "life".to_string());
    let health = stats(&[("characterLifeModifier", 10.0)]);
    assert!(life.stats(&health) > armor.stats(&health));
    assert!(armor.stats(&health) > 0.0);
    // Block counts only for a build that holds a shield.
    let block = stats(&[("defensiveBlockModifier", 10.0)]);
    assert_eq!(armor.stats(&block), 0.0);
    assert!(weighting(|q| q.weapons = "shield".to_string()).stats(&block) > 0.0);
    let second = weighting(|q| q.second_survive = "life".to_string());
    assert!(second.stats(&health) > armor.stats(&health));
    assert!(life.stats(&health) > second.stats(&health));
}

#[test]
fn a_skill_is_worth_more_with_every_level_and_nothing_without_its_weapon() {
    let weights = weighting(|_| {});
    let mut passive = node(
        SkillKind::Passive,
        &[
            &[("offensivePhysicalModifier", 10.0)],
            &[("offensivePhysicalModifier", 20.0)],
        ],
    );
    assert_eq!(weights.skill(&passive, 0), 0.0);
    assert!(weights.skill(&passive, 2) > weights.skill(&passive, 1));
    // More levels than the skill has count as its last one.
    assert_eq!(weights.skill(&passive, 5), weights.skill(&passive, 2));
    passive.weapons = vec!["Shield"];
    assert_eq!(weights.skill(&passive, 2), 0.0);
    let shield = weighting(|q| q.weapons = "shield".to_string());
    assert!(shield.skill(&passive, 2) > 0.0);
    passive.weapons = Vec::new();
    passive.dual_only = true;
    assert_eq!(shield.skill(&passive, 2), 0.0);
    assert!(weighting(|q| q.weapons = "dual".to_string()).skill(&passive, 2) > 0.0);
}

#[test]
fn an_attack_counts_by_source_area_and_cooldown() {
    let mut swing = node(SkillKind::Attack, &[&[("offensivePhysicalMin", 100.0)]]);
    swing.weapon_damage = vec![200.0];
    let mut spell = node(SkillKind::Attack, &[&[("offensivePhysicalMin", 100.0)]]);
    let melee = weighting(|_| {});
    let caster = weighting(|q| q.source = "spells".to_string());
    // A weapon attack is for melee and ranged, a spell for spells.
    assert!(melee.skill(&swing, 1) > melee.skill(&spell, 1));
    assert!(caster.skill(&spell, 1) > melee.skill(&spell, 1));
    // The second source counts, less than the first.
    let both = weighting(|q| q.second_source = "spells".to_string());
    assert!(both.skill(&spell, 1) > melee.skill(&spell, 1));
    assert!(caster.skill(&spell, 1) > both.skill(&spell, 1));
    // An area counts for area first, a single target for single target first.
    let single = weighting(|q| {
        q.source = "spells".to_string();
        q.focus = "single".to_string();
    });
    let narrow = caster.skill(&spell, 1);
    assert!(single.skill(&spell, 1) > narrow);
    spell.radius = 4.0;
    assert!(caster.skill(&spell, 1) > narrow);
    // A long cooldown takes from an attack.
    let quick = caster.skill(&spell, 1);
    spell.cooldown = 8.0;
    assert!(caster.skill(&spell, 1) < quick);
}

#[test]
fn pets_count_for_a_pet_build_and_the_play_style_shifts_passives_and_attacks() {
    let pet = node(SkillKind::Pet, &[&[], &[]]);
    let melee = weighting(|_| {});
    let master = weighting(|q| q.source = "pets".to_string());
    let helper = weighting(|q| q.second_source = "pets".to_string());
    assert!(master.skill(&pet, 1) > helper.skill(&pet, 1));
    assert!(helper.skill(&pet, 1) > 0.0);
    // A build without pets gives a pet nothing.
    assert_eq!(melee.skill(&pet, 1), 0.0);
    assert!(master.skill(&pet, 2) > master.skill(&pet, 1));
    // A form holds nothing itself: it counts with the best attack it gives.
    let mut form = node(SkillKind::Buff, &[&[], &[]]);
    assert_eq!(melee.skill(&form, 2), 0.0);
    let mut claws = node(
        SkillKind::Attack,
        &[
            &[("offensivePhysicalMin", 10.0)],
            &[("offensivePhysicalMin", 30.0)],
        ],
    );
    claws.weapon_damage = vec![70.0, 77.0];
    let mut charge = node(SkillKind::Attack, &[&[], &[]]);
    charge.weapon_damage = vec![20.0, 22.0];
    form.gives = vec![charge.clone(), claws.clone()];
    assert_eq!(melee.skill(&form, 1), melee.skill(&claws, 1));
    assert_eq!(melee.skill(&form, 2), melee.skill(&claws, 2));
    assert!(melee.skill(&form, 2) > melee.skill(&form, 1));
    assert!(melee.skill(&claws, 2) > melee.skill(&charge, 2));

    // What a pet learns counts with every level, for a pet build only.
    let learns = node(SkillKind::PetModifier, &[&[], &[]]);
    assert!(master.skill(&learns, 2) > master.skill(&learns, 1));
    assert!(master.skill(&learns, 1) > 0.0);
    assert_eq!(melee.skill(&learns, 2), 0.0);
    // What an item or a skill gives to pets counts for the pet build only.
    let bonus = stats(&[("pet:offensiveTotalDamageModifier", 40.0)]);
    assert!(master.stats(&bonus) > 0.0);
    assert_eq!(melee.stats(&bonus), 0.0);
    // Few buttons: a passive counts more than with many active skills.
    let passive = node(SkillKind::Passive, &[&[("offensivePhysicalModifier", 10.0)]]);
    let many = weighting(|q| q.style = "many".to_string());
    assert!(melee.skill(&passive, 1) > many.skill(&passive, 1));
}
