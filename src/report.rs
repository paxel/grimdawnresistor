//! One run of the tool: read everything, search, and say what to move.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::character::Character;
use crate::damage::DamageGoal;
use crate::game::GameData;
use crate::item::{ATTRIBUTE_NAMES, Points, Slot};
use crate::optimize::{Evaluation, Hands, Mode, Problem, Solution, WeaponSetup, Wearer};
use crate::paths::GamePaths;
use crate::pool::Pool;
use crate::recipes::Recipes;
use crate::resist::ResistGoal;
use crate::skills::SkillGoal;
use crate::stash::{Materials, SharedStash};
use crate::tough::Toughness;
use crate::{Error, Result};

/// The time the search may take when nothing else is asked for.
pub const DEFAULT_TIME_LIMIT: Duration = Duration::from_secs(30);

/// What one run is asked to do.
#[derive(Debug, Clone)]
pub struct Options {
    /// Name of the character to equip.
    pub character: String,
    pub mode: Mode,
    pub resist: ResistGoal,
    pub damage: DamageGoal,
    /// The weights of the toughness sum, for the tank mode.
    pub toughness: Toughness,
    /// The weapon setup; `None` keeps the one the character holds.
    pub weapons: Option<WeaponSetup>,
    /// Slots that stay as they are.
    pub locked: Vec<Slot>,
    /// Whether a loose component may take the place of an inserted one.
    pub replace_components: bool,
    /// Whether attribute points may be moved to make a set wearable.
    pub respec: bool,
    pub time_limit: Duration,
}

/// The names of the characters in the savegame folder.
pub fn character_names(paths: &GamePaths) -> Result<Vec<String>> {
    paths
        .character_files()
        .iter()
        .map(|file| Character::open(file).map(|c| c.name))
        .collect()
}

/// Reads game and savegames, searches the best set and describes it.
pub fn run(paths: &GamePaths, options: &Options) -> Result<String> {
    let data = GameData::open(paths)?;
    let mut characters = Vec::new();
    for file in paths.character_files() {
        characters.push(Character::open(&file)?);
    }
    let hero = characters
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case(&options.character))
        .ok_or_else(|| {
            let names: Vec<&str> = characters.iter().map(|c| c.name.as_str()).collect();
            Error::Input(format!(
                "no character named {}; found: {}",
                options.character,
                names.join(", ")
            ))
        })?
        .clone();
    // Softcore and hardcore characters cannot hand items to each other.
    characters.retain(|c| c.hardcore == hero.hardcore);
    let stash_file = paths.save_dir.join(SharedStash::file_name(hero.hardcore));
    let shared = if stash_file.exists() {
        SharedStash::open(&stash_file)?
    } else {
        SharedStash::default()
    };
    let mut pool = Pool::build(&data, &characters, &shared, &hero.name)?;
    let materials_file = paths.save_dir.join(Materials::file_name(hero.hardcore));
    if materials_file.exists() {
        pool.add_materials(&data, &Materials::open(&materials_file)?)?;
    }
    let recipes_file = paths.save_dir.join(Recipes::file_name(hero.hardcore));
    if recipes_file.exists() {
        pool.add_recipes(&data, &Recipes::open(&recipes_file)?)?;
    }

    // Without the skills of the character the skills mode has nothing to
    // go by; the damage mode only loses its last goal.
    let skills = match data.skill_goal(&hero)? {
        Some(skills) => skills,
        None if options.mode == Mode::Skills => {
            return Err(Error::Input(format!(
                "the savegame of {} does not tell its skills in a layout this tool knows; the skills mode needs them",
                hero.name
            )));
        }
        None => SkillGoal::default(),
    };
    let problem = Problem {
        pool: &pool,
        resist: &options.resist,
        damage: &options.damage,
        toughness: options.toughness,
        skills: &skills,
        wearer: Wearer {
            level: hero.level,
            attributes: data.attribute_base(&hero)?,
            points: if options.respec {
                let mut points = data.attribute_points(&hero)?;
                // The other weapon set must stay wearable.
                for entry in &pool.items {
                    if entry.location == crate::pool::Location::WeaponSwap {
                        let asked = &entry.item.requirements.attributes;
                        points.floor = [0, 1, 2].map(|n| points.floor[n].max(asked[n]));
                    }
                }
                Some(points)
            } else {
                None
            },
        },
        hands: Hands::of(options.weapons, &pool),
        locked: options.locked.clone(),
        replace_components: options.replace_components,
        mode: options.mode,
        time_limit: options.time_limit,
    };
    let before = problem.evaluate_current();
    let solution = problem.solve();
    Ok(render(
        &hero,
        options,
        &pool,
        &skills,
        problem.wearer.points,
        &before,
        &solution,
    ))
}

