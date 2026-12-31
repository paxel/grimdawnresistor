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
        ..SkillNode::default()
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
    // A bonus in percent counts by the share its type has in what the
    // build deals. Nothing is measured here, so the named types stand
    // in: the main one with 2 parts, the second with 1.5, and a second
    // type counts three quarters.
    let near = |left: f32, right: f32| assert!((left - right).abs() < 1e-3, "{left} is not {right}");
    let both = weighting(|q| q.second_damage = "fire".to_string());
    // A bonus to all damage counts once for a main type and three
    // quarters for a second one: 1.75 here, spread by the shares.
    near(
        both.stats(&other),
        physical.stats(&bonus) * 1.75 * 0.75 * 1.5 / 3.5,
    );
    near(both.stats(&bonus), physical.stats(&bonus) * 1.75 * 2.0 / 3.5);
    // Flat damage counts whatever its type: half for one that is not named.
    let flat = |field: &str| physical.stats(&stats(&[(field, 10.0)]));
    assert_eq!(flat("offensiveFireMin"), flat("offensivePhysicalMin") / 2.0);
    assert_eq!(
        both.stats(&stats(&[("offensiveFireMin", 10.0)])),
        flat("offensivePhysicalMin") * 0.75
    );
    // Several main types share what one alone would count.
    let many = weighting(|q| {
        q.damage = "physical,fire".to_string();
        q.second_damage = "elemental".to_string();
    });
    near(many.stats(&other), physical.stats(&bonus) * 3.5 * 2.0 / 7.0);
    let cold = stats(&[("offensiveColdModifier", 50.0)]);
    near(many.stats(&cold), physical.stats(&bonus) * 3.5 * 0.75 * 1.5 / 7.0);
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
    // Few buttons: a passive counts more than with many skills to press.
    let passive = node(SkillKind::Passive, &[&[("offensivePhysicalModifier", 10.0)]]);
    let few = weighting(|q| q.buttons = "3".to_string());
    assert!(few.skill(&passive, 1) > melee.skill(&passive, 1));
}

#[test]
fn the_parts_of_a_worth_add_up_to_it_and_name_what_counts_most() {
    let melee = weighting(|_| {});
    let mut swing = node(
        SkillKind::Attack,
        &[&[("offensivePhysicalMin", 10.0), ("characterLife", 100.0)]],
    );
    swing.weapon_damage = vec![120.0];
    let aura = node(
        SkillKind::Aura,
        &[&[
            ("offensivePhysicalModifier", 20.0),
            ("defensiveProtectionModifier", 5.0),
        ]],
    );
    let pet = node(SkillKind::Pet, &[&[]]);
    let mut form = node(SkillKind::Buff, &[&[]]);
    form.gives = vec![swing.clone()];
    for skill in [&swing, &aura, &pet, &form] {
        for weights in [&melee, &weighting(|q| q.source = "pets".to_string())] {
            assert_eq!(weights.parts(skill, 1).total(), weights.skill(skill, 1));
        }
    }
    let parts = melee.parts(&swing, 1);
    assert!(parts.pressed > 0.0 && parts.alive > 0.0 && parts.bonus == 0.0);
    assert_eq!(parts.most(), Some("its damage when pressed"));
    let text = parts.text();
    assert!(text.starts_with("damage when pressed "), "{text}");
    assert!(text.contains(", staying alive "), "{text}");
    assert_eq!(melee.parts(&aura, 1).most(), Some("its bonuses to the damage"));
    assert_eq!(melee.parts(&form, 1).most(), Some("the attacks its form gives"));
    // Nothing is said plainly.
    assert_eq!(melee.parts(&pet, 1).most(), None);
    assert_eq!(melee.parts(&pet, 1).text(), "nothing the answers ask for");
}

