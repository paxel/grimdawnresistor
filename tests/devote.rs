use grimdawnresistor::devote::{Sky, Taken};
use grimdawnresistor::devotion::{Affinity, Constellation, Star, Trigger};
use grimdawnresistor::item::Stats;
use grimdawnresistor::rate::Weighting;
use grimdawnresistor::wizard::Questions;

/// A constellation whose stars hang in a row and give `worth` percent of
/// physical damage each.
fn constellation(name: &str, stars: usize, worth: f32, requires: Affinity, gives: Affinity) -> Constellation {
    Constellation {
        record: format!(
            "records/ui/skills/devotion/constellations/{}.dbr",
            name.to_lowercase()
        ),
        name: name.to_string(),
        requires,
        gives,
        stars: (0..stars)
            .map(|star| {
                let mut stats = Stats::default();
                stats.add("offensivePhysicalModifier", worth);
                Star {
                    record: format!("records/skills/devotion/{}_{star}.dbr", name.to_lowercase()),
                    stats,
                    power: None,
                    link: star.checked_sub(1),
                }
            })
            .collect(),
    }
}

/// A small sky: two crossroads, a cheap constellation that is worth
/// nothing, and two that are worth much and ask for affinity.
fn sky() -> Vec<Constellation> {
    vec![
        constellation("Crossroads Order", 1, 0.0, [0; 5], [0, 0, 0, 1, 0]),
        constellation("Crossroads Chaos", 1, 0.0, [0; 5], [0, 1, 0, 0, 0]),
        constellation("Lantern", 3, 0.0, [0, 0, 0, 1, 0], [0, 0, 0, 3, 0]),
        constellation("Anvil", 4, 20.0, [0, 0, 0, 3, 0], [0, 0, 0, 4, 0]),
        constellation("Titan", 5, 50.0, [0, 0, 0, 4, 0], [0, 0, 0, 0, 0]),
        constellation("Demon", 5, 90.0, [0, 20, 0, 0, 0], [0, 0, 0, 0, 0]),
    ]
}

fn weights() -> Weighting {
    Weighting::of(&Questions::default().answers().unwrap())
}

fn names(sky: &Sky, taken: &Taken) -> Vec<String> {
    let mut names = Vec::new();
    for (c, stars) in taken.iter().enumerate() {
        let count = stars.iter().filter(|star| **star).count();
        if count > 0 {
            names.push(format!("{} {count}", sky.constellations[c].name));
        }
    }
    names
}

#[test]
fn the_rules_of_the_game_decide_which_stars_go_together() {
    let all = sky();
    let sky = Sky::new(&all, &weights(), 9);
    let mut taken = sky.empty();
    assert!(sky.valid(&taken));
    // A constellation needs its affinity from the first star on.
    taken[2][0] = true;
    assert!(!sky.valid(&taken));
    taken[0][0] = true;
    assert!(sky.valid(&taken));
    // A star hangs on the one before it.
    taken[2][2] = true;
    assert!(!sky.valid(&taken));
    taken[2][1] = true;
    assert!(sky.valid(&taken));
    // Complete, the constellation gives affinity and holds itself.
    assert_eq!(sky.affinity(&taken), [0, 0, 0, 4, 0]);
    taken[0][0] = false;
    assert!(sky.valid(&taken));
    // An incomplete one gives nothing.
    taken[2][2] = false;
    assert_eq!(sky.affinity(&taken), [0; 5]);
    assert!(!sky.valid(&taken));
    // No more stars than there are points.
    let few = Sky::new(&all, &weights(), 2);
    let mut taken = few.empty();
    taken[0][0] = true;
    taken[2].fill(true);
    assert!(!few.valid(&taken));
}

#[test]
fn the_target_takes_what_is_worth_most_with_what_holds_it() {
    let all = sky();
    let sky = Sky::new(&all, &weights(), 9);
    let wanted = sky.target();
    assert!(sky.valid(&wanted));
    // Anvil and Titan hold each other; the Lantern is not needed at the
    // end, and the Demon's affinity is out of reach.
    assert_eq!(names(&sky, &wanted), ["Anvil 4", "Titan 5"]);
    // With eight points the Titan gets the four that are left.
    let few = Sky::new(&all, &weights(), 8);
    let wanted = few.target();
    assert!(few.valid(&wanted));
    assert_eq!(names(&few, &wanted), ["Anvil 4", "Titan 4"]);
    // Five points hold the Anvil, but do not get there: the helpers on
    // the way take four of them.
    let fewer = Sky::new(&all, &weights(), 5);
    assert!(names(&fewer, &fewer.target()).is_empty());
}

