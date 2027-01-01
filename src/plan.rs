//! The skill plan of a build: where its points are at level 100, and in
//! which order they get there, level by level.
//!
//! The plan is made for the bare character: bonus levels from items are
//! not counted, and no skill goes above the most points it takes.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "every index and count comes from the skill tree and the tables built beside it"
)]

use crate::damage::DamageType;
use crate::rate::Job;
use crate::rate::{Parts, Weighting};
use crate::tree::Mastery;
use crate::wizard::{Answers, Source, Survive};
use crate::{Error, Result};

/// The highest level a character reaches.
/// What a point in a skill the player wants kept counts more than any
/// other point in the order of the plan.
const KEPT_FIRST: f32 = 1.0e6;

pub const MAX_LEVEL: u32 = 100;
/// The level from which a second mastery can be taken.
pub const SECOND_MASTERY_LEVEL: u32 = 10;

/// Where the skill points of a build are: per mastery of the build the
/// points in its bar and in each of its skills.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Allocation {
    pub bars: Vec<u32>,
    pub skills: Vec<Vec<u32>>,
}

impl Allocation {
    /// No point anywhere, for these masteries.
    pub fn empty(masteries: &[&Mastery]) -> Self {
        Self {
            bars: vec![0; masteries.len()],
            skills: masteries.iter().map(|m| vec![0; m.skills.len()]).collect(),
        }
    }

    /// The points spent.
    pub fn spent(&self) -> u32 {
        self.bars.iter().sum::<u32>() + self.skills.iter().flatten().sum::<u32>()
    }
}

/// A place points go to: the bar of a mastery of the build, or one of its skills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub mastery: usize,
    /// `None` is the bar.
    pub skill: Option<usize>,
}

/// Points put into one place at one level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spend {
    pub place: Place,
    pub points: u32,
    /// The points the place holds afterwards.
    pub total: u32,
}

/// An attribute a level's point goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribute {
    Physique,
    Cunning,
    Spirit,
}

impl Attribute {
    pub const ALL: [Attribute; 3] = [Self::Physique, Self::Cunning, Self::Spirit];

    pub fn name(self) -> &'static str {
        match self {
            Self::Physique => "physique",
            Self::Cunning => "cunning",
            Self::Spirit => "spirit",
        }
    }
}

/// True for an attack that stands in for the default weapon attack: it
/// swings the weapon, has no wait and carries the character nowhere. A
/// form has its own attacks in the place of that one.
fn stands_in(node: &crate::tree::SkillNode) -> bool {
    node.kind == crate::tree::SkillKind::Attack
        && !node.moves
        && node.cooldown < 1.0
        && node.weapon_damage.iter().any(|share| *share > 0.0)
}

/// The share of the attribute points each attribute gets, in the order of
/// [`Attribute::ALL`]: what the skills of such a build live on. Physique
/// keeps every build alive; cunning carries physical, pierce, bleeding and
/// internal trauma damage of weapons; spirit carries the other damage
/// types and the energy of spells.
pub fn attribute_shares(answers: &Answers) -> [f32; 3] {
    let of_cunning = |kind: DamageType| {
        matches!(
            kind,
            DamageType::Physical | DamageType::Pierce | DamageType::Bleeding | DamageType::InternalTrauma
        )
    };
    let mut physique = 0.5;
    let mut cunning = 0.0;
    let mut spirit = 0.0;
    if matches!(answers.survive, Survive::Life | Survive::Armor) {
        physique += 0.1;
    }
    match answers.source {
        // The pets fight; the character stays alive.
        Source::Pets => physique += 0.3,
        Source::Spells => spirit += 0.2,
        Source::Melee | Source::Ranged => cunning += 0.1,
    }
    let mut damage = |kind: DamageType, share: f32| {
        if of_cunning(kind) {
            cunning += share;
        } else {
            spirit += share;
        }
    };
    // Several types share what one alone would give.
    for kind in &answers.damage {
        damage(*kind, 0.3 / answers.damage.len() as f32);
    }
    for kind in &answers.second_damage {
        damage(*kind, 0.1 / answers.second_damage.len() as f32);
    }
    let all = physique + cunning + spirit;
    [physique / all, cunning / all, spirit / all]
}

/// How `points` attribute points lie by the shares, in whole points.
pub fn attribute_split(shares: [f32; 3], points: u32) -> [u32; 3] {
    let mut split = [0; 3];
    let mut given = 0;
    for n in 0..3 {
        split[n] = (shares[n] * points as f32).floor() as u32;
        given += split[n];
    }
    // The points the rounding left go to the attributes that lost most.
    for _ in given..points {
        let owed = |n: usize| shares[n] * points as f32 - split[n] as f32;
        let next = (0..3).fold(0, |best, n| if owed(n) > owed(best) { n } else { best });
        split[next] += 1;
    }
    split
}

/// The attribute of the point of each level from 2 on, so that at every
/// level the points lie as close to the shares as whole points can.
pub fn attributes(shares: [f32; 3]) -> Vec<Attribute> {
    let mut given = [0.0f32; 3];
    (2..=MAX_LEVEL)
        .map(|level| {
            let points = (level - 1) as f32;
            let owed = |n: usize| shares[n] * points - given[n];
            let next = (0..3).fold(0, |best, n| if owed(n) > owed(best) { n } else { best });
            given[next] += 1.0;
            Attribute::ALL[next]
        })
        .collect()
}

/// What to do with the points of one level. A step that takes points out
/// is a turning point: they go into the places it spends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelStep {
    pub level: u32,
    /// Points to take out again, with what the place holds afterwards.
    pub take_out: Vec<Spend>,
    pub spend: Vec<Spend>,
    /// Where the attribute point of the level goes; none for the step of
    /// the level the character has already.
    pub attribute: Option<Attribute>,
}

/// How much more than the plan's own next point a point in a helper must
/// bring at once.
const HELPER_EDGE: f32 = 1.5;

