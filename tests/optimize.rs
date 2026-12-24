mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use grimdawnresistor::damage::{DamageGoal, DamageType, Weights};
use grimdawnresistor::item::{Item, ItemKind, Slot, Stats};
use grimdawnresistor::optimize::{Mode, Problem};
use grimdawnresistor::pool::{Location, Pool, PoolItem};
use grimdawnresistor::resist::{Difficulty, ResistGoal, Resistance};
use grimdawnresistor::save::SavedItem;

pub fn make(name: &str, kind: ItemKind, values: &[(&str, f32)]) -> Item {
    let mut stats = Stats::default();
    for (field, value) in values {
        stats.add(field, *value);
    }
    Item {
        name: name.to_string(),
        kind,
        stats,
        level_requirement: 1,
        set: None,
        component: None,
        augment: None,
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
        difficulty: Difficulty::Normal,
        overcap: 0.0,
        base: BTreeMap::new(),
    }
}

fn names(pool: &Pool, slots: &BTreeMap<Slot, usize>) -> Vec<(Slot, String)> {
    slots
        .iter()
        .map(|(slot, index)| (*slot, pool.items[*index].item.name.clone()))
        .collect()
}

#[test]
fn resist_mode_fills_resistances_first_and_breaks_ties_with_damage() {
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
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        mode: Mode::ResistFirst,
        time_limit: Duration::from_secs(10),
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

    let solution = Problem {
        mode: Mode::DamageFirst,
        ..problem.clone()
    }
    .solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Hot Helm".to_string()),
            (Slot::Feet, "Damage Boots".to_string())
        ]
    );
    assert_eq!(solution.evaluation.damage, 130.0);
    assert_eq!(solution.evaluation.missing, 20.0);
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
    };
    let resist = resist_goal(&[Resistance::Cold]);
    let damage = fire_goal();
    let problem = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        mode: Mode::ResistFirst,
        time_limit: Duration::from_secs(10),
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
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        mode: Mode::ResistFirst,
        time_limit: Duration::from_secs(10),
    }
    .solve();
    assert!(solution.slots.is_empty());
}

#[test]
fn hands_keep_what_they_hold_and_count() {
    let pool = Pool {
        items: vec![
            worn(
                make("Sword", ItemKind::OneHand, &[("offensiveFireModifier", 10.0)]),
                Slot::MainHand,
            ),
            spare(
                make(
                    "Better Sword",
                    ItemKind::OneHand,
                    &[("offensiveFireModifier", 50.0)],
                ),
                0,
            ),
            spare(make("Helm", ItemKind::Head, &[("offensiveFireModifier", 7.0)]), 1),
        ],
        unknown: 0,
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        mode: Mode::DamageFirst,
        time_limit: Duration::from_secs(10),
    }
    .solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![
            (Slot::Head, "Helm".to_string()),
            (Slot::MainHand, "Sword".to_string())
        ]
    );
    assert_eq!(solution.evaluation.damage, 17.0);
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
    };
    let resist = resist_goal(&[Resistance::Fire]);
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        mode: Mode::ResistFirst,
        time_limit: Duration::from_secs(10),
    }
    .solve();
    assert_eq!(
        names(&pool, &solution.slots),
        vec![(Slot::Chest, "Raised".to_string())]
    );
    assert_eq!(solution.evaluation.resistances[0].shown(), 84.0);
}

/// Every way to fill the slots, to check the search against.
fn brute_force(problem: &Problem) -> (f32, f32) {
    let kinds = [ItemKind::Head, ItemKind::Chest, ItemKind::Feet, ItemKind::Ring];
    let by_kind = |kind: ItemKind| -> Vec<usize> {
        problem
            .pool
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.item.kind == kind)
            .map(|(n, _)| n)
            .collect()
    };
    let mut options: Vec<Vec<Vec<usize>>> = Vec::new();
    for kind in kinds {
        let items = by_kind(kind);
        let mut picks: Vec<Vec<usize>> = vec![vec![]];
        picks.extend(items.iter().map(|i| vec![*i]));
        if kind == ItemKind::Ring {
            for (n, a) in items.iter().enumerate() {
                picks.extend(items[n + 1..].iter().map(|b| vec![*a, *b]));
            }
        }
        options.push(picks);
    }
    let mut best: Option<(f32, f32)> = None;
    let mut counter = vec![0usize; options.len()];
    loop {
        let chosen: Vec<usize> = counter
            .iter()
            .zip(&options)
            .flat_map(|(c, o)| o[*c].clone())
            .collect();
        let e = problem.evaluate(&chosen);
        let score = match problem.mode {
            Mode::ResistFirst => (e.counted, e.damage),
            Mode::DamageFirst => (e.damage, e.counted),
        };
        let better =
            best.is_none_or(|b| score.0 > b.0 + 1e-3 || ((score.0 - b.0).abs() <= 1e-3 && score.1 > b.1));
        if better {
            best = Some(score);
        }
        let mut n = 0;
        loop {
            if n == counter.len() {
                return best.unwrap();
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
    for round in 0..40 {
        let mut items = Vec::new();
        for n in 0..14 {
            let kind = [ItemKind::Head, ItemKind::Chest, ItemKind::Feet, ItemKind::Ring][next(4) as usize];
            let values = [
                ("defensiveFire", next(50) as f32 - 5.0),
                ("defensiveCold", next(50) as f32),
                ("defensiveElementalResistance", next(12) as f32),
                ("defensiveColdMaxResist", (next(8) / 6) as f32 * 3.0),
                ("offensiveFireModifier", next(60) as f32),
            ];
            items.push(spare(make(&format!("item {n}"), kind, &values), n));
        }
        let pool = Pool { items, unknown: 0 };
        let mut resist = resist_goal(&[Resistance::Fire, Resistance::Cold]);
        resist.overcap = (round % 3) as f32 * 10.0;
        let damage = fire_goal();
        for mode in [Mode::ResistFirst, Mode::DamageFirst] {
            let problem = Problem {
                pool: &pool,
                resist: &resist,
                damage: &damage,
                mode,
                time_limit: Duration::from_secs(30),
            };
            let solution = problem.solve();
            assert!(solution.proven_optimal);
            let found = match mode {
                Mode::ResistFirst => (solution.evaluation.counted, solution.evaluation.damage),
                Mode::DamageFirst => (solution.evaluation.damage, solution.evaluation.counted),
            };
            let expected = brute_force(&problem);
            assert!(
                (found.0 - expected.0).abs() < 0.01 && (found.1 - expected.1).abs() < 0.01,
                "round {round} {mode:?}: found {found:?}, expected {expected:?}"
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
        // Every item is best in a different mix, so nothing can be dropped up front.
        let a = (n * 37 % 41) as f32;
        let values = [
            ("defensiveFire", a),
            ("defensiveCold", 41.0 - a),
            ("offensiveFireModifier", (n * 53 % 47) as f32),
        ];
        items.push(spare(make(&format!("item {n}"), kind, &values), n));
    }
    let pool = Pool { items, unknown: 0 };
    let mut resist = resist_goal(&[Resistance::Fire, Resistance::Cold]);
    resist.overcap = 500.0;
    let damage = fire_goal();
    let solution = Problem {
        pool: &pool,
        resist: &resist,
        damage: &damage,
        mode: Mode::ResistFirst,
        time_limit: Duration::ZERO,
    }
    .solve();
    assert!(!solution.proven_optimal);
    assert!(!solution.slots.is_empty());
}
