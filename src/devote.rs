//! The devotion plan of a build: which stars it ends with, and in which
//! order they are taken, one step for every devotion point.
//!
//! The rules of the game are in [`Sky::valid`]. A constellation asks for
//! affinity while one of its stars is taken, and gives affinity only once
//! all its stars are. So the plan takes helpers early, constellations
//! that are only there for their affinity, and takes them out again when
//! the constellations it wants give that affinity themselves.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "every index comes from the sky, which is walked as it was read"
)]

use crate::devotion::{Affinity, Constellation};
use crate::rate::Weighting;

/// Which stars are taken: per constellation, per star.
pub type Taken = Vec<Vec<bool>>;

/// A star, by the place of its constellation and its own place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StarRef {
    pub constellation: usize,
    pub star: usize,
}

/// What to do when a devotion point comes in. A step that takes stars out
/// is a turning point: their points go into the stars it puts in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevotionStep {
    /// The number of devotion points the character has at this step.
    pub point: u32,
    pub take_out: Vec<StarRef>,
    pub put_in: Vec<StarRef>,
}

fn covers(have: &Affinity, need: &Affinity) -> bool {
    have.iter().zip(need).all(|(have, need)| have >= need)
}

/// What is missing of each kind.
fn short(have: &Affinity, need: &Affinity) -> Affinity {
    let mut short = [0; 5];
    for kind in 0..5 {
        short[kind] = need[kind].saturating_sub(have[kind]);
    }
    short
}

/// What a star is worth to a build, split into what the worth comes from.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StarParts {
    /// The bonuses to the damage of the build.
    pub damage: f32,
    /// What it does for staying alive.
    pub alive: f32,
    /// What its celestial power does.
    pub power: f32,
}

impl StarParts {
    pub fn total(&self) -> f32 {
        self.damage + self.alive + self.power
    }

    /// The parts that are not nothing, as text.
    pub fn text(&self) -> String {
        let named = [
            ("damage bonuses", self.damage),
            ("staying alive", self.alive),
            ("its power", self.power),
        ];
        let parts: Vec<String> = named
            .iter()
            .filter(|(_, worth)| worth.abs() >= 0.05)
            .map(|(name, worth)| format!("{name} {worth:.1}"))
            .collect();
        match parts.is_empty() {
            true => "nothing the answers ask for".to_string(),
            false => parts.join(", "),
        }
    }
}

/// The devotion tree with what each star is worth to a build.
#[derive(Debug, Clone)]
pub struct Sky<'a> {
    pub constellations: &'a [Constellation],
    /// Per constellation and star: what it is worth.
    worth: Vec<Vec<f32>>,
    /// Per constellation and star: what that worth comes from.
    parts: Vec<Vec<StarParts>>,
    /// The most points a character has.
    points: u32,
}

impl<'a> Sky<'a> {
    pub fn new(constellations: &'a [Constellation], weights: &Weighting, points: u32) -> Self {
        let parts: Vec<Vec<StarParts>> = constellations
            .iter()
            .map(|constellation| {
                constellation
                    .stars
                    .iter()
                    .map(|star| StarParts {
                        damage: weights.damage(&star.stats),
                        alive: weights.alive(&star.stats),
                        power: star.power.as_ref().map_or(0.0, |power| {
                            weights.power(
                                &power.stats,
                                power.weapon_damage,
                                power.trigger == crate::devotion::Trigger::LowHealth,
                            )
                        }),
                    })
                    .collect()
            })
            .collect();
        let worth = parts
            .iter()
            .map(|stars| stars.iter().map(StarParts::total).collect())
            .collect();
        Self {
            constellations,
            worth,
            parts,
            points,
        }
    }

    /// No star taken.
    pub fn empty(&self) -> Taken {
        self.constellations
            .iter()
            .map(|c| vec![false; c.stars.len()])
            .collect()
    }

    /// The points that are in stars.
    pub fn held(taken: &Taken) -> u32 {
        taken.iter().flatten().filter(|star| **star).count() as u32
    }

    /// What the taken stars are worth to the build.
    pub fn worth(&self, taken: &Taken) -> f32 {
        let mut worth = 0.0;
        for (c, stars) in taken.iter().enumerate() {
            for (s, star) in stars.iter().enumerate() {
                if *star {
                    worth += self.worth[c][s];
                }
            }
        }
        worth
    }

    /// What these stars of a constellation are worth, split into parts.
    pub fn parts(&self, constellation: usize, stars: impl Iterator<Item = usize>) -> StarParts {
        let mut sum = StarParts::default();
        for star in stars {
            let part = self.parts[constellation][star];
            sum.damage += part.damage;
            sum.alive += part.alive;
            sum.power += part.power;
        }
        sum
    }