#[test]
fn what_is_at_odds_with_the_answers_is_said_in_words() {
    let melee = weighting(|_| {});
    // A pet in a build without pets.
    let pet = node(SkillKind::Pet, &[&[]]);
    assert_eq!(melee.odds(&pet), ["pets are no damage source of this build"]);
    assert!(weighting(|q| q.source = "pets".to_string()).odds(&pet).is_empty());
    // A spell of another damage type that waits long, in a melee build.
    let mut curse = node(SkillKind::Attack, &[&[("offensiveLifeMin", 50.0)]]);
    curse.cooldown = 6.0;
    assert_eq!(
        melee.odds(&curse),
        [
            "it is a spell, which is no damage source of this build",
            "it waits 6 s between two uses",
            "it deals vitality damage, which counts half: the build is about physical"
        ]
    );
    // A skill for a weapon the build does not hold.
    let mut shot = node(SkillKind::Attack, &[&[("offensivePhysicalMin", 5.0)]]);
    shot.weapons = vec!["Ranged2h"];
    assert_eq!(melee.odds(&shot), ["the build cannot use it with its weapons"]);
    // Nothing is at odds with a swing of the weapon.
    let mut swing = node(SkillKind::Attack, &[&[("offensivePhysicalMin", 10.0)]]);
    swing.weapon_damage = vec![120.0];
    assert!(melee.odds(&swing).is_empty());
}

#[test]
fn crit_damage_and_what_the_enemy_loses_count_for_the_damage() {
    let pierce = weighting(|q| q.damage = "pierce".to_string());
    assert!(pierce.stats(&stats(&[("offensiveCritDamageModifier", 10.0)])) > 0.0);
    // A debuff lowers the enemy's resistance to the damage of the build;
    // its values are no loss of the character.
    let cry = stats(&[
        ("enemy:defensivePierce", -20.0),
        ("enemy:characterDefensiveAbility", -100.0),
    ]);
    assert!(pierce.stats(&cry) > 0.0);
    let fire = weighting(|q| q.damage = "fire".to_string());
    assert!(pierce.stats(&cry) > fire.stats(&cry));
    // Reduced resistance of every kind, and of all elements for one of them.
    let all = stats(&[("offensiveTotalResistanceReductionAbsoluteMin", 10.0)]);
    assert_eq!(pierce.stats(&all), fire.stats(&all));
    let elemental = stats(&[("enemy:defensiveElementalResistance", -10.0)]);
    assert!(fire.stats(&elemental) > pierce.stats(&elemental));
    assert!(pierce.stats(&elemental) > 0.0);
    // A resistance point counts more than a percent of damage bonus.
    let bonus = stats(&[("offensivePierceModifier", 10.0)]);
    assert!(pierce.stats(&stats(&[("enemy:defensivePierce", -10.0)])) > pierce.stats(&bonus));
    // An attack that carries a debuff is worth it beside its damage.
    let attack = node(SkillKind::Attack, &[&[("enemy:defensivePierce", -20.0)]]);
    assert!(pierce.parts(&attack, 1).bonus > 0.0);
}

#[test]
fn speed_counts_for_the_source_it_serves() {
    let melee = weighting(|_| {});
    let spells = weighting(|q| q.source = "spells".to_string());
    let attack = stats(&[("characterAttackSpeedModifier", 10.0)]);
    let cast = stats(&[("characterSpellCastSpeedModifier", 10.0)]);
    assert!(melee.stats(&attack) > 0.0 && melee.stats(&cast) == 0.0);
    assert!(spells.stats(&cast) > 0.0 && spells.stats(&attack) == 0.0);
    let both = weighting(|q| q.second_source = "spells".to_string());
    assert_eq!(both.stats(&cast), melee.stats(&attack) / 2.0);
}

