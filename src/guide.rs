//! The whole plan of a build as lines to show: the masteries, where the
//! points end, the skill points level by level with the attribute of each
//! level, the devotion points one by one, the turning points, and the
//! skill each celestial power is bound to.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "every index comes from the build and the sky the plan was made for"
)]

use crate::character::Character;
use crate::devote::{DevotionStep, Sky, StarRef, Taken};
use crate::devotion::{Constellation, Trigger};
use crate::game::GameData;
use crate::paths::GamePaths;
use crate::plan::{Allocation, Build, LevelStep, MAX_LEVEL, Place, Spend, choose, points_by};
use crate::rate::{Job, Weighting};
use crate::tree::{Mastery, SkillKind};
use crate::wizard::{Answers, Questions};
use crate::{Error, Result};

/// What a line of the plan is, for how it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// The heading of a part.
    Title,
    /// Where points end, or what a level or a point brings.
    Step,
    /// A turning point: points come out and go elsewhere.
    Turn,
    /// Something to know about the plan.
    Note,
}

/// A line of the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: LineKind,
    pub text: String,
}

/// The plan of a build, to show; nothing of it is written into a save.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Guide {
    pub lines: Vec<Line>,
    /// The skill points the plan ends with: record and points.
    pub ends: Vec<(String, u32)>,
    /// The attack the plan holds down.
    pub main_attack: Option<String>,
}

impl Guide {
    fn push(&mut self, kind: LineKind, text: impl Into<String>) {
        self.lines.push(Line {
            kind,
            text: text.into(),
        });
    }

    /// The plan with colours for a terminal: headings bold, turning
    /// points like the tasks of the gear search, notes faint.
    pub fn painted(&self) -> String {
        let mut text = String::new();
        for line in &self.lines {
            if line.kind == LineKind::Title && !text.is_empty() {
                text.push('\n');
            }
            let on = match line.kind {
                LineKind::Title => "\x1b[1m",
                LineKind::Turn => "\x1b[1;33;40m",
                LineKind::Note => "\x1b[2m",
                LineKind::Step => "",
            };
            match on {
                "" => text.push_str(&line.text),
                on => text.push_str(&format!("{on}{}\x1b[0m", line.text)),
            }
            text.push('\n');
        }
        text
    }

    /// The plan as plain text, a line each.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for line in &self.lines {
            if line.kind == LineKind::Title && !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&line.text);
            text.push('\n');
        }
        text
    }
}

/// What the game database says about skills and devotions.
#[derive(Debug, Clone, Default)]
pub struct Tables {
    pub masteries: Vec<Mastery>,
    pub constellations: Vec<Constellation>,
    /// The skill points of each level, the entry for level 2 first.
    pub skill_points: Vec<u32>,
    /// The most devotion points a character gets.
    pub devotion_points: u32,
}

impl Tables {
    pub fn read(game: &GameData) -> Result<Self> {
        Ok(Self {
            masteries: game.masteries()?,
            constellations: game.constellations()?,
            skill_points: game.skill_points()?,
            devotion_points: game.devotion_points()?,
        })
    }
}

/// Where a character stands. The default is a new character.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    pub level: u32,
    /// Skill points that are not spent.
    pub skill_points: u32,
    /// Devotion points that are not spent.
    pub devotion_points: u32,
    /// Masteries, skills and stars with points: database record and points.
    pub skills: Vec<(String, u32)>,
    /// The celestial powers that are bound: the record of the skill and
    /// the record of the power.
    pub bound: Vec<(String, String)>,
    /// The gear the plan counts: what the character wears.
    pub gear: crate::gear::Gear,
    /// The gear from a later level on, when an item the player named
    /// can be worn: the level, the gear then, the names that come in.
    pub later: Vec<(u32, crate::gear::Gear, Vec<String>)>,
}

impl Default for Standing {
    fn default() -> Self {
        Self {
            level: 1,
            skill_points: 0,
            devotion_points: 0,
            skills: Vec::new(),
            bound: Vec::new(),
            gear: crate::gear::Gear::default(),
            later: Vec::new(),
        }
    }
}

impl Standing {
    /// Gives the standing its gear: what the character wears, with the
    /// items the answers name in their slots. Named weapons decide the
    /// weapons of the build.
    pub fn wear(
        &mut self,
        game: &GameData,
        character: Option<&Character>,
        answers: &mut Answers,
    ) -> Result<()> {
        let dual = answers.weapons == crate::optimize::WeaponSetup::Dual;
        let outfit = game.outfit(character, &answers.around, dual)?;
        if let Some(weapons) = outfit.weapons() {
            answers.weapons = weapons;
        }
        // A named item counts from the level it can be worn.
        let level = self.level.clamp(1, MAX_LEVEL);
        self.gear = game.gear_at(&outfit, level)?;
        self.later.clear();
        for turn in outfit.turns(level) {
            let names = outfit.arriving(turn).into_iter().map(str::to_string).collect();
            self.later.push((turn, game.gear_at(&outfit, turn)?, names));
        }
        Ok(())
    }

    /// Where the character of a savegame stands.
    pub fn of(character: &Character) -> Result<Self> {
        let Some(skills) = &character.skills else {
            return Err(Error::Input(
                "the savegame keeps its skills in a layout this tool does not know".to_string(),
            ));
        };
        Ok(Self {
            level: character.level,
            skill_points: character.skill_points,
            devotion_points: character.devotion_points,
            skills: skills
                .iter()
                .map(|skill| (crate::arz::normalize(&skill.record), skill.level))
                .collect(),
            bound: skills
                .iter()
                .filter(|skill| !skill.power.is_empty())
                .map(|skill| {
                    (
                        crate::arz::normalize(&skill.record),
                        crate::arz::normalize(&skill.power),
                    )
                })
                .collect(),
            gear: crate::gear::Gear::default(),
            later: Vec::new(),
        })
    }
}