/// The helper of a plan: a skill the build does not end with, taken while
/// the skills it wants are out of reach.
#[derive(Debug, Clone, Default)]
struct Helpers {
    /// The helper that takes points now.
    active: Option<Place>,
    /// Places that were taken out; they get no point again.
    retired: Vec<Place>,
}

fn held(allocation: &Allocation, place: Place) -> u32 {
    match place.skill {
        Some(skill) => allocation.skills[place.mastery][skill],
        None => allocation.bars[place.mastery],
    }
}

fn set(allocation: &mut Allocation, place: Place, points: u32) {
    match place.skill {
        Some(skill) => allocation.skills[place.mastery][skill] = points,
        None => allocation.bars[place.mastery] = points,
    }
}

fn note(list: &mut Vec<Spend>, place: Place, points: u32, total: u32) {
    match list.iter_mut().find(|spent| spent.place == place) {
        Some(spent) => {
            spent.points += points;
            spent.total = total;
        }
        None => list.push(Spend { place, points, total }),
    }
}

/// The masteries of a build with what every level of their bars and skills
/// is worth to it.
#[derive(Debug, Clone)]
pub struct Build<'a> {
    pub masteries: Vec<&'a Mastery>,
    /// Per mastery: the worth of the bar at 0, 1, 2, … points.
    bars: Vec<Vec<f32>>,
    /// Per mastery and skill: the worth at 0, 1, 2, … points.
    skills: Vec<Vec<Vec<f32>>>,
    /// Per mastery and skill: the skill it hangs on. A skill that can
    /// hang on several hangs on the one the build is worth most with.
    base: Vec<Vec<Option<usize>>>,
    /// Per mastery and skill: the jobs it fills when it has a point; a
    /// form fills the jobs of the attacks it gives.
    jobs: Vec<Vec<Vec<Job>>>,
    /// How many skills each job takes, in the order of [`Job::ALL`].
    limits: [usize; 6],
    /// The most skills the build presses.
    buttons: usize,
    /// The forms the build may be in: its stance, and the ones the
    /// player named among the skills to keep.
    forms: Vec<Place>,
    /// The form the build fights in; it has a point.
    stance: Option<Place>,
    /// The attribute of each level's point, the one of level 2 first.
    attributes: Vec<Attribute>,
    /// The skills the player wants kept and filled.
    keep: Vec<Place>,
    /// What rated the skills, for the reasons of the plan.
    weights: Weighting,
}

/// What every level of the bar and of the skills of one mastery is worth
/// to a build.
#[derive(Debug, Clone)]
struct Rated {
    bar: Vec<f32>,
    skills: Vec<Vec<f32>>,
}

impl Rated {
    fn of(mastery: &Mastery, weights: &Weighting) -> Self {
        let bar = std::iter::once(0.0)
            .chain(mastery.bar.iter().map(|stats| weights.stats(stats)))
            .collect();
        let skills = mastery
            .skills
            .iter()
            .map(|node| {
                // What hangs on a skill the build cannot use is no use either.
                let base = node.parent.and_then(|parent| mastery.skills.get(parent));
                let dead = base.is_some_and(|base| !weights.usable(base));
                (0..=node.max_level)
                    .map(|level| match dead {
                        true => 0.0,
                        false => weights.parts_on(node, base, level).total(),
                    })
                    .collect()
            })
            .collect();
        Self { bar, skills }
    }
}

impl<'a> Build<'a> {
    pub fn new(masteries: Vec<&'a Mastery>, weights: &Weighting, answers: &Answers) -> Self {
        let rated = masteries
            .iter()
            .map(|mastery| Rated::of(mastery, weights))
            .collect();
        Self::of(masteries, rated, weights, answers)
    }