#[test]
fn every_build_needs_all_ways_of_staying_alive_and_its_attributes() {
    // A way the answers do not name counts half of a named one.
    let armor = weighting(|_| {});
    let life = weighting(|q| q.survive = "life".to_string());
    let health = stats(&[("characterLife", 1000.0)]);
    assert_eq!(armor.stats(&health), life.stats(&health) / 2.0);
    // Physique is life and defensive ability; resistances and a weaker
    // enemy count for every build alike.
    assert!(armor.stats(&stats(&[("characterStrength", 100.0)])) > 0.0);
    let resist = stats(&[("defensivePhysical", 10.0)]);
    assert_eq!(armor.stats(&resist), life.stats(&resist));
    assert!(armor.stats(&stats(&[("enemy:offensiveTotalDamageReductionPercentMin", 20.0)])) > 0.0);
    // Cunning serves weapon damage, spirit the damage of magic.
    let fire = weighting(|q| q.damage = "fire".to_string());
    let cunning = stats(&[("characterDexterity", 100.0)]);
    let spirit = stats(&[("characterIntelligence", 100.0)]);
    assert!(armor.stats(&cunning) > fire.stats(&cunning));
    assert!(fire.stats(&spirit) > armor.stats(&spirit));
    assert_eq!(armor.stats(&spirit), 0.0);
}

#[test]
fn a_skill_that_fires_at_low_health_saves_and_hard_content_counts_it_more() {
    let levels: &[&[(&str, f32)]] = &[&[("damageAbsorptionPercent", 40.0)]];
    let always = node(SkillKind::Passive, levels);
    let mut low = node(SkillKind::Passive, levels);
    low.low_health = true;
    low.duration = 5.0;
    low.cooldown = 5.0;
    let farming = weighting(|_| {});
    // It is on half of the time, and then it counts double: as much as a
    // skill that is always there, under a name of its own.
    let parts = farming.parts(&low, 1);
    assert_eq!(parts.alive, 0.0);
    assert_eq!(parts.saves, farming.parts(&always, 1).alive);
    assert!(
        parts.text().starts_with("saving you when low "),
        "{}",
        parts.text()
    );
    // One that is ready more often is worth more.
    low.cooldown = 1.0;
    assert!(farming.parts(&low, 1).saves > parts.saves);
    // Hard content weighs all of staying alive higher, damage not.
    let hard = weighting(|q| q.content = "hard".to_string());
    assert!(hard.parts(&always, 1).alive > farming.parts(&always, 1).alive);
    let bonus = stats(&[("offensivePhysicalModifier", 50.0)]);
    assert_eq!(hard.stats(&bonus), farming.stats(&bonus));
    // A celestial power that fires at low health counts the same way.
    let shell = stats(&[("damageAbsorptionPercent", 40.0)]);
    assert_eq!(
        farming.power(&shell, 0.0, true),
        farming.power(&shell, 0.0, false)
    );
}

#[test]
fn the_first_point_of_an_effect_counts_for_the_effect_being_there() {
    let weights = weighting(|q| q.survive = "regeneration".to_string());
    let levels: &[&[(&str, f32)]] = &[
        &[("skillLifePercent", 3.0)],
        &[("skillLifePercent", 4.0)],
        &[("skillLifePercent", 6.0)],
    ];
    let heal = node(SkillKind::Passive, levels);
    let first = weights.parts(&heal, 1);
    assert!(first.presence > 0.0);
    assert!(first.text().contains("being there"), "{}", first.text());
    // The first point is worth more than any later one, and more points
    // are still worth more.
    let worth: Vec<f32> = (0..=3).map(|level| weights.skill(&heal, level)).collect();
    assert!(worth[1] - worth[0] > worth[2] - worth[1]);
    assert!(worth[1] - worth[0] > worth[3] - worth[2]);
    assert!(worth[3] > worth[2] && worth[2] > worth[1]);
    // A plain bonus is only as big as its points.
    let bonus = node(
        SkillKind::Passive,
        &[
            &[("offensivePhysicalModifier", 10.0)],
            &[("offensivePhysicalModifier", 20.0)],
        ],
    );
    assert_eq!(weighting(|_| {}).parts(&bonus, 1).presence, 0.0);
}