/// A table with left-aligned columns, two spaces apart.
fn table(rows: &[Vec<String>]) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|n| {
            rows.iter()
                .filter_map(|r| r.get(n))
                .map(|c| c.chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut out = String::new();
    for row in rows {
        let line: Vec<String> = row
            .iter()
            .enumerate()
            .map(|(n, cell)| format!("{cell:<width$}", width = widths[n]))
            .collect();
        out.push_str(line.join("  ").trim_end());
        out.push('\n');
    }
    out
}

fn number(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

fn render(
    hero: &Character,
    options: &Options,
    pool: &Pool,
    skills: &SkillGoal,
    points: Option<Points>,
    before: &Evaluation,
    solution: &Solution,
) -> String {
    let mut out = String::new();
    let mode = match options.mode {
        Mode::Damage => "resistances first, damage second, skills third",
        Mode::Skills => "resistances first, skills second, damage third",
        Mode::Tank => "resistances first, toughness second, damage third",
    };
    out.push_str(&format!(
        "{}, level {}: {mode}; difficulty {}\n",
        hero.name,
        hero.level,
        options.resist.difficulty.name()
    ));
    out.push_str(&format!(
        "Chosen from {} items and {} loose components.\n",
        pool.items.len(),
        pool.components.iter().map(|c| c.count).sum::<u32>()
    ));
    if pool.unknown > 0 {
        out.push_str(&format!(
            "{} stored items are unknown to the game database (mods?) and were left out.\n",
            pool.unknown
        ));
    }

    let now: BTreeMap<Slot, usize> = Slot::ALL
        .iter()
        .filter_map(|slot| {
            let index = pool
                .items
                .iter()
                .position(|i| i.location == crate::pool::Location::Equipped(*slot))?;
            Some((*slot, index))
        })
        .collect();
    let name = |index: &usize| pool.items[*index].item.name.clone();
    let mut rows = vec![vec![
        "Slot".to_string(),
        "Do".to_string(),
        "Item".to_string(),
        "Where".to_string(),
    ]];
    let mut swaps = 0;
    let mut crafts = 0;
    for slot in Slot::ALL {
        let locked = if options.locked.contains(&slot) {
            " (locked)"
        } else {
            ""
        };
        let (action, item, place) = match (now.get(&slot), solution.slots.get(&slot)) {
            (None, None) => ("-".to_string(), "empty".to_string(), String::new()),
            (Some(old), Some(new)) if old == new => (format!("keep{locked}"), name(new), String::new()),
            (Some(old), None) => ("take off".to_string(), name(old), String::new()),
            (old, Some(new)) => {
                let instead = match old {
                    Some(old) => format!("{} (instead of {})", name(new), name(old)),
                    None => name(new),
                };
                let place = &pool.items[*new].location;
                let action = if matches!(place, crate::pool::Location::Craft { .. }) {
                    crafts += 1;
                    "craft"
                } else {
                    "swap"
                };
                (action.to_string(), instead, place.to_string())
            }
        };
        if action == "swap" || action == "craft" || action == "take off" {
            swaps += 1;
        }
        rows.push(vec![slot.to_string(), action, item, place]);
    }
    out.push('\n');
    out.push_str(&table(&rows));

    if !solution.components.is_empty() {
        out.push_str("\nComponents to insert:\n");
        let rows: Vec<Vec<String>> = solution
            .components
            .iter()
            .map(|(slot, component)| {
                let loose = &pool.components[*component];
                let old = solution
                    .slots
                    .get(slot)
                    .and_then(|index| pool.items[*index].item.component.as_deref());
                vec![
                    format!("  {slot}"),
                    match old {
                        Some(old) => format!("{} (replaces {old})", loose.component.name),
                        None => loose.component.name.clone(),
                    },
                    loose.location.to_string(),
                ]
            })
            .collect();
        out.push_str(&table(&rows));
    }

    if let Some(now) = points {
        out.push('\n');
        match solution.points {
            Some(next) => {
                out.push_str("Attribute points to move, so that the set can be worn:\n");
                let mut rows = vec![vec![
                    "  Attribute".to_string(),
                    "Points now".to_string(),
                    "Points then".to_string(),
                    "Change".to_string(),
                ]];
                for (n, name) in ATTRIBUTE_NAMES.iter().enumerate() {
                    let change = i64::from(next.spent[n]) - i64::from(now.spent[n]);
                    rows.push(vec![
                        format!("  {name}"),
                        now.spent[n].to_string(),
                        next.spent[n].to_string(),
                        format!("{change:+}"),
                    ]);
                }
                rows.push(vec![
                    "  not spent".to_string(),
                    now.unspent.to_string(),
                    next.unspent.to_string(),
                    format!("{:+}", i64::from(next.unspent) - i64::from(now.unspent)),
                ]);
                out.push_str(&table(&rows));
            }
            None => out.push_str("No attribute point has to move for this set.\n"),
        }
    }

    out.push('\n');
    let mut rows = vec![vec![
        "Resistance".to_string(),
        "Before".to_string(),
        "After".to_string(),
        "Cap".to_string(),
    ]];
    for (old, new) in before.resistances.iter().zip(&solution.evaluation.resistances) {
        rows.push(vec![
            new.resistance.name().to_string(),
            number(old.value),
            number(new.value),
            number(new.cap),
        ]);
    }
    out.push_str(&table(&rows));
    let target = if let Some(target) = options.resist.target {
        format!("the target of {}", number(target))
    } else if options.resist.overcap > 0.0 {
        format!("cap plus {}", number(options.resist.overcap))
    } else {
        "cap".to_string()
    };
    out.push_str(&format!(
        "\nResistance points missing to {target}: {} before, {} after\n",
        number(before.missing),
        number(solution.evaluation.missing)
    ));
    if options.mode == Mode::Tank {
        out.push_str(&format!(
            "Toughness score: {} before, {} after\n",
            number(before.toughness),
            number(solution.evaluation.toughness)
        ));
    }
    out.push_str(&format!(
        "Damage score: {} before, {} after\n",
        number(before.damage),
        number(solution.evaluation.damage)
    ));

    if options.mode == Mode::Skills {
        out.push_str(&skill_report(pool, skills, before, solution));
    }

    out.push('\n');
    if swaps == 0 && solution.components.is_empty() && solution.points.is_none() {
        out.push_str("Nothing to change: the character already wears the best set.\n");
    }
    if crafts > 0 {
        out.push_str(
            "Crafted items count with the values of their base item; the affixes the smith adds are random.\n",
        );
    }
    if solution.materials_short {
        out.push_str(
            "Not proven optimal: the materials do not cover every craft of the best set; this is the best set found without one of them.\n",
        );
    } else if solution.proven_optimal {
        out.push_str("No better set exists among these items.\n");
    } else {
        out.push_str(&format!(
            "Not proven optimal: the search hit the time limit of {} seconds; this is the best set found so far.\n",
            options.time_limit.as_secs()
        ));
    }
    out
}

/// The bonus levels to the skills of the character, and the skills that
/// items of the set change without raising them.
fn skill_report(pool: &Pool, skills: &SkillGoal, before: &Evaluation, solution: &Solution) -> String {
    let mut out = String::from("\n");
    let mut rows = vec![vec![
        "Skill".to_string(),
        "Points".to_string(),
        "Before".to_string(),
        "After".to_string(),
        "Counts up to".to_string(),
    ]];
    let levels = before.skill_levels.iter().zip(&solution.evaluation.skill_levels);
    for (skill, (old, new)) in skills.skills.iter().zip(levels) {
        if *old > 0.0 || *new > 0.0 {
            rows.push(vec![
                skill.name.clone(),
                number(skill.weight),
                format!("+{}", number(*old)),
                format!("+{}", number(*new)),
                format!("+{}", number(skill.room)),
            ]);
        }
    }
    if rows.len() > 1 {
        out.push_str(&table(&rows));
    } else {
        out.push_str("No item raises a skill the character has points in.\n");
    }
    out.push_str(&format!(
        "\nSkill score (bonus levels times points in the skill): {} before, {} after\n",
        number(before.skills),
        number(solution.evaluation.skills)
    ));
    let mut rows = Vec::new();
    for index in solution.slots.values() {
        let item = &pool.items[*index].item;
        for skill in &item.modifies {
            if let Some(name) = skills.names.get(skill) {
                let row = vec![format!("  {name}"), item.name.clone()];
                if !rows.contains(&row) {
                    rows.push(row);
                }
            }
        }
    }
    if !rows.is_empty() {
        out.push_str("\nSkills that items of this set change (not rated):\n");
        out.push_str(&table(&rows));
    }
    out
}