    /// What one star is worth to the build.
    pub fn star_worth(&self, star: StarRef) -> f32 {
        self.worth[star.constellation][star.star]
    }

    /// The name of a star: its constellation and its number in it.
    pub fn name(&self, star: StarRef) -> String {
        let constellation = &self.constellations[star.constellation];
        match &constellation.stars[star.star].power {
            Some(power) => format!("{} {} ({})", constellation.name, star.star + 1, power.name),
            None => format!("{} {}", constellation.name, star.star + 1),
        }
    }

    /// The affinity the complete constellations give.
    pub fn affinity(&self, taken: &Taken) -> Affinity {
        let mut sum = [0; 5];
        for (c, stars) in taken.iter().enumerate() {
            if stars.iter().all(|star| *star) {
                for kind in 0..5 {
                    sum[kind] += self.constellations[c].gives[kind];
                }
            }
        }
        sum
    }

    /// True when the game allows these stars together: no more than there
    /// are points, every star hangs on a taken one, and every constellation
    /// with a star has its affinity, from the complete constellations, itself
    /// among them.
    pub fn valid(&self, taken: &Taken) -> bool {
        if Self::held(taken) > self.points {
            return false;
        }
        let affinity = self.affinity(taken);
        taken.iter().enumerate().all(|(c, stars)| {
            let constellation = &self.constellations[c];
            let hang = stars
                .iter()
                .enumerate()
                .all(|(s, star)| !*star || constellation.stars[s].link.is_none_or(|link| stars[link]));
            hang && (!stars.contains(&true) || covers(&affinity, &constellation.requires))
        })
    }

    fn value(&self, constellation: usize) -> f32 {
        self.worth[constellation].iter().sum()
    }

    fn size(&self, set: &[usize]) -> u32 {
        set.iter()
            .map(|c| self.constellations[*c].stars.len() as u32)
            .sum()
    }

    /// What a set of complete constellations still lacks to hold itself.
    fn lacks(&self, set: &[usize]) -> Affinity {
        let mut gives = [0; 5];
        let mut needs = [0; 5];
        for c in set {
            for kind in 0..5 {
                gives[kind] += self.constellations[*c].gives[kind];
                needs[kind] = needs[kind].max(self.constellations[*c].requires[kind]);
            }
        }
        short(&gives, &needs)
    }

    /// True when the plan gets from no star to these stars. Stars that
    /// hold each other at the end can still be out of reach: the helpers
    /// on the way need points too.
    fn reaches(&self, wanted: &Taken) -> bool {
        let empty = self.empty();
        Self::after(&empty, &self.walk(&empty, wanted, 0)) == *wanted
    }

    fn whole(&self, set: &[usize]) -> Taken {
        let mut taken = self.empty();
        for c in set {
            taken[*c].fill(true);
        }
        taken
    }

    /// The set with one more constellation and with what it takes to hold
    /// them all: the constellations that give most of the missing affinity
    /// per star. `None` when the points do not reach.
    fn supported(&self, set: &[usize], more: usize) -> Option<Vec<usize>> {
        let mut set = set.to_vec();
        set.push(more);
        loop {
            if self.size(&set) > self.points {
                return None;
            }
            let lacks = self.lacks(&set);
            if lacks.iter().all(|kind| *kind == 0) {
                return Some(set);
            }
            let filler = (0..self.constellations.len())
                .filter(|c| !set.contains(c))
                .filter_map(|c| Some((self.fills(c, &lacks)?, c)))
                .fold(None, |best: Option<(f32, usize)>, (fill, c)| match best {
                    Some((most, _)) if most >= fill => best,
                    _ => Some((fill, c)),
                })?;
            set.push(filler.1);
        }
    }

    /// How much of the missing affinity a constellation gives per star,
    /// with a little for what it is worth itself.
    fn fills(&self, constellation: usize, lacks: &Affinity) -> Option<f32> {
        let gives = &self.constellations[constellation].gives;
        let covered: u32 = (0..5).map(|kind| gives[kind].min(lacks[kind])).sum();
        let stars = self.constellations[constellation].stars.len() as f32;
        (covered > 0).then(|| (covered as f32 + 0.01 * self.value(constellation)) / stars)
    }