    /// The same from masteries rated before: what a mastery is worth does
    /// not hang on the one beside it.
    fn of(masteries: Vec<&'a Mastery>, rated: Vec<Rated>, weights: &Weighting, answers: &Answers) -> Self {
        let (bars, skills): (Vec<Vec<f32>>, Vec<Vec<Vec<f32>>>) =
            rated.into_iter().map(|rated| (rated.bar, rated.skills)).unzip();
        let mut keep = Vec::new();
        // The attacks the player names are buttons the player wants.
        let mut pressed = Vec::new();
        for (m, mastery) in masteries.iter().enumerate() {
            for (s, node) in mastery.skills.iter().enumerate() {
                if !answers
                    .keep
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&node.name))
                {
                    continue;
                }
                keep.push(Place {
                    mastery: m,
                    skill: Some(s),
                });
                for at in [Some(s), node.parent].into_iter().flatten() {
                    if !pressed.contains(&(m, at)) {
                        pressed.push((m, at));
                    }
                }
            }
        }
        // A skill that can hang on several hangs on one the player named,
        // or on the one worth most.
        let base = masteries
            .iter()
            .enumerate()
            .map(|(m, mastery)| {
                mastery
                    .skills
                    .iter()
                    .map(|node| {
                        let named = |at: &usize| {
                            keep.contains(&Place {
                                mastery: m,
                                skill: Some(*at),
                            })
                        };
                        let full = |at: &usize| skills[m][*at].last().copied().unwrap_or(0.0);
                        let all = || node.parent.into_iter().chain(node.also.iter().copied());
                        all().find(named).or_else(|| {
                            all().fold(None, |best: Option<usize>, at| match best {
                                Some(most) if full(&most) >= full(&at) => best,
                                _ => Some(at),
                            })
                        })
                    })
                    .collect()
            })
            .collect();
        let jobs: Vec<Vec<Vec<Job>>> = masteries
            .iter()
            .map(|mastery| {
                mastery
                    .skills
                    .iter()
                    .map(|node| match node.gives.is_empty() {
                        true => weights.job(node).into_iter().collect(),
                        false => node.gives.iter().filter_map(|given| weights.job(given)).collect(),
                    })
                    .collect()
            })
            .collect();
        // One skill for a job, and as many second attacks as the buttons
        // leave; what the player named has its place whatever it is.
        let buttons = answers.buttons as usize;
        let mut limits = [1, buttons.saturating_sub(4).max(1), 1, 1, 1, 1];
        let mut named = [0usize; 6];
        let stance = answers.stance.as_ref().and_then(|name| {
            masteries.iter().enumerate().find_map(|(m, mastery)| {
                let s = mastery
                    .skills
                    .iter()
                    .position(|node| !node.gives.is_empty() && node.name.eq_ignore_ascii_case(name))?;
                Some(Place {
                    mastery: m,
                    skill: Some(s),
                })
            })
        });
        let mut forms: Vec<Place> = stance.into_iter().collect();
        for (m, s) in &pressed {
            let place = Place {
                mastery: *m,
                skill: Some(*s),
            };
            if !masteries[*m].skills[*s].gives.is_empty() && !forms.contains(&place) {
                forms.push(place);
            }
            for job in &jobs[*m][*s] {
                named[*job as usize] += 1;
            }
        }
        for (limit, named) in limits.iter_mut().zip(named) {
            *limit = (*limit).max(named);
        }
        Self {
            masteries,
            bars,
            skills,
            base,
            jobs,
            limits,
            buttons: buttons.max(named.iter().sum()),
            forms,
            stance,
            attributes: attributes(attribute_shares(answers)),
            keep,
            weights: weights.clone(),
        }
    }

    /// The skills of the build the player wants kept.
    pub fn kept(&self) -> &[Place] {
        &self.keep
    }

    /// True for the skill that lets the build hold its two weapons.
    pub fn holds(&self, place: Place) -> bool {
        place
            .skill
            .is_some_and(|skill| self.weights.holds(&self.masteries[place.mastery].skills[skill]))
    }

    /// `start` with the kept skills filled, as far as `points` more points
    /// go, the first one named in the tree first.
    fn floor(&self, start: &Allocation, points: u32) -> Allocation {
        let mut now = start.clone();
        let budget = start.spent() + points;
        for place in &self.keep {
            let Some(skill) = place.skill else {
                continue;
            };
            let node = &self.masteries[place.mastery].skills[skill];
            let mut levels = node.max_level.saturating_sub(held(&now, *place));
            let mut next = self.with(&now, place.mastery, skill, levels);
            let over = next.spent().saturating_sub(budget);
            if over >= levels {
                continue;
            }
            if over > 0 {
                levels -= over;
                next = self.with(&now, place.mastery, skill, levels);
            }
            if self.allowed(&next) {
                now = next;
            }
        }
        // The form the build fights in is on: one point in it.
        if let Some(Place {
            mastery,
            skill: Some(skill),
        }) = self.stance
            && now.skills[mastery][skill] == 0
        {
            let next = self.with(&now, mastery, skill, 1);
            if next.spent() <= budget && self.allowed(&next) {
                now = next;
            }
        }
        // Two one-handed weapons need the skill that lets the character
        // hold them: one point in it, in the one lowest in its mastery.
        let mut holds: Vec<(u32, usize, usize)> = Vec::new();
        for (m, mastery) in self.masteries.iter().enumerate() {
            for (s, node) in mastery.skills.iter().enumerate() {
                if self.weights.holds(node) {
                    holds.push((node.mastery_level(), m, s));
                }
            }
        }
        holds.sort();
        if !holds.iter().any(|(_, m, s)| now.skills[*m][*s] > 0) {
            for (_, m, s) in holds {
                let next = self.with(&now, m, s, 1);
                if next.spent() <= budget && self.allowed(&next) {
                    now = next;
                    break;
                }
            }
        }
        now
    }

    /// What `points` points in a skill are worth, split into what the
    /// worth comes from; `None` for a bar.
    pub fn parts(&self, place: Place, points: u32) -> Option<Parts> {
        let mastery = self.masteries[place.mastery];
        let node = &mastery.skills[place.skill?];
        let base = self.base[place.mastery][place.skill?].and_then(|parent| mastery.skills.get(parent));
        Some(match base.is_some_and(|base| !self.weights.usable(base)) {
            true => Parts::default(),
            false => self.weights.parts_on(node, base, points),
        })
    }

    /// What keeps a skill small in the build, in words: a rule the plan
    /// keeps, then what about the skill is at odds with the answers.
    pub fn odds(&self, target: &Allocation, place: Place) -> Vec<String> {
        let mastery = self.masteries[place.mastery];
        let Some(skill) = place.skill else {
            return Vec::new();
        };
        let node = &mastery.skills[skill];
        let mut odds = Vec::new();
        if let Some(base) = self.base[place.mastery][skill].and_then(|parent| mastery.skills.get(parent))
            && !self.weights.usable(base)
        {
            odds.push(format!(
                "it hangs on {}, which the build cannot use with its weapons",
                base.name
            ));
            return odds;
        }
        // The rules of `allowed` that a point more in it would break.
        let others = |wanted: &dyn Fn(&crate::tree::SkillNode) -> bool| -> Vec<&str> {
            let mut names = Vec::new();
            for (m, other) in self.masteries.iter().enumerate() {
                for (s, held) in other.skills.iter().enumerate() {
                    let same = m == place.mastery && s == skill;
                    if !same && target.skills[m][s] > 0 && wanted(held) {
                        names.push(held.name.as_str());
                    }
                }
            }
            names
        };
        // The jobs it would fill, and who has them.
        let mut taken: Vec<(Job, &str)> = Vec::new();
        let mut pressed = 0;
        for (m, other) in self.masteries.iter().enumerate() {
            for (s, held) in other.skills.iter().enumerate() {
                if (m == place.mastery && s == skill) || target.skills[m][s] == 0 {
                    continue;
                }
                pressed += self.jobs[m][s].len();
                taken.extend(self.jobs[m][s].iter().map(|job| (*job, held.name.as_str())));
            }
        }
        let own = &self.jobs[place.mastery][skill];
        for job in Job::ALL {
            let wanted = own.iter().filter(|have| **have == job).count();
            let holders: Vec<&str> = taken
                .iter()
                .filter(|(have, _)| *have == job)
                .map(|(_, name)| *name)
                .collect();
            if wanted > 0 && holders.len() + wanted > self.limits[job as usize] {
                odds.push(format!(
                    "it would be a {} of the build, and that is {}",
                    job.name(),
                    holders.join(", ")
                ));
            }
        }
        if !own.is_empty() && odds.is_empty() && pressed + own.len() > self.buttons {
            odds.push(format!("the build presses {} skills and has them", self.buttons));
        }
        // The build fights in its stance, or with its weapons.
        let forms: Vec<&str> = self.forms.iter().map(|form| self.name(*form)).collect();
        if !node.gives.is_empty() && !self.forms.contains(&place) {
            odds.push(match forms.is_empty() {
                true => "the stance of the build is none: it fights with its weapons".to_string(),
                false => format!("the stance of the build is {}", forms.join(", ")),
            });
        }
        // A form attacks with what it gives: nothing fires with a default
        // weapon attack.
        if !node.share_of_hits.is_empty() && !forms.is_empty() {
            odds.push(format!(
                "it fires with a default weapon attack, and the build is in the form of {}, which has none",
                forms.join(", ")
            ));
        }
        if stands_in(node) && !forms.is_empty() {
            odds.push(format!(
                "it stands in for the default weapon attack, and the build is in the form of {}, which has none",
                forms.join(", ")
            ));
        }
        if node.exclusive {
            let other = others(&|held| held.exclusive);
            if let Some(other) = other.first() {
                odds.push(format!("only one such skill can be on, and that is {other}"));
            }
        }
        odds.extend(self.weights.odds(node));
        odds
    }

    /// The attribute the point of a level goes to; `None` for level 1.
    pub fn attribute(&self, level: u32) -> Option<Attribute> {
        self.attributes.get((level as usize).checked_sub(2)?).copied()
    }

    /// The name of a place.
    pub fn name(&self, place: Place) -> &str {
        let mastery = self.masteries[place.mastery];
        match place.skill {
            Some(skill) => &mastery.skills[skill].name,
            None => &mastery.name,
        }
    }

    /// The most points a place takes.
    pub fn most(&self, place: Place) -> u32 {
        let mastery = self.masteries[place.mastery];
        match place.skill {
            Some(skill) => mastery.skills[skill].max_level,
            None => mastery.max_level,
        }
    }

    /// What `points` points in a place are worth to the build.
    pub fn worth_at(&self, place: Place, points: u32) -> f32 {
        let values = match place.skill {
            Some(skill) => &self.skills[place.mastery][skill],
            None => &self.bars[place.mastery],
        };
        values
            .get(points as usize)
            .or(values.last())
            .copied()
            .unwrap_or(0.0)
    }

    /// What an allocation is worth to the build.
    pub fn worth(&self, allocation: &Allocation) -> f32 {
        let mut worth = 0.0;
        for (mastery, bar) in allocation.bars.iter().enumerate() {
            worth += self.worth_at(Place { mastery, skill: None }, *bar);
            for (skill, points) in allocation.skills[mastery].iter().enumerate() {
                worth += self.worth_at(
                    Place {
                        mastery,
                        skill: Some(skill),
                    },
                    *points,
                );
            }
        }
        worth
    }

    /// True when the allocation breaks no rule of the game or the answers:
    /// bars high enough, base skills there, one exclusive skill, one form,
    /// one skill for a job, and no more skills to press than buttons.
    fn allowed(&self, allocation: &Allocation) -> bool {
        let mut exclusive = 0;
        let mut filled = [0usize; 6];
        // Skills that fire with a default weapon attack: a form has none.
        let mut pool = 0;
        for (m, mastery) in self.masteries.iter().enumerate() {
            if allocation.bars[m] > mastery.max_level {
                return false;
            }
            for (s, node) in mastery.skills.iter().enumerate() {
                let points = allocation.skills[m][s];
                if points == 0 {
                    continue;
                }
                if points > node.max_level || allocation.bars[m] < node.mastery_level() {
                    return false;
                }
                if self.base[m][s].is_some_and(|parent| allocation.skills[m][parent] == 0) {
                    return false;
                }
                exclusive += usize::from(node.exclusive);
                // A form that is neither the stance nor named is not taken.
                let place = Place {
                    mastery: m,
                    skill: Some(s),
                };
                if !node.gives.is_empty() && !self.forms.contains(&place) {
                    return false;
                }
                pool += usize::from(!node.share_of_hits.is_empty() || stands_in(node));
                for job in &self.jobs[m][s] {
                    filled[*job as usize] += 1;
                }
            }
        }
        exclusive <= 1
            && (self.forms.is_empty() || pool == 0)
            && filled.iter().sum::<usize>() <= self.buttons
            && filled
                .iter()
                .zip(self.limits)
                .all(|(filled, limit)| *filled <= limit)
    }

    /// The allocation with `levels` more points in a skill, and with what
    /// that asks for: the bar high enough and a point in its base skill.
    fn with(&self, allocation: &Allocation, mastery: usize, skill: usize, levels: u32) -> Allocation {
        let mut next = allocation.clone();
        let node = &self.masteries[mastery].skills[skill];
        next.skills[mastery][skill] += levels;
        let mut bar = node.mastery_level();
        if let Some(parent) = self.base[mastery][skill] {
            let base = &self.masteries[mastery].skills[parent];
            if next.skills[mastery][parent] == 0 {
                next.skills[mastery][parent] = 1;
            }
            bar = bar.max(base.mastery_level());
        }
        next.bars[mastery] = next.bars[mastery].max(bar);
        next
    }

    /// Starts from `start` and adds, again and again, the step that brings
    /// most per point: more levels of a skill with all it asks for, or a
    /// point in a bar.
    fn greedy(&self, start: &Allocation, points: u32) -> Allocation {
        let mut now = start.clone();
        let budget = start.spent() + points;
        loop {
            let left = budget.saturating_sub(now.spent());
            if left == 0 {
                return now;
            }
            let worth = self.worth(&now);
            let mut best: Option<(f32, Allocation)> = None;
            let mut offer = |next: Allocation| {
                let cost = next.spent() - now.spent();
                if cost == 0 || cost > left || !self.allowed(&next) {
                    return;
                }
                let gain = (self.worth(&next) - worth) / cost as f32;
                if gain > 0.0 && best.as_ref().is_none_or(|(most, _)| gain > *most) {
                    best = Some((gain, next));
                }
            };
            for (m, mastery) in self.masteries.iter().enumerate() {
                let mut bar = now.clone();
                bar.bars[m] += 1;
                offer(bar);
                for (s, node) in mastery.skills.iter().enumerate() {
                    let room = node.max_level.saturating_sub(now.skills[m][s]);
                    for levels in [1, room] {
                        if levels > 0 && levels <= room {
                            offer(self.with(&now, m, s, levels));
                        }
                    }
                }
            }
            match best {
                Some((_, next)) => now = next,
                // Nothing left that helps the build: the bars take the rest,
                // the first one first.
                None => {
                    let Some(m) =
                        (0..self.masteries.len()).find(|m| now.bars[*m] < self.masteries[*m].max_level)
                    else {
                        return now;
                    };
                    now.bars[m] += 1;
                }
            }
        }
    }

    /// A plan without the tries of [`Self::target`]: enough to sort many
    /// pairs of masteries.
    fn rough(&self, start: &Allocation, points: u32) -> Allocation {
        let filled = self.floor(start, points);
        self.settle(&filled, points - (filled.spent() - start.spent()))
    }

    /// Where `points` points serve the build best: the steps that bring
    /// most per point, then every move of points from one skill to another
    /// that makes the build worth more. The moves undo what the first part
    /// took too early: a cheap skill whose points do more in a late one.
    pub fn target(&self, start: &Allocation, points: u32) -> Allocation {
        // What the player wants kept comes first and is not moved again.
        let filled = self.floor(start, points);
        let points = points - (filled.spent() - start.spent());
        let first = self.settle(&filled, points);
        let mut best = self.greedy(&filled, points);
        // The skills late in a mastery share the way up its bar, and no
        // single one of them pays for it. And a job is held by the skill
        // that came first, though another one with its modifiers may be
        // worth more. So the plan is made again from each higher level of
        // a bar that opens skills, and with each skill that has a job
        // holding it; the plan worth most stays, until none is better. The
        // tries are weighed by their first part alone, the moves come at
        // the end.
        let budget = filled.spent() + points;
        let mut floor = filled.clone();
        loop {
            // Each try: where it starts from, and the plan it starts with.
            let mut tries: Vec<(Allocation, Allocation)> = Vec::new();
            for (m, mastery) in self.masteries.iter().enumerate() {
                for level in crate::tree::TIER_LEVELS {
                    if level > best.bars[m] && level <= mastery.max_level {
                        let mut seed = floor.clone();
                        seed.bars[m] = level;
                        tries.push((seed.clone(), seed));
                    }
                }
                for s in 0..mastery.skills.len() {
                    // Only a skill the plan had no room for: one it could
                    // have taken was weighed already.
                    if self.jobs[m][s].is_empty()
                        || best.skills[m][s] > 0
                        || self.allowed(&self.with(&best, m, s, 1))
                    {
                        continue;
                    }
                    // The skills that hold its jobs give way, with what
                    // hangs on them; only their points are planned anew.
                    let (mut seed, mut plan) = (floor.clone(), best.clone());
                    for (other, skills) in self.jobs.iter().enumerate() {
                        for (skill, jobs) in skills.iter().enumerate() {
                            if !jobs.iter().any(|job| self.jobs[m][s].contains(job)) {
                                continue;
                            }
                            seed.skills[other][skill] = filled.skills[other][skill];
                            plan.skills[other][skill] = filled.skills[other][skill];
                            for hangs in 0..skills.len() {
                                if self.base[other][hangs] == Some(skill) && plan.skills[other][skill] == 0 {
                                    plan.skills[other][hangs] = 0;
                                }
                            }
                        }
                    }
                    tries.push((self.with(&seed, m, s, 1), self.with(&plan, m, s, 1)));
                }
            }
            let mut better: Option<(f32, Allocation, Allocation)> = None;
            for (seed, plan) in tries {
                if plan.spent() > budget || !self.allowed(&plan) || !self.allowed(&seed) {
                    continue;
                }
                let next = self.greedy(&plan, budget - plan.spent());
                let worth = self.worth(&next);
                if worth > self.worth(&best) + 0.01 && better.as_ref().is_none_or(|(most, ..)| worth > *most)
                {
                    better = Some((worth, next, seed));
                }
            }
            match better {
                Some((_, next, seed)) => {
                    best = next;
                    floor = seed;
                }
                None => break,
            }
        }
        let last = self.moves(&floor, best);
        match self.worth(&last) > self.worth(&first) {
            true => last,
            false => first,
        }
    }

    /// The steps that bring most per point from `start`, then the moves.
    fn settle(&self, start: &Allocation, points: u32) -> Allocation {
        self.moves(start, self.greedy(start, points))
    }

    /// Every move of points from one skill to another that makes the plan
    /// worth more; what `start` holds stays.
    fn moves(&self, start: &Allocation, mut now: Allocation) -> Allocation {
        loop {
            let worth = self.worth(&now);
            let mut best: Option<(f32, Allocation)> = None;
            for from in self.places() {
                let (Some(_), spare) = (from.skill, held(&now, from) - held(start, from)) else {
                    continue;
                };
                for to in self.places() {
                    let Some(skill) = to.skill else {
                        continue;
                    };
                    let node = &self.masteries[to.mastery].skills[skill];
                    let room = node.max_level.saturating_sub(held(&now, to));
                    let moved = spare.min(room);
                    if to == from || moved == 0 || now.bars[to.mastery] < node.mastery_level() {
                        continue;
                    }
                    let mut next = now.clone();
                    set(&mut next, from, held(&now, from) - moved);
                    set(&mut next, to, held(&now, to) + moved);
                    let gain = self.worth(&next) - worth;
                    if gain > 0.01
                        && self.allowed(&next)
                        && best.as_ref().is_none_or(|(most, _)| gain > *most)
                    {
                        best = Some((gain, next));
                    }
                }
            }
            match best {
                Some((_, next)) => now = next,
                None => return now,
            }
        }
    }

    /// The places that hold fewer points than the target, with the next
    /// point's worth for the order of the plan; `None` for a place that
    /// cannot take a point yet.
    fn next_point(&self, now: &Allocation, target: &Allocation, place: Place, level: u32) -> Option<f32> {
        let m = place.mastery;
        let mastery = self.masteries[m];
        match place.skill {
            None => {
                if now.bars[m] >= target.bars[m] || (m > 0 && level < SECOND_MASTERY_LEVEL) {
                    return None;
                }
                let own = self.worth_at(place, now.bars[m] + 1) - self.worth_at(place, now.bars[m]);
                // What the bar opens counts for it: the best skill that
                // waits for it, per point it takes to have that skill.
                let opens = mastery
                    .skills
                    .iter()
                    .enumerate()
                    .filter(|(s, node)| {
                        target.skills[m][*s] > now.skills[m][*s] && node.mastery_level() > now.bars[m]
                    })
                    .map(|(s, node)| {
                        let skill = Place {
                            mastery: m,
                            skill: Some(s),
                        };
                        let gain = self.worth_at(skill, target.skills[m][s])
                            - self.worth_at(skill, now.skills[m][s]);
                        let points =
                            target.skills[m][s] - now.skills[m][s] + node.mastery_level() - now.bars[m];
                        gain / points as f32
                    })
                    .fold(0.0, f32::max);
                // The bar a kept skill waits for comes first too.
                let wanted = self.keep.iter().any(|kept| {
                    kept.mastery == m
                        && kept.skill.is_some_and(|s| {
                            target.skills[m][s] > now.skills[m][s]
                                && mastery.skills[s].mastery_level() > now.bars[m]
                        })
                });
                Some(own + opens + if wanted { KEPT_FIRST } else { 0.0 })
            }
            Some(s) => {
                let node = &mastery.skills[s];
                let have = now.skills[m][s];
                if have >= target.skills[m][s]
                    || now.bars[m] < node.mastery_level()
                    || self.base[m][s].is_some_and(|parent| now.skills[m][parent] == 0)
                {
                    return None;
                }
                let own = self.worth_at(place, have + 1) - self.worth_at(place, have);
                // A base skill counts for what hangs on it.
                let hangs = mastery
                    .skills
                    .iter()
                    .enumerate()
                    .filter(|(o, _)| have == 0 && self.base[m][*o] == Some(s) && target.skills[m][*o] > 0)
                    .map(|(o, _)| {
                        let other = Place {
                            mastery: m,
                            skill: Some(o),
                        };
                        self.worth_at(other, target.skills[m][o]) / (target.skills[m][o] + 1) as f32
                    })
                    .fold(0.0, f32::max);
                // What the player wants kept is filled before the rest.
                let wanted = match self.keep.contains(&place) {
                    true => KEPT_FIRST,
                    false => 0.0,
                };
                Some(own + hangs + wanted)
            }
        }
    }

    /// Every place of the build: the bars first, then the skills.
    pub fn places(&self) -> Vec<Place> {
        let mut places = Vec::new();
        for (mastery, tree) in self.masteries.iter().enumerate() {
            places.push(Place { mastery, skill: None });
            places.extend((0..tree.skills.len()).map(|skill| Place {
                mastery,
                skill: Some(skill),
            }));
        }
        places
    }

    /// The helper a point could go to now, with what the point brings: a
    /// skill the build does not end with, that the character can take.
    fn helper(
        &self,
        now: &Allocation,
        target: &Allocation,
        helpers: &Helpers,
        level: u32,
    ) -> Option<(f32, Place)> {
        let mut best: Option<(f32, Place)> = None;
        for (m, mastery) in self.masteries.iter().enumerate() {
            if m > 0 && level < SECOND_MASTERY_LEVEL {
                continue;
            }
            for (s, node) in mastery.skills.iter().enumerate() {
                let place = Place {
                    mastery: m,
                    skill: Some(s),
                };
                let have = now.skills[m][s];
                if target.skills[m][s] > 0
                    || helpers.retired.contains(&place)
                    || helpers.active.is_some_and(|active| active != place)
                    || have >= node.max_level
                    || now.bars[m] < node.mastery_level()
                    || self.base[m][s].is_some_and(|parent| now.skills[m][parent] == 0)
                {
                    continue;
                }
                let mut next = now.clone();
                next.skills[m][s] += 1;
                let worth = self.worth_at(place, have + 1) - self.worth_at(place, have);
                if worth > 0.0 && self.allowed(&next) && best.is_none_or(|(most, _)| worth > most) {
                    best = Some((worth, place));
                }
            }
        }
        best
    }

    /// Spends `count` points, each where the next point is worth most on
    /// the way to the target, or in a helper that brings much more at once.
    fn spend(
        &self,
        now: &mut Allocation,
        target: &Allocation,
        level: u32,
        count: u32,
        mut helpers: Option<&mut Helpers>,
    ) -> Vec<Spend> {
        let mut spend: Vec<Spend> = Vec::new();
        for _ in 0..count {
            let best = self
                .places()
                .into_iter()
                .filter_map(|place| Some((self.next_point(now, target, place, level)?, place)))
                .fold(None, |best: Option<(f32, Place)>, (worth, place)| match best {
                    Some((most, _)) if most >= worth => best,
                    _ => Some((worth, place)),
                });
            let Some((worth, mut place)) = best else {
                break;
            };
            if let Some(helpers) = helpers.as_deref_mut() {
                match self.helper(now, target, helpers, level) {
                    Some((at_once, helper)) if at_once > HELPER_EDGE * worth => {
                        helpers.active = Some(helper);
                        place = helper;
                    }
                    _ => {}
                }
            }
            let total = held(now, place) + 1;
            set(now, place, total);
            note(&mut spend, place, 1, total);
        }
        spend
    }

    /// The bar a mastery needs for the skills that hold points.
    fn bar_needed(&self, allocation: &Allocation, mastery: usize) -> u32 {
        self.masteries[mastery]
            .skills
            .iter()
            .enumerate()
            .filter(|(s, _)| allocation.skills[mastery][*s] > 0)
            .map(|(_, node)| node.mastery_level())
            .max()
            .unwrap_or(0)
    }

    /// True when the allocation holds an exclusive skill.
    fn has_exclusive(&self, allocation: &Allocation) -> bool {
        self.masteries
            .iter()
            .zip(&allocation.skills)
            .any(|(mastery, points)| {
                mastery
                    .skills
                    .iter()
                    .zip(points)
                    .any(|(node, points)| node.exclusive && *points > 0)
            })
    }

    /// The turning point of a level, see [`Build::turn_over`]. An exclusive
    /// skill stays until the one the build ends with has a point: a turn
    /// that leaves the character without one is made again around it.
    fn turn(
        &self,
        now: &mut Allocation,
        target: &Allocation,
        level: u32,
        force: bool,
        helpers: &mut Helpers,
    ) -> (Vec<Spend>, Vec<Spend>) {
        let (before, helped) = (now.clone(), helpers.clone());
        let turned = self.turn_over(now, target, level, force, false, helpers);
        let gap = self.has_exclusive(&before) && self.has_exclusive(target) && !self.has_exclusive(now);
        if force || !gap {
            return turned;
        }
        *now = before;
        *helpers = helped;
        self.turn_over(now, target, level, force, true, helpers)
    }

    /// Takes out what holds more points than the build ends with, where
    /// the build is worth more with these points on the way to the target;
    /// with `force`, wherever the game allows it. With `hold` an exclusive
    /// skill stays unless another one has a point. Returns what came out and
    /// where the points went.
    fn turn_over(
        &self,
        now: &mut Allocation,
        target: &Allocation,
        level: u32,
        force: bool,
        hold: bool,
        helpers: &mut Helpers,
    ) -> (Vec<Spend>, Vec<Spend>) {
        let (mut out, mut put) = (Vec::new(), Vec::new());
        loop {
            // The skills first, the one that brings least per point first;
            // a bar can only come down once its skills are out.
            let mut over: Vec<(f32, Place)> = self
                .places()
                .into_iter()
                .filter(|place| held(now, *place) > held(target, *place))
                .map(|place| {
                    let per_point = self.worth_at(place, held(now, place)) / held(now, place) as f32;
                    (
                        if place.skill.is_some() {
                            per_point
                        } else {
                            f32::MAX
                        },
                        place,
                    )
                })
                .collect();
            over.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut turned = false;
            for (_, place) in over {
                let keep = match place.skill {
                    Some(_) => held(target, place),
                    // A mastery that is taken stays: its first point cannot come out.
                    None => held(target, place)
                        .max(self.bar_needed(now, place.mastery))
                        .max(1),
                };
                if keep >= held(now, place) {
                    continue;
                }
                let mut without = now.clone();
                set(&mut without, place, keep);
                // A skill that others hang on stays while they hold points.
                let hangs = place.skill.is_some_and(|s| {
                    keep == 0
                        && self.masteries[place.mastery]
                            .skills
                            .iter()
                            .enumerate()
                            .any(|(o, _)| {
                                self.base[place.mastery][o] == Some(s) && without.skills[place.mastery][o] > 0
                            })
                });
                if hangs {
                    continue;
                }
                let freed = held(now, place) - keep;
                // Without this skill the points would break no rule any more.
                let in_the_way = !self.allowed(now) && self.allowed(&without);
                let spent = self.spend(&mut without, target, level, freed, None);
                if hold && !in_the_way && self.has_exclusive(now) && !self.has_exclusive(&without) {
                    continue;
                }
                if force || !self.allowed(now) || self.worth(&without) > self.worth(now) {
                    note(&mut out, place, freed, keep);
                    for spend in spent {
                        note(&mut put, spend.place, spend.points, spend.total);
                    }
                    *now = without;
                    helpers.retired.push(place);
                    if helpers.active == Some(place) {
                        helpers.active = None;
                    }
                    turned = true;
                    break;
                }
            }
            if !turned {
                return (out, put);
            }
        }
    }

    /// The way from `start` to `target`: a step for the level the
    /// character has, when there is something to do at once, and one for
    /// every level after it. Each point goes where the next point is worth
    /// most. `unspent` points are there to begin with; `points` says what
    /// each level brings, the entry for level 2 first.
    ///
    /// Points that are spent move only at turning points: when the build
    /// is worth more with them on the way to the target, and at level 100
    /// for what is still in the wrong place. An exclusive skill stays until
    /// the one that replaces it has a point.
    pub fn steps(
        &self,
        start: &Allocation,
        target: &Allocation,
        level: u32,
        unspent: u32,
        points: &[u32],
    ) -> Vec<LevelStep> {
        let mut now = start.clone();
        let mut steps = Vec::new();
        let mut carried = unspent;
        let mut helpers = Helpers::default();
        for reached in level..=MAX_LEVEL {
            let first = reached == level;
            let gained = match first {
                true => 0,
                false => points.get(reached as usize - 2).copied().unwrap_or(0),
            };
            let mut spend = self.spend(&mut now, target, reached, carried + gained, Some(&mut helpers));
            let used: u32 = spend.iter().map(|spent| spent.points).sum();
            carried = carried + gained - used;
            let (mut take_out, put) =
                self.turn(&mut now, target, reached, reached == MAX_LEVEL, &mut helpers);
            for more in put {
                note(&mut spend, more.place, more.points, more.total);
            }
            // A point this level puts in and takes out again never moves.
            for out in &mut take_out {
                if let Some(put) = spend.iter_mut().find(|put| put.place == out.place) {
                    let both = out.points.min(put.points);
                    out.points -= both;
                    put.points -= both;
                    put.total = held(&now, put.place);
                    out.total = put.total - put.points;
                }
            }
            take_out.retain(|out| out.points > 0);
            spend.retain(|put| put.points > 0);
            if first && take_out.is_empty() && spend.is_empty() {
                continue;
            }
            steps.push(LevelStep {
                level: reached,
                take_out,
                spend,
                attribute: match first {
                    true => None,
                    false => self.attributes.get(reached as usize - 2).copied(),
                },
            });
        }
        steps
    }
}

