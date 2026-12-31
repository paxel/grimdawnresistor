//! One run of the tool: read everything, search, and say what to move.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::string_slice,
    reason = "choices are indices of the pool they were made from, and lines are cut where a word was found"
)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::character::Character;
use crate::damage::{DamageGoal, DamageType};
use crate::game::GameData;
use crate::item::{ATTRIBUTE_NAMES, Points, Rarity, Slot};
use crate::optimize::{
    Evaluation, Hands, Mode, Problem, Score, SecondSet, Solution, WeaponSetup, Wearer, better,
};
use crate::paths::GamePaths;
use crate::pool::{Mules, Pool};
use crate::recipes::Recipes;
use crate::resist::{Prefer, ResistGoal};
use crate::save::ItemKey;
use crate::skills::SkillGoal;
use crate::stash::{Materials, SharedStash};
use crate::tough::Toughness;
use crate::{Error, Result};

/// The time the search may take when nothing else is asked for.
pub const DEFAULT_TIME_LIMIT: Duration = Duration::from_secs(30);

/// The threads a search uses when none are named: half the cores, so that
/// the game next to it keeps the other half.
pub fn default_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get());
    (cores / 2).max(1)
}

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
    /// The share of the attribute points the build plan gives to physique,
    /// cunning and spirit, for a character with a plan: a move of points
    /// is then shown as a deviation from it.
    pub plan: Option<[f32; 3]>,
    /// The other characters whose worn items may be taken.
    pub mules: Mules,
    /// Items that must not be chosen. An item in a locked slot stays.
    pub excluded: Vec<ItemKey>,
    /// The mode by which the hands of the second weapon set are chosen;
    /// `None` leaves that set alone.
    pub second_set: Option<Mode>,
    /// The weapon setup of the second set; `None` keeps the one it holds.
    pub second_weapons: Option<WeaponSetup>,
    /// The form the build fights in; `None`: with its weapons.
    pub stance: Option<String>,
    /// The attack the build holds down; `None`: the attack the
    /// character has the most points in.
    pub main_attack: Option<String>,
    pub time_limit: Duration,
    /// How many threads search.
    pub threads: usize,
}

/// The names of the characters in the savegame folder.
pub fn character_names(paths: &GamePaths) -> Result<Vec<String>> {
    paths
        .character_files()
        .iter()
        .map(|file| Character::open(file).map(|c| c.name))
        .collect()
}

/// One row of a proposal: what to do in a slot.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub slot: Slot,
    /// `keep`, `swap`, `craft`, `take off` or `-`.
    pub action: String,
    /// The name of the item, with the one it replaces.
    pub item: String,
    /// Where the item to put on lies; empty when nothing moves.
    pub place: String,
    /// The item the proposal puts into the slot, if any: its name and key.
    pub proposed: Option<(String, ItemKey)>,
    /// The item `item` names first, with its rarity; `None` in an empty slot.
    pub named: Option<(String, Rarity)>,
    /// The item that makes way for it.
    pub replaced: Option<(String, Rarity)>,
    /// True when the player has something to do in this slot: move an
    /// item, or put a component into the one that stays.
    pub task: bool,
}

/// How a piece of a row is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Plain,
    /// Nothing to do here: shown faintly.
    Dim,
    /// A word that marks something for the player to do: yellow on black.
    Task,
    /// The name of an item, in the colour the game gives its rarity.
    Name(Rarity),
}

impl Row {
    /// The text of `item` in pieces, the names apart from the words around them.
    pub fn item_pieces(&self) -> Vec<(String, Paint)> {
        if !self.task {
            return vec![(self.item.clone(), Paint::Dim)];
        }
        let Some((name, rarity)) = &self.named else {
            return vec![(self.item.clone(), Paint::Plain)];
        };
        let mut pieces = vec![(name.clone(), Paint::Name(*rarity))];
        if let Some((old, rarity)) = &self.replaced {
            pieces.push((" (instead of ".to_string(), Paint::Plain));
            pieces.push((old.clone(), Paint::Name(*rarity)));
            pieces.push((")".to_string(), Paint::Plain));
        }
        pieces
    }
}

impl Row {
    /// How the action word and the marks of the row are shown.
    pub fn action_paint(&self) -> Paint {
        if self.task { Paint::Task } else { Paint::Dim }
    }