/// How much more the plan from no point must be worth than the plan that
/// keeps the character's points, before spent points are moved.
const MOVE_EDGE: f32 = 1.05;

/// The level a devotion point is expected at. Shrines give the points,
/// not levels; the plan spreads the points that are still to come evenly
/// over the levels that are still to come.
fn level_of(point: u32, have: u32, level: u32, most: u32) -> u32 {
    if point <= have || most <= have {
        return level;
    }
    let levels = MAX_LEVEL.saturating_sub(level);
    (level + ((point - have) * levels).div_ceil(most - have)).min(MAX_LEVEL)
}

/// How much better another skill must carry a power before the power
/// is moved off the skill it is bound to.
const REBIND_EDGE: f32 = 1.25;

/// How well a skill carries a power with this trigger; 0 when it cannot.
/// `job` is what the skill is pressed for; a form counts as the attacks
/// it gives.
fn carries(trigger: Trigger, kind: SkillKind, job: Option<Job>, radius: f32, cooldown: f32) -> f32 {
    let hits = matches!(
        trigger,
        Trigger::Attack | Trigger::Crit | Trigger::Kill | Trigger::Other
    );
    // What reaches around its target hits more than one.
    let reach = 1.0 + radius.min(8.0) / 8.0;
    match (kind, job, hits) {
        // The attack that is held down hits all the time.
        (_, Some(Job::Main), true) => 2.0,
        (_, Some(Job::Second), true) => reach / (1.0 + cooldown),
        // What is cast now and then for its effect hits now and then.
        (SkillKind::Attack, _, true) => 0.5 * reach / (1.0 + cooldown),
        (SkillKind::Pet, _, true) => 0.4,
        (SkillKind::Aura | SkillKind::Buff, _, true) => 0.05,
        // What is always on fires whenever the character is hit.
        (SkillKind::Aura, _, false) => 1.0,
        (SkillKind::Buff, _, false) => 0.5 / (1.0 + cooldown / 10.0),
        (SkillKind::Attack, _, false) => 0.2,
        _ => 0.0,
    }
}

/// What a celestial power is bound to: a skill of the build, or one of
/// the attacks a form gives, by its number among them. The game binds a
/// power to the form and one to each of its attacks.
type Slot = (Place, Option<usize>);

/// The name of the skill or the given attack a power is bound to.
fn slot_name<'a>(build: &'a Build, (place, given): Slot) -> &'a str {
    match (place.skill, given) {
        (Some(skill), Some(given)) => build.masteries[place.mastery].skills[skill]
            .gives
            .get(given)
            .map_or_else(|| build.name(place), |given| given.name.as_str()),
        _ => build.name(place),
    }
}

/// The skill each held power is bound to: the power worth most chooses
/// first, and a skill carries one power only. A power stays on the skill
/// it is bound to in `before` unless another carries it clearly better.
fn bindings(
    build: &Build,
    weights: &Weighting,
    now: &Allocation,
    sky: &Sky,
    taken: &Taken,
    before: &[(StarRef, Option<Slot>)],
) -> Vec<(StarRef, Option<Slot>)> {
    let mut powers: Vec<(StarRef, Trigger)> = Vec::new();
    for (c, stars) in taken.iter().enumerate() {
        for (s, held) in stars.iter().enumerate() {
            if let (true, Some(power)) = (*held, &sky.constellations[c].stars[s].power) {
                powers.push((
                    StarRef {
                        constellation: c,
                        star: s,
                    },
                    power.trigger,
                ));
            }
        }
    }
    powers.sort_by(|a, b| sky.star_worth(b.0).total_cmp(&sky.star_worth(a.0)));
    // How well each skill with a point carries a power with this trigger.
    let fits = |trigger: Trigger| -> Vec<(f32, Slot)> {
        let mut fits = Vec::new();
        for place in build.places() {
            let Some(skill) = place.skill else {
                continue;
            };
            if now.skills[place.mastery][skill] == 0 {
                continue;
            }
            let node = &build.masteries[place.mastery].skills[skill];
            // A form is on all the time for what fires when the character
            // is hit; each attack it gives is pressed and carries a power
            // of its own.
            let kind = match node.gives.is_empty() {
                true => node.kind,
                false => SkillKind::Aura,
            };
            let own = carries(trigger, kind, weights.job(node), node.radius, node.cooldown);
            let given = node.gives.iter().enumerate().map(|(n, given)| {
                let fit = carries(
                    trigger,
                    SkillKind::Attack,
                    weights.job(given),
                    given.radius,
                    given.cooldown,
                );
                (fit, (place, Some(n)))
            });
            fits.extend(
                std::iter::once((own, (place, None)))
                    .chain(given)
                    .filter(|(fit, _)| *fit > 0.0),
            );
        }
        fits
    };
    // First what stays: a power whose skill no other beats clearly.
    let mut used: Vec<Slot> = Vec::new();
    let mut stays: Vec<(StarRef, Slot)> = Vec::new();
    for (star, trigger) in &powers {
        let held = before
            .iter()
            .find(|(old, _)| old == star)
            .and_then(|(_, place)| *place);
        let fits = fits(*trigger);
        let most = fits.iter().map(|(fit, _)| *fit).fold(0.0, f32::max);
        if let Some(place) = held
            && let Some((fit, _)) = fits.iter().find(|(_, at)| *at == place)
            && most <= REBIND_EDGE * fit
            && !used.contains(&place)
        {
            used.push(place);
            stays.push((*star, place));
        }
    }
    let mut bound = Vec::new();
    for (star, trigger) in powers {
        if let Some((_, place)) = stays.iter().find(|(old, _)| *old == star) {
            bound.push((star, Some(*place)));
            continue;
        }
        let mut best: Option<(f32, Slot)> = None;
        for (fit, place) in fits(trigger) {
            if !used.contains(&place) && best.is_none_or(|(most, _)| fit > most) {
                best = Some((fit, place));
            }
        }
        if let Some((_, place)) = best {
            used.push(place);
        }
        bound.push((star, best.map(|(_, place)| place)));
    }
    bound
}

