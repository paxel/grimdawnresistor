//! The skill plan of a build: where its points are at level 100, and in
//! which order they get there, level by level.
//!
//! The plan is made for the bare character: bonus levels from items are
//! not counted, and no skill goes above the most points it takes.

use crate::damage::DamageType;
use crate::rate::Weighting;
use crate::tree::{Mastery, SkillKind};
use crate::wizard::{Answers, Source, Style, Survive};
use crate::{Error, Result};

/// The highest level a character reaches.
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
    damage(answers.damage, 0.3);
    if let Some(second) = answers.second_damage {
        damage(second, 0.1);
    }
    let all = physique + cunning + spirit;
    [physique / all, cunning / all, spirit / all]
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

/// What to do with the points of one level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelStep {
    pub level: u32,
    pub spend: Vec<Spend>,
    /// Where the attribute point of the level goes.
    pub attribute: Attribute,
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
    /// The most skills the build presses to deal damage.
    attacks: usize,
    /// The attribute of each level's point, the one of level 2 first.
    attributes: Vec<Attribute>,
}

impl<'a> Build<'a> {
    pub fn new(masteries: Vec<&'a Mastery>, weights: &Weighting, answers: &Answers) -> Self {
        let bars = masteries
            .iter()
            .map(|mastery| {
                std::iter::once(0.0)
                    .chain(mastery.bar.iter().map(|stats| weights.stats(stats)))
                    .collect()
            })
            .collect();
        let skills = masteries
            .iter()
            .map(|mastery| {
                mastery
                    .skills
                    .iter()
                    .map(|node| {
                        // What hangs on a skill the build cannot use is no use either.
                        let base = node.parent.and_then(|parent| mastery.skills.get(parent));
                        let dead = base.is_some_and(|base| !weights.usable(base));
                        (0..=node.max_level)
                            .map(|level| if dead { 0.0 } else { weights.skill(node, level) })
                            .collect()
                    })
                    .collect()
            })
            .collect();
        Self {
            masteries,
            bars,
            skills,
            attacks: match answers.style {
                Style::Few => 2,
                Style::Many => 6,
            },
            attributes: attributes(attribute_shares(answers)),
        }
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

    fn worth_at(&self, place: Place, points: u32) -> f32 {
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
    /// bars high enough, base skills there, one exclusive skill, and no
    /// more attacks than the play style wants.
    fn allowed(&self, allocation: &Allocation) -> bool {
        let mut exclusive = 0;
        let mut attacks = 0;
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
                if node
                    .parent
                    .is_some_and(|parent| allocation.skills[m][parent] == 0)
                {
                    return false;
                }
                exclusive += usize::from(node.exclusive);
                attacks += usize::from(node.kind == SkillKind::Attack);
            }
        }
        exclusive <= 1 && attacks <= self.attacks
    }

    /// The allocation with `levels` more points in a skill, and with what
    /// that asks for: the bar high enough and a point in its base skill.
    fn with(&self, allocation: &Allocation, mastery: usize, skill: usize, levels: u32) -> Allocation {
        let mut next = allocation.clone();
        let node = &self.masteries[mastery].skills[skill];
        next.skills[mastery][skill] += levels;
        let mut bar = node.mastery_level();
        if let Some(parent) = node.parent {
            let base = &self.masteries[mastery].skills[parent];
            if next.skills[mastery][parent] == 0 {
                next.skills[mastery][parent] = 1;
            }
            bar = bar.max(base.mastery_level());
        }
        next.bars[mastery] = next.bars[mastery].max(bar);
        next
    }