/// The two masteries of a build. `fixed` are the ones the character has
/// and keeps; `named` the ones the player asks for by name. What is still
/// open goes to the masteries whose plan with `points` points is worth
/// most. The mastery that carries more of the build comes first, behind
/// the ones the character has.
pub fn choose<'a>(
    all: &'a [Mastery],
    fixed: &[&'a Mastery],
    named: &[String],
    weights: &Weighting,
    answers: &Answers,
    points: u32,
) -> Result<Vec<&'a Mastery>> {
    let mut chosen: Vec<&Mastery> = fixed.iter().copied().take(2).collect();
    for name in named {
        if chosen.len() == 2 {
            break;
        }
        let Some(mastery) = all
            .iter()
            .find(|mastery| mastery.name.eq_ignore_ascii_case(name.trim()))
        else {
            let known: Vec<&str> = all.iter().map(|mastery| mastery.name.as_str()).collect();
            return Err(Error::Input(format!(
                "masteries: unknown mastery {name}; known: {}",
                known.join(", ")
            )));
        };
        if !chosen.iter().any(|have| have.record == mastery.record) {
            chosen.push(mastery);
        }
    }
    // Every mastery is rated once, whatever pairs it is tried in.
    let rated: Vec<(&str, Rated)> = all
        .iter()
        .map(|mastery| (mastery.record.as_str(), Rated::of(mastery, weights)))
        .collect();
    let made = |masteries: &[&'a Mastery]| {
        let tables = masteries
            .iter()
            .map(|mastery| {
                rated
                    .iter()
                    .find(|(record, _)| *record == mastery.record)
                    .map_or_else(|| Rated::of(mastery, weights), |(_, rated)| rated.clone())
            })
            .collect();
        Build::of(masteries.to_vec(), tables, weights, answers)
    };
    let worth = |masteries: &[&'a Mastery]| {
        let build = made(masteries);
        let target = build.target(&Allocation::empty(masteries), points);
        // What each mastery carries of it, the first one first.
        let parts: Vec<f32> = (0..masteries.len())
            .map(|m| {
                let mut alone = Allocation::empty(masteries);
                alone.bars[m] = target.bars[m];
                alone.skills[m] = target.skills[m].clone();
                build.worth(&alone)
            })
            .collect();
        // The mastery with more of the skills to keep counts as the one
        // that carries more: it is taken first.
        let kept = |m: usize| build.kept().iter().filter(|place| place.mastery == m).count();
        let first = match masteries.len() {
            2 if kept(0) != kept(1) => usize::from(kept(1) > kept(0)),
            2 => usize::from(parts[1] > parts[0]),
            _ => 0,
        };
        (build.kept().len(), build.worth(&target), first)
    };
    let open: Vec<&Mastery> = all
        .iter()
        .filter(|mastery| !chosen.iter().any(|have| have.record == mastery.record))
        .collect();
    // The masteries that hold most of the skills the player wants kept
    // come first, then the ones worth most.
    let mut best: Option<((usize, f32), Vec<&Mastery>)> = None;
    let mut offer = |masteries: Vec<&'a Mastery>| {
        let (kept, total, first) = worth(&masteries);
        let total = (kept, total);
        if best.as_ref().is_none_or(|(most, _)| total > *most) {
            let mut ordered = masteries;
            // Only masteries the character does not have yet change places.
            if fixed.is_empty() && first == 1 {
                ordered.swap(0, 1);
            }
            best = Some((total, ordered));
        }
    };
    let mut pairs: Vec<Vec<&'a Mastery>> = Vec::new();
    match chosen.len() {
        0 => {
            for (n, first) in open.iter().enumerate() {
                for second in &open[n + 1..] {
                    pairs.push(vec![first, second]);
                }
            }
        }
        1 => {
            for second in &open {
                pairs.push(vec![chosen[0], second]);
            }
        }
        _ => pairs.push(chosen.clone()),
    }
    // Among many pairs a rough plan sorts first: the full one, with all
    // its tries, is made for the few that lead.
    if pairs.len() > FULL_PLANS {
        let mut rough: Vec<((usize, f32), Vec<&'a Mastery>)> = pairs
            .into_iter()
            .map(|masteries| {
                let build = made(&masteries);
                let plan = build.rough(&Allocation::empty(&masteries), points);
                ((build.kept().len(), build.worth(&plan)), masteries)
            })
            .collect();
        rough.sort_by(|(a, _), (b, _)| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        rough.truncate(FULL_PLANS);
        pairs = rough.into_iter().map(|(_, masteries)| masteries).collect();
    }
    for masteries in pairs {
        offer(masteries);
    }
    Ok(best.map_or(chosen, |(_, masteries)| masteries))
}

/// The pairs of masteries the full plan is made for when many can be taken.
const FULL_PLANS: usize = 3;

/// The skill points a character has got by `level`.
pub fn points_by(level: u32, points: &[u32]) -> u32 {
    (2..=level.min(MAX_LEVEL))
        .map(|reached| points.get(reached as usize - 2).copied().unwrap_or(0))
        .sum()
}
