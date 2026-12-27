//! The whole plan of a build as lines to show: the masteries, where the
//! points end, the skill points level by level with the attribute of each
//! level, the devotion points one by one, the turning points, and the
//! skill each celestial power is bound to.

use crate::character::Character;
use crate::devote::{DevotionStep, Sky, StarRef, Taken};
use crate::devotion::{Constellation, Trigger};
use crate::game::GameData;
use crate::paths::GamePaths;
use crate::plan::{Allocation, Build, LevelStep, MAX_LEVEL, Place, Spend, choose, points_by};
use crate::rate::Weighting;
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub level: u32,
    /// Skill points that are not spent.
    pub skill_points: u32,
    /// Devotion points that are not spent.
    pub devotion_points: u32,
    /// Masteries, skills and stars with points: database record and points.
    pub skills: Vec<(String, u32)>,
}

impl Default for Standing {
    fn default() -> Self {
        Self {
            level: 1,
            skill_points: 0,
            devotion_points: 0,
            skills: Vec::new(),
        }
    }
}

impl Standing {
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

/// How well a skill carries a power with this trigger; 0 when it cannot.
fn carries(trigger: Trigger, kind: SkillKind, radius: f32, cooldown: f32) -> f32 {
    let hits = matches!(
        trigger,
        Trigger::Attack | Trigger::Crit | Trigger::Kill | Trigger::Other
    );
    match (kind, hits) {
        // What hits often and many fires most.
        (SkillKind::Attack, true) => (1.0 + radius.min(8.0) / 4.0) / (1.0 + cooldown),
        (SkillKind::Pet, true) => 0.4,
        (SkillKind::Aura | SkillKind::Buff, true) => 0.05,
        // What is always on fires whenever the character is hit.
        (SkillKind::Aura, false) => 1.0,
        (SkillKind::Buff, false) => 0.5 / (1.0 + cooldown / 10.0),
        (SkillKind::Attack, false) => 0.2,
        _ => 0.0,
    }
}

/// The skill each held power is bound to: the power worth most chooses
/// first, and a skill carries one power only.
fn bindings(build: &Build, now: &Allocation, sky: &Sky, taken: &Taken) -> Vec<(StarRef, Option<Place>)> {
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
    let mut used: Vec<Place> = Vec::new();
    let mut bound = Vec::new();
    for (star, trigger) in powers {
        let mut best: Option<(f32, Place)> = None;
        for place in build.places() {
            let Some(skill) = place.skill else {
                continue;
            };
            let points = now.skills[place.mastery][skill];
            let node = &build.masteries[place.mastery].skills[skill];
            let fit = carries(trigger, node.kind, node.radius, node.cooldown);
            if points == 0 || fit <= 0.0 || used.contains(&place) {
                continue;
            }
            if best.is_none_or(|(most, _)| fit > most) {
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

/// Reads the game and makes the plan from the answers: for the character
/// of that name, or for a new one. Nothing is written into a save.
pub fn run(paths: &GamePaths, questions: &Questions, character: Option<&str>) -> Result<Guide> {
    let answers = questions.answers()?;
    let tables = Tables::read(&GameData::open(paths)?)?;
    let (title, standing) = match character {
        Some(name) => {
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
            (
                format!("Build plan for {}, level {}", hero.name, hero.level),
                Standing::of(hero)?,
            )
        }
        None => ("Build plan for a new character".to_string(), Standing::default()),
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

/// Makes the plan of a build from the answers, for a character that
/// stands where `standing` says.
pub fn guide(tables: &Tables, answers: &Answers, standing: &Standing) -> Result<Guide> {
    let weights = Weighting::of(answers);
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

    // The skills.
    let build = Build::new(masteries.clone(), &weights, answers);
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
    let level = standing.level.clamp(1, MAX_LEVEL);
    let to_come = all_points - points_by(level, &tables.skill_points);
    // A character's points stay where they are, unless the build is worth
    // clearly more with them elsewhere.
    let kept = build.target(&start, standing.skill_points + to_come);
    let free = build.target(&Allocation::empty(&masteries), kept.spent());
    let moves = start.spent() > 0 && build.worth(&free) > MOVE_EDGE * build.worth(&kept);
    let target = if moves { free } else { kept };
    let steps = build.steps(
        &start,
        &target,
        level,
        standing.skill_points,
        &tables.skill_points,
    );

    guide.push(
        LineKind::Title,
        format!("Skills at level {MAX_LEVEL}, without bonus levels from items"),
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
    let mut bound: Vec<(StarRef, Option<Place>)> = Vec::new();
    let mut level_lines: Vec<Line> = Vec::new();
    let mut point_lines: Vec<Line> = Vec::new();
    let mut next_point = 0;
    for reached in level..=MAX_LEVEL {
        let step = steps.iter().find(|step| step.level == reached);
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
            for star in &point.take_out {
                taken[star.constellation][star.star] = false;
            }
            for star in &point.put_in {
                taken[star.constellation][star.star] = true;
            }
            let after = bindings(&build, &now, &sky, &taken);
            let binds: Vec<String> = point
                .put_in
                .iter()
                .filter_map(|star| after.iter().find(|(power, _)| power == star))
                .map(|(power, place)| {
                    fresh.push(*power);
                    match place {
                        Some(place) => format!("bind {} to {}", power_name(&sky, *power), build.name(*place)),
                        None => format!("{} waits for a skill to bind it to", power_name(&sky, *power)),
                    }
                })
                .collect();
            // A point the plan has no star for gets no line.
            if !point.take_out.is_empty() || !point.put_in.is_empty() {
                point_lines.push(devotion_line(&sky, point, reached, &binds));
            }
            next_point += 1;
        }
        // The powers whose skill changes with this level.
        let after = bindings(&build, &now, &sky, &taken);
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
                    build.name(place)
                ))
            })
            .collect();
        bound = after;
        match step {
            Some(step) => level_lines.push(level_line(&build, step, &moved)),
            None if !moved.is_empty() => level_lines.push(Line {
                kind: LineKind::Step,
                text: format!("Level {reached}: {}", moved.join("; ")),
            }),
            None => {}
        }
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