    /// How slot and place of the row are shown.
    pub fn rest_paint(&self) -> Paint {
        if self.task { Paint::Plain } else { Paint::Dim }
    }
}

impl Paint {
    /// The escape sequence that switches a terminal to this paint; empty
    /// for plain text.
    fn ansi(self) -> &'static str {
        match self {
            Paint::Dim => "\x1b[2m",
            Paint::Task => "\x1b[1;33;40m",
            Paint::Plain | Paint::Name(Rarity::Common) => "",
            Paint::Name(Rarity::Magical) => "\x1b[33m",
            Paint::Name(Rarity::Rare) => "\x1b[32m",
            Paint::Name(Rarity::Epic) => "\x1b[94m",
            Paint::Name(Rarity::Legendary) => "\x1b[35m",
        }
    }
}

/// Text in the colours of `pieces`, for a terminal.
fn painted(pieces: &[(String, Paint)]) -> String {
    let mut out = String::new();
    for (text, paint) in pieces {
        match paint.ansi() {
            "" => out.push_str(text),
            on => {
                out.push_str(on);
                out.push_str(text);
                out.push_str("\x1b[0m");
            }
        }
    }
    out
}

/// The slot rows of a set with the text that belongs to them.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The lines above the rows.
    pub header: String,
    pub rows: Vec<Row>,
    /// Everything below the rows: components, resistances, scores.
    pub details: String,
    /// How many things the part asks to change: items to move, components
    /// to insert, and one for attribute points to move.
    pub changes: usize,
    /// The component each slot gets, by name.
    pub components: Vec<(Slot, String)>,
    /// The lines of `details` that ask the player to do something, by
    /// their number.
    pub tasks: Vec<usize>,
}

/// What a part puts where, without the places the things lie at: two
/// proposals with the same outfit ask for the same result.
type Outfit = Vec<(Slot, String, Option<ItemKey>)>;

impl Part {
    fn outfit(&self) -> Outfit {
        let rows = self.rows.iter().map(|row| {
            (
                row.slot,
                row.action.clone(),
                row.proposed.as_ref().map(|(_, key)| key.clone()),
            )
        });
        let components = self
            .components
            .iter()
            .map(|(slot, name)| (*slot, name.clone(), None));
        rows.chain(components).collect()
    }
}

/// The components `solution` puts into the items in `slots`.
fn component_names(pool: &Pool, solution: &Solution, slots: &[Slot]) -> Vec<(Slot, String)> {
    solution
        .components
        .iter()
        .filter(|(slot, _)| slots.contains(slot))
        .map(|(slot, component)| (*slot, pool.components[*component].component.name.clone()))
        .collect()
}

/// What a run proposes.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub main: Part,
    /// The hands of the second weapon set, when asked for.
    pub second: Option<Part>,
    /// False when a search ended before its result was proven.
    pub proven: bool,
    /// True when the search was stopped from outside.
    pub stopped: bool,
    /// The scores of the main set by goal, then those of the second set.
    pub scores: Vec<Score>,
}

impl Part {
    /// The rows as a table of text, under the titles of the columns.
    fn rows_table(&self) -> String {
        let mut rows = vec![vec![
            "Slot".to_string(),
            "Do".to_string(),
            "Item".to_string(),
            "Where".to_string(),
        ]];
        for row in &self.rows {
            rows.push(vec![
                row.slot.to_string(),
                row.action.clone(),
                row.item.clone(),
                row.place.clone(),
            ]);
        }
        table(&rows)
    }

    fn text(&self) -> String {
        format!("{}\n{}{}", self.header, self.rows_table(), self.details)
    }

    /// The lines below the rows in pieces, without the empty lines around
    /// them: a line that asks for something has its first word marked.
    pub fn detail_pieces(&self) -> Vec<Vec<(String, Paint)>> {
        let mut lines: Vec<Vec<(String, Paint)>> = self
            .details
            .lines()
            .enumerate()
            .map(|(number, line)| {
                if !self.tasks.contains(&number) {
                    return vec![(line.to_string(), Paint::Plain)];
                }
                let text = line.trim_start();
                let indent = line.len() - text.len();
                let word = text.find(' ').unwrap_or(text.len());
                vec![
                    (line[..indent].to_string(), Paint::Plain),
                    (text[..word].to_string(), Paint::Task),
                    (text[word..].to_string(), Paint::Plain),
                ]
            })
            .collect();
        let empty = |line: &Vec<(String, Paint)>| line.iter().all(|(text, _)| text.is_empty());
        while lines.last().is_some_and(empty) {
            lines.pop();
        }
        let filled = lines.iter().position(|line| !empty(line)).unwrap_or(0);
        lines.split_off(filled)
    }