#[test]
fn what_a_modifier_gives_an_attack_counts_for_that_attack_alone() {
    let fire = weighting(|q| {
        q.source = "spells".to_string();
        q.damage = "fire".to_string();
    });
    let more = node(SkillKind::Modifier, &[&[("offensiveFireModifier", 100.0)]]);
    let weak = node(SkillKind::Attack, &[&[("offensiveFireMin", 10.0)]]);
    let strong = node(SkillKind::Attack, &[&[("offensiveFireMin", 100.0)]]);
    // The bonus is no bonus of the build: it doubles what the attack deals.
    let on_weak = fire.parts_on(&more, Some(&weak), 1);
    assert_eq!(on_weak.bonus, 0.0);
    assert!((on_weak.pressed - fire.parts(&weak, 1).pressed).abs() < 1e-3);
    assert!(fire.parts_on(&more, Some(&strong), 1).pressed > on_weak.pressed);
    // Crit damage of the attack is the attack's as well.
    let crit = node(SkillKind::Modifier, &[&[("offensiveCritDamageModifier", 50.0)]]);
    assert_eq!(fire.parts_on(&crit, Some(&weak), 1).bonus, 0.0);
    assert!(fire.parts_on(&crit, Some(&weak), 1).pressed > 0.0);
    // What it takes from the enemy helps every hit of the build.
    let shred = node(
        SkillKind::Modifier,
        &[&[("offensiveTotalResistanceReductionAbsoluteMin", 10.0)]],
    );
    assert!(fire.parts_on(&shred, Some(&weak), 1).bonus > 0.0);
    // So does what it gives the character while the attack is used.
    let keen = node(SkillKind::Modifier, &[&[("characterOffensiveAbility", 50.0)]]);
    assert!(fire.parts_on(&keen, Some(&weak), 1).bonus > 0.0);
    // The modifier of an aura gives the character what it has.
    let aura = node(SkillKind::Aura, &[&[("offensiveFireModifier", 10.0)]]);
    assert!(fire.parts_on(&more, Some(&aura), 1).bonus > 0.0);
}

#[test]
fn a_buff_that_is_pressed_has_a_job_of_its_own() {
    use grimdawnresistor::rate::Job;
    let weights = weighting(|q| q.damage = "fire".to_string());
    // Ten seconds of more damage every 24: pressed, and no attack.
    let mut buff = node(SkillKind::Buff, &[&[("offensiveFireModifier", 100.0)]]);
    buff.duration = 10.0;
    buff.cooldown = 24.0;
    assert_eq!(weights.job(&buff), Some(Job::Buff));
    // What is set down and deals damage itself is an attack beside the main one.
    let mut totem = node(SkillKind::Buff, &[&[("offensiveFireMin", 50.0)]]);
    totem.summon = true;
    totem.cooldown = 4.0;
    assert_eq!(weights.job(&totem), Some(Job::Second));
    // A buff that is kept up is no button.
    buff.duration = 60.0;
    assert_eq!(weights.job(&buff), None);
}

#[test]
fn damage_a_skill_absorbs_counts_for_every_build() {
    let dodge = weighting(|q| q.survive = "dodge".to_string());
    let armor = weighting(|q| q.survive = "armor".to_string());
    // A share of every hit counts whatever way the build stays alive.
    let share = stats(&[("damageAbsorptionPercent", 20.0)]);
    assert!(dodge.alive(&share) > 0.0);
    assert_eq!(dodge.alive(&share), armor.alive(&share));
    // It is worth what an enemy is worth that deals as much less.
    let weaker = stats(&[("offensiveTotalDamageReductionPercentMin", 20.0)]);
    assert_eq!(dodge.alive(&share), dodge.alive(&weaker));
    // Points taken off a hit are the way of armor.
    let points = stats(&[("damageAbsorption", 100.0)]);
    assert!(armor.alive(&points) > dodge.alive(&points));
    assert!(dodge.alive(&points) > 0.0);
}