    /// The stars the build ends with. Constellations are added whole, the
    /// one first that brings most per point with all it takes to hold it;
    /// the points left go into single stars.
    pub fn target(&self) -> Taken {
        let mut set: Vec<usize> = Vec::new();
        loop {
            let (worth, size) = (set.iter().map(|c| self.value(*c)).sum::<f32>(), self.size(&set));
            let mut offers: Vec<(f32, Vec<usize>)> = Vec::new();
            for c in 0..self.constellations.len() {
                if set.contains(&c) || self.value(c) <= 0.0 {
                    continue;
                }
                let Some(next) = self.supported(&set, c) else {
                    continue;
                };
                let gain = (next.iter().map(|c| self.value(*c)).sum::<f32>() - worth)
                    / (self.size(&next) - size) as f32;
                if gain > 0.0 {
                    offers.push((gain, next));
                }
            }
            // The best one the plan can get to.
            offers.sort_by(|a, b| b.0.total_cmp(&a.0));
            match offers
                .into_iter()
                .find(|(_, next)| self.reaches(&self.whole(next)))
            {
                Some((_, next)) => set = next,
                None => break,
            }
        }
        let mut taken = self.whole(&set);
        // Single stars for the points that are left.
        let affinity = self.affinity(&taken);
        let mut refused: Vec<StarRef> = Vec::new();
        while Self::held(&taken) < self.points {
            let mut best: Option<(f32, StarRef)> = None;
            for (c, constellation) in self.constellations.iter().enumerate() {
                if !covers(&affinity, &constellation.requires) {
                    continue;
                }
                for (s, star) in constellation.stars.iter().enumerate() {
                    let free = !taken[c][s] && star.link.is_none_or(|link| taken[c][link]);
                    let worth = self.worth[c][s];
                    // The last star of a constellation would change the affinity.
                    let last = taken[c].iter().filter(|star| !**star).count() == 1;
                    let star = StarRef {
                        constellation: c,
                        star: s,
                    };
                    let open = free && !last && !refused.contains(&star);
                    if open && worth > 0.0 && best.is_none_or(|(most, _)| worth > most) {
                        best = Some((worth, star));
                    }
                }
            }
            let Some((_, star)) = best else {
                break;
            };
            taken[star.constellation][star.star] = true;
            if !self.reaches(&taken) {
                taken[star.constellation][star.star] = false;
                refused.push(star);
            }
        }
        taken
    }

    /// The affinity the wanted constellations that are not begun still
    /// wait for, added up.
    fn waiting(&self, now: &Taken, wanted: &Taken) -> u32 {
        let affinity = self.affinity(now);
        (0..self.constellations.len())
            .filter(|c| wanted[*c].contains(&true) && now[*c] != wanted[*c])
            .map(|c| {
                short(&affinity, &self.constellations[c].requires)
                    .iter()
                    .sum::<u32>()
            })
            .sum()
    }

    /// Takes out the stars the build does not end with, a constellation at
    /// a time, where the rest holds without them and nothing the build
    /// still wants waits longer for it. Stars that are worth something
    /// come out when their points do more elsewhere, or with `force`.
    fn take_out(&self, now: &mut Taken, wanted: &Taken, helper: Option<usize>, force: bool) -> Vec<StarRef> {
        let mut out = Vec::new();
        loop {
            let mut any = false;
            for c in 0..self.constellations.len() {
                let stars: Vec<usize> = (0..now[c].len())
                    .filter(|s| now[c][*s] && !wanted[c][*s])
                    .collect();
                // A helper that is not complete yet has not done its work.
                let growing = helper == Some(c) && now[c].contains(&false);
                if stars.is_empty() || growing {
                    continue;
                }
                let mut without = now.clone();
                for s in &stars {
                    without[c][*s] = false;
                }
                let allowed =
                    self.valid(&without) && self.waiting(&without, wanted) <= self.waiting(now, wanted);
                // Stars that are worth something stay until their points
                // do more in the stars the build ends with.
                let pays = || {
                    let mut with = without.clone();
                    let mut next = helper;
                    while Self::held(&with) < Self::held(now) {
                        let Some(star) = self.put_in(&with, wanted, &mut next) else {
                            break;
                        };
                        with[star.constellation][star.star] = true;
                    }
                    self.worth(&with) > self.worth(now)
                };
                let idle = stars.iter().all(|s| self.worth[c][*s] <= 0.0);
                if allowed && (force || idle || pays()) {
                    *now = without;
                    out.extend(stars.into_iter().rev().map(|star| StarRef {
                        constellation: c,
                        star,
                    }));
                    any = true;
                }
            }
            if !any {
                return out;
            }
        }
    }