#[test]
fn the_plan_takes_helpers_and_takes_them_out_when_they_are_no_longer_needed() {
    let all = sky();
    let sky = Sky::new(&all, &weights(), 9);
    let wanted = sky.target();
    let steps = sky.plan(&sky.empty(), &wanted, 0);
    // One step for every point, and a second one for the turning point.
    let points: Vec<u32> = steps.iter().map(|step| step.point).collect();
    assert_eq!(points, [1, 2, 3, 4, 5, 6, 7, 8, 8, 9]);
    let mut now = sky.empty();
    let mut turning = Vec::new();
    for step in &steps {
        for star in &step.take_out {
            assert!(now[star.constellation][star.star]);
            now[star.constellation][star.star] = false;
        }
        for star in &step.put_in {
            assert!(!now[star.constellation][star.star]);
            now[star.constellation][star.star] = true;
        }
        // Every step is one the game allows, and uses every point.
        assert!(sky.valid(&now), "point {}", step.point);
        assert_eq!(Sky::held(&now), step.point);
        if !step.take_out.is_empty() {
            let out: Vec<String> = step.take_out.iter().map(|star| sky.name(*star)).collect();
            turning.push((step.point, out));
        }
    }
    assert_eq!(now, wanted);
    // The crossroads opens the Lantern, the Lantern the Anvil. With the
    // Anvil complete both are taken out again, in one step, and their
    // points go into the Titan.
    assert_eq!(sky.name(steps[0].put_in[0]), "Crossroads Order 1");
    assert_eq!(sky.name(steps[1].put_in[0]), "Lantern 1");
    assert_eq!(
        turning,
        [(
            8,
            vec![
                "Crossroads Order 1".to_string(),
                "Lantern 3".to_string(),
                "Lantern 2".to_string(),
                "Lantern 1".to_string()
            ]
        )]
    );
}

#[test]
fn a_character_with_stars_gets_the_steps_from_where_it_stands() {
    let all = sky();
    let sky = Sky::new(&all, &weights(), 9);
    let wanted = sky.target();
    // It has the crossroads of chaos, which the build does not end with,
    // and one point it has not spent.
    let mut start = sky.empty();
    start[1][0] = true;
    let steps = sky.plan(&start, &wanted, 2);
    // The first step is for now: the star comes out, both points go in.
    assert_eq!(steps[0].point, 2);
    assert_eq!(steps[0].take_out.len(), 1);
    assert_eq!(sky.name(steps[0].take_out[0]), "Crossroads Chaos 1");
    assert_eq!(steps[0].put_in.len(), 2);
    assert_eq!(steps.last().map(|step| step.point), Some(9));
    // A character that stands at the target has nothing to do.
    assert!(sky.plan(&wanted, &wanted, 9).is_empty());
}

#[test]
fn the_trigger_of_a_power_is_read_from_its_controller() {
    let of = |name: &str| Trigger::of(&format!("records/controllers/itemskills/cast_{name}.dbr"));
    assert_eq!(of("@enemyonattack_20%"), Trigger::Attack);
    assert_eq!(of("@enemyonattackcrit_100%"), Trigger::Crit);
    assert_eq!(of("@selfonhitcritical_50%"), Trigger::Crit);
    assert_eq!(of("@enemyonkill_25%"), Trigger::Kill);
    assert_eq!(of("@selfonblock_50%"), Trigger::Block);
    assert_eq!(of("@selfonanyhit_15%"), Trigger::Hit);
    assert_eq!(of("@enemyonmeleehit_15%"), Trigger::Hit);
    assert_eq!(of("@selfat25%health"), Trigger::LowHealth);
    assert_eq!(of("@selfonlowhealth"), Trigger::LowHealth);
}

#[test]
fn the_plan_ends_at_the_wanted_stars_wherever_the_character_stands() {
    let all = sky();
    let sky = Sky::new(&all, &weights(), 9);
    let wanted = sky.target();
    // Every way of holding stars the rules allow: each constellation
    // filled from its first star up to some star.
    let mut starts = vec![sky.empty()];
    for (c, constellation) in all.iter().enumerate() {
        let mut more = Vec::new();
        for start in &starts {
            for count in 1..=constellation.stars.len() {
                let mut next = start.clone();
                next[c][..count].fill(true);
                more.push(next);
            }
        }
        starts.extend(more);
    }
    let mut checked = 0;
    for start in starts.iter().filter(|start| sky.valid(start)) {
        let mut now = start.clone();
        for step in sky.plan(start, &wanted, Sky::held(start)) {
            // The game takes one star at a time: the stars must hold
            // after each constellation that goes, and after each star
            // that comes.
            for (n, star) in step.take_out.iter().enumerate() {
                assert!(now[star.constellation][star.star]);
                now[star.constellation][star.star] = false;
                let more = step
                    .take_out
                    .get(n + 1)
                    .is_some_and(|next| next.constellation == star.constellation);
                assert!(more || sky.valid(&now), "out, from {:?}", names(&sky, start));
            }
            for star in &step.put_in {
                assert!(!now[star.constellation][star.star]);
                now[star.constellation][star.star] = true;
                assert!(sky.valid(&now), "in, from {:?}", names(&sky, start));
            }
            assert!(Sky::held(&now) <= step.point, "{:?}", names(&sky, start));
        }
        assert_eq!(now, wanted, "from {:?}", names(&sky, start));
        checked += 1;
    }
    assert!(checked > 50, "{checked}");
}