#[test]
fn a_pet_counts_by_how_many_there_are_and_its_skills_by_what_they_do() {
    let master = weighting(|q| q.source = "pets".to_string());
    let melee = weighting(|_| {});
    // Three skeletons are worth three times one hound.
    let hound = node(SkillKind::Pet, &[&[], &[]]);
    let mut skeletons = node(SkillKind::Pet, &[&[], &[]]);
    skeletons.pets = vec![3.0, 3.0];
    assert_eq!(master.skill(&skeletons, 2), 3.0 * master.skill(&hound, 2));
    // One that lasts 5 s and can be called every 10 is there half the time.
    let mut wraith = hound.clone();
    wraith.lasts = 5.0;
    wraith.cooldown = 10.0;
    assert_eq!(master.skill(&wraith, 2), 0.5 * master.skill(&hound, 2));
    // A modifier that adds pets is worth the pets it adds, at their full level.
    let mut legion = node(SkillKind::Modifier, &[&[], &[]]);
    legion.pets = vec![1.0, 2.0];
    assert_eq!(
        master.parts_on(&legion, Some(&skeletons), 2).pets,
        2.0 * master.skill(&hound, 2)
    );
    assert_eq!(melee.parts_on(&legion, Some(&skeletons), 2).total(), 0.0);
    // A skill of a pet counts by its hits and by what it gives the pet.
    let mut bite = node(SkillKind::PetModifier, &[&[("offensiveFireMin", 100.0)]]);
    bite.weapon_damage = vec![200.0];
    let idle = node(SkillKind::PetModifier, &[&[]]);
    assert!(master.skill(&bite, 1) > master.skill(&idle, 1));
    let tough = node(SkillKind::PetModifier, &[&[("characterLifeModifier", 30.0)]]);
    assert!(master.skill(&tough, 1) > master.skill(&idle, 1));
    // What it gives the pet is not the character's; an aura is.
    assert_eq!(master.parts(&tough, 1).alive, 0.0);
    let mut aura = tough.clone();
    aura.shared = true;
    assert!(master.parts(&aura, 1).alive > 0.0);
    // A build without pets does not count on a pet staying alive.
    assert_eq!(melee.skill(&aura, 1), 0.0);
    // Life and resistances of the pets count for the build about pets.
    let bonds = stats(&[("pet:characterLifeModifier", 40.0), ("pet:defensiveFire", 20.0)]);
    assert!(master.stats(&bonds) > 0.0);
    assert_eq!(melee.stats(&bonds), 0.0);
}

#[test]
fn a_transmuter_that_shortens_the_wait_is_worth_a_number() {
    let weights = weighting(|_| {});
    let mut quick = node(SkillKind::Transmuter, &[&[]]);
    quick.cooldown = -4.0;
    assert!(weights.skill(&quick, 1).is_finite());
}

#[test]
fn a_pressed_skill_counts_by_the_share_of_the_time_it_lasts() {
    let weights = weighting(|q| q.damage = "fire".to_string());
    let levels: &[&[(&str, f32)]] = &[&[
        ("offensiveFireModifier", 100.0),
        ("defensiveFire", 20.0),
        ("skillLifePercent", 10.0),
    ]];
    let mut always = node(SkillKind::Buff, levels);
    always.duration = 10.0;
    always.cooldown = 10.0;
    let mut short = always.clone();
    short.cooldown = 40.0;
    // Ten seconds of every forty: a quarter of the bonus.
    let (full, part) = (weights.parts(&always, 1), weights.parts(&short, 1));
    assert!((part.bonus - 0.25 * full.bonus).abs() < 1e-3);
    // The heal comes at once, whatever the buff lasts.
    let heal = weights.alive(&stats(&[("skillLifePercent", 10.0)]));
    assert!((part.alive - heal - 0.25 * (full.alive - heal)).abs() < 1e-3);
    // A debuff an attack leaves counts the same way; its damage does not.
    let hit: &[&[(&str, f32)]] = &[&[("offensiveFireMin", 100.0), ("enemy:defensiveFire", -20.0)]];
    let mut curse = node(SkillKind::Attack, hit);
    curse.duration = 3.0;
    curse.cooldown = 6.0;
    let mut lasting = curse.clone();
    lasting.duration = 6.0;
    assert!((weights.parts(&curse, 1).bonus - 0.5 * weights.parts(&lasting, 1).bonus).abs() < 1e-3);
    assert_eq!(
        weights.parts(&curse, 1).pressed,
        weights.parts(&lasting, 1).pressed
    );
}