    /// The text in colour, for a terminal: the names of the items by their
    /// rarity, what is to do marked, the rest of the rows faint.
    fn painted(&self) -> String {
        let mut out = format!("{}\n", self.header);
        for (number, line) in self.rows_table().lines().enumerate() {
            match number.checked_sub(1).and_then(|row| self.rows.get(row)) {
                Some(row) if row.task => {
                    let action = format!("  {}", row.action);
                    let marked = format!("  {}", painted(&[(row.action.clone(), Paint::Task)]));
                    let line = line.replacen(&action, &marked, 1);
                    out.push_str(&line.replacen(&row.item, &painted(&row.item_pieces()), 1));
                }
                Some(_) => out.push_str(&painted(&[(line.to_string(), Paint::Dim)])),
                None => out.push_str(line),
            }
            out.push('\n');
        }
        for (number, line) in self.details.split_inclusive('\n').enumerate() {
            if self.tasks.contains(&number) {
                let text = line.trim_start();
                let word = text.find(' ').unwrap_or(text.trim_end().len());
                out.push_str(&line[..line.len() - text.len()]);
                out.push_str(&painted(&[(text[..word].to_string(), Paint::Task)]));
                out.push_str(&text[word..]);
            } else {
                out.push_str(line);
            }
        }
        out
    }
}

impl Proposal {
    /// How many things the proposal asks to change; 0 when the character
    /// already wears the best set.
    pub fn changes(&self) -> usize {
        self.main.changes + self.second.as_ref().map_or(0, |second| second.changes)
    }

    /// True when `other` asks for the same items and components in the
    /// same slots, wherever they lie and whatever else was found.
    pub fn same_outfit(&self, other: &Proposal) -> bool {
        let second = |proposal: &Proposal| proposal.second.as_ref().map(Part::outfit);
        self.main.outfit() == other.main.outfit() && second(self) == second(other)
    }

    /// True when the sets are better than sets with the scores `other`:
    /// the main set first, then the second one.
    pub fn better_than(&self, other: &[Score]) -> bool {
        for (mine, theirs) in self.scores.iter().zip(other) {
            if better(*mine, *theirs) {
                return true;
            }
            if better(*theirs, *mine) {
                return false;
            }
        }
        false
    }

    /// The report as the command line prints it.
    pub fn text(&self) -> String {
        let mut text = self.main.text();
        if let Some(second) = &self.second {
            text.push_str(&second.text());
        }
        text
    }

    /// Only what the player has to do, a line each: the rows that move an
    /// item, then the lines below them that ask for something.
    pub fn tasks(&self) -> String {
        let mut text = String::new();
        let parts = [("", Some(&self.main)), ("Weapon set 2:\n", self.second.as_ref())];
        for (title, part) in parts {
            let Some(part) = part else {
                continue;
            };
            let mut lines: Vec<String> = part
                .rows
                .iter()
                .filter(|row| row.task)
                .map(|row| {
                    let place = match row.place.is_empty() {
                        true => String::new(),
                        false => format!(" ({})", row.place),
                    };
                    format!("{}: {} {}{place}", row.slot, row.action, row.item)
                })
                .collect();
            lines.extend(
                part.details
                    .lines()
                    .enumerate()
                    .filter(|(number, _)| part.tasks.contains(number))
                    .map(|(_, line)| line.trim().to_string()),
            );
            if !lines.is_empty() {
                text.push_str(title);
                text.push_str(&lines.join("\n"));
                text.push('\n');
            }
        }
        text
    }

    /// The report with colours, as the command line prints it on a terminal.
    pub fn painted(&self) -> String {
        let mut text = self.main.painted();
        if let Some(second) = &self.second {
            text.push_str(&second.painted());
        }
        text
    }
}

