mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use grimdawnresistor::damage::{DamageGoal, DamageType, Weights};
use grimdawnresistor::item::Component;
use grimdawnresistor::item::{AttributeBonus, Item, ItemKind, Points, Requirements, Slot, Stats};
use grimdawnresistor::optimize::{Hands, Mode, Problem, WeaponSetup, Wearer, parse_slots};
use grimdawnresistor::pool::{Location, LooseComponent, Pool, PoolItem, SetBonus};
use grimdawnresistor::recipes::Ingredient;
use grimdawnresistor::resist::{Difficulty, Prefer, ResistGoal, Resistance};
use grimdawnresistor::save::SavedItem;
use grimdawnresistor::skills::{NO_SKILLS, SkillGoal};
use grimdawnresistor::tough::Toughness;

pub fn make(name: &str, kind: ItemKind, values: &[(&str, f32)]) -> Item {
    let mut stats = Stats::default();
    for (field, value) in values {
        stats.add(field, *value);
    }
    Item {
        name: name.to_string(),
        rarity: Default::default(),
        kind,
        stats,
        requirements: Requirements::default(),
        set: None,
        component: None,
        inserted: Stats::default(),
        augment: None,
        modifies: Vec::new(),
        component_slot: format!("{kind:?}").to_ascii_lowercase(),
        saved: SavedItem::default(),
    }
}

pub fn spare(item: Item, n: u32) -> PoolItem {
    PoolItem {
        item,
        location: Location::SharedStash { tab: 1, x: n, y: 0 },
    }
}

pub fn worn(item: Item, slot: Slot) -> PoolItem {
    PoolItem {
        item,
        location: Location::Equipped(slot),
    }
}

pub fn fire_goal() -> DamageGoal {
    DamageGoal {
        types: vec![DamageType::Fire],
        second: Vec::new(),
        dealt: Default::default(),
        weights: Weights {
            percent_damage: 1.0,
            flat_damage: 0.0,
            attack_speed: 0.0,
            cast_speed: 0.0,
            offensive_ability: 0.0,
            offensive_ability_percent: 0.0,
        },
    }
}

pub fn resist_goal(list: &[Resistance]) -> ResistGoal {
    ResistGoal {
        resistances: list.to_vec(),
        prefer: Prefer::Capped,
        difficulty: Difficulty::Normal,
        overcap: 0.0,
        target: None,
        base: BTreeMap::new(),
        keep: BTreeMap::new(),
        sacrifice: None,
        floor: None,
    }
}

/// Two skills of one mastery and one of another, with little room each.
fn skill_goal() -> SkillGoal {
    SkillGoal::of(&[
        ("records/skills/playerclass01/strike.dbr", "Strike", 12, 3),
        ("records/skills/playerclass01/guard.dbr", "Guard", 1, 2),
        ("records/skills/playerclass02/bolt.dbr", "Bolt", 5, 4),
    ])
}

const STRIKE: &str = "skill:records/skills/playerclass01/strike.dbr";
const BOLT: &str = "skill:records/skills/playerclass02/bolt.dbr";
const FIRST_MASTERY: &str = "mastery:records/skills/playerclass01";
const ALL_SKILLS: &str = "skill:*";

/// The goals of a set in the order of the mode.
fn ordered(resist: &ResistGoal, mode: Mode, e: &grimdawnresistor::optimize::Evaluation) -> [f32; 6] {
    // Counted by hand, not taken from the evaluation: capped means 80, or
    // the target when that is lower, whatever an item did to the cap.
    let line = resist.target.map_or(80.0, |target| target.min(80.0));
    let capped = match resist.prefer {
        Prefer::Capped => e.resistances.iter().filter(|v| v.value >= line - 1e-3).count() as f32,
        Prefer::Balanced => 0.0,
    };
    // The points that come before the other goals: each resistance up to
    // what the goal keeps of it. Those above decide last.
    // The balanced way with a floor keeps all of them for later.
    let all_later = resist.prefer == Prefer::Balanced && resist.floor.is_some();
    let keeps = all_later || (resist.prefer == Prefer::Capped && !resist.keep.is_empty());
    let kept: f32 = e
        .resistances
        .iter()
        .map(|v| {
            let limit = resist
                .target
                .map_or(v.cap + resist.overcap, |t| t.min(v.cap + resist.overcap));
            let keep = resist.keep.get(&v.resistance).filter(|_| keeps && !all_later);
            let keep = if all_later { Some(&0.0) } else { keep };
            v.value.min(keep.map_or(limit, |keep| limit.min(*keep)))
        })
        .sum();
    let last = if keeps { e.counted } else { 0.0 };
    let (second, next) = match mode {
        Mode::Damage => (e.damage, e.skills),
        Mode::Skills => (e.skills, e.damage),
        Mode::Tank => (e.toughness, e.damage),
    };
    // Up to the floor the second goal comes before the points above what
    // is kept, and what it has above the floor after them.
    match resist.floor.filter(|_| keeps) {
        Some(floor) => [capped, kept, second.min(floor), last, second, next],
        None => [capped, kept, second, next, last, 0.0],
    }
}

fn names(pool: &Pool, slots: &BTreeMap<Slot, usize>) -> Vec<(Slot, String)> {
    slots
        .iter()
        .map(|(slot, index)| (*slot, pool.items[*index].item.name.clone()))
        .collect()
}

#[test]
fn resistances_come_first_and_damage_breaks_ties() {
    let pool = Pool {
        items: vec![
            spare(make("Fire Helm", ItemKind::Head, &[("defensiveFire", 80.0)]), 0),
            spare(
                make(
                    "Hot Helm",
                    ItemKind::Head,
                    &[("defensiveFire", 60.0), ("offensiveFireModifier", 90.0)],
                ),
                1,
            ),
            spare(
                make(
                    "Fire Boots",
                    ItemKind::Feet,
                    &[("defensiveFire", 20.0), ("offensiveFireModifier", 5.0)],
                ),
                2,
            ),
            spare(
                make("Damage Boots", ItemKind::Feet, &[("offensiveFireModifier", 40.0)]),
                3,
            ),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    let solution = problem.solve();
    // Both helms reach the cap with the right boots; Hot Helm + Fire Boots has more damage.
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Hot Helm".to_string()),
            (Slot::Feet, "Fire Boots".to_string())
        ]
    );
    assert_eq!(solution.evaluation.missing, 0.0);
    assert_eq!(solution.evaluation.damage, 95.0);
    assert!(solution.proven_optimal);
}

#[test]
fn two_rings_are_two_different_items_and_a_worn_ring_keeps_its_finger() {
    let pool = Pool {
        items: vec![
            worn(
                make("Old Ring", ItemKind::Ring, &[("defensiveCold", 5.0)]),
                Slot::Ring1,
            ),
            worn(
                make("Good Ring", ItemKind::Ring, &[("defensiveCold", 30.0)]),
                Slot::Ring2,
            ),
            spare(make("Best Ring", ItemKind::Ring, &[("defensiveCold", 45.0)]), 0),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Cold]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    let solution = problem.solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Ring1, "Best Ring".to_string()),
            (Slot::Ring2, "Good Ring".to_string())
        ]
    );
    assert_eq!(solution.evaluation.missing, 5.0);
    assert_eq!(problem.evaluate_current().missing, 45.0);
}