    /// The best star of a constellation that can be taken next, among the
    /// ones `of` names.
    fn next_star(&self, now: &Taken, c: usize, of: &[bool]) -> Option<StarRef> {
        let constellation = &self.constellations[c];
        (0..constellation.stars.len())
            .filter(|s| of[*s] && !now[c][*s] && constellation.stars[*s].link.is_none_or(|link| now[c][link]))
            .fold(None, |best: Option<usize>, s| match best {
                Some(most) if self.worth[c][most] >= self.worth[c][s] => best,
                _ => Some(s),
            })
            .map(|star| StarRef {
                constellation: c,
                star,
            })
    }

    /// The star the next point goes into. A wanted constellation that is
    /// begun comes first, then the wanted one that has its affinity and
    /// brings most per point, then a helper: the constellation that gives
    /// most of the affinity the nearest wanted one waits for.
    fn put_in(&self, now: &Taken, wanted: &Taken, helper: &mut Option<usize>) -> Option<StarRef> {
        let affinity = self.affinity(now);
        let all: Vec<usize> = (0..self.constellations.len()).collect();
        let open = |c: &usize| wanted[*c].contains(&true) && now[*c] != wanted[*c];
        if let Some(c) = all.iter().copied().filter(open).find(|c| now[*c].contains(&true))
            && let Some(star) = self.next_star(now, c, &wanted[c])
        {
            return Some(star);
        }
        if let Some(c) = *helper {
            let every = vec![true; now[c].len()];
            match self.next_star(now, c, &every) {
                Some(star) => return Some(star),
                None => *helper = None,
            }
        }
        let density = |c: usize| {
            let (mut worth, mut stars) = (0.0, 0.0);
            for s in 0..wanted[c].len() {
                if wanted[c][s] && !now[c][s] {
                    worth += self.worth[c][s];
                    stars += 1.0;
                }
            }
            worth / stars
        };
        // A constellation that holds without the helpers comes before one
        // that leans on them: it is what lets the helpers go.
        let own = {
            let mut own = now.clone();
            for c in 0..own.len() {
                if own[c] != wanted[c] {
                    own[c].fill(false);
                }
            }
            self.affinity(&own)
        };
        let stands = |c: usize| {
            let mut with = own;
            if wanted[c].iter().all(|star| *star) {
                for kind in 0..5 {
                    with[kind] += self.constellations[c].gives[kind];
                }
            }
            covers(&with, &self.constellations[c].requires)
        };
        let ready = all
            .iter()
            .copied()
            .filter(open)
            .filter(|c| covers(&affinity, &self.constellations[*c].requires))
            .fold(None, |best: Option<usize>, c| match best {
                Some(most) if (stands(most), density(most)) >= (stands(c), density(c)) => best,
                _ => Some(c),
            });
        if let Some(c) = ready {
            return self.next_star(now, c, &wanted[c]);
        }
        // Nothing wanted has its affinity: a helper for the nearest one.
        let lack = |c: usize| short(&affinity, &self.constellations[c].requires);
        let near = all
            .iter()
            .copied()
            .filter(open)
            .min_by_key(|c| lack(*c).iter().sum::<u32>())?;
        let lacks = lack(near);
        let free = self.points.saturating_sub(Self::held(now));
        let (_, c) = all
            .iter()
            .copied()
            .filter(|c| !now[*c].contains(&true) && !wanted[*c].contains(&true))
            .filter(|c| covers(&affinity, &self.constellations[*c].requires))
            .filter(|c| self.constellations[*c].stars.len() as u32 <= free)
            .filter_map(|c| Some((self.fills(c, &lacks)?, c)))
            .fold(None, |best: Option<(f32, usize)>, (fill, c)| match best {
                Some((most, _)) if most >= fill => best,
                _ => Some((fill, c)),
            })?;
        *helper = Some(c);
        let every = vec![true; now[c].len()];
        self.next_star(now, c, &every)
    }