fn power_name<'a>(sky: &Sky<'a>, star: StarRef) -> &'a str {
    sky.constellations[star.constellation].stars[star.star]
        .power
        .as_ref()
        .map_or("", |power| power.name.as_str())
}

fn spends(build: &Build, spend: &[Spend]) -> String {
    let parts: Vec<String> = spend
        .iter()
        .map(|spend| format!("{} +{} ({})", build.name(spend.place), spend.points, spend.total))
        .collect();
    parts.join(", ")
}

fn level_line(build: &Build, step: &LevelStep, binds: &[String]) -> Line {
    let mut text = format!("Level {}: ", step.level);
    if !step.take_out.is_empty() {
        let out: Vec<String> = step
            .take_out
            .iter()
            .map(|out| format!("{} -{} ({})", build.name(out.place), out.points, out.total))
            .collect();
        text.push_str(&format!("respec now: take out {}; put in ", out.join(", ")));
    }
    text.push_str(&spends(build, &step.spend));
    if step.spend.is_empty() {
        text.push_str("nothing");
    }
    if let Some(attribute) = step.attribute {
        text.push_str(&format!("; {} +1", attribute.name()));
    }
    for bind in binds {
        text.push_str(&format!("; {bind}"));
    }
    Line {
        kind: match step.take_out.is_empty() {
            true => LineKind::Step,
            false => LineKind::Turn,
        },
        text,
    }
}

fn stars(sky: &Sky, stars: &[StarRef]) -> String {
    let names: Vec<String> = stars.iter().map(|star| sky.name(*star)).collect();
    names.join(", ")
}

fn devotion_line(sky: &Sky, step: &DevotionStep, level: u32, binds: &[String]) -> Line {
    let mut text = format!("Point {} (around level {level}): ", step.point);
    if !step.take_out.is_empty() {
        text.push_str(&format!(
            "respec now: take out {}; put in ",
            stars(sky, &step.take_out)
        ));
    }
    text.push_str(&stars(sky, &step.put_in));
    if step.put_in.is_empty() {
        text.push_str("nothing");
    }
    for bind in binds {
        text.push_str(&format!("; {bind}"));
    }
    Line {
        kind: match step.take_out.is_empty() {
            true => LineKind::Step,
            false => LineKind::Turn,
        },
        text,
    }
}

fn note(text: String) -> Line {
    Line {
        kind: LineKind::Note,
        text,
    }
}

/// "Its 1 point is" or "Its 4 points are".
fn count(number: u32, before: &str, one: &str, many: &str) -> String {
    match number {
        1 => format!("{before} 1 {one}"),
        number => format!("{before} {number} {many}"),
    }
}

fn held(allocation: &Allocation, place: Place) -> u32 {
    match place.skill {
        Some(skill) => allocation.skills[place.mastery][skill],
        None => allocation.bars[place.mastery],
    }
}

/// The reasons of a level's step, a line each: why a skill loses points,
/// and why a skill gets its first point. `before` is where the points
/// were, `target` where the plan wants them, `ends` where its steps end.
fn skill_reasons(
    build: &Build,
    before: &Allocation,
    target: &Allocation,
    ends: &Allocation,
    step: &LevelStep,
) -> Vec<Line> {
    let mut lines = Vec::new();
    for out in step.take_out.iter().filter(|out| out.place.skill.is_some()) {
        let had = held(before, out.place);
        let name = build.name(out.place);
        let goes = match out.total {
            0 => format!("why {name} goes"),
            left => format!("why {name} goes down to {left}"),
        };
        let odds = build.odds(target, out.place);
        let worth = build.worth_at(out.place, had);
        let cause = match odds.is_empty() {
            true if worth < 0.05 => "nothing it gives is among what the answers ask for".to_string(),
            true => "its points bring more elsewhere".to_string(),
            false => odds.join("; "),
        };
        let parts = build.parts(out.place, had).unwrap_or_default();
        lines.push(note(format!(
            "    {goes}: {cause}. {} worth {worth:.1} ({}), {:.1} a point.",
            count(had, "Its", "point is", "points are"),
            parts.text(),
            worth / had.max(1) as f32
        )));
    }
    if !lines.is_empty() {
        let lost: f32 = step
            .take_out
            .iter()
            .map(|out| {
                build.worth_at(out.place, held(before, out.place)) - build.worth_at(out.place, out.total)
            })
            .sum();
        let gained: f32 = step
            .spend
            .iter()
            .map(|spend| {
                build.worth_at(spend.place, spend.total)
                    - build.worth_at(spend.place, spend.total.saturating_sub(spend.points))
            })
            .sum();
        lines.push(note(format!(
            "    What comes out was worth {lost:.1} where it was; what goes in at this level adds {gained:.1}."
        )));
    }
    for spend in step
        .spend
        .iter()
        .filter(|spend| spend.place.skill.is_some() && held(before, spend.place) == 0)
    {
        let name = build.name(spend.place);
        let end = held(ends, spend.place).max(spend.total);
        let worth = build.worth_at(spend.place, end);
        let parts = build.parts(spend.place, end).unwrap_or_default();
        let kept = build.kept().contains(&spend.place);
        lines.push(note(match parts.most() {
            _ if build.holds(spend.place) => format!(
                "    why {name}: it lets the character dual wield, which the build asks for."
            ),
            _ if kept => format!(
                "    why {name}: you named it under \"Skills to keep\". {} it is worth {worth:.1} ({}), {:.1} a point.",
                count(end, "At", "point", "points"),
                parts.text(),
                worth / end.max(1) as f32
            ),
            Some(most) => format!(
                "    why {name}: for {most}. {} it is worth {worth:.1} ({}), {:.1} a point.",
                count(end, "At", "point", "points"),
                parts.text(),
                worth / end.max(1) as f32
            ),
            None => format!(
                "    why {name}: it is worth nothing by itself; a skill that hangs on it, or one to keep, needs it."
            ),
        }));
    }
    lines
}