    /// Where `points` points serve the build best. Starts from `start` and
    /// adds, again and again, the step that brings most per point: more
    /// levels of a skill with all it asks for, or a point in a bar.
    pub fn target(&self, start: &Allocation, points: u32) -> Allocation {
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
                Some(own + opens)
            }
            Some(s) => {
                let node = &mastery.skills[s];
                let have = now.skills[m][s];
                if have >= target.skills[m][s]
                    || now.bars[m] < node.mastery_level()
                    || node.parent.is_some_and(|parent| now.skills[m][parent] == 0)
                {
                    return None;
                }
                let own = self.worth_at(place, have + 1) - self.worth_at(place, have);
                // A base skill counts for what hangs on it.
                let hangs = mastery
                    .skills
                    .iter()
                    .enumerate()
                    .filter(|(o, other)| have == 0 && other.parent == Some(s) && target.skills[m][*o] > 0)
                    .map(|(o, _)| {
                        let other = Place {
                            mastery: m,
                            skill: Some(o),
                        };
                        self.worth_at(other, target.skills[m][o]) / (target.skills[m][o] + 1) as f32
                    })
                    .fold(0.0, f32::max);
                Some(own + hangs)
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

    /// The way from `start` to `target`, one step for every level after
    /// `level`: each point goes where the next point is worth most.
    /// `unspent` points are there to begin with and go into the first
    /// step; `points` says what each level brings, the entry for level 2
    /// first.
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
        for reached in level + 1..=MAX_LEVEL {
            let gained = points.get(reached as usize - 2).copied().unwrap_or(0);
            let mut spend: Vec<Spend> = Vec::new();
            for _ in 0..carried + gained {
                let best = self
                    .places()
                    .into_iter()
                    .filter_map(|place| Some((self.next_point(&now, target, place, reached)?, place)))
                    .fold(None, |best: Option<(f32, Place)>, (worth, place)| match best {
                        Some((most, _)) if most >= worth => best,
                        _ => Some((worth, place)),
                    });
                let Some((_, place)) = best else {
                    break;
                };
                let total = match place.skill {
                    Some(skill) => {
                        now.skills[place.mastery][skill] += 1;
                        now.skills[place.mastery][skill]
                    }
                    None => {
                        now.bars[place.mastery] += 1;
                        now.bars[place.mastery]
                    }
                };
                match spend.iter_mut().find(|spent| spent.place == place) {
                    Some(spent) => {
                        spent.points += 1;
                        spent.total = total;
                    }
                    None => spend.push(Spend {
                        place,
                        points: 1,
                        total,
                    }),
                }
            }
            let used: u32 = spend.iter().map(|spent| spent.points).sum();
            carried = carried + gained - used;
            steps.push(LevelStep {
                level: reached,
                spend,
                attribute: self
                    .attributes
                    .get(reached as usize - 2)
                    .copied()
                    .unwrap_or(Attribute::Physique),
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
    let worth = |masteries: &[&'a Mastery]| {
        let build = Build::new(masteries.to_vec(), weights, answers);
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
        (build.worth(&target), parts)
    };
    let open: Vec<&Mastery> = all
        .iter()
        .filter(|mastery| !chosen.iter().any(|have| have.record == mastery.record))
        .collect();
    let mut best: Option<(f32, Vec<&Mastery>)> = None;
    let mut offer = |masteries: Vec<&'a Mastery>| {
        let (total, parts) = worth(&masteries);
        if best.as_ref().is_none_or(|(most, _)| total > *most) {
            let mut ordered = masteries;
            // Only masteries the character does not have yet change places.
            if fixed.is_empty() && parts.len() == 2 && parts[1] > parts[0] {
                ordered.swap(0, 1);
            }
            best = Some((total, ordered));
        }
    };
    match chosen.len() {
        0 => {
            for (n, first) in open.iter().enumerate() {
                for second in &open[n + 1..] {
                    offer(vec![first, second]);
                }
            }
        }
        1 => {
            for second in &open {
                offer(vec![chosen[0], second]);
            }
        }
        _ => offer(chosen.clone()),
    }
    Ok(best.map_or(chosen, |(_, masteries)| masteries))
}

/// The skill points a character has got by `level`.
pub fn points_by(level: u32, points: &[u32]) -> u32 {
    (2..=level.min(MAX_LEVEL))
        .map(|reached| points.get(reached as usize - 2).copied().unwrap_or(0))
        .sum()
}