    /// The way from `start` to the wanted stars: a step for the points
    /// the character has now, when there is something to do with them, and
    /// one for every point after that. A point whose star lets helpers go
    /// gets a second step that takes them out and spends their points.
    pub fn plan(&self, start: &Taken, wanted: &Taken, have: u32) -> Vec<DevotionStep> {
        let steps = self.walk(start, wanted, have);
        if Self::after(start, &steps) == *wanted {
            return steps;
        }
        // The stars the character holds can stand in the way: the points
        // run out before the helpers can go. Then the first step moves the
        // character onto the way from no star, which gets there.
        let empty = self.empty();
        let fresh = self.walk(&empty, wanted, 0);
        if Self::after(&empty, &fresh) != *wanted {
            return steps;
        }
        let have = have.max(Self::held(start)).min(self.points);
        let later = |fresh: Vec<DevotionStep>| fresh.into_iter().filter(move |step| step.point > have);
        // Where the way from no star stands with the points of now.
        let early: Vec<DevotionStep> = fresh.iter().filter(|step| step.point <= have).cloned().collect();
        let base = Self::after(&empty, &early);
        // The stars both have stay, when the game lets the others go and
        // come one at a time.
        let keep = |c: usize, star: usize| base[c][star];
        let (take_out, left, held) = self.clear(start, &keep);
        let mut now = left;
        let mut put_in: Vec<StarRef> = Vec::new();
        let mut holds = held;
        for star in early.iter().flat_map(|step| step.put_in.iter().copied()) {
            if base[star.constellation][star.star] && !now[star.constellation][star.star] {
                now[star.constellation][star.star] = true;
                holds &= self.valid(&now);
                put_in.push(star);
            }
        }
        if holds && now == base {
            let mut moved = Vec::new();
            if !take_out.is_empty() || !put_in.is_empty() {
                moved.push(DevotionStep {
                    point: have,
                    take_out,
                    put_in,
                });
            }
            moved.extend(later(fresh));
            return moved;
        }
        // If not, all the character holds comes out.
        let (take_out, _, _) = self.clear(start, &|_, _| false);
        // Then the way from no star, as far as the points go now, star
        // by star as it was found: each one holds when it comes.
        let mut moved = Vec::new();
        let mut step = DevotionStep {
            point: have,
            take_out,
            put_in: Vec::new(),
        };
        for early in fresh.iter().filter(|step| step.point <= have) {
            if !early.take_out.is_empty() {
                moved.push(step);
                step = DevotionStep {
                    point: have,
                    take_out: early.take_out.clone(),
                    put_in: Vec::new(),
                };
            }
            step.put_in.extend(early.put_in.iter().copied());
        }
        moved.push(step);
        moved.extend(later(fresh));
        moved
    }

    /// Takes out the stars `keep` does not name, a constellation at a
    /// time and one first that the others hold without. Gives the stars
    /// taken, what is left, and whether the stars held after each one.
    fn clear(&self, start: &Taken, keep: &dyn Fn(usize, usize) -> bool) -> (Vec<StarRef>, Taken, bool) {
        let mut now = start.clone();
        let mut out = Vec::new();
        let mut held = true;
        loop {
            let without = |now: &Taken, c: usize| {
                let mut next = now.clone();
                for star in 0..next[c].len() {
                    next[c][star] &= keep(c, star);
                }
                next
            };
            let goes: Vec<usize> = (0..now.len()).filter(|c| without(&now, *c) != now).collect();
            let Some(c) = goes
                .iter()
                .copied()
                .find(|c| self.valid(&without(&now, *c)))
                .or(goes.first().copied())
            else {
                return (out, now, held);
            };
            let next = without(&now, c);
            for star in (0..now[c].len()).rev() {
                if now[c][star] && !next[c][star] {
                    out.push(StarRef {
                        constellation: c,
                        star,
                    });
                }
            }
            held &= self.valid(&next);
            now = next;
        }
    }

    /// The stars held after these steps.
    fn after(start: &Taken, steps: &[DevotionStep]) -> Taken {
        let mut now = start.clone();
        for step in steps {
            for star in &step.take_out {
                now[star.constellation][star.star] = false;
            }
            for star in &step.put_in {
                now[star.constellation][star.star] = true;
            }
        }
        now
    }

    /// The steps the rules of thumb find; they can end short of the
    /// wanted stars.
    fn walk(&self, start: &Taken, wanted: &Taken, have: u32) -> Vec<DevotionStep> {
        let mut now = start.clone();
        let mut steps = Vec::new();
        let mut helper = None;
        let have = have.max(Self::held(start)).min(self.points);
        for point in have..=self.points {
            // A star put in can free a helper: then the same point gets a
            // second step, the turning point.
            let mut first = true;
            loop {
                let take_out = self.take_out(&mut now, wanted, helper, point == self.points);
                if !first && take_out.is_empty() {
                    break;
                }
                let mut put_in = Vec::new();
                while Self::held(&now) < point {
                    let Some(star) = self.put_in(&now, wanted, &mut helper) else {
                        break;
                    };
                    now[star.constellation][star.star] = true;
                    put_in.push(star);
                }
                if (first && point > have) || !take_out.is_empty() || !put_in.is_empty() {
                    steps.push(DevotionStep {
                        point,
                        take_out,
                        put_in,
                    });
                }
                first = false;
            }
        }
        steps
    }
}