#[test]
fn a_pet_grows_by_what_its_own_scaling_gives_it() {
    let master = weighting(|q| q.source = "pets".to_string());
    let plain = node(SkillKind::Pet, &[&[], &[]]);
    let mut grown = plain.clone();
    grown.creature = vec![
        stats(&[]),
        stats(&[
            ("offensiveTotalDamageModifier", 50.0),
            ("characterLifeModifier", 20.0),
        ]),
    ];
    // At its first level the creature has nothing yet; then its damage
    // and its life count.
    assert!(master.skill(&grown, 1) < master.skill(&plain, 1));
    let mut strong = grown.clone();
    strong.creature[1] = stats(&[("offensiveTotalDamageModifier", 150.0)]);
    assert!(master.skill(&strong, 2) > master.skill(&grown, 2));
    // A bonus to all pets counts more than the same bonus of one creature.
    let one = master.skill(&strong, 2) - master.skill(&grown, 2);
    let all = master.stats(&stats(&[("pet:offensiveTotalDamageModifier", 100.0)]))
        - master.stats(&stats(&[("pet:characterLifeModifier", 20.0)]));
    assert!(all > one);
}

#[test]
fn what_a_modifier_gives_through_an_attack_counts_by_how_the_attack_fits() {
    let gift: &[&[(&str, f32)]] = &[&[
        ("characterDefensiveAbility", 100.0),
        ("characterAttackSpeedModifier", 10.0),
    ]];
    let modifier = node(SkillKind::Modifier, gift);
    let mut swing = node(SkillKind::Attack, &[&[("offensivePhysicalMin", 50.0)]]);
    swing.weapon_damage = vec![120.0];
    let spell = node(SkillKind::Attack, &[&[("offensivePhysicalMin", 50.0)]]);
    // A build of spells never swings: what hangs on the weapon attack is
    // worth less to it than the same on a spell.
    let caster = weighting(|q| q.source = "spells".to_string());
    let on_swing = caster.parts_on(&modifier, Some(&swing), 1);
    let on_spell = caster.parts_on(&modifier, Some(&spell), 1);
    assert!(on_spell.alive > 0.0);
    assert!(on_swing.alive < on_spell.alive);
    // For a build of weapons it is the other way round.
    let fighter = weighting(|_| {});
    assert!(
        fighter.parts_on(&modifier, Some(&swing), 1).total()
            > fighter.parts_on(&modifier, Some(&spell), 1).total()
    );
}

#[test]
fn damage_counts_by_how_often_it_is_dealt() {
    let weights = weighting(|q| q.source = "spells".to_string());
    let hit: &[&[(&str, f32)]] = &[&[("offensivePhysicalMin", 100.0)]];
    let spam = node(SkillKind::Attack, hit);
    let mut waits = spam.clone();
    waits.cooldown = 4.0;
    let mut long = spam.clone();
    long.cooldown = 8.0;
    // Used every half second against once in four: eight times the
    // damage, and a quarter more as the attack that is held down.
    assert!((weights.skill(&spam, 1) - 1.25 * 8.0 * weights.skill(&waits, 1)).abs() < 1e-3);
    assert!((weights.skill(&waits, 1) - 2.0 * weights.skill(&long, 1)).abs() < 1e-3);
    // What a modifier adds is dealt as often as its attack is used.
    let more = node(SkillKind::Modifier, hit);
    let on_spam = weights.parts_on(&more, Some(&spam), 1).pressed;
    let on_wait = weights.parts_on(&more, Some(&waits), 1).pressed;
    // And counts a quarter more on the attack that is held down.
    assert!((on_spam - 1.25 * 8.0 * on_wait).abs() < 1e-3);
}