fn affinity_text(affinity: &crate::devotion::Affinity) -> String {
    let kinds: Vec<String> = affinity
        .iter()
        .zip(crate::devotion::AFFINITIES)
        .filter(|(points, _)| **points > 0)
        .map(|(points, kind)| format!("{points} {kind}"))
        .collect();
    match kinds.is_empty() {
        true => "no affinity".to_string(),
        false => kinds.join(", "),
    }
}

/// The reasons of a devotion point, a line each: why a constellation
/// loses stars, and why one gets its first star. `before` is what was
/// taken, `own` what the character came with, `wanted` where the plan ends.
fn star_reasons(sky: &Sky, own: &Taken, before: &Taken, wanted: &Taken, step: &DevotionStep) -> Vec<Line> {
    let mut lines = Vec::new();
    let of = |stars: &[StarRef]| {
        let mut list: Vec<usize> = Vec::new();
        for star in stars {
            if !list.contains(&star.constellation) {
                list.push(star.constellation);
            }
        }
        list
    };
    let end_points = Sky::held(wanted).max(1) as f32;
    let end_each = sky.worth(wanted) / end_points;
    for c in of(&step.take_out) {
        let constellation = &sky.constellations[c];
        let out: Vec<usize> = step
            .take_out
            .iter()
            .filter(|star| star.constellation == c)
            .map(|star| star.star)
            .collect();
        let parts = sky.parts(c, out.iter().copied());
        let numbers = format!(
            "{} worth {:.1} ({}), {:.1} a point; the stars the plan ends with bring {end_each:.1} a point.",
            count(out.len() as u32, "Its", "star is", "stars are"),
            parts.total(),
            parts.text(),
            parts.total() / out.len().max(1) as f32
        );
        let name = &constellation.name;
        // Stars the plan ends with go only to come back: the held ones
        // stood in each other's way.
        let back = out.iter().all(|star| wanted[c][*star]);
        lines.push(note(match own[c].contains(&true) {
            true if back => format!(
                "    why {name} goes: the stars held now stand in the way of the ones the plan ends with, so it starts over; {name} comes back later."
            ),
            true => format!("    why {name} goes: the plan does not end with it. {numbers}"),
            false => format!(
                "    why {name} goes: it was taken for its affinity ({}), and the stars that stay hold without it now. {numbers}",
                affinity_text(&constellation.gives)
            ),
        }));
    }
    for c in of(&step.put_in) {
        if before[c].contains(&true) {
            continue;
        }
        let constellation = &sky.constellations[c];
        let name = &constellation.name;
        let stays: Vec<usize> = (0..wanted[c].len()).filter(|s| wanted[c][*s]).collect();
        if stays.is_empty() {
            // A helper: what of the end build waits for the affinity it gives.
            let has = sky.affinity(before);
            let waits: Vec<&str> = (0..sky.constellations.len())
                .filter(|other| wanted[*other].contains(&true) && before[*other] != wanted[*other])
                .filter(|other| {
                    (0..5).any(|kind| {
                        constellation.gives[kind] > 0 && sky.constellations[*other].requires[kind] > has[kind]
                    })
                })
                .map(|other| sky.constellations[other].name.as_str())
                .collect();
            let needs = match waits.is_empty() {
                true => "the constellations the plan ends with".to_string(),
                false => waits.join(", "),
            };
            lines.push(note(format!(
                "    why {name}: a helper. Complete it gives {}, which {needs} need; it comes out again later.",
                affinity_text(&constellation.gives)
            )));
        } else {
            let parts = sky.parts(c, stays.iter().copied());
            // What it gives the others, when that is part of why it is there.
            let gives = match constellation.gives.iter().any(|points| *points > 0) {
                true => format!(" Complete it gives {}.", affinity_text(&constellation.gives)),
                false => String::new(),
            };
            lines.push(note(format!(
                "    why {name}: the plan ends with {} of its stars, worth {:.1} ({}), {:.1} a point.{gives}",
                stays.len(),
                parts.total(),
                parts.text(),
                parts.total() / stays.len() as f32
            )));
        }
    }
    lines
}