/// Reads game and savegames, searches the best set and describes it.
pub fn run(paths: &GamePaths, options: &Options) -> Result<String> {
    propose(paths, options, None).map(|proposal| proposal.text())
}

/// Like [`run`], with colours for a terminal.
pub fn run_painted(paths: &GamePaths, options: &Options) -> Result<String> {
    propose(paths, options, None).map(|proposal| proposal.painted())
}

/// Reads game and savegames and searches the best set. `stop` ends the
/// search early when it is set; the proposal is then the best set so far.
pub fn propose(paths: &GamePaths, options: &Options, stop: Option<&AtomicBool>) -> Result<Proposal> {
    // The game next to the search comes first: this thread and the ones
    // the search starts take what the game leaves.
    crate::idle::step_back();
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
    pool.add_mules(&data, &characters, &hero.name, &options.mules)?;
    let materials_file = paths.save_dir.join(Materials::file_name(hero.hardcore));
    if materials_file.exists() {
        pool.add_materials(&data, &Materials::open(&materials_file)?)?;
    }
    let recipes_file = paths.save_dir.join(Recipes::file_name(hero.hardcore));
    let recipes = if recipes_file.exists() {
        Recipes::open(&recipes_file)?
    } else {
        Recipes::default()
    };
    pool.add_recipes(&data, &recipes)?;

    // What the character deals with the skills it has and the set it
    // wears, measured once: the search does not move it.
    let damage = DamageGoal {
        dealt: match options.damage.types.contains(&DamageType::Pets) {
            true => crate::damage::Dealt::default(),
            false => crate::infer::dealt(
                &crate::guide::Tables::read(&data)?,
                &crate::guide::Standing::of(&hero)?.skills,
                &data.worn(&hero)?,
                options.main_attack.as_deref(),
            ),
        },
        ..options.damage.clone()
    };
    // Without the skills of the character the skills mode has nothing to
    // go by; the damage mode only loses its last goal.
    let skills = match data.skill_goal(&hero)? {
        Some(skills) => skills
            .in_stance(options.stance.as_deref())
            .holding(damage.dealt.attack.as_deref()),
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
        damage: &damage,
        toughness: options.toughness,
        skills: &skills,
        wearer: Wearer {
            level: hero.level,
            attributes: data.attribute_base(&hero)?,
            points: if options.respec {
                let mut points = data.attribute_points(&hero)?;
                // The other weapon set must stay wearable.
                for entry in &pool.items {
                    if matches!(entry.location, crate::pool::Location::WeaponSwap(_)) {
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
        excluded: pool
            .items
            .iter()
            .enumerate()
            .filter(|(_, entry)| options.excluded.contains(&entry.item.saved.key()))
            .map(|(index, _)| index)
            .collect(),
        stop,
        replace_components: options.replace_components,
        mode: options.mode,
        time_limit: options.time_limit,
        threads: options.threads.max(1),
    };
    // With the capped resistances first, no resistance falls below what is
    // worn now, and the points above that come after the other goals.
    let resist = ResistGoal {
        keep: match options.resist.prefer {
            Prefer::Capped => problem.worn_values(),
            Prefer::Balanced => BTreeMap::new(),
        },
        floor: problem.worn_floor(),
        ..options.resist.clone()
    };
    let problem = Problem {
        resist: &resist,
        ..problem
    };
    let before = problem.evaluate_current();
    // The time limit holds for the whole run: with a second weapon set,
    // the main set has three quarters of it and the second set the rest.
    let started = Instant::now();
    let solution = match options.second_set {
        Some(_) => Problem {
            time_limit: options.time_limit - options.time_limit / 4,
            ..problem.clone()
        }
        .solve(),
        None => problem.solve(),
    };
    let second = options.second_set.map(|mode| {
        Problem {
            time_limit: options.time_limit.saturating_sub(started.elapsed()),
            ..problem.clone()
        }
        .second_set(&solution, mode, options.second_weapons)
    });
    let stopped = stop.is_some_and(|stop| stop.load(Ordering::Relaxed));
    let main = render(
        &hero,
        options,
        stopped,
        &pool,
        &skills,
        problem.wearer.points,
        &before,
        &solution,
    );
    let proven = solution.proven_optimal && second.as_ref().is_none_or(|s| s.solution.proven_optimal);
    let mut scores = vec![problem.ordered(&solution.evaluation)];
    if let (Some(second), Some(mode)) = (&second, options.second_set) {
        let by_mode = Problem {
            mode,
            ..problem.clone()
        };
        scores.push(by_mode.ordered(&second.solution.evaluation));
    }
    // What is kept moves with what is worn, so it says nothing about a
    // proposal against an earlier one.
    if resist.keeps() {
        for score in &mut scores {
            score[1] = 0.0;
            // So does the floor of the second goal.
            if resist.floored().is_some() {
                score[2] = 0.0;
            }
        }
    }
    let second = match (&second, options.second_set) {
        (Some(second), Some(mode)) => Some(second_report(options, mode, stopped, &pool, second)),
        _ => None,
    };
    Ok(Proposal {
        main,
        second,
        proven,
        stopped,
        scores,
    })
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

#[expect(
    clippy::too_many_arguments,
    reason = "one call, which hands over what the search was made of"
)]
fn render(
    hero: &Character,
    options: &Options,
    stopped: bool,
    pool: &Pool,
    skills: &SkillGoal,
    points: Option<Points>,
    before: &Evaluation,
    solution: &Solution,
) -> Part {
    let mut out = String::new();
    let mode = mode_text(options.mode);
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
    let (set_rows, swaps, crafts) = slot_rows(pool, &now, solution, &Slot::ALL, &options.locked);
    let header = std::mem::take(&mut out);
    out.push_str(&component_rows(pool, solution, &Slot::ALL));
    // The rows of the components follow an empty line and their title.
    let mut tasks: Vec<usize> = (0..solution.components.len()).map(|row| row + 2).collect();

    if let Some(now) = points {
        out.push('\n');
        match solution.points {
            Some(next) => {
                // The attributes follow this line and the titles of the columns.
                let first = out.matches('\n').count() + 2;
                tasks.extend(
                    (0..3)
                        .filter(|n| next.spent[*n] != now.spent[*n])
                        .map(|n| first + n),
                );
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
                if let Some(shares) = options.plan {
                    let all = next.spent.iter().sum::<u32>() + next.unspent;
                    let plan = crate::plan::attribute_split(shares, all);
                    let list = |points: [u32; 3]| {
                        format!(
                            "{} physique, {} cunning, {} spirit",
                            points[0], points[1], points[2]
                        )
                    };
                    if plan == next.spent {
                        out.push_str("This is what the build plan says for these points.\n");
                    } else {
                        out.push_str("This deviates from the build plan:\n");
                        out.push_str(&format!("  the plan says  {}\n", list(plan)));
                        out.push_str(&format!("  the set needs  {}\n", list(next.spent)));
                    }
                }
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
    let target = limit_text(options);
    out.push_str(&format!(
        "\nResistances at {}: {} before, {} after\n",
        number(options.resist.capped_at()),
        before.capped,
        solution.evaluation.capped
    ));
    out.push_str(&format!(
        "Resistance points missing to {target}: {} before, {} after\n",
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
    } else if stopped {
        out.push_str("Not proven optimal: the search was stopped; this is the best set found so far.\n");
    } else {
        out.push_str(&format!(
            "Not proven optimal: the search hit the time limit of {} seconds; this is the best set found so far.\n",
            options.time_limit.as_secs()
        ));
    }
    Part {
        header,
        rows: set_rows,
        details: out,
        changes: swaps + solution.components.len() + usize::from(solution.points.is_some()),
        components: component_names(pool, solution, &Slot::ALL),
        tasks,
    }
}

/// What the resistances count up to, in words.
fn limit_text(options: &Options) -> String {
    if let Some(target) = options.resist.target {
        format!("the target of {}", number(target))
    } else if options.resist.overcap > 0.0 {
        format!("cap plus {}", number(options.resist.overcap))
    } else {
        "cap".to_string()
    }
}

fn mode_text(mode: Mode) -> &'static str {
    match mode {
        Mode::Damage => "resistances first, damage second, skills third",
        Mode::Skills => "resistances first, skills second, damage third",
        Mode::Tank => "resistances first, toughness second, damage third",
    }
}

/// The rows that say what to do in each of `slots`, with the number of
/// items to move and of items to craft among them.
fn slot_rows(
    pool: &Pool,
    now: &BTreeMap<Slot, usize>,
    solution: &Solution,
    slots: &[Slot],
    locked: &[Slot],
) -> (Vec<Row>, usize, usize) {
    let name = |index: &usize| pool.items[*index].item.name.clone();
    let named = |index: &usize| {
        let item = &pool.items[*index].item;
        (item.name.clone(), item.rarity)
    };
    let mut rows = Vec::new();
    let mut swaps = 0;
    let mut crafts = 0;
    for slot in slots {
        let locked = if locked.contains(slot) { " (locked)" } else { "" };
        let (action, item, place) = match (now.get(slot), solution.slots.get(slot)) {
            (None, None) => ("-".to_string(), "empty".to_string(), String::new()),
            (Some(old), Some(new)) if old == new => {
                // The item stays; a component that goes into it is the work.
                let action = if solution.components.contains_key(slot) {
                    "socket"
                } else {
                    "keep"
                };
                (format!("{action}{locked}"), name(new), String::new())
            }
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
        let moves = action == "swap" || action == "craft" || action == "take off";
        if moves {
            swaps += 1;
        }
        let (shown, replaced) = match (now.get(slot), solution.slots.get(slot)) {
            (old, Some(new)) => (Some(named(new)), old.filter(|old| *old != new).map(named)),
            (Some(old), None) => (Some(named(old)), None),
            (None, None) => (None, None),
        };
        rows.push(Row {
            slot: *slot,
            action,
            item,
            place,
            named: shown,
            replaced,
            task: moves || solution.components.contains_key(slot),
            proposed: solution.slots.get(slot).map(|index| {
                let item = &pool.items[*index].item;
                (item.name.clone(), item.saved.key())
            }),
        });
    }
    (rows, swaps, crafts)
}

/// The list of components to insert into the items in `slots`, empty when
/// there is none.
fn component_rows(pool: &Pool, solution: &Solution, slots: &[Slot]) -> String {
    let rows: Vec<Vec<String>> = solution
        .components
        .iter()
        .filter(|(slot, _)| slots.contains(slot))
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
    if rows.is_empty() {
        String::new()
    } else {
        format!("\nComponents to insert:\n{}", table(&rows))
    }
}

/// What to put into the hands of weapon set 2.
fn second_report(options: &Options, mode: Mode, stopped: bool, pool: &Pool, second: &SecondSet) -> Part {
    let target = limit_text(options);
    const HANDS: [Slot; 2] = [Slot::MainHand, Slot::OffHand];
    let now: BTreeMap<Slot, usize> = pool
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| match entry.location {
            crate::pool::Location::WeaponSwap(slot) => Some((slot, index)),
            _ => None,
        })
        .collect();
    let solution = &second.solution;
    let (rows, swaps, _) = slot_rows(pool, &now, solution, &HANDS, &[]);
    let inserted = solution
        .components
        .keys()
        .filter(|slot| HANDS.contains(slot))
        .count();
    let header = format!("\nSecond weapon set: {}\n", mode_text(mode));
    let mut out = component_rows(pool, solution, &HANDS);
    out.push_str(&format!(
        "\nWith the second set in hand, resistance points missing to {target}: {} before, {} after\n",
        number(second.before.missing),
        number(solution.evaluation.missing)
    ));
    let (label, before, after) = match mode {
        Mode::Damage => ("Damage", second.before.damage, solution.evaluation.damage),
        Mode::Skills => ("Skill", second.before.skills, solution.evaluation.skills),
        Mode::Tank => (
            "Toughness",
            second.before.toughness,
            solution.evaluation.toughness,
        ),
    };
    out.push_str(&format!(
        "{label} score: {} before, {} after\n",
        number(before),
        number(after)
    ));
    if !solution.proven_optimal && stopped {
        out.push_str("Not proven optimal: the search for the second set was stopped.\n");
    } else if !solution.proven_optimal {
        out.push_str(&format!(
            "Not proven optimal: the search for the second set hit the time limit of {} seconds.\n",
            options.time_limit.as_secs()
        ));
    }
    Part {
        header,
        rows,
        details: out,
        changes: swaps + inserted,
        components: component_names(pool, solution, &HANDS),
        tasks: (0..inserted).map(|row| row + 2).collect(),
    }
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