#[test]
fn the_attack_that_is_held_down_deals_a_named_damage_type() {
    use grimdawnresistor::rate::Job;
    let physical = weighting(|_| {});
    let swing = |field: &str| {
        let mut attack = node(SkillKind::Attack, &[&[(field, 10.0)]]);
        attack.weapon_damage = vec![120.0];
        attack
    };
    assert_eq!(physical.job(&swing("offensivePhysicalMin")), Some(Job::Main));
    // An attack of another type is an attack beside it, and worth less.
    let fire = swing("offensiveFireMin");
    assert_eq!(physical.job(&fire), Some(Job::Second));
    assert!(physical.skill(&fire, 1) > 0.0);
    assert!(physical.skill(&fire, 1) < physical.skill(&swing("offensivePhysicalMin"), 1));
    // Named as a second type it can be held down.
    let both = weighting(|q| q.second_damage = "fire".to_string());
    assert_eq!(both.job(&fire), Some(Job::Main));
    // A swing that deals nothing but the weapon's damage can, too.
    let mut bare = node(SkillKind::Attack, &[&[]]);
    bare.weapon_damage = vec![120.0];
    assert_eq!(physical.job(&bare), Some(Job::Main));
}

#[test]
fn every_way_of_staying_alive_counts_and_the_named_ones_count_more() {
    // Healing counts for every build; the two named ways count twice
    // and one and a half times what any other way counts.
    let heal = stats(&[("characterLifeRegen", 10.0)]);
    let other = weighting(|_| {}).stats(&heal);
    let main = weighting(|q| q.survive = "regeneration".to_string()).stats(&heal);
    let second = weighting(|q| q.second_survive = "regeneration".to_string()).stats(&heal);
    assert!(other > 0.0);
    assert!((main - 2.0 * other).abs() < 1e-3, "{main} {other}");
    assert!((second - 1.5 * other).abs() < 1e-3, "{second} {other}");
}

#[test]
fn the_attack_the_player_names_is_the_one_that_is_held_down() {
    use grimdawnresistor::rate::Job;
    let swing = |name: &str, field: &str| {
        let mut attack = node(SkillKind::Attack, &[&[(field, 10.0)]]);
        attack.name = name.to_string();
        attack.weapon_damage = vec![120.0];
        attack
    };
    let slash = swing("Slash", "offensivePhysicalMin");
    let burn = swing("Burn", "offensiveFireMin");
    // The plan proposes the attack of the named type.
    let proposed = weighting(|_| {});
    assert_eq!(proposed.job(&slash), Some(Job::Main));
    assert_eq!(proposed.job(&burn), Some(Job::Second));
    // A named attack wins over the damage types, and no other is held down.
    let named = weighting(|q| q.main_attack = "burn".to_string());
    assert_eq!(named.job(&burn), Some(Job::Main));
    assert_eq!(named.job(&slash), Some(Job::Second));
    // A pet build has no main attack; "propose" is none either.
    let pets = Questions {
        source: "pets".to_string(),
        main_attack: "Burn".to_string(),
        ..Questions::default()
    };
    assert_eq!(pets.answers().unwrap().main_attack, None);
    let asked = Questions {
        main_attack: "propose".to_string(),
        ..Questions::default()
    };
    assert_eq!(asked.answers().unwrap().main_attack, None);
    let two = Questions {
        main_attack: "Slash,Burn".to_string(),
        ..Questions::default()
    };
    assert!(two.answers().is_err());
}

#[test]
fn the_attack_that_is_held_down_counts_more_than_any_other() {
    let swing = |name: &str, field: &str| {
        let mut attack = node(SkillKind::Attack, &[&[(field, 10.0)]]);
        attack.name = name.to_string();
        attack.weapon_damage = vec![120.0];
        attack
    };
    let slash = swing("Slash", "offensivePhysicalMin");
    let burn = swing("Burn", "offensiveFireMin");
    let proposed = weighting(|_| {});
    let named = weighting(|q| q.main_attack = "burn".to_string());
    // Held down, the fire attack counts with all it deals, whatever the
    // build names, and as much as the physical one does when it is held.
    assert!(named.skill(&burn, 1) > 1.25 * proposed.skill(&burn, 1));
    assert!((named.skill(&burn, 1) - proposed.skill(&slash, 1)).abs() < 1e-3);
    // An attack that is not held down counts a fifth less.
    assert!((named.skill(&slash, 1) - proposed.skill(&slash, 1) / 1.25).abs() < 1e-3);
}