/// Reads the game and makes the plan from the answers: for the character
/// of that name, or for a new one. Nothing is written into a save.
pub fn run(paths: &GamePaths, questions: &Questions, character: &str) -> Result<Guide> {
    let mut answers = questions.answers()?;
    let game = GameData::open(paths)?;
    let tables = Tables::read(&game)?;
    let (title, standing) = {
        let name = character;
        {
            let mut characters = Vec::new();
            for file in paths.character_files() {
                characters.push(Character::open(&file)?);
            }
            let Some(hero) = characters.iter().find(|c| c.name.eq_ignore_ascii_case(name)) else {
                let names: Vec<&str> = characters.iter().map(|c| c.name.as_str()).collect();
                return Err(Error::Input(format!(
                    "no character named {name}; found: {}",
                    names.join(", ")
                )));
            };
            let mut standing = Standing::of(hero)?;
            standing.wear(&game, Some(hero), &mut answers)?;
            (
                format!("Build plan for {}, level {}", hero.name, hero.level),
                standing,
            )
        }
    };
    let mut plan = guide(&tables, &answers, &standing)?;
    plan.lines.insert(
        0,
        Line {
            kind: LineKind::Title,
            text: title,
        },
    );
    Ok(plan)
}

/// The names a build can be made around: every epic and legendary item
/// and set of the game, the ones a character of the save folder or the
/// shared stash holds first, marked with [`crate::wizard::OWNED`].
pub fn item_names(paths: &GamePaths) -> Result<Vec<String>> {
    let catalogue = GameData::open(paths)?.catalogue()?;
    let mut held: Vec<String> = Vec::new();
    let mut hold = |item: &crate::save::SavedItem| {
        if !item.base.is_empty() {
            held.push(crate::arz::normalize(&item.base));
        }
    };
    for file in paths.character_files() {
        let Ok(hero) = Character::open(&file) else {
            continue;
        };
        hero.gear.iter().for_each(&mut hold);
        for set in &hero.weapon_sets {
            hold(&set.main_hand);
            hold(&set.off_hand);
        }
        for placed in hero.bags.iter().chain(&hero.stash).flatten() {
            hold(&placed.item);
        }
    }
    for hardcore in [false, true] {
        let file = paths
            .save_dir
            .join(crate::stash::SharedStash::file_name(hardcore));
        if let Ok(stash) = crate::stash::SharedStash::open(&file) {
            for placed in stash.tabs.iter().flatten() {
                hold(&placed.item);
            }
        }
    }
    let owned = |named: &crate::gear::Named| named.records.iter().all(|record| held.contains(record));
    // The answer is a list split at commas: a name is shown without its own.
    let shown = |named: &crate::gear::Named| named.name.replace(',', "");
    let mut names: Vec<String> = catalogue
        .iter()
        .filter(|named| owned(named))
        .map(|named| format!("{}{}", crate::wizard::OWNED, shown(named)))
        .collect();
    names.extend(catalogue.iter().filter(|named| !owned(named)).map(shown));
    Ok(names)
}

/// The names of the skills a plan can keep: the skills of the masteries
/// the character has, or of all masteries for a new character.
pub fn skill_names(paths: &GamePaths, character: Option<&str>) -> Result<Vec<String>> {
    let masteries = GameData::open(paths)?.masteries()?;
    let mut has = Vec::new();
    if let Some(name) = character {
        for file in paths.character_files() {
            let hero = Character::open(&file)?;
            if hero.name.eq_ignore_ascii_case(name) {
                has = Standing::of(&hero)?.skills;
            }
        }
    }
    let own = |mastery: &&Mastery| has.iter().any(|(record, _)| *record == mastery.record);
    let mut names: Vec<String> = Vec::new();
    for mastery in masteries
        .iter()
        .filter(|mastery| !masteries.iter().any(|m| own(&m)) || own(mastery))
    {
        for node in &mastery.skills {
            if !names.contains(&node.name) {
                names.push(node.name.clone());
            }
        }
    }
    Ok(names)
}

/// The names of the forms a build can be in: those of the masteries
/// [`skill_names`] takes the skills of.
pub fn form_names(paths: &GamePaths, character: Option<&str>) -> Result<Vec<String>> {
    let skills = skill_names(paths, character)?;
    let mut names: Vec<String> = Vec::new();
    for mastery in GameData::open(paths)?.masteries()? {
        for node in &mastery.skills {
            if !node.gives.is_empty() && skills.contains(&node.name) && !names.contains(&node.name) {
                names.push(node.name.clone());
            }
        }
    }
    Ok(names)
}

/// The names of the attacks a build can hold down: the attacks of the
/// masteries of `character`, and those their forms give.
pub fn attack_names(paths: &GamePaths, character: Option<&str>) -> Result<Vec<String>> {
    let skills = skill_names(paths, character)?;
    let mut names: Vec<String> = Vec::new();
    for mastery in GameData::open(paths)?.masteries()? {
        for node in mastery.skills.iter().filter(|node| skills.contains(&node.name)) {
            for attack in std::iter::once(node).chain(&node.gives) {
                if attack.kind == crate::tree::SkillKind::Attack && !names.contains(&attack.name) {
                    names.push(attack.name.clone());
                }
            }
        }
    }
    Ok(names)
}

/// Makes the plan of a build from the answers, for a character that
/// stands where `standing` says.
///
/// The plan is made twice: a bonus in percent counts by the share its
/// damage type has in what the build deals, and that is known only once
/// there is a build. The first plan counts the named types alone; the
/// second counts what the first one ends with.
pub fn guide(tables: &Tables, answers: &Answers, standing: &Standing) -> Result<Guide> {
    let first = pass(tables, answers, standing, &crate::damage::Dealt::default())?;
    let last = standing.later.last().map_or(&standing.gear, |(_, gear, _)| gear);
    let dealt = crate::infer::dealt(tables, &first.ends, last, first.main_attack.as_deref());
    match dealt.shares.is_empty() {
        true => Ok(first),
        false => pass(tables, answers, standing, &dealt),
    }
}