#[test]
fn a_slot_stays_empty_when_every_item_makes_it_worse() {
    let pool = Pool {
        items: vec![spare(
            make("Cursed Belt", ItemKind::Waist, &[("defensiveFire", -20.0)]),
            0,
        )],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    assert!(solution.slots.is_empty());
}

fn weapon_pool() -> Vec<PoolItem> {
    let dmg = |n: f32| [("offensiveFireModifier", n)];
    vec![
        spare(make("Better Sword", ItemKind::OneHand, &dmg(50.0)), 0),
        spare(make("Good Axe", ItemKind::OneHand, &dmg(40.0)), 1),
        spare(make("Better Shield", ItemKind::Shield, &dmg(20.0)), 2),
        spare(make("Tome", ItemKind::Focus, &dmg(60.0)), 3),
        spare(make("Greatsword", ItemKind::TwoHand, &dmg(200.0)), 4),
        spare(make("Pistol", ItemKind::Ranged1h, &dmg(300.0)), 5),
        spare(make("Second Pistol", ItemKind::Ranged1h, &dmg(250.0)), 6),
        spare(make("Rifle", ItemKind::Ranged2h, &dmg(400.0)), 7),
    ]
}

fn best_hands(
    mut items: Vec<PoolItem>,
    held: Vec<PoolItem>,
    setup: Option<WeaponSetup>,
) -> Vec<(Slot, String)> {
    items.extend(held);
    let pool = Pool {
        items,
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(setup, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    names(&pool, &solution.slots)
}

fn hands(main: &str, off: &str) -> Vec<(Slot, String)> {
    let mut hands = vec![(Slot::MainHand, main.to_string())];
    if !off.is_empty() {
        hands.push((Slot::OffHand, off.to_string()));
    }
    hands
}

#[test]
fn without_an_option_the_held_weapon_setup_is_kept() {
    let dmg = |n: f32| [("offensiveFireModifier", n)];
    let sword = || worn(make("Sword", ItemKind::OneHand, &dmg(10.0)), Slot::MainHand);

    let shield = worn(make("Shield", ItemKind::Shield, &dmg(1.0)), Slot::OffHand);
    assert_eq!(
        best_hands(weapon_pool(), vec![sword(), shield], None),
        hands("Better Sword", "Better Shield")
    );

    let focus = worn(make("Orb", ItemKind::Focus, &dmg(1.0)), Slot::OffHand);
    assert_eq!(
        best_hands(weapon_pool(), vec![sword(), focus], None),
        hands("Better Sword", "Tome")
    );

    let dagger = worn(make("Dagger", ItemKind::OneHand, &dmg(1.0)), Slot::OffHand);
    assert_eq!(
        best_hands(weapon_pool(), vec![sword(), dagger], None),
        hands("Better Sword", "Good Axe")
    );

    let maul = worn(make("Maul", ItemKind::TwoHand, &dmg(1.0)), Slot::MainHand);
    assert_eq!(
        best_hands(weapon_pool(), vec![maul], None),
        hands("Greatsword", "")
    );

    // Ranged stays ranged.
    let gun = worn(make("Old Pistol", ItemKind::Ranged1h, &dmg(1.0)), Slot::MainHand);
    let other = worn(make("Other Pistol", ItemKind::Ranged1h, &dmg(1.0)), Slot::OffHand);
    assert_eq!(
        best_hands(weapon_pool(), vec![gun, other], None),
        hands("Pistol", "Second Pistol")
    );
    let bow = worn(make("Bow", ItemKind::Ranged2h, &dmg(1.0)), Slot::MainHand);
    assert_eq!(best_hands(weapon_pool(), vec![bow], None), hands("Rifle", ""));

    // Empty hands stay empty.
    assert_eq!(best_hands(weapon_pool(), vec![], None), vec![]);
}

#[test]
fn the_weapon_setup_option_overrides_what_is_held() {
    let dmg = |n: f32| [("offensiveFireModifier", n)];
    let held = || {
        vec![
            worn(make("Sword", ItemKind::OneHand, &dmg(10.0)), Slot::MainHand),
            worn(make("Shield", ItemKind::Shield, &dmg(1.0)), Slot::OffHand),
        ]
    };
    assert_eq!(
        best_hands(weapon_pool(), held(), Some(WeaponSetup::TwoHand)),
        hands("Greatsword", "")
    );
    assert_eq!(
        best_hands(weapon_pool(), held(), Some(WeaponSetup::OffHand)),
        hands("Better Sword", "Tome")
    );
    assert_eq!(
        best_hands(weapon_pool(), held(), Some(WeaponSetup::Dual)),
        hands("Better Sword", "Good Axe")
    );
    assert_eq!(
        best_hands(weapon_pool(), held(), Some(WeaponSetup::Shield)),
        hands("Better Sword", "Better Shield")
    );
    // With empty hands a setup opens melee and ranged alike.
    assert_eq!(
        best_hands(weapon_pool(), vec![], Some(WeaponSetup::TwoHand)),
        hands("Rifle", "")
    );

    assert_eq!(WeaponSetup::parse("Two-Hand").unwrap(), WeaponSetup::TwoHand);
    assert_eq!(WeaponSetup::parse("dual wield").unwrap(), WeaponSetup::Dual);
    assert!(WeaponSetup::parse("three hands").is_err());
}

#[test]
fn a_raised_cap_counts_when_it_is_filled() {
    let pool = Pool {
        items: vec![
            spare(make("Plain", ItemKind::Chest, &[("defensiveFire", 85.0)]), 0),
            spare(
                make(
                    "Raised",
                    ItemKind::Chest,
                    &[("defensiveFire", 84.0), ("defensiveFireMaxResist", 4.0)],
                ),
                1,
            ),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Chest, "Raised".to_string())]
    );
    assert_eq!(solution.evaluation.resistances[0].shown(), 84.0);
}

/// Every way to fill the slots, to check the search against.
fn brute_force(problem: &Problem) -> [f32; 6] {
    let kinds = [
        ItemKind::Head,
        ItemKind::Chest,
        ItemKind::Feet,
        ItemKind::Ring,
        ItemKind::OneHand,
    ];
    // What a locked slot holds is part of every set.
    let fixed: Vec<usize> = problem
        .locked
        .iter()
        .filter_map(|slot| {
            problem
                .pool
                .items
                .iter()
                .position(|i| i.location == Location::Equipped(*slot))
        })
        .collect();
    let by_kind = |kind: ItemKind| -> Vec<usize> {
        problem
            .pool
            .items
            .iter()
            .enumerate()
            .filter(|(n, i)| i.item.kind == kind && !fixed.contains(n))
            .map(|(n, _)| n)
            .collect()
    };
    let mut options: Vec<Vec<Vec<usize>>> = Vec::new();
    for kind in kinds {
        if kind == ItemKind::OneHand && problem.hands.main.is_empty() {
            continue;
        }
        let items = by_kind(kind);
        let taken = fixed
            .iter()
            .filter(|i| problem.pool.items[**i].item.kind == kind)
            .count();
        let free = if matches!(kind, ItemKind::Ring | ItemKind::OneHand) {
            2
        } else {
            1
        } - taken;
        let mut picks: Vec<Vec<usize>> = vec![vec![]];
        if free >= 1 {
            picks.extend(items.iter().map(|i| vec![*i]));
        }
        if free >= 2 {
            for (n, a) in items.iter().enumerate() {
                picks.extend(items[n + 1..].iter().map(|b| vec![*a, *b]));
            }
        }
        options.push(picks);
    }
    let mut best: Option<[f32; 6]> = None;
    let mut counter = vec![0usize; options.len()];
    loop {
        let chosen: Vec<usize> = fixed
            .iter()
            .copied()
            .chain(counter.iter().zip(&options).flat_map(|(c, o)| o[*c].clone()))
            .collect();
        let score = ordered(problem.resist, problem.mode, &problem.evaluate(&chosen));
        let beats = |b: [f32; 6]| {
            for n in 0..6 {
                if (score[n] - b[n]).abs() > 1e-3 {
                    return score[n] > b[n];
                }
            }
            false
        };
        let better = problem.wearable(&chosen) && best.is_none_or(beats);
        if better {
            best = Some(score);
        }
        let mut n = 0;
        loop {
            if n == counter.len() {
                return best.unwrap_or([f32::MIN; 6]);
            }
            counter[n] += 1;
            if counter[n] < options[n].len() {
                break;
            }
            counter[n] = 0;
            n += 1;
        }
    }
}

#[test]
fn the_search_finds_what_trying_everything_finds() {
    let mut seed = 0x2545_f491_u32;
    let mut next = move |max: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % max
    };
    for round in 0..80 {
        // The later rounds are wider: four resistances with losses, two
        // weapons, few different damage values, one locked worn item.
        let wide = round >= 40;
        let mut items = Vec::new();
        for n in 0..14 {
            let kinds = [
                ItemKind::Head,
                ItemKind::Chest,
                ItemKind::Feet,
                ItemKind::Ring,
                ItemKind::OneHand,
            ];
            let kind = kinds[next(if wide { 5 } else { 4 }) as usize];
            let mut values = vec![
                ("defensiveFire", next(50) as f32 - 5.0),
                ("defensiveCold", next(50) as f32),
                ("defensiveElementalResistance", next(12) as f32),
                ("defensiveColdMaxResist", (next(8) / 6) as f32 * 3.0),
            ];
            if wide {
                values.push(("defensivePoison", next(40) as f32 - 15.0));
                values.push(("defensivePierce", next(30) as f32 - 10.0));
                values.push((
                    "offensiveFireModifier",
                    [0.0, 0.0, 0.0, 10.0, 20.0][next(5) as usize],
                ));
            } else {
                values.push(("offensiveFireModifier", next(60) as f32));
            }
            // Bonus levels to skills, more than the skills have room for.
            values.push((STRIKE, (next(4) / 2) as f32));
            values.push((BOLT, (next(6) / 2) as f32));
            values.push((FIRST_MASTERY, (next(5) / 4) as f32));
            values.push((ALL_SKILLS, (next(7) / 6) as f32));
            // What the tank mode rates.
            values.push(("characterLife", next(4) as f32 * 100.0));
            values.push(("defensiveProtection", next(3) as f32 * 50.0));
            let mut item = make(&format!("item {n}"), kind, &values);
            item.saved.base = format!("base {n}");
            // Every other round, items ask for physique and some give it.
            if round % 2 == 1 {
                item.requirements.attributes[0] = (next(6) * 20) as f32;
                item.requirements.level = 1 + next(12);
                item.stats.add("characterStrength", (next(4) / 3 * 25) as f32);
                item.stats
                    .add("characterStrengthModifier", (next(5) / 4 * 10) as f32);
            }
            // Every third round, some items are pieces of two sets; some pieces twice.
            if round % 3 == 2 && next(2) == 0 {
                let set = next(2);
                item.set = Some(format!("set {set}"));
                item.saved.base = format!("piece {set} {}", next(4));
            }
            items.push(spare(item, n));
        }
        let mut locked = Vec::new();
        if wide {
            let slot = match items[0].item.kind {
                ItemKind::Head => Slot::Head,
                ItemKind::Chest => Slot::Chest,
                ItemKind::Feet => Slot::Feet,
                ItemKind::Ring => Slot::Ring1,
                _ => Slot::MainHand,
            };
            items[0].location = Location::Equipped(slot);
            items[0].item.requirements = Requirements::default();
            locked.push(slot);
        }
        let mut pool = Pool {
            items,
            unknown: 0,
            stock: Default::default(),
            components: Vec::new(),
            sets: Default::default(),
        };
        for set in 0..2 {
            let tiers = (0..4)
                .map(|pieces| {
                    let mut stats = Stats::default();
                    stats.add("defensiveFire", (pieces * next(12)) as f32);
                    stats.add("defensiveColdMaxResist", (pieces / 2 * next(4)) as f32);
                    stats.add("offensiveFireModifier", (pieces * next(40)) as f32);
                    stats.add("characterStrength", (pieces / 3 * 40) as f32);
                    stats.add(STRIKE, (pieces / 2 * next(2)) as f32);
                    stats.add(FIRST_MASTERY, (pieces / 3) as f32);
                    stats
                })
                .collect();
            pool.sets.insert(
                format!("set {set}"),
                SetBonus {
                    name: format!("Set {set}"),
                    tiers,
                },
            );
        }
        let mut resist = resist_goal(if wide {
            &[
                Resistance::Fire,
                Resistance::Cold,
                Resistance::Poison,
                Resistance::Pierce,
            ]
        } else {
            &[Resistance::Fire, Resistance::Cold]
        });
        resist.overcap = (round % 3) as f32 * 10.0;
        // Every fourth round, less than the cap is enough.
        if round % 4 == 3 {
            resist.target = Some(55.0);
        }
        let wearer = Wearer {
            level: 10,
            attributes: AttributeBonus {
                flat: [50.0, 0.0, 0.0],
                percent: [0.0; 3],
            },
            // Every fourth round two more points may go to the first attribute.
            points: (round % 4 == 1).then_some(Points {
                step: [10.0; 3],
                spent: [5, 0, 0],
                unspent: 2,
                floor: [0.0; 3],
            }),
        };
        let damage = fire_goal();
        let skills = skill_goal();
        for (mode, prefer) in [Mode::Damage, Mode::Skills, Mode::Tank]
            .into_iter()
            .flat_map(|mode| [(mode, Prefer::Capped), (mode, Prefer::Balanced)])
        {
            let resist = ResistGoal {
                prefer,
                ..resist.clone()
            };
            let problem = Problem {
                pool: &pool,
                resist: &resist,
                damage: &damage,
                skills: &skills,
                toughness: Toughness::default(),
                wearer: if round % 2 == 1 {
                    wearer
                } else {
                    Wearer::unrestricted()
                },
                hands: Hands::of(wide.then_some(WeaponSetup::Dual), &pool),
                locked: locked.clone(),
                excluded: Vec::new(),
                stop: None,
                mode,
                replace_components: false,
                time_limit: Duration::from_secs(30),
                threads: 1,
            };
            let solution = problem.solve();
            assert!(solution.proven_optimal);
            // More threads find the very same set.
            for threads in [2, 4] {
                let other = Problem {
                    threads,
                    ..problem.clone()
                }
                .solve();
                assert!(other.proven_optimal);
                assert_eq!(
                    (&other.slots, &other.components),
                    (&solution.slots, &solution.components),
                    "round {round} {mode:?} {:?}: {threads} threads",
                    resist.prefer
                );
            }
            let chosen: Vec<usize> = solution.slots.values().copied().collect();
            assert!(
                problem.wearable(&chosen),
                "round {round} {mode:?}: the set cannot be worn"
            );
            let found = ordered(&resist, mode, &solution.evaluation);
            let expected = brute_force(&problem);
            assert!(
                found.iter().zip(expected).all(|(f, e)| (f - e).abs() < 0.01),
                "round {round} {mode:?} {:?}: found {found:?}, expected {expected:?}",
                resist.prefer
            );
        }
    }
}

#[test]
fn a_search_that_runs_out_of_time_says_so() {
    let mut items = Vec::new();
    for n in 0..400u32 {
        let kind = [
            ItemKind::Head,
            ItemKind::Chest,
            ItemKind::Feet,
            ItemKind::Ring,
            ItemKind::Legs,
            ItemKind::Hands,
            ItemKind::Waist,
            ItemKind::Shoulders,
            ItemKind::Amulet,
            ItemKind::Medal,
        ][(n % 10) as usize];
        // Every item is best in a different mix, so nothing can be dropped
        // up front, and the best set is not made of the best few items for
        // one goal: the shortlist does not hold it.
        let a = (n * 37 % 41) as f32 / 3.0;
        let values = [
            ("defensiveFire", a),
            ("defensiveCold", 14.0 - a),
            ("defensiveLightning", (n * 29 % 43) as f32 / 3.0),
            ("offensiveFireModifier", (n * 53 % 47) as f32),
        ];
        items.push(spare(make(&format!("item {n}"), kind, &values), n));
    }
    let pool = Pool {
        items,
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    // The caps count: a set has to mix its items to reach them.
    let resist = resist_goal(&[Resistance::Fire, Resistance::Cold, Resistance::Lightning]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::ZERO,
        threads: 1,
    }
    .solve();
    assert!(!solution.proven_optimal);
    assert!(!solution.slots.is_empty());
}

#[test]
fn a_search_that_runs_out_of_time_gives_no_set_below_what_is_worn() {
    // No set caps a resistance, and what is worn has none at all: the
    // damage decides, and the worn items have the most of it.
    let kinds = [
        ItemKind::Head,
        ItemKind::Chest,
        ItemKind::Feet,
        ItemKind::Legs,
        ItemKind::Hands,
        ItemKind::Waist,
        ItemKind::Shoulders,
        ItemKind::Amulet,
        ItemKind::Medal,
    ];
    let slots = [
        Slot::Head,
        Slot::Chest,
        Slot::Feet,
        Slot::Legs,
        Slot::Hands,
        Slot::Waist,
        Slot::Shoulders,
        Slot::Amulet,
        Slot::Medal,
    ];
    let mut items = Vec::new();
    for (kind, slot) in kinds.iter().zip(slots) {
        let values = [("offensiveFireModifier", 100.0)];
        items.push(worn(make(&format!("worn {slot:?}"), *kind, &values), slot));
    }
    for n in 0..360u32 {
        let kind = kinds[(n % 9) as usize];
        // Every item is best in a different mix, so nothing can be dropped up front.
        let a = (n * 37 % 41) as f32 / 10.0;
        let values = [
            ("defensiveFire", a),
            ("defensiveCold", 4.1 - a),
            ("offensiveFireModifier", (n * 53 % 47) as f32),
        ];
        items.push(spare(make(&format!("item {n}"), kind, &values), n));
    }
    let pool = Pool {
        items,
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let strict = resist_goal(&[Resistance::Fire, Resistance::Cold]);
    let damage = fire_goal();
    let problem = |resist| Problem {
        pool: &pool,
        resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::ZERO,
        threads: 1,
    };
    let keeping = ResistGoal {
        keep: problem(&strict).worn_values(),
        ..strict.clone()
    };
    let problem = problem(&keeping);
    let solution = problem.solve();
    assert!(solution.evaluation.damage >= problem.evaluate_current().damage);
}

#[test]
fn an_item_above_the_level_or_attributes_of_the_wearer_is_not_chosen() {
    let mut too_high = make("Level 60 Helm", ItemKind::Head, &[("defensiveFire", 80.0)]);
    too_high.requirements.level = 60;
    let mut too_heavy = make("Heavy Helm", ItemKind::Head, &[("defensiveFire", 70.0)]);
    too_heavy.requirements.attributes = [400.0, 0.0, 0.0];
    let mut fits = make("Light Helm", ItemKind::Head, &[("defensiveFire", 30.0)]);
    fits.requirements.attributes = [300.0, 0.0, 0.0];
    fits.requirements.level = 50;
    let pool = Pool {
        items: vec![spare(too_high, 0), spare(too_heavy, 1), spare(fits, 2)],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer {
            level: 50,
            attributes: AttributeBonus {
                flat: [300.0, 100.0, 100.0],
                percent: [0.0; 3],
            },
            points: None,
        },
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    assert_eq!(
        names(&pool, &problem.solve().slots),
        vec![(Slot::Head, "Light Helm".to_string())]
    );
}

#[test]
fn attribute_bonuses_of_chosen_items_count_for_the_others() {
    let mut heavy = make("Heavy Helm", ItemKind::Head, &[("defensiveFire", 70.0)]);
    heavy.requirements.attributes = [400.0, 0.0, 0.0];
    let belt = make("Belt of Might", ItemKind::Waist, &[("characterStrength", 60.0)]);
    let ring = make(
        "Ring of the Ox",
        ItemKind::Ring,
        &[("characterStrengthModifier", 10.0)],
    );
    let pool = Pool {
        items: vec![spare(heavy, 0), spare(belt, 1), spare(ring, 2)],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let wearer = |physique: f32| Wearer {
        level: 50,
        attributes: AttributeBonus {
            flat: [physique, 0.0, 0.0],
            percent: [0.0; 3],
        },
        points: None,
    };
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: wearer(310.0),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    // (310 + 60) * 1.10 = 407: helm, belt and ring only work together.
    let solution = problem.solve();
    assert_eq!(solution.slots.len(), 3);
    assert_eq!(solution.evaluation.missing, 10.0);

    // (290 + 60) * 1.10 = 385: the helm stays off.
    let weaker = Problem {
        wearer: wearer(290.0),
        ..problem.clone()
    };
    assert!(!weaker.solve().slots.contains_key(&Slot::Head));
}

#[test]
fn a_locked_slot_keeps_its_item_and_the_item_still_counts() {
    let pool = Pool {
        items: vec![
            worn(
                make("Build Ring", ItemKind::Ring, &[("defensiveCold", 10.0)]),
                Slot::Ring1,
            ),
            worn(
                make("Plain Ring", ItemKind::Ring, &[("defensiveCold", 5.0)]),
                Slot::Ring2,
            ),
            worn(
                make("Old Helm", ItemKind::Head, &[("defensiveCold", 5.0)]),
                Slot::Head,
            ),
            spare(make("Great Ring", ItemKind::Ring, &[("defensiveCold", 40.0)]), 0),
            spare(make("Fine Ring", ItemKind::Ring, &[("defensiveCold", 30.0)]), 1),
            spare(make("Great Helm", ItemKind::Head, &[("defensiveCold", 60.0)]), 2),
            spare(make("Belt", ItemKind::Waist, &[("defensiveCold", 20.0)]), 3),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Cold]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: parse_slots("ring1, Head, legs").unwrap(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    let solution = problem.solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Old Helm".to_string()),
            (Slot::Ring1, "Build Ring".to_string()),
            (Slot::Ring2, "Great Ring".to_string()),
            (Slot::Waist, "Belt".to_string()),
        ]
    );
    // 10 + 5 from the locked items, 40 + 20 from the chosen ones.
    assert_eq!(solution.evaluation.missing, 5.0);
    assert!(solution.proven_optimal);
    assert!(parse_slots("ring3").unwrap_err().to_string().contains("known:"));
    assert_eq!(
        parse_slots("main-hand,Off_Hand").unwrap(),
        vec![Slot::MainHand, Slot::OffHand]
    );
}

#[test]
fn a_locked_hand_keeps_its_weapon() {
    let dmg = |n: f32| [("offensiveFireModifier", n)];
    let pool = Pool {
        items: vec![
            worn(make("Sword", ItemKind::OneHand, &dmg(10.0)), Slot::MainHand),
            worn(make("Dagger", ItemKind::OneHand, &dmg(5.0)), Slot::OffHand),
            spare(make("Better Sword", ItemKind::OneHand, &dmg(50.0)), 0),
            spare(make("Good Axe", ItemKind::OneHand, &dmg(40.0)), 1),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: vec![Slot::OffHand],
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::MainHand, "Better Sword".to_string()),
            (Slot::OffHand, "Dagger".to_string())
        ]
    );
}

fn set_piece(name: &str, kind: ItemKind, base: &str, values: &[(&str, f32)]) -> Item {
    let mut item = make(name, kind, values);
    item.set = Some("records/sets/flame.dbr".to_string());
    item.saved.base = base.to_string();
    item
}

fn flame_set(tiers: &[&[(&str, f32)]]) -> BTreeMap<String, SetBonus> {
    let tiers = tiers
        .iter()
        .map(|values| {
            let mut stats = Stats::default();
            for (field, amount) in *values {
                stats.add(field, *amount);
            }
            stats
        })
        .collect();
    BTreeMap::from([(
        "records/sets/flame.dbr".to_string(),
        SetBonus {
            name: "Flame Set".to_string(),
            tiers,
        },
    )])
}

#[test]
fn a_set_bonus_can_beat_items_that_are_better_alone() {
    let pool = Pool {
        items: vec![
            spare(
                set_piece("Flame Helm", ItemKind::Head, "helm", &[("defensiveFire", 10.0)]),
                0,
            ),
            spare(
                set_piece("Flame Boots", ItemKind::Feet, "boots", &[("defensiveFire", 10.0)]),
                1,
            ),
            spare(
                set_piece("Flame Belt", ItemKind::Waist, "belt", &[("defensiveFire", 10.0)]),
                2,
            ),
            spare(make("Good Helm", ItemKind::Head, &[("defensiveFire", 25.0)]), 3),
            spare(make("Good Boots", ItemKind::Feet, &[("defensiveFire", 25.0)]), 4),
            spare(make("Good Belt", ItemKind::Waist, &[("defensiveFire", 12.0)]), 5),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        // Nothing for one piece, 5 for two, 5 + 40 for three.
        sets: flame_set(&[&[], &[("defensiveFire", 5.0)], &[("defensiveFire", 45.0)]]),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    // Alone the good items give 62; the three pieces give 30 + 45 = 75.
    let solution = problem.solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Flame Helm".to_string()),
            (Slot::Feet, "Flame Boots".to_string()),
            (Slot::Waist, "Flame Belt".to_string()),
        ]
    );
    assert_eq!(solution.evaluation.missing, 5.0);
    assert!(solution.proven_optimal);
}

#[test]
fn two_copies_of_a_set_piece_count_once_and_locked_pieces_count() {
    let ring = |name: &str, base: &str| set_piece(name, ItemKind::Ring, base, &[("defensiveFire", 5.0)]);
    let pool = Pool {
        items: vec![
            worn(
                set_piece("Flame Helm", ItemKind::Head, "helm", &[("defensiveFire", 1.0)]),
                Slot::Head,
            ),
            spare(make("Good Helm", ItemKind::Head, &[("defensiveFire", 30.0)]), 0),
            spare(ring("Flame Ring", "ring"), 1),
            spare(ring("Flame Ring", "ring"), 2),
            spare(make("Plain Ring", ItemKind::Ring, &[("defensiveFire", 6.0)]), 3),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: flame_set(&[&[], &[("defensiveFire", 20.0)], &[("defensiveFire", 60.0)]]),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: vec![Slot::Head],
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    // Locked helm 1 + ring 5 + set of two 20 + plain ring 6 = 32; a second
    // copy of the ring would not make it a set of three.
    let solution = problem.solve();
    assert_eq!(solution.evaluation.resistances[0].value, 32.0);
    let rings: Vec<String> = names(&pool, &solution.slots)
        .into_iter()
        .filter(|(slot, _)| matches!(slot, Slot::Ring1 | Slot::Ring2))
        .map(|(_, name)| name)
        .collect();
    assert_eq!(rings.len(), 2);
    assert!(rings.contains(&"Plain Ring".to_string()) && rings.contains(&"Flame Ring".to_string()));
}

fn loose(name: &str, fits: &[&str], count: u32, values: &[(&str, f32)]) -> LooseComponent {
    let mut stats = Stats::default();
    for (field, amount) in values {
        stats.add(field, *amount);
    }
    LooseComponent {
        component: Component {
            name: name.to_string(),
            stats,
            level_requirement: 1,
            fits: fits.iter().map(|f| f.to_string()).collect(),
        },
        location: Location::SharedStash { tab: 2, x: 0, y: 0 },
        count,
        needs: Vec::new(),
    }
}

#[test]
fn loose_components_go_into_empty_sockets_of_the_chosen_set() {
    let mut socketed = make("Socketed Boots", ItemKind::Feet, &[("defensiveFire", 10.0)]);
    socketed.saved.component = "records/items/materia/old.dbr".to_string();
    let mut high = loose(
        "Level 90 Stone",
        &["head", "feet", "waist"],
        5,
        &[("defensiveFire", 70.0)],
    );
    high.component.level_requirement = 90;
    let pool = Pool {
        items: vec![
            spare(make("Helm", ItemKind::Head, &[("defensiveFire", 10.0)]), 0),
            spare(socketed, 1),
            spare(make("Belt", ItemKind::Waist, &[("defensiveFire", 10.0)]), 2),
            worn(
                make("Locked Gloves", ItemKind::Hands, &[("defensiveFire", 10.0)]),
                Slot::Hands,
            ),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: vec![
            loose("Ember", &["head", "feet", "hands"], 1, &[("defensiveFire", 20.0)]),
            loose("Spark", &["head", "waist", "hands"], 2, &[("defensiveFire", 8.0)]),
            loose("Frost", &["head", "waist"], 3, &[("defensiveCold", 30.0)]),
            high,
        ],
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer {
            level: 50,
            ..Wearer::unrestricted()
        },
        hands: Hands::of(None, &pool),
        locked: vec![Slot::Hands],
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    let solution = problem.solve();
    // The one Ember goes to the helm, a Spark to the belt; the boots have a
    // component, the gloves are locked, Frost helps nothing that is asked for.
    let filled: Vec<(Slot, &str)> = solution
        .components
        .iter()
        .map(|(slot, c)| (*slot, pool.components[*c].component.name.as_str()))
        .collect();
    assert_eq!(filled, vec![(Slot::Head, "Ember"), (Slot::Waist, "Spark")]);
    assert_eq!(solution.evaluation.resistances[0].value, 68.0);
    // Without components the same set gives 40.
    let chosen: Vec<usize> = solution.slots.values().copied().collect();
    assert_eq!(problem.evaluate(&chosen).resistances[0].value, 40.0);
}

#[test]
fn a_component_is_used_no_more_often_than_the_pool_holds_it() {
    let pool = Pool {
        items: vec![
            spare(make("Helm", ItemKind::Head, &[("offensiveFireModifier", 1.0)]), 0),
            spare(
                make("Belt", ItemKind::Waist, &[("offensiveFireModifier", 1.0)]),
                1,
            ),
            spare(
                make("Boots", ItemKind::Feet, &[("offensiveFireModifier", 1.0)]),
                2,
            ),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: vec![loose(
            "Ember",
            &["head", "feet", "waist"],
            2,
            &[("offensiveFireModifier", 20.0)],
        )],
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    assert_eq!(solution.components.len(), 2);
    assert_eq!(solution.evaluation.damage, 43.0);
}

#[test]
fn a_worn_item_stays_when_nothing_is_better() {
    // The spare is as good and easier to wear; the amulet helps no goal.
    let mut helm = make("Worn Helm", ItemKind::Head, &[("defensiveFire", 10.0)]);
    helm.requirements.attributes = [100.0, 0.0, 0.0];
    let pool = Pool {
        items: vec![
            worn(helm, Slot::Head),
            worn(make("Plain Amulet", ItemKind::Amulet, &[]), Slot::Amulet),
            spare(make("Twin Helm", ItemKind::Head, &[("defensiveFire", 10.0)]), 0),
            spare(make("Other Amulet", ItemKind::Amulet, &[]), 1),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    for mode in [Mode::Damage, Mode::Skills] {
        let solution = Problem {
            pool: &pool,
            resist: &resist,
            damage: &damage,
            skills: &NO_SKILLS,
            toughness: Toughness::default(),
            wearer: Wearer {
                level: 50,
                attributes: AttributeBonus {
                    flat: [150.0, 0.0, 0.0],
                    percent: [0.0; 3],
                },
                points: None,
            },
            hands: Hands::of(None, &pool),
            locked: Vec::new(),
            excluded: Vec::new(),
            stop: None,
            mode,
            replace_components: false,
            time_limit: Duration::from_secs(10),
            threads: 1,
        }
        .solve();
        assert_eq!(
            names(&pool, &solution.slots),
            vec![
                (Slot::Head, "Worn Helm".to_string()),
                (Slot::Amulet, "Plain Amulet".to_string())
            ],
            "{mode:?}"
        );
    }
}

/// A worn item with a component in it that gives `inserted` fire resistance.
fn socketed(name: &str, kind: ItemKind, slot: Slot, inserted: f32) -> PoolItem {
    let mut item = make(name, kind, &[("defensiveFire", 5.0 + inserted)]);
    item.component = Some("Old Dust".to_string());
    item.inserted.add("defensiveFire", inserted);
    item.saved.component = "records/dust.dbr".to_string();
    worn(item, slot)
}

#[test]
fn an_inserted_component_is_replaced_only_on_request_and_only_by_a_better_one() {
    let pool = Pool {
        items: vec![
            socketed("Helm", ItemKind::Head, Slot::Head, 4.0),
            socketed("Belt", ItemKind::Waist, Slot::Waist, 30.0),
            socketed("Boots", ItemKind::Feet, Slot::Feet, 4.0),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: vec![loose(
            "Ember",
            &["head", "waist", "feet"],
            9,
            &[("defensiveFire", 12.0)],
        )],
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: vec![Slot::Feet],
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    let kept = problem.solve();
    assert!(kept.components.is_empty());
    assert_eq!(kept.evaluation.resistances[0].value, 53.0);

    let replaced = Problem {
        replace_components: true,
        ..problem.clone()
    }
    .solve();
    // The belt's component is better than the ember, the boots are locked.
    assert_eq!(
        replaced.components.keys().copied().collect::<Vec<_>>(),
        vec![Slot::Head]
    );
    assert_eq!(replaced.evaluation.resistances[0].value, 61.0);
}

#[test]
fn two_components_do_not_change_places_for_nothing() {
    // An amulet with fire in its socket and a medal with cold in its
    // socket; the storage holds the same two components. Cold is at its
    // cap with one of them, and the search tries the stronger one first.
    let holding = |name: &str, kind: ItemKind, slot: Slot, field: &str, amount: f32| {
        let mut item = make(name, kind, &[(field, amount), ("defensiveCold", 25.0)]);
        item.component = Some("Old Dust".to_string());
        item.inserted.add(field, amount);
        item.saved.component = "records/dust.dbr".to_string();
        worn(item, slot)
    };
    let pool = Pool {
        items: vec![
            holding("Amulet", ItemKind::Amulet, Slot::Amulet, "defensiveFire", 20.0),
            holding("Medal", ItemKind::Medal, Slot::Medal, "defensiveCold", 30.0),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: vec![
            loose("Ember", &["amulet", "medal"], 1, &[("defensiveFire", 20.0)]),
            loose("Frost", &["amulet", "medal"], 1, &[("defensiveCold", 30.0)]),
        ],
    };
    let resist = resist_goal(&[Resistance::Fire, Resistance::Cold]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: true,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    // Frost into the amulet and Ember into the medal gives what is there.
    assert!(problem.solve().components.is_empty());
}

#[test]
fn a_socket_and_a_craft_do_not_spend_the_same_material_twice() {
    // Two embers in the storage: either both go into sockets, or one flame
    // made of them. The flame is worth more than one ember, less than two.
    let mut ember = loose("Ember", &["head", "feet"], 2, &[("defensiveFire", 10.0)]);
    ember.location = Location::Materials;
    ember.needs = vec![("ember".to_string(), 1)];
    let mut flame = loose("Flame", &["head", "feet"], 1, &[("defensiveFire", 15.0)]);
    flame.needs = vec![("ember".to_string(), 2)];
    let pool = Pool {
        items: vec![
            spare(make("Helm", ItemKind::Head, &[("defensiveFire", 1.0)]), 0),
            spare(make("Boots", ItemKind::Feet, &[("defensiveFire", 1.0)]), 1),
        ],
        unknown: 0,
        stock: [("ember".to_string(), 2)].into_iter().collect(),
        sets: Default::default(),
        components: vec![ember, flame],
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    // Two embers bring more than the one flame that uses both up.
    assert_eq!(
        solution.components,
        BTreeMap::from([(Slot::Head, 0), (Slot::Feet, 0)])
    );
    assert_eq!(solution.evaluation.resistances[0].value, 22.0);
    assert!(solution.proven_optimal);
}

fn crafted(item: Item, needs: &[(&str, u32)]) -> PoolItem {
    PoolItem {
        item,
        location: Location::Craft {
            ingredients: needs
                .iter()
                .map(|(record, count)| Ingredient {
                    record: record.to_string(),
                    name: record.to_string(),
                    count: *count,
                })
                .collect(),
            cost: 100,
            steps: Vec::new(),
            takes: needs
                .iter()
                .map(|(record, count)| (record.to_string(), *count))
                .collect(),
        },
    }
}

#[test]
fn a_stored_component_goes_in_first_and_the_smith_makes_the_rest() {
    // One ember lies in the storage, and the smith makes as many as wanted.
    let mut stored = loose("Ember", &["head", "feet"], 1, &[("defensiveFire", 10.0)]);
    stored.location = Location::Materials;
    stored.needs = vec![("ember".to_string(), 1)];
    let mut made = loose("Ember", &["head", "feet"], 50, &[("defensiveFire", 10.0)]);
    made.needs = vec![("ore".to_string(), 2)];
    made.location = Location::Craft {
        ingredients: vec![Ingredient {
            record: "ore".to_string(),
            name: "Ore".to_string(),
            count: 2,
        }],
        cost: 100,
        steps: Vec::new(),
        takes: made.needs.clone(),
    };
    let pool = Pool {
        items: vec![
            spare(make("Helm", ItemKind::Head, &[("defensiveFire", 1.0)]), 0),
            spare(make("Boots", ItemKind::Feet, &[("defensiveFire", 1.0)]), 1),
        ],
        unknown: 0,
        stock: [("ember".to_string(), 1), ("ore".to_string(), 100)]
            .into_iter()
            .collect(),
        sets: Default::default(),
        components: vec![stored, made],
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = craft_problem(&pool, &resist, &damage).solve();
    assert_eq!(solution.evaluation.resistances[0].value, 22.0);
    let mut used: Vec<usize> = solution.components.values().copied().collect();
    used.sort_unstable();
    assert_eq!(used, [0, 1]);
    assert!(solution.proven_optimal);
    assert!(!solution.materials_short);
}

fn craft_problem<'a>(pool: &'a Pool, resist: &'a ResistGoal, damage: &'a DamageGoal) -> Problem<'a> {
    Problem {
        pool,
        resist,
        damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
}

#[test]
fn crafts_that_fit_alone_but_not_together_are_not_both_chosen() {
    let pool = Pool {
        items: vec![
            spare(make("Old Helm", ItemKind::Head, &[("defensiveFire", 5.0)]), 0),
            crafted(
                make("Made Helm", ItemKind::Head, &[("defensiveFire", 30.0)]),
                &[("scrap", 3)],
            ),
            crafted(
                make("Made Boots", ItemKind::Feet, &[("defensiveFire", 20.0)]),
                &[("scrap", 2)],
            ),
        ],
        unknown: 0,
        stock: [("scrap".to_string(), 4)].into_iter().collect(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = craft_problem(&pool, &resist, &damage).solve();
    // The search keeps count of the scrap, so the result is proven.
    assert!(solution.proven_optimal && !solution.materials_short);
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Made Helm".to_string())]
    );
    assert_eq!(solution.evaluation.resistances[0].value, 30.0);

    // With enough scrap both are made and the result is proven.
    let rich = Pool {
        stock: [("scrap".to_string(), 5)].into_iter().collect(),
        ..pool.clone()
    };
    let solution = craft_problem(&rich, &resist, &damage).solve();
    assert!(solution.proven_optimal && !solution.materials_short);
    assert_eq!(solution.evaluation.resistances[0].value, 50.0);
}

#[test]
fn a_crafted_item_that_is_no_better_than_an_owned_one_is_not_made() {
    let pool = Pool {
        items: vec![
            crafted(
                make("Made Helm", ItemKind::Head, &[("defensiveFire", 30.0)]),
                &[("scrap", 1)],
            ),
            spare(make("Stash Helm", ItemKind::Head, &[("defensiveFire", 30.0)]), 0),
            crafted(
                make("Made Boots", ItemKind::Feet, &[("defensiveFire", 20.0)]),
                &[("scrap", 1)],
            ),
            spare(make("Weak Boots", ItemKind::Feet, &[("defensiveFire", 19.0)]), 1),
        ],
        unknown: 0,
        stock: [("scrap".to_string(), 9)].into_iter().collect(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = craft_problem(&pool, &resist, &damage).solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Stash Helm".to_string()),
            (Slot::Feet, "Made Boots".to_string())
        ]
    );
    assert!(solution.proven_optimal);
}

#[test]
fn a_craft_leaves_its_materials_out_of_the_sockets() {
    let mut ember = loose("Ember", &["head"], 1, &[("defensiveFire", 10.0)]);
    ember.location = Location::Materials;
    ember.needs = vec![("ember".to_string(), 1)];
    let pool = Pool {
        items: vec![crafted(
            make("Made Helm", ItemKind::Head, &[("defensiveFire", 30.0)]),
            &[("ember", 1)],
        )],
        unknown: 0,
        stock: [("ember".to_string(), 1)].into_iter().collect(),
        sets: Default::default(),
        components: vec![ember],
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = craft_problem(&pool, &resist, &damage).solve();
    assert!(solution.components.is_empty());
    assert_eq!(solution.evaluation.resistances[0].value, 30.0);
}

/// The pool after the advice of `solution` was followed in the game.
fn followed(pool: &Pool, solution: &grimdawnresistor::optimize::Solution) -> Pool {
    let mut next = pool.clone();
    for entry in &mut next.items {
        if matches!(entry.location, Location::Equipped(_)) {
            entry.location = Location::SharedStash { tab: 9, x: 0, y: 0 };
        }
    }
    for (slot, index) in &solution.slots {
        next.items[*index].location = Location::Equipped(*slot);
    }
    for (slot, number) in &solution.components {
        let item = &mut next.items[solution.slots[slot]].item;
        let old: Vec<(String, f32)> = item.inserted.iter().map(|(f, a)| (f.to_string(), a)).collect();
        for (field, amount) in old {
            item.stats.add(&field, -amount);
        }
        let component = &pool.components[*number].component;
        item.stats.add_all(&component.stats);
        item.inserted = component.stats.clone();
        item.component = Some(component.name.clone());
        item.saved.component = "records/inserted.dbr".to_string();
        next.components[*number].count -= 1;
    }
    next
}

#[test]
fn advice_that_was_followed_leads_to_no_new_advice() {
    let mut seed = 0x9e37_79b9_u32;
    let mut next = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) % n
    };
    for round in 0..60 {
        let kinds = [
            (ItemKind::Head, Slot::Head),
            (ItemKind::Feet, Slot::Feet),
            (ItemKind::Waist, Slot::Waist),
        ];
        let mut items = Vec::new();
        for n in 0..9 {
            let (kind, slot) = kinds[(n % 3) as usize];
            let mut item = make(
                &format!("item {n}"),
                kind,
                &[
                    ("defensiveFire", next(40) as f32),
                    ("defensiveCold", next(40) as f32),
                    ("offensiveFireMin", next(6) as f32),
                    ("offensiveFireModifier", next(4) as f32 * 10.0),
                    (STRIKE, (next(4) / 2) as f32),
                    (FIRST_MASTERY, (next(5) / 4) as f32),
                ],
            );
            // Some items hold a component already, some with a damage range.
            if next(2) == 0 {
                let inserted = [
                    ("defensiveFire", next(15) as f32),
                    ("offensiveFireMin", next(5) as f32),
                    ("offensiveFireMax", next(12) as f32),
                ];
                for (field, amount) in inserted {
                    item.stats.add(field, amount);
                    item.inserted.add(field, amount);
                }
                item.component = Some("Old".to_string());
                item.saved.component = "records/old.dbr".to_string();
            }
            items.push(if n < 3 { worn(item, slot) } else { spare(item, n) });
        }
        let components = (0..4)
            .map(|n| {
                loose(
                    &format!("component {n}"),
                    &["head", "feet", "waist"],
                    1 + next(2),
                    &[
                        ("defensiveFire", next(20) as f32),
                        ("defensiveCold", next(20) as f32),
                        ("offensiveFireMin", next(8) as f32),
                        ("offensiveFireMax", next(16) as f32),
                        (BOLT, (next(3) / 2 * 2) as f32),
                        (STRIKE, (next(4) / 3) as f32),
                    ],
                )
            })
            .collect();
        let pool = Pool {
            items,
            unknown: 0,
            stock: Default::default(),
            sets: Default::default(),
            components,
        };
        let resist = resist_goal(&[Resistance::Fire, Resistance::Cold]);
        let damage = fire_goal();
        let skills = skill_goal();
        for mode in [Mode::Damage, Mode::Skills, Mode::Tank] {
            let problem = |pool| Problem {
                pool,
                resist: &resist,
                damage: &damage,
                skills: &skills,
                toughness: Toughness::default(),
                wearer: Wearer::unrestricted(),
                hands: Hands::of(None, pool),
                locked: Vec::new(),
                excluded: Vec::new(),
                stop: None,
                mode,
                replace_components: round % 2 == 0,
                time_limit: Duration::from_secs(10),
                threads: 1,
            };
            let first = problem(&pool).solve();
            let after = followed(&pool, &first);
            let second = problem(&after).solve();
            let worn_now = |pool: &Pool, slots: &BTreeMap<Slot, usize>| {
                slots
                    .iter()
                    .all(|(slot, index)| pool.items[*index].location == Location::Equipped(*slot))
            };
            assert!(
                worn_now(&after, &second.slots) && second.components.is_empty(),
                "round {round} {mode:?}: {:?} {:?}",
                names(&after, &second.slots),
                second.components
            );
            assert_eq!(
                first.evaluation.counted, second.evaluation.counted,
                "round {round} {mode:?}"
            );
            assert!(
                (first.evaluation.damage - second.evaluation.damage).abs() < 0.01,
                "round {round} {mode:?}"
            );
            assert_eq!(
                first.evaluation.skills, second.evaluation.skills,
                "round {round} {mode:?}"
            );
        }
    }
}

#[test]
fn skills_mode_counts_levels_by_points_and_only_up_to_the_highest_level() {
    // Strike has 12 points and room for 3 levels, Guard 1 point and room for 2.
    let skills = skill_goal();
    let pool = Pool {
        items: vec![
            // +2 Strike is worth 24, and beats any damage.
            spare(make("Striker", ItemKind::Head, &[(STRIKE, 2.0)]), 0),
            spare(
                make("Fire Hood", ItemKind::Head, &[("offensiveFireModifier", 80.0)]),
                1,
            ),
            // With the head, +1 to the mastery fills Strike; the +3 of the
            // other chest would be wasted on it, and Guard has room for 2.
            spare(
                make(
                    "Tutor",
                    ItemKind::Chest,
                    &[(FIRST_MASTERY, 2.0), ("offensiveFireModifier", 5.0)],
                ),
                2,
            ),
            spare(
                make(
                    "Brute",
                    ItemKind::Chest,
                    &[(STRIKE, 3.0), ("offensiveFireModifier", 60.0)],
                ),
                3,
            ),
            // Resistances come before any skill or damage.
            spare(make("Strike Boots", ItemKind::Feet, &[(STRIKE, 3.0)]), 4),
            spare(make("Fire Boots", ItemKind::Feet, &[("defensiveFire", 30.0)]), 5),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &skills,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Skills,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    assert!(solution.proven_optimal);
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Striker".to_string()),
            (Slot::Chest, "Tutor".to_string()),
            (Slot::Feet, "Fire Boots".to_string()),
        ]
    );
    // Strike: 2 + 2 = 4, of which 3 count, times 12. Guard: 2 times 1.
    assert_eq!(solution.evaluation.skills, 38.0);
    assert_eq!(solution.evaluation.skill_levels, vec![4.0, 2.0, 0.0]);
}

#[test]
fn a_target_below_the_cap_leaves_slots_to_the_second_goal() {
    let pool = Pool {
        items: vec![
            spare(make("Fire Helm", ItemKind::Head, &[("defensiveFire", 60.0)]), 0),
            spare(make("Fire Boots", ItemKind::Feet, &[("defensiveFire", 20.0)]), 1),
            spare(
                make("Hot Boots", ItemKind::Feet, &[("offensiveFireModifier", 50.0)]),
                2,
            ),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let mut resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let feet = |resist: &ResistGoal| {
        let solution = Problem {
            pool: &pool,
            resist,
            damage: &damage,
            skills: &NO_SKILLS,
            toughness: Toughness::default(),
            wearer: Wearer::unrestricted(),
            hands: Hands::of(None, &pool),
            locked: Vec::new(),
            excluded: Vec::new(),
            stop: None,
            mode: Mode::Damage,
            replace_components: false,
            time_limit: Duration::from_secs(10),
            threads: 1,
        }
        .solve();
        assert!(solution.proven_optimal);
        (
            pool.items[solution.slots[&Slot::Feet]].item.name.clone(),
            solution.evaluation.missing,
        )
    };
    // Up to the cap of 80 the boots with resistance are needed.
    assert_eq!(feet(&resist), ("Fire Boots".to_string(), 0.0));
    // 60 is enough: the helm reaches it alone, and the boots may deal damage.
    resist.target = Some(60.0);
    assert_eq!(feet(&resist), ("Hot Boots".to_string(), 0.0));
}

#[test]
fn the_components_count_when_the_items_are_chosen() {
    // Alone both helms give 70 points and the hot one more damage. With the
    // one Ember the cold helm gives 100; in the hot helm 20 of its 30 points
    // would lie above the cap.
    let pool = Pool {
        items: vec![
            spare(
                make(
                    "Hot Helm",
                    ItemKind::Head,
                    &[("defensiveFire", 70.0), ("offensiveFireModifier", 10.0)],
                ),
                0,
            ),
            spare(make("Cold Helm", ItemKind::Head, &[("defensiveCold", 70.0)]), 1),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: vec![loose("Ember", &["head"], 1, &[("defensiveFire", 30.0)])],
    };
    // The balanced way: the points decide.
    let resist = ResistGoal {
        prefer: Prefer::Balanced,
        ..resist_goal(&[Resistance::Fire, Resistance::Cold])
    };
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    assert!(solution.proven_optimal);
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Cold Helm".to_string())]
    );
    assert_eq!(solution.components, BTreeMap::from([(Slot::Head, 0)]));
    assert_eq!(solution.evaluation.missing, 60.0);
}

/// Every way to pick items and to put the loose components into them.
fn brute_force_with_components(problem: &Problem) -> [f32; 6] {
    let pool = problem.pool;
    let of_kind = |kind: ItemKind| -> Vec<usize> {
        (0..pool.items.len())
            .filter(|n| pool.items[*n].item.kind == kind)
            .collect()
    };
    let mut sets: Vec<Vec<usize>> = vec![vec![]];
    for kind in [ItemKind::Head, ItemKind::Feet] {
        let mut wider = sets.clone();
        for index in of_kind(kind) {
            wider.extend(sets.iter().map(|set| [set.as_slice(), &[index]].concat()));
        }
        sets = wider;
    }
    let rings = of_kind(ItemKind::Ring);
    let mut wider = sets.clone();
    for (n, a) in rings.iter().enumerate() {
        wider.extend(sets.iter().map(|set| [set.as_slice(), &[*a]].concat()));
        for b in &rings[n + 1..] {
            wider.extend(sets.iter().map(|set| [set.as_slice(), &[*a, *b]].concat()));
        }
    }
    let mut best: Option<[f32; 6]> = None;
    for chosen in &wider {
        // Per item of the set: no component, or the number of one plus 1.
        let mut choice = vec![0usize; chosen.len()];
        loop {
            let mut left: Vec<u32> = pool.components.iter().map(|c| c.count).collect();
            let mut stock = pool.stock.clone();
            let mut components = Vec::new();
            let mut allowed = true;
            for (index, pick) in chosen.iter().zip(&choice) {
                let Some(number) = pick.checked_sub(1) else {
                    continue;
                };
                let item = &pool.items[*index].item;
                allowed &= pool.components[number]
                    .component
                    .fits
                    .contains(&item.component_slot)
                    && (item.saved.component.is_empty() || problem.replace_components)
                    && left[number] > 0;
                left[number] = left[number].saturating_sub(1);
                for (record, count) in &pool.components[number].needs {
                    let stored = stock.entry(record.clone()).or_default();
                    allowed &= *stored >= *count;
                    *stored = stored.saturating_sub(*count);
                }
                components.push((*index, number));
            }
            if allowed {
                let score = ordered(
                    problem.resist,
                    problem.mode,
                    &problem.evaluate_with(chosen, &components),
                );
                let beats = |b: [f32; 6]| {
                    for n in 0..6 {
                        if (score[n] - b[n]).abs() > 1e-3 {
                            return score[n] > b[n];
                        }
                    }
                    false
                };
                if best.is_none_or(beats) {
                    best = Some(score);
                }
            }
            let mut n = 0;
            while n < choice.len() {
                choice[n] += 1;
                if choice[n] <= pool.components.len() {
                    break;
                }
                choice[n] = 0;
                n += 1;
            }
            if n == choice.len() {
                break;
            }
        }
    }
    best.unwrap_or([f32::MIN; 6])
}

#[test]
fn the_search_finds_what_trying_every_item_and_component_finds() {
    let mut seed = 0x1f3d_5b79_u32;
    let mut next = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) % n
    };
    for round in 0..40 {
        let kinds = [ItemKind::Head, ItemKind::Feet, ItemKind::Ring];
        let mut items = Vec::new();
        for n in 0..7 {
            let mut item = make(
                &format!("item {n}"),
                kinds[next(3) as usize],
                &[
                    ("defensiveFire", next(8) as f32 * 10.0),
                    ("defensiveCold", next(8) as f32 * 10.0),
                    ("offensiveFireModifier", next(3) as f32 * 10.0),
                    ("offensiveFireMin", next(4) as f32),
                    (STRIKE, (next(4) / 3) as f32),
                    ("characterLife", next(4) as f32 * 100.0),
                ],
            );
            // Some items hold a component already.
            if next(3) == 0 {
                let inserted = [
                    ("defensiveFire", next(3) as f32 * 10.0),
                    ("offensiveFireMax", next(9) as f32),
                ];
                for (field, amount) in inserted {
                    item.stats.add(field, amount);
                    item.inserted.add(field, amount);
                }
                item.saved.component = "records/old.dbr".to_string();
            }
            items.push(spare(item, n));
        }
        let components = (0..3)
            .map(|n| {
                let fits: Vec<&str> = ["head", "feet", "ring"]
                    .into_iter()
                    .filter(|_| next(3) > 0)
                    .collect();
                let mut component = loose(
                    &format!("component {n}"),
                    &fits,
                    1 + next(2),
                    &[
                        ("defensiveFire", next(5) as f32 * 10.0),
                        ("defensiveCold", next(5) as f32 * 10.0),
                        ("offensiveFireMin", next(4) as f32),
                        ("offensiveFireMax", next(9) as f32),
                        (BOLT, (next(3) / 2) as f32),
                        ("characterDefensiveAbility", next(3) as f32 * 20.0),
                    ],
                );
                // In some rounds components are made of a material they share.
                if round % 3 == 1 && next(3) > 0 {
                    component.count = 9;
                    component.needs = vec![("dust".to_string(), 1 + next(2))];
                }
                component
            })
            .collect();
        let pool = Pool {
            items,
            unknown: 0,
            stock: [("dust".to_string(), 1 + next(3))].into_iter().collect(),
            sets: Default::default(),
            components,
        };
        let mut resist = resist_goal(&[Resistance::Fire, Resistance::Cold]);
        if round % 4 == 3 {
            resist.target = Some(60.0);
        }
        // In some rounds the points above a level come after the other goals.
        if round % 3 == 2 {
            resist.keep = [Resistance::Fire, Resistance::Cold]
                .into_iter()
                .map(|r| (r, next(9) as f32 * 10.0))
                .collect();
            // And in some of them the second goal comes before those
            // points only up to a floor.
            if next(2) == 0 {
                resist.floor = Some(next(8) as f32 * 15.0);
            }
        }
        let damage = DamageGoal {
            weights: Weights {
                flat_damage: 1.0,
                ..fire_goal().weights
            },
            ..fire_goal()
        };
        let skills = skill_goal();
        for (mode, prefer) in [Mode::Damage, Mode::Skills, Mode::Tank]
            .into_iter()
            .flat_map(|mode| [(mode, Prefer::Capped), (mode, Prefer::Balanced)])
        {
            let resist = ResistGoal {
                prefer,
                ..resist.clone()
            };
            let problem = Problem {
                pool: &pool,
                resist: &resist,
                damage: &damage,
                skills: &skills,
                toughness: Toughness::default(),
                wearer: Wearer::unrestricted(),
                hands: Hands::of(None, &pool),
                locked: Vec::new(),
                excluded: Vec::new(),
                stop: None,
                mode,
                replace_components: round % 2 == 0,
                time_limit: Duration::from_secs(30),
                threads: 1,
            };
            let solution = problem.solve();
            assert!(solution.proven_optimal);
            // More threads find the very same set, components included.
            for threads in [2, 4] {
                let other = Problem {
                    threads,
                    ..problem.clone()
                }
                .solve();
                assert!(other.proven_optimal);
                assert_eq!(
                    (&other.slots, &other.components),
                    (&solution.slots, &solution.components),
                    "round {round} {mode:?} {:?}: {threads} threads",
                    resist.prefer
                );
            }
            let found = ordered(&resist, mode, &solution.evaluation);
            let expected = brute_force_with_components(&problem);
            assert!(
                found.iter().zip(expected).all(|(f, e)| (f - e).abs() < 0.01),
                "round {round} {mode:?} {:?}: found {found:?}, expected {expected:?}",
                resist.prefer
            );
        }
    }
}

#[test]
fn a_component_that_can_run_out_does_not_push_other_items_aside() {
    // With the one Ember the plain helm beats the helm whose socket is
    // taken. But the Ember is worth the same in the boots, and then the
    // other helm is the better one.
    let pool = Pool {
        items: vec![
            spare(make("Plain Helm", ItemKind::Head, &[("defensiveFire", 10.0)]), 0),
            PoolItem {
                location: Location::SharedStash { tab: 1, x: 1, y: 0 },
                ..socketed("Set Helm", ItemKind::Head, Slot::Head, 15.0)
            },
            spare(make("Boots", ItemKind::Feet, &[]), 2),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: vec![loose("Ember", &["head", "feet"], 1, &[("defensiveFire", 30.0)])],
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Set Helm".to_string()),
            (Slot::Feet, "Boots".to_string())
        ]
    );
    assert_eq!(solution.components, BTreeMap::from([(Slot::Feet, 0)]));
    assert_eq!(solution.evaluation.resistances[0].value, 50.0);
}

/// A wearer of level 50 with ten points in physique, none in cunning and
/// five in spirit; a point is worth 8.
fn pointed(unspent: u32, respec: bool) -> Wearer {
    Wearer {
        level: 50,
        attributes: AttributeBonus {
            flat: [130.0, 50.0, 90.0],
            percent: [0.0; 3],
        },
        points: respec.then_some(Points {
            step: [8.0; 3],
            spent: [10, 0, 5],
            unspent,
            floor: [0.0; 3],
        }),
    }
}

fn respec_problem<'a>(
    pool: &'a Pool,
    resist: &'a ResistGoal,
    damage: &'a DamageGoal,
    wearer: Wearer,
) -> Problem<'a> {
    Problem {
        pool,
        resist,
        damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer,
        hands: Hands::of(None, pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
}

#[test]
fn moving_points_makes_an_item_wearable_and_takes_unspent_points_first() {
    // 160 physique are 14 points, four more than the wearer has there.
    let mut heavy = make("Heavy Helm", ItemKind::Head, &[("defensiveFire", 40.0)]);
    heavy.requirements.attributes = [160.0, 0.0, 0.0];
    let pool = Pool {
        items: vec![
            spare(heavy, 0),
            worn(
                make("Light Helm", ItemKind::Head, &[("defensiveFire", 10.0)]),
                Slot::Head,
            ),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();

    let plain = respec_problem(&pool, &resist, &damage, pointed(0, false)).solve();
    assert_eq!(
        names(&pool, &plain.slots),
        vec![(Slot::Head, "Light Helm".to_string())]
    );
    assert_eq!(plain.points, None);

    // Only spirit has points to spare.
    let moved = respec_problem(&pool, &resist, &damage, pointed(0, true)).solve();
    assert_eq!(
        names(&pool, &moved.slots),
        vec![(Slot::Head, "Heavy Helm".to_string())]
    );
    let points = moved.points.unwrap();
    assert_eq!((points.spent, points.unspent), ([14, 0, 1], 0));
    assert!(moved.proven_optimal);

    // Three unspent points go first, one comes from spirit.
    let moved = respec_problem(&pool, &resist, &damage, pointed(3, true)).solve();
    let points = moved.points.unwrap();
    assert_eq!((points.spent, points.unspent), ([14, 0, 4], 0));
}

#[test]
fn points_do_not_move_for_a_set_that_is_no_better() {
    let mut heavy = make("Heavy Helm", ItemKind::Head, &[("defensiveFire", 10.0)]);
    heavy.requirements.attributes = [160.0, 0.0, 0.0];
    let pool = Pool {
        items: vec![
            spare(heavy, 0),
            spare(make("Light Helm", ItemKind::Head, &[("defensiveFire", 10.0)]), 1),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = respec_problem(&pool, &resist, &damage, pointed(0, true)).solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Light Helm".to_string())]
    );
    assert_eq!(solution.points, None);
}

#[test]
fn the_points_must_cover_every_item_of_the_set_together() {
    // The helm asks for four more points of physique, the boots for twelve
    // of cunning; fifteen points are there, five of them free to move.
    let mut helm = make("Heavy Helm", ItemKind::Head, &[("defensiveFire", 40.0)]);
    helm.requirements.attributes = [160.0, 0.0, 0.0];
    let mut boots = make("Deft Boots", ItemKind::Feet, &[("defensiveFire", 30.0)]);
    boots.requirements.attributes = [0.0, 146.0, 0.0];
    let pool = Pool {
        items: vec![spare(helm, 0), spare(boots, 1)],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    // Fourteen for the helm leave one point: not enough for the boots.
    let solution = respec_problem(&pool, &resist, &damage, pointed(0, true)).solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Heavy Helm".to_string())]
    );
    // With eleven unspent points both fit: 14 + 12 = 26 of 26.
    let solution = respec_problem(&pool, &resist, &damage, pointed(11, true)).solve();
    assert_eq!(solution.slots.len(), 2);
    let points = solution.points.unwrap();
    assert_eq!((points.spent, points.unspent), ([14, 12, 0], 0));

    // Followed: the same set, and nothing left to move.
    let after = Wearer {
        attributes: AttributeBonus {
            flat: [50.0 + 14.0 * 8.0, 50.0 + 12.0 * 8.0, 50.0],
            percent: [0.0; 3],
        },
        points: Some(points),
        ..pointed(0, true)
    };
    let again = respec_problem(&pool, &resist, &damage, after).solve();
    assert_eq!(again.slots, solution.slots);
    assert_eq!(again.points, None);
}

#[test]
fn an_owned_item_that_needs_points_does_not_replace_an_equal_crafted_one() {
    let mut owned = make("Stash Helm", ItemKind::Head, &[("defensiveFire", 30.0)]);
    owned.requirements.attributes = [160.0, 0.0, 0.0];
    let pool = Pool {
        items: vec![
            crafted(
                make("Made Helm", ItemKind::Head, &[("defensiveFire", 30.0)]),
                &[("scrap", 1)],
            ),
            spare(owned, 0),
        ],
        unknown: 0,
        stock: [("scrap".to_string(), 9)].into_iter().collect(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = respec_problem(&pool, &resist, &damage, pointed(0, true)).solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Made Helm".to_string())]
    );
    assert_eq!(solution.points, None);
}

#[test]
fn points_that_items_outside_the_set_need_stay_where_they_are() {
    let mut heavy = make("Heavy Helm", ItemKind::Head, &[("defensiveFire", 40.0)]);
    heavy.requirements.attributes = [160.0, 0.0, 0.0];
    let pool = Pool {
        items: vec![
            spare(heavy, 0),
            spare(make("Light Helm", ItemKind::Head, &[("defensiveFire", 10.0)]), 1),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    // The other weapon set asks for 66 spirit, two of the five points
    // there: three are free, the helm needs four.
    let keeping = |unspent: u32| {
        let mut wearer = pointed(unspent, true);
        if let Some(points) = &mut wearer.points {
            points.floor = [0.0, 0.0, 66.0];
        }
        wearer
    };
    let solution = respec_problem(&pool, &resist, &damage, keeping(0)).solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Light Helm".to_string())]
    );
    assert_eq!(solution.points, None);

    let solution = respec_problem(&pool, &resist, &damage, keeping(1)).solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Heavy Helm".to_string())]
    );
    let points = solution.points.unwrap();
    assert_eq!((points.spent, points.unspent), ([14, 0, 2], 0));
}

#[test]
fn the_tank_mode_rates_toughness_before_damage_and_leaves_skills_out() {
    let pool = Pool {
        items: vec![
            // Equal in fire: the tough helm wins over the one for damage
            // and the one for the skill.
            spare(
                make(
                    "Hot Helm",
                    ItemKind::Head,
                    &[("defensiveFire", 20.0), ("offensiveFireModifier", 50.0)],
                ),
                0,
            ),
            spare(
                make(
                    "Skilled Helm",
                    ItemKind::Head,
                    &[("defensiveFire", 20.0), (STRIKE, 3.0)],
                ),
                1,
            ),
            spare(
                make(
                    "Tough Helm",
                    ItemKind::Head,
                    &[("defensiveFire", 20.0), ("characterLife", 200.0)],
                ),
                2,
            ),
            // Resistances still come first.
            spare(make("Fire Boots", ItemKind::Feet, &[("defensiveFire", 30.0)]), 3),
            spare(
                make("Tough Boots", ItemKind::Feet, &[("defensiveProtection", 900.0)]),
                4,
            ),
            // Equal in toughness: damage decides.
            spare(
                make(
                    "Hot Belt",
                    ItemKind::Waist,
                    &[("characterLife", 100.0), ("offensiveFireModifier", 10.0)],
                ),
                5,
            ),
            spare(
                make("Plain Belt", ItemKind::Waist, &[("characterLife", 100.0)]),
                6,
            ),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let skills = skill_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        toughness: Toughness::default(),
        skills: &skills,
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Tank,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Tough Helm".to_string()),
            (Slot::Feet, "Fire Boots".to_string()),
            (Slot::Waist, "Hot Belt".to_string()),
        ]
    );
    // 200 and 100 health at 0.05 each.
    assert_eq!(solution.evaluation.toughness, 15.0);
    assert!(solution.proven_optimal);
}

/// A hero with a sword and a tome in hand, an old sword and an old shield
/// in the second weapon set, better ones in the stash and one plating.
fn two_sets(second: bool) -> Pool {
    let mut items = vec![
        worn(
            make(
                "Fire Sword",
                ItemKind::OneHand,
                &[("offensiveFireModifier", 50.0), ("characterLife", 400.0)],
            ),
            Slot::MainHand,
        ),
        worn(
            make("Tome", ItemKind::Focus, &[("offensiveFireModifier", 30.0)]),
            Slot::OffHand,
        ),
        worn(
            make("Helm", ItemKind::Head, &[("defensiveFire", 10.0)]),
            Slot::Head,
        ),
        spare(
            make("Great Shield", ItemKind::Shield, &[("defensiveBlock", 2000.0)]),
            0,
        ),
        spare(
            make("Tough Sword", ItemKind::OneHand, &[("characterLife", 200.0)]),
            1,
        ),
    ];
    if second {
        items.push(PoolItem {
            item: make("Old Sword", ItemKind::OneHand, &[]),
            location: Location::WeaponSwap(Slot::MainHand),
        });
        items.push(PoolItem {
            item: make("Old Shield", ItemKind::Shield, &[("defensiveBlock", 500.0)]),
            location: Location::WeaponSwap(Slot::OffHand),
        });
    }
    Pool {
        items,
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: vec![loose(
            "Plating",
            &["focus", "shield"],
            1,
            &[("defensiveFire", 20.0), ("characterLife", 100.0)],
        )],
    }
}

fn held(pool: &Pool, slots: &BTreeMap<Slot, usize>, slot: Slot) -> Option<String> {
    slots.get(&slot).map(|index| pool.items[*index].item.name.clone())
}

#[test]
fn the_second_set_is_chosen_by_its_own_mode_from_what_the_main_set_leaves() {
    let pool = two_sets(true);
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = respec_problem(&pool, &resist, &damage, Wearer::unrestricted());
    let main = problem.solve();
    assert_eq!(
        held(&pool, &main.slots, Slot::MainHand).as_deref(),
        Some("Fire Sword")
    );
    assert_eq!(held(&pool, &main.slots, Slot::OffHand).as_deref(), Some("Tome"));
    // The one plating goes into the tome: resistances come first.
    assert_eq!(main.components, BTreeMap::from([(Slot::OffHand, 0)]));

    let second = problem.second_set(&main, Mode::Tank, None);
    let slots = &second.solution.slots;
    // The fire sword has the most health, but the main set holds it.
    assert_eq!(held(&pool, slots, Slot::MainHand).as_deref(), Some("Tough Sword"));
    // The set stays a shield set.
    assert_eq!(held(&pool, slots, Slot::OffHand).as_deref(), Some("Great Shield"));
    // The rest of the gear is the main set's.
    assert_eq!(held(&pool, slots, Slot::Head).as_deref(), Some("Helm"));
    // The plating is used up.
    assert!(second.solution.components.is_empty());
    // 500 block before; 200 health and 2000 block after.
    assert_eq!(second.before.toughness, 5.0);
    assert_eq!(second.solution.evaluation.toughness, 30.0);
    // The main set's weapons give nothing while the second set is in hand.
    assert_eq!(second.solution.evaluation.damage, 0.0);
    assert!(second.solution.proven_optimal);
}

#[test]
fn a_second_set_that_follows_the_advice_gets_no_new_advice() {
    let mut pool = two_sets(false);
    for entry in &mut pool.items {
        match entry.item.name.as_str() {
            "Tough Sword" => entry.location = Location::WeaponSwap(Slot::MainHand),
            "Great Shield" => entry.location = Location::WeaponSwap(Slot::OffHand),
            _ => {}
        }
    }
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = respec_problem(&pool, &resist, &damage, Wearer::unrestricted());
    let main = problem.solve();
    let second = problem.second_set(&main, Mode::Tank, None);
    let slots = &second.solution.slots;
    assert_eq!(held(&pool, slots, Slot::MainHand).as_deref(), Some("Tough Sword"));
    assert_eq!(held(&pool, slots, Slot::OffHand).as_deref(), Some("Great Shield"));
    assert_eq!(second.before.toughness, second.solution.evaluation.toughness);
}

#[test]
fn an_empty_second_set_stays_empty_unless_a_setup_is_named() {
    let pool = two_sets(false);
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = respec_problem(&pool, &resist, &damage, Wearer::unrestricted());
    let main = problem.solve();
    let second = problem.second_set(&main, Mode::Tank, None);
    assert_eq!(held(&pool, &second.solution.slots, Slot::MainHand), None);
    assert_eq!(held(&pool, &second.solution.slots, Slot::OffHand), None);

    let second = problem.second_set(&main, Mode::Tank, Some(WeaponSetup::Shield));
    let slots = &second.solution.slots;
    assert_eq!(held(&pool, slots, Slot::MainHand).as_deref(), Some("Tough Sword"));
    assert_eq!(held(&pool, slots, Slot::OffHand).as_deref(), Some("Great Shield"));
}

#[test]
fn a_crafted_weapon_for_the_second_set_is_not_swapped_for_the_main_sets_equal_one() {
    let mut pool = two_sets(false);
    // As tough as the main set's sword, and nothing else is.
    pool.items.retain(|entry| entry.item.name != "Tough Sword");
    pool.items.push(crafted(
        make("Forged Sword", ItemKind::OneHand, &[("characterLife", 400.0)]),
        &[("iron", 1)],
    ));
    pool.stock.insert("iron".to_string(), 1);
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = respec_problem(&pool, &resist, &damage, Wearer::unrestricted());
    let main = problem.solve();
    assert_eq!(
        held(&pool, &main.slots, Slot::MainHand).as_deref(),
        Some("Fire Sword")
    );
    let second = problem.second_set(&main, Mode::Tank, Some(WeaponSetup::Shield));
    assert_eq!(
        held(&pool, &second.solution.slots, Slot::MainHand).as_deref(),
        Some("Forged Sword")
    );
}

#[test]
fn the_second_set_is_worn_with_the_points_as_the_main_set_moves_them() {
    let mut helm = make("Spirit Helm", ItemKind::Head, &[("defensiveFire", 40.0)]);
    helm.requirements.attributes = [0.0, 0.0, 100.0];
    let mut heavy = make("Heavy Sword", ItemKind::OneHand, &[("characterLife", 900.0)]);
    heavy.requirements.attributes = [130.0, 0.0, 0.0];
    let mut wand = make("Wand", ItemKind::OneHand, &[("characterLife", 300.0)]);
    wand.requirements.attributes = [0.0, 0.0, 100.0];
    let pool = Pool {
        items: vec![
            spare(helm, 0),
            spare(heavy, 1),
            spare(wand, 2),
            PoolItem {
                item: make("Old Sword", ItemKind::OneHand, &[]),
                location: Location::WeaponSwap(Slot::MainHand),
            },
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = respec_problem(&pool, &resist, &damage, pointed(0, true));
    let main = problem.solve();
    // Two points go from physique to spirit for the helm: 114 and 106.
    assert_eq!(main.points.map(|p| p.spent), Some([8, 0, 7]));

    let second = problem.second_set(&main, Mode::Tank, None);
    // The heavy sword no longer fits, the wand does now.
    assert_eq!(
        held(&pool, &second.solution.slots, Slot::MainHand).as_deref(),
        Some("Wand")
    );
    // The second set moves no points of its own.
    assert_eq!(second.solution.points, None);
}

#[test]
fn a_ruled_out_item_is_not_chosen_unless_its_slot_is_locked() {
    let pool = Pool {
        items: vec![
            worn(
                make("Worn Helm", ItemKind::Head, &[("defensiveFire", 30.0)]),
                Slot::Head,
            ),
            spare(make("Good Helm", ItemKind::Head, &[("defensiveFire", 20.0)]), 0),
            spare(make("Weak Helm", ItemKind::Head, &[("defensiveFire", 10.0)]), 1),
            spare(make("Boots", ItemKind::Feet, &[("defensiveFire", 10.0)]), 2),
        ],
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = |excluded: Vec<usize>, locked: Vec<Slot>| Problem {
        excluded,
        locked,
        ..respec_problem(&pool, &resist, &damage, Wearer::unrestricted())
    };
    let head = |solution: &grimdawnresistor::optimize::Solution| held(&pool, &solution.slots, Slot::Head);

    assert_eq!(
        head(&problem(vec![], vec![]).solve()).as_deref(),
        Some("Worn Helm")
    );
    // The worn helm ruled out: the next best takes its place.
    let solution = problem(vec![0], vec![]).solve();
    assert_eq!(head(&solution).as_deref(), Some("Good Helm"));
    assert!(solution.proven_optimal);
    // Everything for the head ruled out: the slot stays empty.
    let solution = problem(vec![0, 1, 2], vec![]).solve();
    assert_eq!(head(&solution), None);
    assert_eq!(held(&pool, &solution.slots, Slot::Feet).as_deref(), Some("Boots"));
    // A locked slot keeps its item all the same.
    let solution = problem(vec![0], vec![Slot::Head]).solve();
    assert_eq!(head(&solution).as_deref(), Some("Worn Helm"));
}

#[test]
fn a_stopped_search_gives_a_set_that_can_be_worn_and_is_not_proven() {
    // Too many nearly equal items to finish before the stop is seen.
    let mut seed = 7u32;
    let mut next = |range: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % range
    };
    let fields = [
        "defensiveFire",
        "defensiveCold",
        "defensiveLightning",
        "defensivePoison",
        "defensivePierce",
    ];
    let kinds = [
        ItemKind::Head,
        ItemKind::Chest,
        ItemKind::Legs,
        ItemKind::Feet,
        ItemKind::Hands,
        ItemKind::Waist,
        ItemKind::Shoulders,
        ItemKind::Ring,
        ItemKind::Amulet,
        ItemKind::Medal,
    ];
    let mut items = Vec::new();
    for kind in kinds {
        for n in 0..30 {
            let mut values: Vec<(&str, f32)> = fields.iter().map(|f| (*f, next(14) as f32)).collect();
            values.push(("offensiveFireModifier", next(50) as f32));
            items.push(spare(
                make(&format!("{kind:?} {n}"), kind, &values),
                items.len() as u32,
            ));
        }
    }
    let pool = Pool {
        items,
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: Vec::new(),
    };
    let resist = resist_goal(&[
        Resistance::Fire,
        Resistance::Cold,
        Resistance::Lightning,
        Resistance::Poison,
        Resistance::Pierce,
    ]);
    let damage = fire_goal();
    let mut pool = pool;
    // A strong stone for every helm: the stopped search must not lose it.
    pool.components
        .push(loose("Stone", &["head"], 12, &[("offensiveFireModifier", 500.0)]));
    let stop = std::sync::atomic::AtomicBool::new(true);
    let problem = Problem {
        stop: Some(&stop),
        time_limit: Duration::from_secs(60),
        threads: 1,
        ..respec_problem(&pool, &resist, &damage, Wearer::unrestricted())
    };
    let started = std::time::Instant::now();
    let solution = problem.solve();
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert!(!solution.proven_optimal);
    assert!(solution.slots.len() >= 10, "{:?}", solution.slots);
    let chosen: Vec<usize> = solution.slots.values().copied().collect();
    assert!(problem.wearable(&chosen));
    assert_eq!(
        solution.components.get(&Slot::Head),
        Some(&0),
        "{:?}",
        solution.components
    );
    // The second set honours the stop as well.
    let second = problem.second_set(&solution, Mode::Tank, Some(WeaponSetup::Shield));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert!(second.solution.slots.len() >= 10);
}

/// A helm per name with the given resistances, all spare.
fn helms(list: &[(&str, &[(&str, f32)])]) -> Pool {
    Pool {
        items: list
            .iter()
            .enumerate()
            .map(|(n, (name, values))| spare(make(name, ItemKind::Head, values), n as u32))
            .collect(),
        unknown: 0,
        stock: Default::default(),
        sets: Default::default(),
        components: Vec::new(),
    }
}

fn head_of(pool: &Pool, resist: &ResistGoal) -> String {
    let damage = fire_goal();
    let solution = Problem {
        pool,
        resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    }
    .solve();
    assert!(solution.proven_optimal);
    names(pool, &solution.slots)[0].1.clone()
}

#[test]
fn more_capped_resistances_win_over_more_points_unless_balanced_is_asked_for() {
    // The wide helm brings 100 points and caps nothing; the narrow one
    // brings 80 and caps fire.
    let pool = helms(&[
        ("Wide Helm", &[("defensiveFire", 50.0), ("defensiveCold", 50.0)]),
        ("Narrow Helm", &[("defensiveFire", 80.0)]),
    ]);
    let mut resist = resist_goal(&[Resistance::Fire, Resistance::Cold]);
    assert_eq!(resist.prefer, ResistGoal::default().prefer);
    assert_eq!(head_of(&pool, &resist), "Narrow Helm");
    resist.prefer = Prefer::Balanced;
    assert_eq!(head_of(&pool, &resist), "Wide Helm");
}

#[test]
fn with_as_many_capped_the_points_decide_and_a_raised_cap_loses_nothing() {
    // Both cap fire. The second also raises the cap of fire, which must
    // not make its fire look uncapped, and brings cold on top.
    let pool = helms(&[
        ("Plain Helm", &[("defensiveFire", 80.0)]),
        (
            "Raised Helm",
            &[
                ("defensiveFire", 80.0),
                ("defensiveFireMaxResist", 5.0),
                ("defensiveCold", 10.0),
            ],
        ),
    ]);
    let resist = resist_goal(&[Resistance::Fire, Resistance::Cold]);
    assert_eq!(head_of(&pool, &resist), "Raised Helm");
}

#[test]
fn with_a_target_a_resistance_is_capped_when_it_reaches_the_target() {
    // With 60 as the target the narrow helm caps fire and the wide one
    // caps nothing, though the wide one brings more points up to 60.
    let pool = helms(&[
        ("Wide Helm", &[("defensiveFire", 50.0), ("defensiveCold", 50.0)]),
        ("Narrow Helm", &[("defensiveFire", 60.0)]),
    ]);
    let mut resist = resist_goal(&[Resistance::Fire, Resistance::Cold]);
    resist.target = Some(60.0);
    assert_eq!(head_of(&pool, &resist), "Narrow Helm");
}

#[test]
fn no_damage_is_given_up_for_points_above_what_is_worn() {
    // No helm caps the fire resistance. The Warm Helm brings more of it
    // than what is worn, the Hot Helm as much and damage on top.
    let pool = Pool {
        items: vec![
            worn(
                make("Old Helm", ItemKind::Head, &[("defensiveFire", 30.0)]),
                Slot::Head,
            ),
            spare(make("Warm Helm", ItemKind::Head, &[("defensiveFire", 60.0)]), 0),
            spare(
                make(
                    "Hot Helm",
                    ItemKind::Head,
                    &[("defensiveFire", 30.0), ("offensiveFireModifier", 90.0)],
                ),
                1,
            ),
            spare(
                make(
                    "Cool Helm",
                    ItemKind::Head,
                    &[("defensiveFire", 20.0), ("offensiveFireModifier", 200.0)],
                ),
                2,
            ),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let damage = fire_goal();
    let problem = |resist| Problem {
        pool: &pool,
        resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    // Every point first: the Warm Helm.
    let strict = resist_goal(&[Resistance::Fire]);
    let solution = problem(&strict).solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Warm Helm".to_string())]
    );
    // What is worn kept: the Hot Helm, and not the Cool Helm, which has
    // the most damage and less fire resistance than the Old Helm.
    let keeping = ResistGoal {
        keep: problem(&strict).worn_values(),
        ..strict.clone()
    };
    assert_eq!(keeping.keep, [(Resistance::Fire, 30.0)].into_iter().collect());
    let solution = problem(&keeping).solve();
    assert!(solution.proven_optimal);
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Hot Helm".to_string())]
    );
    // The balanced goal does not keep anything back.
    let balanced = ResistGoal {
        prefer: Prefer::Balanced,
        ..keeping.clone()
    };
    let solution = problem(&balanced).solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Head, "Warm Helm".to_string())]
    );
}

#[test]
fn the_points_above_what_is_worn_decide_between_equal_sets_and_a_capped_resistance_beats_them() {
    let pool = Pool {
        items: vec![
            worn(
                make("Old Helm", ItemKind::Head, &[("defensiveFire", 30.0)]),
                Slot::Head,
            ),
            spare(make("Warm Helm", ItemKind::Head, &[("defensiveFire", 60.0)]), 0),
            spare(make("Mild Helm", ItemKind::Head, &[("defensiveFire", 40.0)]), 1),
            worn(
                make(
                    "Old Boots",
                    ItemKind::Feet,
                    &[("defensiveCold", 50.0), ("offensiveFireModifier", 10.0)],
                ),
                Slot::Feet,
            ),
            // Caps the fire resistance with the Warm Helm, at the price of
            // the cold resistance that is worn and of the damage.
            spare(make("Fire Boots", ItemKind::Feet, &[("defensiveFire", 20.0)]), 2),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let damage = fire_goal();
    let problem = |resist| Problem {
        pool: &pool,
        resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    let strict = resist_goal(&[Resistance::Fire, Resistance::Cold]);
    let keeping = ResistGoal {
        keep: problem(&strict).worn_values(),
        ..strict.clone()
    };
    let solution = problem(&keeping).solve();
    assert!(solution.proven_optimal);
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Warm Helm".to_string()),
            (Slot::Feet, "Fire Boots".to_string())
        ]
    );
    // Without the boots that cap it, the helm with the most points wins
    // among the two that are equal in everything else.
    let without = Problem {
        excluded: vec![4],
        ..problem(&keeping)
    };
    let solution = without.solve();
    assert!(solution.proven_optimal);
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Warm Helm".to_string()),
            (Slot::Feet, "Old Boots".to_string())
        ]
    );
}

#[test]
fn up_to_the_given_share_of_the_damage_goes_for_points_above_what_is_worn() {
    let helm = |name: &str, fire: f32, damage: f32| {
        make(
            name,
            ItemKind::Head,
            &[("defensiveFire", fire), ("offensiveFireModifier", damage)],
        )
    };
    let pool = Pool {
        items: vec![
            worn(helm("Old Helm", 30.0, 100.0), Slot::Head),
            // As much damage as what is worn, and more of it.
            spare(helm("Hot Helm", 30.0, 300.0), 0),
            // A little less damage than what is worn, more fire resistance.
            spare(helm("Warm Helm", 60.0, 98.0), 1),
            // The most fire resistance, at the price of half the damage.
            spare(helm("Dull Helm", 70.0, 50.0), 2),
        ],
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: Default::default(),
    };
    let damage = fire_goal();
    fn problem<'a>(pool: &'a Pool, damage: &'a DamageGoal, resist: &'a ResistGoal) -> Problem<'a> {
        Problem {
            pool,
            resist,
            damage,
            skills: &NO_SKILLS,
            toughness: Toughness::default(),
            wearer: Wearer::unrestricted(),
            hands: Hands::of(None, pool),
            locked: Vec::new(),
            excluded: Vec::new(),
            stop: None,
            mode: Mode::Damage,
            replace_components: false,
            time_limit: Duration::from_secs(10),
            threads: 1,
        }
    }
    let strict = resist_goal(&[Resistance::Fire]);
    let chosen_by = |prefer: Prefer, sacrifice: Option<f32>| {
        let asked = ResistGoal {
            prefer,
            sacrifice,
            ..strict.clone()
        };
        let keeping = ResistGoal {
            keep: match prefer {
                Prefer::Capped => problem(&pool, &damage, &asked).worn_values(),
                Prefer::Balanced => BTreeMap::new(),
            },
            floor: problem(&pool, &damage, &asked).worn_floor(),
            ..asked.clone()
        };
        let solution = problem(&pool, &damage, &keeping).solve();
        assert!(solution.proven_optimal);
        names(&pool, &solution.slots)
    };
    let chosen = |sacrifice| chosen_by(Prefer::Capped, sacrifice);
    // Nothing of the damage may go: the most damage wins.
    assert_eq!(chosen(None), vec![(Slot::Head, "Hot Helm".to_string())]);
    // Five percent may go: the most points among the sets that keep the
    // rest, whatever damage another set has on top.
    assert_eq!(chosen(Some(5.0)), vec![(Slot::Head, "Warm Helm".to_string())]);
    // Not even that: only a set with the damage that is worn counts, and
    // among those the one with the most damage, as none has more points.
    assert_eq!(chosen(Some(0.0)), vec![(Slot::Head, "Hot Helm".to_string())]);
    // All of it may go: the most points.
    assert_eq!(chosen(Some(100.0)), vec![(Slot::Head, "Dull Helm".to_string())]);
    // The balanced way: every point first when nothing is said, and the
    // same floor when a share is given.
    let balanced = |sacrifice| chosen_by(Prefer::Balanced, sacrifice);
    assert_eq!(balanced(None), vec![(Slot::Head, "Dull Helm".to_string())]);
    assert_eq!(balanced(Some(5.0)), vec![(Slot::Head, "Warm Helm".to_string())]);
    assert_eq!(balanced(Some(100.0)), vec![(Slot::Head, "Dull Helm".to_string())]);
}

#[test]
fn a_set_piece_that_is_on_no_shortlist_is_still_found_and_proven() {
    // Four helms beat the piece of the set alone, so the shortlist of the
    // best three leaves it out; the whole pool has it, and the set wins.
    let mut items = vec![
        spare(
            set_piece("Flame Helm", ItemKind::Head, "helm", &[("defensiveFire", 10.0)]),
            0,
        ),
        spare(
            set_piece("Flame Boots", ItemKind::Feet, "boots", &[("defensiveFire", 10.0)]),
            1,
        ),
        spare(
            set_piece("Flame Belt", ItemKind::Waist, "belt", &[("defensiveFire", 10.0)]),
            2,
        ),
    ];
    for n in 0..4 {
        items.push(spare(
            make(
                &format!("Helm {n}"),
                ItemKind::Head,
                &[("defensiveFire", 20.0 + n as f32)],
            ),
            3 + n,
        ));
    }
    let pool = Pool {
        items,
        unknown: 0,
        stock: Default::default(),
        components: Vec::new(),
        sets: flame_set(&[&[], &[("defensiveFire", 5.0)], &[("defensiveFire", 45.0)]]),
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        skills: &NO_SKILLS,
        toughness: Toughness::default(),
        wearer: Wearer::unrestricted(),
        hands: Hands::of(None, &pool),
        locked: Vec::new(),
        excluded: Vec::new(),
        stop: None,
        mode: Mode::Damage,
        replace_components: false,
        time_limit: Duration::from_secs(10),
        threads: 1,
    };
    // The best helm with boots and belt gives 23 + 20 + 5 = 48; the three
    // pieces give 30 + 45 = 75.
    let solution = problem.solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Flame Helm".to_string()),
            (Slot::Feet, "Flame Boots".to_string()),
            (Slot::Waist, "Flame Belt".to_string()),
        ]
    );
    assert!(solution.proven_optimal);
}