/// One plan, with what the build is measured to deal; nothing measured:
/// the named types stand in.
fn pass(
    tables: &Tables,
    answers: &Answers,
    standing: &Standing,
    dealt: &crate::damage::Dealt,
) -> Result<Guide> {
    let weighting = || Weighting::of(answers).measured(dealt);
    // The gear the build ends with decides the masteries and the stars.
    let last = standing.later.last().map_or(&standing.gear, |(_, gear, _)| gear);
    let weights = weighting().with(last);
    let mut guide = Guide::default();

    // The masteries: the ones the character has, then the ones named,
    // then what serves the answers best.
    let has = |record: &str| {
        standing
            .skills
            .iter()
            .find(|(have, _)| have == record)
            .map(|(_, points)| *points)
    };
    let fixed: Vec<&Mastery> = tables
        .masteries
        .iter()
        .filter(|mastery| has(&mastery.record).is_some())
        .collect();
    let all_points = points_by(MAX_LEVEL, &tables.skill_points);
    let masteries = choose(
        &tables.masteries,
        &fixed,
        &answers.masteries,
        &weights,
        answers,
        all_points,
    )?;
    let named = |mastery: &Mastery| {
        fixed.iter().any(|have| have.record == mastery.record)
            || answers
                .masteries
                .iter()
                .any(|name| name.trim().eq_ignore_ascii_case(&mastery.name))
    };
    let shown: Vec<String> = masteries
        .iter()
        .map(|mastery| match named(mastery) {
            true => mastery.name.clone(),
            false => format!("{} (proposed)", mastery.name),
        })
        .collect();
    guide.push(LineKind::Title, format!("Masteries: {}", shown.join(" + ")));
    if let Some(gear) = standing.gear.text() {
        guide.push(LineKind::Note, gear);
    }
    for (from, gear, names) in &standing.later {
        guide.push(
            LineKind::Note,
            format!(
                "From level {from} with {}: {}",
                names.join(", "),
                gear.text().unwrap_or_default()
            ),
        );
    }

    // The skills.
    let level = standing.level.clamp(1, MAX_LEVEL);
    // A build for every stretch of levels with gear of its own: what is
    // worn now, then every named item from the level it can be worn.
    let mut stretches: Vec<(u32, Build)> = vec![(
        level,
        Build::new(masteries.clone(), &weighting().with(&standing.gear), answers),
    )];
    for (from, gear, _) in &standing.later {
        if *from > level && *from <= MAX_LEVEL {
            stretches.push((
                *from,
                Build::new(masteries.clone(), &weighting().with(gear), answers),
            ));
        }
    }
    let build: &Build = match stretches.last() {
        Some((_, build)) => build,
        None => return Err(Error::Input("the plan has no level to start at".to_string())),
    };
    if let Some(name) = &answers.stance {
        let forms: Vec<&str> = masteries
            .iter()
            .flat_map(|mastery| &mastery.skills)
            .filter(|node| !node.gives.is_empty())
            .map(|node| node.name.as_str())
            .collect();
        if !forms.iter().any(|form| form.eq_ignore_ascii_case(name)) {
            let of: Vec<&str> = masteries.iter().map(|mastery| mastery.name.as_str()).collect();
            return Err(Error::Input(match forms.is_empty() {
                true => format!("stance: {} has no form; choose none", of.join(" + ")),
                false => format!(
                    "stance: {} has no form {name}; its forms: {}",
                    of.join(" + "),
                    forms.join(", ")
                ),
            }));
        }
    }
    if let Some(name) = &answers.main_attack {
        let attacks: Vec<&crate::tree::SkillNode> = masteries
            .iter()
            .flat_map(|mastery| &mastery.skills)
            .flat_map(|node| std::iter::once(node).chain(&node.gives))
            .filter(|node| node.kind == crate::tree::SkillKind::Attack)
            .collect();
        let of: Vec<&str> = masteries.iter().map(|mastery| mastery.name.as_str()).collect();
        let Some(attack) = attacks.iter().find(|node| node.name.eq_ignore_ascii_case(name)) else {
            let names: Vec<&str> = attacks.iter().map(|node| node.name.as_str()).collect();
            return Err(Error::Input(format!(
                "main attack: {} has no attack {name}; its attacks: {}",
                of.join(" + "),
                names.join(", ")
            )));
        };
        // A form has the attacks it gives in place of the default weapon
        // attack: nothing that fires with one or stands in for it.
        let given = masteries
            .iter()
            .flat_map(|mastery| &mastery.skills)
            .any(|node| node.gives.iter().any(|given| given.record == attack.record));
        let swings = attack.cooldown < 1.0 && attack.weapon_damage.iter().any(|share| *share > 0.0);
        if let Some(stance) = &answers.stance
            && !given
            && (!attack.share_of_hits.is_empty() || swings)
        {
            return Err(Error::Input(format!(
                "main attack: {} is or fires with a default weapon attack, and the form {stance} has none",
                attack.name
            )));
        }
    }
    for name in &answers.keep {
        let known = |node: &crate::tree::SkillNode| node.name.eq_ignore_ascii_case(name);
        if !masteries.iter().any(|mastery| mastery.skills.iter().any(known)) {
            let names: Vec<&str> = masteries
                .iter()
                .flat_map(|mastery| mastery.skills.iter().map(|node| node.name.as_str()))
                .collect();
            let of: Vec<&str> = masteries.iter().map(|mastery| mastery.name.as_str()).collect();
            return Err(Error::Input(format!(
                "skills to keep: {} has no skill {name}; its skills: {}",
                of.join(" + "),
                names.join(", ")
            )));
        }
    }
    let mut start = Allocation::empty(&masteries);
    for (m, mastery) in masteries.iter().enumerate() {
        start.bars[m] = has(&mastery.record).unwrap_or(0).min(mastery.max_level);
        for (s, node) in mastery.skills.iter().enumerate() {
            start.skills[m][s] = has(&node.record).unwrap_or(0).min(node.max_level);
        }
    }
    // A character's points stay where they are, unless the build is worth
    // clearly more with them elsewhere. Every stretch is planned with the
    // gear it has, from where the one before ends.
    let gained = |from: u32, until: u32| {
        points_by(until, &tables.skill_points) - points_by(from, &tables.skill_points)
    };
    let mut steps: Vec<crate::plan::LevelStep> = Vec::new();
    // Per stretch: its first level, where it wants to end, where it ends.
    let mut plans: Vec<(u32, Allocation, Allocation)> = Vec::new();
    let mut moves = false;
    let mut from_here = start.clone();
    let mut unspent = standing.skill_points;
    for (n, (from, stretch)) in stretches.iter().enumerate() {
        let until = stretches.get(n + 1).map_or(MAX_LEVEL, |(next, _)| next - 1);
        let to_come = gained(*from, until);
        let kept = stretch.target(&from_here, unspent + to_come);
        let free = stretch.target(&Allocation::empty(&masteries), kept.spent());
        // New gear is a turning point: from there the plan goes for the
        // build made for it, whenever that is worth more at all.
        let edge = if n == 0 { MOVE_EDGE } else { 1.0 };
        let moved = from_here.spent() > 0 && stretch.worth(&free) > edge * stretch.worth(&kept);
        moves |= moved && n == 0;
        let wanted = if moved { free } else { kept };
        let mut part = stretch.steps(&from_here, &wanted, *from, unspent, &tables.skill_points);
        part.retain(|step| step.level <= until);
        // The first level of a later stretch is a level like any other.
        if n > 0 {
            match part.first_mut() {
                Some(step) if step.level == *from => step.attribute = stretch.attribute(*from),
                _ => part.insert(
                    0,
                    crate::plan::LevelStep {
                        level: *from,
                        take_out: Vec::new(),
                        spend: Vec::new(),
                        attribute: stretch.attribute(*from),
                    },
                ),
            }
        }
        let mut reached = from_here.clone();
        for step in &part {
            for change in step.take_out.iter().chain(&step.spend) {
                set(&mut reached, change.place, change.total);
            }
        }
        let had = from_here.spent() + unspent + to_come;
        unspent = had.saturating_sub(reached.spent()) + gained(until, (until + 1).min(MAX_LEVEL));
        steps.extend(part);
        plans.push((*from, wanted, reached.clone()));
        from_here = reached;
    }
    let target = match plans.last() {
        Some((_, wanted, _)) => wanted.clone(),
        None => start.clone(),
    };
    // The attack the build holds down: the one that is named, else the
    // one the plan ends with.
    let mut held: Option<&str> = None;
    for (m, mastery) in masteries.iter().enumerate() {
        for (s, node) in mastery.skills.iter().enumerate() {
            if target.skills[m][s] > 0 {
                guide.ends.push((node.record.clone(), target.skills[m][s]));
                for attack in std::iter::once(node).chain(&node.gives) {
                    if held.is_none() && weights.job(attack) == Some(crate::rate::Job::Main) {
                        held = Some(attack.name.as_str());
                    }
                }
            }
        }
    }
    if answers.source != crate::wizard::Source::Pets {
        guide.main_attack = held.map(str::to_string);
        guide.push(
            LineKind::Title,
            match (&answers.main_attack, held) {
                (Some(_), Some(name)) => format!("Main attack: {name}"),
                (None, Some(name)) => format!("Main attack: {name} (proposed)"),
                (_, None) => "Main attack: none".to_string(),
            },
        );
        if held.is_some() {
            guide.push(
                LineKind::Note,
                "What makes the main attack stronger counts 250 %, a main damage type 200 %, a second one 150 %, any other 100 %.",
            );
        }
    }

    guide.push(
        LineKind::Title,
        format!("Skills at level {MAX_LEVEL}: the points spent, without the levels of items"),
    );
    if moves {
        guide.push(
            LineKind::Note,
            "The build is worth more with some of the spent points elsewhere: they move at the turning points.",
        );
    }
    for place in build.places() {
        let points = match place.skill {
            Some(skill) => target.skills[place.mastery][skill],
            None => target.bars[place.mastery],
        };
        if points > 0 {
            guide.push(
                LineKind::Step,
                format!("{} {points}/{}", build.name(place), build.most(place)),
            );
        }
    }

    // The devotions.
    let sky = Sky::new(&tables.constellations, &weights, tables.devotion_points);
    let mut taken = sky.empty();
    for (c, constellation) in tables.constellations.iter().enumerate() {
        for (s, star) in constellation.stars.iter().enumerate() {
            taken[c][s] = has(&star.record).is_some();
        }
    }
    let have = (Sky::held(&taken) + standing.devotion_points).min(tables.devotion_points);
    let wanted = sky.target();
    let points = sky.plan(&taken, &wanted, have);

    guide.push(
        LineKind::Title,
        format!("Devotion at {} points", tables.devotion_points),
    );
    for (c, stars) in wanted.iter().enumerate() {
        let count = stars.iter().filter(|star| **star).count();
        if count > 0 {
            let name = &tables.constellations[c].name;
            guide.push(LineKind::Step, format!("{name} {count}/{}", stars.len()));
        }
    }

    // Both plans along the levels, for the skill each power is bound to.
    let mut now = start.clone();
    let own = taken.clone();
    // What the savegame has bound stays where it is until a skill that
    // carries it clearly better has a point.
    let mut bound: Vec<(StarRef, Option<Slot>)> = Vec::new();
    for (c, constellation) in tables.constellations.iter().enumerate() {
        for (s, star) in constellation.stars.iter().enumerate() {
            let record = crate::arz::normalize(&star.record);
            let Some((skill, _)) = standing.bound.iter().find(|(_, power)| *power == record) else {
                continue;
            };
            // The skill itself, or an attack a form gives.
            let place = build.places().into_iter().find_map(|place| {
                let node = &build.masteries[place.mastery].skills[place.skill?];
                let given = node.gives.iter().position(|given| given.record == *skill);
                (node.record == *skill || given.is_some()).then_some((place, given))
            });
            if taken[c][s] && place.is_some() {
                bound.push((
                    StarRef {
                        constellation: c,
                        star: s,
                    },
                    place,
                ));
            }
        }
    }
    let mut level_lines: Vec<Line> = Vec::new();
    let mut point_lines: Vec<Line> = Vec::new();
    let mut next_point = 0;
    for reached in level..=MAX_LEVEL {
        let step = steps.iter().find(|step| step.level == reached);
        // The reasons of a step come from the stretch it belongs to.
        let stretch = plans
            .iter()
            .rposition(|(from, _, _)| *from <= reached)
            .unwrap_or(0);
        let reasons = match (step, plans.get(stretch), stretches.get(stretch)) {
            (Some(step), Some((_, wanted, ends)), Some((_, stretch))) => {
                skill_reasons(stretch, &now, wanted, ends, step)
            }
            _ => Vec::new(),
        };
        // A named item that can be worn from here on is a turning point.
        if let Some((_, _, names)) = standing.later.iter().find(|(from, _, _)| *from == reached) {
            level_lines.push(Line {
                kind: LineKind::Turn,
                text: format!(
                    "From level {reached}: wear {}; the plan goes on with what it converts and adds.",
                    names.join(", ")
                ),
            });
        }
        if let Some(step) = step {
            for out in &step.take_out {
                set(&mut now, out.place, out.total);
            }
            for spend in &step.spend {
                set(&mut now, spend.place, spend.total);
            }
        }
        // The devotion points of this level, each with the powers it brings.
        let mut fresh: Vec<StarRef> = Vec::new();
        while let Some(point) = points.get(next_point)
            && level_of(point.point, have, level, tables.devotion_points) <= reached
        {
            let why = star_reasons(&sky, &own, &taken, &wanted, point);
            for star in &point.take_out {
                taken[star.constellation][star.star] = false;
            }
            for star in &point.put_in {
                taken[star.constellation][star.star] = true;
            }
            let after = bindings(build, &weights, &now, &sky, &taken, &bound);
            let binds: Vec<String> = point
                .put_in
                .iter()
                .filter_map(|star| after.iter().find(|(power, _)| power == star))
                .map(|(power, place)| {
                    fresh.push(*power);
                    match place {
                        Some(place) => format!(
                            "bind {} to {}",
                            power_name(&sky, *power),
                            slot_name(build, *place)
                        ),
                        None => format!("{} waits for a skill to bind it to", power_name(&sky, *power)),
                    }
                })
                .collect();
            // A point the plan has no star for gets no line.
            if !point.take_out.is_empty() || !point.put_in.is_empty() {
                point_lines.push(devotion_line(&sky, point, reached, &binds));
                point_lines.extend(why);
            }
            next_point += 1;
        }
        // The powers whose skill changes with this level.
        let after = bindings(build, &weights, &now, &sky, &taken, &bound);
        let moved: Vec<String> = after
            .iter()
            .filter(|(power, _)| !fresh.contains(power))
            .filter(|(power, place)| {
                bound.iter().find(|(old, _)| old == power).map(|(_, old)| old) != Some(place)
            })
            .filter_map(|(power, place)| {
                let place = (*place)?;
                Some(format!(
                    "bind {} to {}",
                    power_name(&sky, *power),
                    slot_name(build, place)
                ))
            })
            .collect();
        bound = after;
        match step {
            Some(step) => level_lines.push(level_line(build, step, &moved)),
            None if !moved.is_empty() => level_lines.push(Line {
                kind: LineKind::Step,
                text: format!("Level {reached}: {}", moved.join("; ")),
            }),
            None => {}
        }
        level_lines.extend(reasons);
    }

    guide.push(LineKind::Title, "Skill points, level by level");
    if level_lines.is_empty() {
        guide.push(
            LineKind::Note,
            "Nothing to do: the points are where the plan ends.",
        );
    }
    guide.lines.extend(level_lines);
    guide.push(LineKind::Title, "Devotion points, point by point");
    if point_lines.is_empty() {
        guide.push(
            LineKind::Note,
            "Nothing to do: the stars are where the plan ends.",
        );
    }
    guide.lines.extend(point_lines);
    Ok(guide)
}

fn set(allocation: &mut Allocation, place: Place, points: u32) {
    match place.skill {
        Some(skill) => allocation.skills[place.mastery][skill] = points,
        None => allocation.bars[place.mastery] = points,
    }
}
