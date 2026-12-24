//! The search for the best set.
//!
//! Every slot gets one item of the pool or stays empty. The goals are
//! compared lexicographically; which one comes first is the mode. The search
//! is a depth-first branch and bound: a branch is cut as soon as even the
//! best items still to come cannot beat the best set found so far.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::damage::DamageGoal;
use crate::item::{AttributeBonus, Attributes, Item, ItemKind, Slot, Stats};
use crate::pool::{Location, Pool};
use crate::resist::{ResistGoal, ResistValue};
use crate::skills::SkillGoal;
use crate::{Error, Result};

/// Which goal is optimised fully; the other one only breaks ties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Resistances first, damage second.
    #[default]
    ResistFirst,
    /// Damage first, resistances second.
    DamageFirst,
    /// Levels of the character's skills first, then resistances, then damage.
    SkillsFirst,
}

impl Mode {
    /// `resist`, `damage` or `skills`.
    pub fn parse(name: &str) -> Result<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "resist" | "resistances" => Ok(Self::ResistFirst),
            "damage" | "dps" => Ok(Self::DamageFirst),
            "skills" | "skill" => Ok(Self::SkillsFirst),
            _ => Err(Error::Input(format!(
                "unknown mode {name}; known: resist, damage, skills"
            ))),
        }
    }
}

/// How the two hands are used. The build decides this, not the optimizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponSetup {
    /// A one-handed weapon and a shield.
    Shield,
    /// A one-handed weapon and a caster off-hand.
    OffHand,
    /// One weapon for both hands.
    TwoHand,
    /// Two one-handed weapons.
    Dual,
}

impl WeaponSetup {
    /// The setup of that name.
    pub fn parse(name: &str) -> Result<Self> {
        match name
            .trim()
            .to_ascii_lowercase()
            .replace(['-', '_', ' '], "")
            .as_str()
        {
            "shield" => Ok(Self::Shield),
            "offhand" | "focus" => Ok(Self::OffHand),
            "twohand" | "2h" => Ok(Self::TwoHand),
            "dual" | "dualwield" => Ok(Self::Dual),
            _ => Err(Error::Input(format!(
                "unknown weapon setup {name}; known: shield, offhand, two-hand, dual"
            ))),
        }
    }

    /// The name used in options and output.
    pub fn name(self) -> &'static str {
        match self {
            Self::Shield => "shield",
            Self::OffHand => "offhand",
            Self::TwoHand => "two-hand",
            Self::Dual => "dual",
        }
    }
}

/// The kinds of items each hand may hold. The search swaps only within them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hands {
    pub main: Vec<ItemKind>,
    pub off: Vec<ItemKind>,
}

impl Hands {
    /// The hands for a given setup, or for what the character holds now when
    /// none is given. Melee stays melee and ranged stays ranged, by the
    /// weapon in the main hand; with empty hands and no setup, hands stay empty.
    pub fn of(setup: Option<WeaponSetup>, pool: &Pool) -> Self {
        let held = |slot: Slot| pool.equipped(slot).map(|i| i.item.kind);
        let (main, off) = (held(Slot::MainHand), held(Slot::OffHand));
        let ranged = matches!(main, Some(ItemKind::Ranged1h | ItemKind::Ranged2h));
        let melee = matches!(main, Some(ItemKind::OneHand | ItemKind::TwoHand));
        let pick = |melee_kind: ItemKind, ranged_kind: ItemKind| match (melee, ranged) {
            (true, _) => vec![melee_kind],
            (_, true) => vec![ranged_kind],
            _ => vec![melee_kind, ranged_kind],
        };
        let one_hand = pick(ItemKind::OneHand, ItemKind::Ranged1h);
        let setup = setup.or(match (main, off) {
            (Some(ItemKind::TwoHand | ItemKind::Ranged2h), _) => Some(WeaponSetup::TwoHand),
            (_, Some(ItemKind::Shield)) => Some(WeaponSetup::Shield),
            (_, Some(ItemKind::Focus)) => Some(WeaponSetup::OffHand),
            (_, Some(ItemKind::OneHand | ItemKind::Ranged1h)) => Some(WeaponSetup::Dual),
            _ => None,
        });
        match setup {
            Some(WeaponSetup::Shield) => Self {
                main: one_hand,
                off: vec![ItemKind::Shield],
            },
            Some(WeaponSetup::OffHand) => Self {
                main: one_hand,
                off: vec![ItemKind::Focus],
            },
            Some(WeaponSetup::TwoHand) => Self {
                main: pick(ItemKind::TwoHand, ItemKind::Ranged2h),
                off: Vec::new(),
            },
            Some(WeaponSetup::Dual) => {
                // Two weapons are both melee or both ranged.
                let kind = if ranged {
                    ItemKind::Ranged1h
                } else {
                    ItemKind::OneHand
                };
                Self {
                    main: vec![kind],
                    off: vec![kind],
                }
            }
            // A single one-handed weapon and nothing else: the free hand may take either.
            None if main.is_some() => Self {
                main: one_hand,
                off: vec![ItemKind::Shield, ItemKind::Focus],
            },
            None => Self::default(),
        }
    }

    /// The slots an item of this kind may go into.
    fn slots(&self, kind: ItemKind) -> Vec<Slot> {
        let mut slots = Vec::new();
        if self.main.contains(&kind) {
            slots.push(Slot::MainHand);
        }
        if self.off.contains(&kind) {
            slots.push(Slot::OffHand);
        }
        slots
    }
}

/// Parses `ring1,relic`: a list of slots.
pub fn parse_slots(text: &str) -> Result<Vec<Slot>> {
    let mut slots = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let slot = Slot::parse(part).ok_or_else(|| {
            let known: Vec<&str> = Slot::ALL.iter().map(|s| s.name()).collect();
            Error::Input(format!("unknown slot {part}; known: {}", known.join(", ")))
        })?;
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    Ok(slots)
}

/// Two scores closer than this count as equal.
const EPSILON: f32 = 1e-3;

/// How good a set is.
#[derive(Debug, Clone, PartialEq)]
pub struct Evaluation {
    /// Every counted resistance with its value and cap.
    pub resistances: Vec<ResistValue>,
    /// Points missing up to cap plus overcap buffer, over all counted resistances.
    pub missing: f32,
    /// The resistance points that count: each value up to its cap plus buffer.
    /// This is what the search maximises; with equal caps it is the same as
    /// minimising `missing`, and a raised cap never makes a set look worse.
    pub counted: f32,
    /// The weighted damage sum.
    pub damage: f32,
    /// The bonus levels to each skill of the skill goal, before any limit.
    pub skill_levels: Vec<f32>,
    /// The weighted sum of the bonus levels that count.
    pub skills: f32,
}

/// The character the set is for, without any item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wearer {
    pub level: u32,
    /// Attributes from the savegame, masteries, passive skills and devotions.
    pub attributes: AttributeBonus,
}

impl Wearer {
    /// A wearer every item fits.
    pub fn unrestricted() -> Self {
        Self {
            level: u32::MAX,
            attributes: AttributeBonus {
                flat: [f32::INFINITY; 3],
                percent: [0.0; 3],
            },
        }
    }
}

/// Requirements are whole numbers; this absorbs rounding in the sums.
const ATTRIBUTE_SLACK: f32 = 1e-3;

/// What to optimise.
#[derive(Debug, Clone)]
pub struct Problem<'a> {
    pub pool: &'a Pool,
    pub resist: &'a ResistGoal,
    pub damage: &'a DamageGoal,
    /// The skills whose levels count; they come first in the skills mode.
    pub skills: &'a SkillGoal,
    /// Who has to be able to wear the set.
    pub wearer: Wearer,
    /// What each hand may hold.
    pub hands: Hands,
    /// Slots the search must leave as they are.
    pub locked: Vec<Slot>,
    pub mode: Mode,
    /// Whether a loose component may take the place of an inserted one.
    pub replace_components: bool,
    /// How long the search may run before it returns the best set so far.
    pub time_limit: Duration,
}

/// How often the set is searched again with its components in place.
const MAX_ROUNDS: usize = 8;

/// Stands for the record of a component that the advice puts into an item.
const INSERTED: &str = "inserted by advice";

/// The result of a search.
#[derive(Debug, Clone)]
pub struct Solution {
    /// The chosen item per slot, as an index into the pool. A slot that is
    /// missing stays empty.
    pub slots: BTreeMap<Slot, usize>,
    /// Loose components to put into sockets of the chosen items, as
    /// indices into the components of the pool. Counted in the evaluation.
    pub components: BTreeMap<Slot, usize>,
    pub evaluation: Evaluation,
    /// False when the time limit ended the search before the optimum was
    /// proven, or when a craft had to be left out, see `materials_short`.
    pub proven_optimal: bool,
    /// True when the best set asked for more materials than the storage
    /// holds for all its crafts together, and was searched again without one.
    pub materials_short: bool,
}

/// The values of one item in the dimensions the search works with.
#[derive(Debug, Clone)]
struct Candidate {
    /// Index into the pool.
    index: usize,
    gain: Vec<f32>,
    cap_gain: Vec<f32>,
    damage: f32,
    /// The bonus levels to each skill of the skill goal.
    skill: Vec<f32>,
    /// The attributes the item asks for.
    needs: Attributes,
    /// The attributes the item gives.
    bonus: AttributeBonus,
    /// Number of the item's set in the search and of its base item among the
    /// pieces of that set.
    piece: Option<(usize, usize)>,
}

/// The sets of the pool as the search sees them.
#[derive(Default)]
struct Sets<'a> {
    names: Vec<&'a str>,
    /// Per set, the bonus for 0, 1, 2, … different pieces.
    tiers: Vec<Vec<Candidate>>,
    /// Per set, the base items seen so far; the position is the piece number.
    bases: Vec<Vec<&'a str>>,
}

/// Slots that take the same items, such as the two rings.
#[derive(Debug, Clone)]
struct Group {
    slots: Vec<Slot>,
    candidates: Vec<Candidate>,
}

impl<'a> Problem<'a> {
    fn candidate(&self, index: usize, sets: &mut Sets<'a>) -> Candidate {
        let item = &self.pool.items[index].item;
        let mut candidate = self.values(&item.stats);
        candidate.index = index;
        candidate.needs = item.requirements.attributes;
        if let Some(name) = &item.set
            && let Some(bonus) = self.pool.sets.get(name)
        {
            let set = match sets.names.iter().position(|n| n == name) {
                Some(set) => set,
                None => {
                    let mut tiers = vec![self.values(&Stats::default())];
                    tiers.extend(bonus.tiers.iter().map(|stats| self.values(stats)));
                    sets.names.push(name);
                    sets.tiers.push(tiers);
                    sets.bases.push(Vec::new());
                    sets.names.len() - 1
                }
            };
            let base = item.saved.base.as_str();
            let bases = &mut sets.bases[set];
            let piece = match bases.iter().position(|b| b.eq_ignore_ascii_case(base)) {
                Some(piece) => piece,
                None => {
                    bases.push(base);
                    bases.len() - 1
                }
            };
            candidate.piece = Some((set, piece));
        }
        candidate
    }

    /// Summed item values in the dimensions of the search.
    fn values(&self, stats: &Stats) -> Candidate {
        Candidate {
            index: usize::MAX,
            gain: self
                .resist
                .resistances
                .iter()
                .map(|r| self.resist.gain(*r, stats))
                .collect(),
            cap_gain: self
                .resist
                .resistances
                .iter()
                .map(|r| self.resist.cap_gain(*r, stats))
                .collect(),
            damage: self.damage.score(stats),
            skill: self.skills.levels(stats),
            needs: [0.0; 3],
            bonus: AttributeBonus::of(stats),
            piece: None,
        }
    }

    /// True when the wearer meets the level and attribute requirements of
    /// every item of the set, the attributes the set itself gives counted in.
    pub fn wearable(&self, chosen: &[usize]) -> bool {
        let items: Vec<&Item> = chosen.iter().map(|i| &self.pool.items[*i].item).collect();
        let mut bonus = self.wearer.attributes;
        for item in &items {
            bonus.add(&AttributeBonus::of(&item.stats));
        }
        bonus.add(&AttributeBonus::of(&self.pool.set_stats(chosen)));
        let total = bonus.total();
        items.iter().all(|item| {
            item.requirements.level <= self.wearer.level
                && (0..3).all(|n| item.requirements.attributes[n] <= total[n] + ATTRIBUTE_SLACK)
        })
    }

    /// The slots the search decides, grouped, and the items that stay as they are.
    fn plan(&self, excluded: &[usize]) -> (Vec<Group>, Vec<Candidate>, Sets<'a>) {
        let mut sets = Sets::default();
        let mut groups: Vec<Group> = Vec::new();
        for (index, entry) in self.pool.items.iter().enumerate() {
            if excluded.contains(&index) {
                continue;
            }
            let kind = entry.item.kind;
            let slots = if kind.is_hand() {
                self.hands.slots(kind)
            } else {
                kind.gear_slots().to_vec()
            };
            if slots.is_empty() || entry.item.requirements.level > self.wearer.level {
                continue;
            }
            match groups.iter_mut().find(|g| g.slots == slots) {
                Some(group) => group.candidates.push(self.candidate(index, &mut sets)),
                None => groups.push(Group {
                    slots,
                    candidates: vec![self.candidate(index, &mut sets)],
                }),
            }
        }
        // A locked slot keeps what is worn there, or stays empty. Its item
        // still counts, but is no candidate for any other slot.
        let mut fixed = Vec::new();
        for slot in &self.locked {
            if let Some(index) = self
                .pool
                .items
                .iter()
                .position(|i| i.location == Location::Equipped(*slot))
            {
                fixed.push(self.candidate(index, &mut sets));
                for group in &mut groups {
                    group.candidates.retain(|c| c.index != index);
                }
            }
            for group in &mut groups {
                group.slots.retain(|s| s != slot);
            }
        }
        groups.retain(|g| !g.slots.is_empty());
        (groups, fixed, sets)
    }

    /// Rates a set given as pool indices.
    pub fn evaluate(&self, chosen: &[usize]) -> Evaluation {
        self.rate(chosen, &[])
    }

    /// Rates a set; `socketed` gives the values of the items (pool indices)
    /// that get a loose component, see [`Self::with_component`].
    fn rate(&self, chosen: &[usize], socketed: &[(usize, Stats)]) -> Evaluation {
        let set_stats = self.pool.set_stats(chosen);
        let items: Vec<&Stats> = chosen
            .iter()
            .map(|i| match socketed.iter().find(|(item, _)| item == i) {
                Some((_, stats)) => stats,
                None => &self.pool.items[*i].item.stats,
            })
            .chain([&set_stats])
            .collect();
        let resistances: Vec<ResistValue> = self
            .resist
            .resistances
            .iter()
            .map(|resistance| ResistValue {
                resistance: *resistance,
                value: self.resist.start(*resistance)
                    + items
                        .iter()
                        .map(|i| self.resist.gain(*resistance, i))
                        .sum::<f32>(),
                cap: crate::resist::BASE_CAP
                    + items
                        .iter()
                        .map(|i| self.resist.cap_gain(*resistance, i))
                        .sum::<f32>(),
            })
            .collect();
        let limit = |v: &ResistValue| v.cap + self.resist.overcap;
        let mut skill_levels = vec![0.0; self.skills.skills.len()];
        for item in &items {
            for (sum, level) in skill_levels.iter_mut().zip(self.skills.levels(item)) {
                *sum += level;
            }
        }
        Evaluation {
            missing: resistances.iter().map(|v| (limit(v) - v.value).max(0.0)).sum(),
            counted: resistances.iter().map(|v| v.value.min(limit(v))).sum(),
            damage: items.iter().map(|i| self.damage.score(i)).sum(),
            skills: self.skills.score(&skill_levels),
            skill_levels,
            resistances,
        }
    }

    /// The scores of a set by goal, the first goal of the mode first.
    fn ordered(&self, evaluation: &Evaluation) -> Score {
        self.order(evaluation.counted, evaluation.damage, evaluation.skills)
    }

    fn order(&self, counted: f32, damage: f32, skills: f32) -> Score {
        match self.mode {
            Mode::ResistFirst => [counted, damage, 0.0],
            Mode::DamageFirst => [damage, counted, 0.0],
            Mode::SkillsFirst => [skills, counted, damage],
        }
    }

    /// Rates what the character wears now.
    pub fn evaluate_current(&self) -> Evaluation {
        let worn: Vec<usize> = self
            .pool
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i.location, Location::Equipped(_)))
            .map(|(index, _)| index)
            .collect();
        self.evaluate(&worn)
    }

    /// Searches the best set.
    pub fn solve(&self) -> Solution {
        // The search chooses the items, the components come after it. They
        // can change which items are best, so the set is searched again with
        // them in place until a round changes nothing: advice that was
        // followed must not lead to new advice.
        let mut solution = self.solve_round();
        for _ in 0..MAX_ROUNDS {
            // Always from the pool as it is: a component of an item that a
            // later round takes off again is free for another socket.
            let pool = applied(self.pool, &solution);
            let next = Problem {
                pool: &pool,
                ..self.clone()
            }
            .solve_round();
            let settled = next.components.is_empty()
                && next
                    .slots
                    .iter()
                    .all(|(slot, index)| pool.items[*index].location == Location::Equipped(*slot));
            let mut components = solution.components;
            components.retain(|slot, _| next.slots.get(slot) == solution.slots.get(slot));
            components.extend(next.components.iter().map(|(slot, number)| (*slot, *number)));
            solution = Solution {
                components,
                proven_optimal: solution.proven_optimal && next.proven_optimal,
                materials_short: solution.materials_short || next.materials_short,
                ..next
            };
            if settled {
                break;
            }
        }
        solution
    }

    /// One search with the components for its result.
    fn solve_round(&self) -> Solution {
        // Every crafted item fits the material storage on its own; when the
        // chosen ones do not fit together, one is left out and the search
        // starts again.
        let mut excluded = Vec::new();
        loop {
            let mut solution = self.solve_without(&excluded);
            match self.unaffordable(&solution.slots) {
                Some(index) => excluded.push(index),
                None => {
                    if !excluded.is_empty() {
                        solution.proven_optimal = false;
                        solution.materials_short = true;
                    }
                    return solution;
                }
            }
        }
    }

    /// The first chosen crafted item that the material storage no longer
    /// covers after the crafts before it.
    fn unaffordable(&self, slots: &BTreeMap<Slot, usize>) -> Option<usize> {
        let mut stock = self.pool.stock.clone();
        for index in slots.values() {
            for (record, count) in self.pool.items[*index].location.needs() {
                match stock.get_mut(record) {
                    Some(stored) if *stored >= count => *stored -= count,
                    _ => return Some(*index),
                }
            }
        }
        None
    }

    fn solve_without(&self, excluded: &[usize]) -> Solution {
        let (mut groups, fixed, sets) = self.plan(excluded);
        let key = |c: &Candidate| match self.mode {
            Mode::ResistFirst => c.gain.iter().sum::<f32>(),
            Mode::DamageFirst => c.damage,
            Mode::SkillsFirst => self
                .skills
                .skills
                .iter()
                .zip(&c.skill)
                .map(|(skill, level)| skill.weight * level)
                .sum(),
        };
        // What is worn in a slot the search decides, before anything is dropped.
        let mut worn: Vec<(Slot, usize)> = Vec::new();
        for group in &groups {
            for candidate in &group.candidates {
                if let Location::Equipped(slot) = self.pool.items[candidate.index].location
                    && group.slots.contains(&slot)
                {
                    worn.push((slot, candidate.index));
                }
            }
        }
        for group in &mut groups {
            drop_dominated(group);
            // Promising items first: the earlier a good set is found, the more is cut.
            group.candidates.sort_by(|a, b| key(b).total_cmp(&key(a)));
        }
        // The slots where most is at stake come first: their items decide
        // early what the rest can still reach and what the character can wear.
        let stake = |g: &Group| g.candidates.first().map_or(0.0, key);
        groups.sort_by(|a, b| stake(b).total_cmp(&stake(a)));

        // With damage first, a set can only tie the best damage with the items
        // of each group that deal the most; the bound on the resistances of
        // such a set looks at those alone.
        let tight: Option<Vec<Group>> =
            (self.mode == Mode::DamageFirst).then(|| groups.iter().map(top_damage).collect());
        let mut search = Search::new(self, &groups, tight.as_deref(), &fixed, sets.tiers);
        search.run();
        let mut slots = BTreeMap::new();
        for item in &fixed {
            if let Location::Equipped(slot) = self.pool.items[item.index].location {
                slots.insert(slot, item.index);
            }
        }
        for (slot, pick) in search.steps.iter().map(|s| s.slot).zip(&search.best_picks) {
            if let Some(index) = pick {
                slots.insert(slot, *index);
            }
        }
        keep_worn_in_place(self.pool, &groups, &mut slots);
        self.keep_equal_worn(&worn, &mut slots);
        self.prefer_owned(excluded, &mut slots);
        let chosen: Vec<usize> = slots.values().copied().collect();
        let components = self.fill_sockets(&slots);
        Solution {
            evaluation: self.rate(&chosen, &self.socketed(&slots, &components)),
            slots,
            components,
            proven_optimal: !search.timed_out,
            materials_short: false,
        }
    }
}

impl Problem<'_> {
    /// Puts a worn item back wherever that costs nothing: a swap or an empty
    /// slot that brings neither goal forward is no advice worth following.
    fn keep_equal_worn(&self, worn: &[(Slot, usize)], slots: &mut BTreeMap<Slot, usize>) {
        let score = |slots: &BTreeMap<Slot, usize>| self.socketed_score(slots);
        loop {
            let mut changed = false;
            for (slot, index) in worn {
                if slots.get(slot) == Some(index) || slots.values().any(|i| i == index) {
                    continue;
                }
                let Some(now) = score(slots) else {
                    return;
                };
                let mut with = slots.clone();
                with.insert(*slot, *index);
                if score(&with).is_some_and(|s| no_worse(s, now)) {
                    *slots = with;
                    changed = true;
                }
            }
            if !changed {
                return;
            }
        }
    }

    /// The goals of a set with the components its sockets can take: a new
    /// item with a free socket may be the better one for that alone. `None`
    /// when the character cannot wear the set.
    fn socketed_score(&self, slots: &BTreeMap<Slot, usize>) -> Option<Score> {
        let chosen: Vec<usize> = slots.values().copied().collect();
        let e = self.rate(&chosen, &self.socketed(slots, &self.fill_sockets(slots)));
        self.wearable(&chosen).then_some(self.ordered(&e))
    }

    /// Replaces a crafted item by one that is there already wherever that
    /// costs nothing: crafting takes materials and iron.
    fn prefer_owned(&self, excluded: &[usize], slots: &mut BTreeMap<Slot, usize>) {
        let crafted = |index: usize| matches!(self.pool.items[index].location, Location::Craft { .. });
        let places: Vec<(Slot, usize)> = slots
            .iter()
            .map(|(slot, index)| (*slot, *index))
            .filter(|(_, index)| crafted(*index))
            .collect();
        for (slot, index) in places {
            let Some(now) = self.socketed_score(slots) else {
                return;
            };
            let kind = self.pool.items[index].item.kind;
            for (other, entry) in self.pool.items.iter().enumerate() {
                if entry.item.kind != kind
                    || crafted(other)
                    || excluded.contains(&other)
                    || slots.values().any(|i| *i == other)
                    || self
                        .locked
                        .iter()
                        .any(|s| entry.location == Location::Equipped(*s))
                {
                    continue;
                }
                let mut with = slots.clone();
                with.insert(slot, other);
                if self.socketed_score(&with).is_some_and(|s| no_worse(s, now)) {
                    *slots = with;
                    break;
                }
            }
        }
    }

    /// The values of an item of the pool once the loose component `number`
    /// sits in it, in place of what it holds now. Item and component are
    /// rated as one, the way the next run sees them when the advice was
    /// followed: ranges of flat damage do not add up piece by piece.
    fn with_component(&self, item: usize, number: usize) -> Stats {
        let item = &self.pool.items[item].item;
        let mut stats = item.stats.clone();
        for (field, amount) in item.inserted.iter() {
            stats.add(field, -amount);
        }
        stats.add_all(&self.pool.components[number].component.stats);
        stats
    }

    /// The items that `filled` puts a loose component into, with their new values.
    fn socketed(&self, slots: &BTreeMap<Slot, usize>, filled: &BTreeMap<Slot, usize>) -> Vec<(usize, Stats)> {
        filled
            .iter()
            .filter_map(|(slot, number)| {
                let item = *slots.get(slot)?;
                Some((item, self.with_component(item, *number)))
            })
            .collect()
    }

    /// Picks loose components for the sockets of a chosen set: again and
    /// again the one that improves the set most, until none does. Sockets
    /// that hold a component are only touched when replacing is allowed.
    /// Each component is used at most as often as the pool holds it. This
    /// comes after the search and is not part of what the search proves.
    fn fill_sockets(&self, slots: &BTreeMap<Slot, usize>) -> BTreeMap<Slot, usize> {
        let chosen: Vec<usize> = slots.values().copied().collect();
        let score = |socketed: &[(usize, Stats)]| self.ordered(&self.rate(&chosen, socketed));
        let mut left: Vec<u32> = self.pool.components.iter().map(|c| c.count).collect();
        // The material storage is one budget for all that is taken or crafted.
        let mut stock = self.pool.stock.clone();
        for index in &chosen {
            for (record, count) in self.pool.items[*index].location.needs() {
                if let Some(stored) = stock.get_mut(record) {
                    *stored = stored.saturating_sub(count);
                }
            }
        }
        let mut filled: BTreeMap<Slot, usize> = BTreeMap::new();
        let mut socketed: Vec<(usize, Stats)> = Vec::new();
        let mut current = score(&socketed);
        loop {
            let mut best: Option<(Slot, usize, Score)> = None;
            for (slot, index) in slots {
                let item = &self.pool.items[*index].item;
                if (!item.saved.component.is_empty() && !self.replace_components)
                    || filled.contains_key(slot)
                    || self.locked.contains(slot)
                {
                    continue;
                }
                for (number, loose) in self.pool.components.iter().enumerate() {
                    let component = &loose.component;
                    if left[number] == 0
                        || component.level_requirement > self.wearer.level
                        || !component.fits.contains(&item.component_slot)
                        || !covers(&stock, &loose.needs)
                    {
                        continue;
                    }
                    socketed.push((*index, self.with_component(*index, number)));
                    let with = score(&socketed);
                    socketed.pop();
                    if better(with, best.map_or(current, |b| b.2)) {
                        best = Some((*slot, number, with));
                    }
                }
            }
            let Some((slot, number, with)) = best else {
                return filled;
            };
            filled.insert(slot, number);
            socketed.push((slots[&slot], self.with_component(slots[&slot], number)));
            left[number] -= 1;
            for (record, count) in &self.pool.components[number].needs {
                if let Some(stored) = stock.get_mut(record) {
                    *stored -= count;
                }
            }
            current = with;
        }
    }
}

/// The pool as it is once the advice of `solution` was followed: the chosen
/// items are worn, the components sit in them, the materials are spent.
fn applied(pool: &Pool, solution: &Solution) -> Pool {
    let mut next = pool.clone();
    let spend = |stock: &mut BTreeMap<String, u32>, record: &str, count: u32| {
        if let Some(stored) = stock.get_mut(record) {
            *stored = stored.saturating_sub(count);
        }
    };
    for entry in &mut next.items {
        if matches!(entry.location, Location::Equipped(_)) {
            entry.location = Location::WeaponSwap;
        }
    }
    for (slot, index) in &solution.slots {
        for (record, count) in pool.items[*index].location.needs() {
            spend(&mut next.stock, record, count);
        }
        next.items[*index].location = Location::Equipped(*slot);
    }
    for (slot, number) in &solution.components {
        let Some(index) = solution.slots.get(slot) else {
            continue;
        };
        let loose = &pool.components[*number];
        let item = &mut next.items[*index].item;
        for (field, amount) in pool.items[*index].item.inserted.iter() {
            item.stats.add(field, -amount);
        }
        item.stats.add_all(&loose.component.stats);
        item.inserted = loose.component.stats.clone();
        item.saved.component = INSERTED.to_string();
        next.components[*number].count = next.components[*number].count.saturating_sub(1);
        for (record, count) in &loose.needs {
            spend(&mut next.stock, record, *count);
        }
    }
    next
}

/// True when the material storage `stock` holds everything in `needs`.
fn covers(stock: &BTreeMap<String, u32>, needs: &[(String, u32)]) -> bool {
    needs
        .iter()
        .all(|(record, count)| stock.get(record).copied().unwrap_or(0) >= *count)
}

/// The group with only the items that a set with the most damage can hold.
fn top_damage(group: &Group) -> Group {
    let floor = ranked(group.candidates.iter().map(|c| c.damage), group.slots.len() - 1) - 3.0 * EPSILON;
    Group {
        slots: group.slots.clone(),
        candidates: group
            .candidates
            .iter()
            .filter(|c| c.damage >= floor)
            .cloned()
            .collect(),
    }
}

/// The scores of a set by goal, the first goal first, all to be maximised.
type Score = [f32; 3];

/// True when the scores `a` are better than `b`: first goal first.
fn better(a: Score, b: Score) -> bool {
    for n in 0..a.len() {
        if a[n] > b[n] + EPSILON {
            return true;
        }
        if a[n] < b[n] - EPSILON {
            return false;
        }
    }
    false
}

/// True when the scores `a` are at least those of `b` in every goal.
fn no_worse(a: Score, b: Score) -> bool {
    a.iter().zip(b).all(|(x, y)| *x >= y - EPSILON)
}

/// True when `a` is at least as good as `b` in everything the search looks
/// at. A piece of a set is only matched by another copy of the same piece.
fn at_least(a: &Candidate, b: &Candidate) -> bool {
    (b.piece.is_none() || a.piece == b.piece)
        && a.damage >= b.damage
        && (0..3).all(|n| {
            a.needs[n] <= b.needs[n]
                && a.bonus.flat[n] >= b.bonus.flat[n]
                && a.bonus.percent[n] >= b.bonus.percent[n]
        })
        && a.gain.iter().zip(&b.gain).all(|(x, y)| x >= y)
        && a.cap_gain.iter().zip(&b.cap_gain).all(|(x, y)| x >= y)
        && a.skill.iter().zip(&b.skill).all(|(x, y)| x >= y)
}

/// Removes items that as many others beat or equal as the group has slots:
/// such an item can always be swapped for one of them without loss.
fn drop_dominated(group: &mut Group) {
    let slots = group.slots.len();
    let candidates = &group.candidates;
    let keep: Vec<bool> = candidates
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let better = candidates
                .iter()
                .enumerate()
                .filter(|(j, d)| *j != i && at_least(d, c) && (!at_least(c, d) || *j < i))
                .count();
            better < slots
        })
        .collect();
    let mut keep = keep.into_iter();
    group.candidates.retain(|_| keep.next().unwrap_or(true));
}

/// An item that is already worn in one slot of its group stays in that slot.
fn keep_worn_in_place(pool: &Pool, groups: &[Group], slots: &mut BTreeMap<Slot, usize>) {
    for group in groups.iter().filter(|g| g.slots.len() == 2) {
        let (first, second) = (group.slots[0], group.slots[1]);
        let worn = |slot: Slot, index: Option<&usize>| {
            index.is_some_and(|i| pool.items[*i].location == Location::Equipped(slot))
        };
        if worn(second, slots.get(&first)) || worn(first, slots.get(&second)) {
            let (a, b) = (slots.remove(&first), slots.remove(&second));
            if let Some(index) = a {
                slots.insert(second, index);
            }
            if let Some(index) = b {
                slots.insert(first, index);
            }
        }
    }
}

/// One decision of the search: a slot and the items it may take.
struct Step<'a> {
    slot: Slot,
    candidates: &'a [Candidate],
    /// True when the previous step fills a slot of the same group.
    follows_same_group: bool,
    /// How many later steps fill slots of the same group. The steps of a
    /// group take different items, so together they add at most the best
    /// few: the last step is granted the best item, the one before it the
    /// second best, and so on.
    later: usize,
}

/// The value at place `rank` (0 is the highest) among `values`, at least 0:
/// a slot may stay empty.
fn ranked(values: impl Iterator<Item = f32>, rank: usize) -> f32 {
    let mut values: Vec<f32> = values.collect();
    values.sort_by(|a, b| b.total_cmp(a));
    values.get(rank).copied().unwrap_or(0.0).max(0.0)
}

/// The best the steps from a given depth on can still add, per dimension.
#[derive(Clone)]
struct Rest {
    /// The most resistance points over all dimensions together. Tighter than
    /// the sum of `gain` when no single item is best everywhere.
    total: f32,
    gain: Vec<f32>,
    cap_gain: Vec<f32>,
    damage: f32,
    skill: Vec<f32>,
    bonus: AttributeBonus,
}

/// A weighting of the resistances, each weight between 0 and 1. A value is
/// never worth more than `weight * value + (1 - weight) * cap`, whatever the
/// weight, and that sum can be maximised slot by slot. Weights that fit the
/// pool give a much sharper bound than looking at each resistance alone.
struct Weighting {
    weights: Vec<f32>,
    /// `rest[d]`: the most weighted points the steps `d..` can add.
    rest: Vec<f32>,
}

impl Weighting {
    fn new(weights: Vec<f32>, steps: &[Step]) -> Self {
        let mut rest = vec![0.0; steps.len() + 1];
        for depth in (0..steps.len()).rev() {
            rest[depth] = rest[depth + 1] + Self::best(&weights, &steps[depth]).1;
        }
        Self { weights, rest }
    }

    fn points(weights: &[f32], candidate: &Candidate) -> f32 {
        weights.iter().zip(&candidate.gain).map(|(w, g)| w * g).sum()
    }

    /// The candidate a step is granted (see [`Step::later`]) and its
    /// weighted points; an empty slot gives 0.
    fn best(weights: &[f32], step: &Step) -> (Option<usize>, f32) {
        let mut order: Vec<(usize, f32)> = step
            .candidates
            .iter()
            .enumerate()
            .map(|(position, candidate)| (position, Self::points(weights, candidate)))
            .collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        match order.get(step.later) {
            Some((position, points)) if *points > 0.0 => (Some(*position), *points),
            _ => (None, 0.0),
        }
    }

    /// Weightings that bound the whole problem well, found by descending
    /// from "every point counts" towards the weights with the lowest bound.
    fn fitted(steps: &[Step], start: &[f32], cap: &[f32]) -> Vec<Self> {
        const ROUNDS: usize = 300;
        const KEPT: usize = 16;
        let dims = start.len();
        let mut weights = vec![1.0f32; dims];
        let mut found: Vec<(f32, Vec<f32>)> = Vec::new();
        for round in 0..ROUNDS {
            let mut value = start.to_vec();
            let mut bound = 0.0;
            for step in steps {
                let (position, points) = Self::best(&weights, step);
                bound += points;
                if let Some(position) = position {
                    for r in 0..dims {
                        value[r] += step.candidates[position].gain[r];
                    }
                }
            }
            for r in 0..dims {
                bound += weights[r] * start[r] + (1.0 - weights[r]) * cap[r];
            }
            found.push((bound, weights.clone()));
            // Where the best picks overshoot the cap, the points count less.
            let pace = 0.02 / (1.0 + round as f32).sqrt();
            for r in 0..dims {
                weights[r] = (weights[r] - pace * (value[r] - cap[r]) / 10.0).clamp(0.0, 1.0);
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.dedup_by(|a, b| a.1 == b.1);
        found.truncate(KEPT);
        found
            .into_iter()
            .map(|(_, weights)| Self::new(weights, steps))
            .collect()
    }
}

/// The steps with only the items that can tie the best first goal, and
/// what they can still add.
struct Tight<'a> {
    steps: Vec<Step<'a>>,
    rest: Vec<Rest>,
    weightings: Vec<Weighting>,
}

fn steps_of(groups: &[Group]) -> Vec<Step<'_>> {
    let mut steps = Vec::new();
    for group in groups {
        for (n, slot) in group.slots.iter().enumerate() {
            steps.push(Step {
                slot: *slot,
                candidates: &group.candidates,
                follows_same_group: n > 0,
                later: group.slots.len() - 1 - n,
            });
        }
    }
    steps
}

/// `rest[d]`: the most the steps `d..` can add, per dimension.
fn rest_of(steps: &[Step], dims: usize, skills: usize) -> Vec<Rest> {
    let mut rest = vec![
        Rest {
            total: 0.0,
            gain: vec![0.0; dims],
            cap_gain: vec![0.0; dims],
            damage: 0.0,
            skill: vec![0.0; skills],
            bonus: AttributeBonus::default(),
        };
        steps.len() + 1
    ];
    for depth in (0..steps.len()).rev() {
        let mut here = rest[depth + 1].clone();
        let best =
            |f: &dyn Fn(&Candidate) -> f32| ranked(steps[depth].candidates.iter().map(f), steps[depth].later);
        for r in 0..dims {
            here.gain[r] += best(&|c| c.gain[r]);
            here.cap_gain[r] += best(&|c| c.cap_gain[r]);
        }
        here.damage += best(&|c| c.damage);
        for s in 0..skills {
            here.skill[s] += best(&|c| c.skill[s]);
        }
        here.total += best(&|c| c.gain.iter().sum());
        for n in 0..3 {
            here.bonus.flat[n] += best(&|c| c.bonus.flat[n]);
            here.bonus.percent[n] += best(&|c| c.bonus.percent[n]);
        }
        rest[depth] = here;
    }
    rest
}

struct Search<'a> {
    problem: &'a Problem<'a>,
    steps: Vec<Step<'a>>,
    /// `rest[d]` covers the steps `d..`.
    rest: Vec<Rest>,
    weightings: Vec<Weighting>,
    tight: Option<Tight<'a>>,
    value: Vec<f32>,
    cap: Vec<f32>,
    damage: f32,
    /// The bonus levels of the picked items to each skill of the skill goal.
    skill: Vec<f32>,
    /// The attributes of the wearer with the picked items.
    bonus: AttributeBonus,
    /// The highest requirement among the picked items, per attribute.
    needs: Attributes,
    /// Per set, the bonus for 0, 1, 2, … different pieces.
    sets: Vec<Vec<Candidate>>,
    /// Per set, the piece numbers of the picked items.
    pieces: Vec<Vec<usize>>,
    /// `set_rest[d][s]`: how many of the steps `d..` can add a piece of set `s`.
    set_rest: Vec<Vec<usize>>,
    picks: Vec<Option<usize>>,
    /// Position of each pick in its candidate list, to keep a group's picks apart.
    positions: Vec<Option<usize>>,
    best_picks: Vec<Option<usize>>,
    best: Option<Score>,
    started: Instant,
    nodes: u64,
    timed_out: bool,
}

impl<'a> Search<'a> {
    fn new(
        problem: &'a Problem<'a>,
        groups: &'a [Group],
        tight: Option<&'a [Group]>,
        fixed: &[Candidate],
        sets: Vec<Vec<Candidate>>,
    ) -> Self {
        let steps = steps_of(groups);
        let dims = problem.resist.resistances.len();
        let skills = problem.skills.skills.len();
        let rest = rest_of(&steps, dims, skills);

        let resist = problem.resist;
        let mut value: Vec<f32> = resist.resistances.iter().map(|r| resist.start(*r)).collect();
        let mut cap = vec![crate::resist::BASE_CAP + resist.overcap; dims];
        let mut damage = 0.0;
        let mut skill = vec![0.0; skills];
        let mut bonus = problem.wearer.attributes;
        let mut needs: Attributes = [0.0; 3];
        let mut pieces = vec![Vec::new(); sets.len()];
        let mut set_rest = vec![vec![0usize; sets.len()]; steps.len() + 1];
        for depth in (0..steps.len()).rev() {
            for set in 0..sets.len() {
                let adds = steps[depth]
                    .candidates
                    .iter()
                    .any(|c| c.piece.is_some_and(|p| p.0 == set));
                set_rest[depth][set] = set_rest[depth + 1][set] + usize::from(adds);
            }
        }
        for fixed in fixed {
            if let Some((set, piece)) = fixed.piece {
                pieces[set].push(piece);
            }
            for r in 0..dims {
                value[r] += fixed.gain[r];
                cap[r] += fixed.cap_gain[r];
            }
            damage += fixed.damage;
            for s in 0..skills {
                skill[s] += fixed.skill[s];
            }
            bonus.add(&fixed.bonus);
            needs = [0, 1, 2].map(|n| needs[n].max(fixed.needs[n]));
        }
        let count = steps.len();
        let cap_upper: Vec<f32> = (0..dims).map(|r| cap[r] + rest[0].cap_gain[r]).collect();
        let weightings = Weighting::fitted(&steps, &value, &cap_upper);
        let tight = tight.map(|groups| {
            let steps = steps_of(groups);
            Tight {
                rest: rest_of(&steps, dims, skills),
                weightings: Weighting::fitted(&steps, &value, &cap_upper),
                steps,
            }
        });
        let mut search = Self {
            problem,
            steps,
            rest,
            weightings,
            tight,
            value,
            cap,
            damage,
            skill,
            bonus,
            needs,
            sets,
            pieces,
            set_rest,
            picks: vec![None; count],
            positions: vec![None; count],
            best_picks: vec![None; count],
            best: None,
            started: Instant::now(),
            nodes: 0,
            timed_out: false,
        };
        search.seed(fixed);
        search
    }

    /// Starts the search with good sets already known: for each weighting
    /// the set that takes the best items by weighted points.
    fn seed(&mut self, fixed: &[Candidate]) {
        let (steps, weightings) = match &self.tight {
            Some(tight) => (&tight.steps, &tight.weightings),
            None => (&self.steps, &self.weightings),
        };
        let mut found: Option<(Score, Vec<Option<usize>>)> = None;
        for weighting in weightings {
            let weights = &weighting.weights;
            let mut picks: Vec<Option<usize>> = vec![None; steps.len()];
            let mut depth = 0;
            while depth < steps.len() {
                let candidates = steps[depth].candidates;
                let slots = steps[depth].later + 1;
                let mut order: Vec<usize> = (0..candidates.len())
                    .filter(|p| Weighting::points(weights, &candidates[*p]) > 0.0 || self.tight.is_some())
                    .collect();
                order.sort_by(|a, b| {
                    Weighting::points(weights, &candidates[*b])
                        .total_cmp(&Weighting::points(weights, &candidates[*a]))
                });
                order.truncate(slots);
                // Slots of one group take their items in list order.
                order.sort_unstable();
                for (n, position) in order.iter().enumerate() {
                    picks[depth + n] = Some(candidates[*position].index);
                }
                depth += slots;
            }
            let chosen: Vec<usize> = fixed
                .iter()
                .map(|c| c.index)
                .chain(picks.iter().flatten().copied())
                .collect();
            if !self.problem.wearable(&chosen) {
                continue;
            }
            let score = self.problem.ordered(&self.problem.evaluate(&chosen));
            if found.as_ref().is_none_or(|(best, _)| better(score, *best)) {
                found = Some((score, picks));
            }
        }
        if let Some((score, picks)) = found {
            self.best = Some(score);
            self.best_picks = picks;
        }
    }

    /// The most the sets can give from `depth` on: per set and dimension the
    /// best tier between the pieces picked and the pieces still reachable.
    /// With nothing left to pick this is exactly the bonus of the picks.
    fn set_extra(&self, depth: usize) -> Rest {
        let dims = self.value.len();
        let skills = self.skill.len();
        let mut extra = Rest {
            total: 0.0,
            gain: vec![0.0; dims],
            cap_gain: vec![0.0; dims],
            damage: 0.0,
            skill: vec![0.0; skills],
            bonus: AttributeBonus::default(),
        };
        for (set, tiers) in self.sets.iter().enumerate() {
            let picked = &self.pieces[set];
            let count = picked
                .iter()
                .enumerate()
                .filter(|(n, p)| !picked[..*n].contains(p))
                .count();
            let last = tiers.len() - 1;
            let reachable = &tiers[count.min(last)..=(count + self.set_rest[depth][set]).min(last)];
            let best = |f: &dyn Fn(&Candidate) -> f32| reachable.iter().map(f).fold(f32::MIN, f32::max);
            for r in 0..dims {
                extra.gain[r] += best(&|c| c.gain[r]);
                extra.cap_gain[r] += best(&|c| c.cap_gain[r]);
            }
            extra.damage += best(&|c| c.damage);
            for s in 0..skills {
                extra.skill[s] += best(&|c| c.skill[s]);
            }
            extra.total += best(&|c| c.gain.iter().sum());
            for n in 0..3 {
                extra.bonus.flat[n] += best(&|c| c.bonus.flat[n]);
                extra.bonus.percent[n] += best(&|c| c.bonus.percent[n]);
            }
        }
        extra
    }

    /// The best scores still reachable from `depth` with the current picks.
    fn bound(&self, depth: usize, sets: &Rest) -> Score {
        let damage = self.damage + self.rest[depth].damage + sets.damage;
        // A set that can at most tie the best damage found has to take the
        // items with the most damage from here on.
        let (rest, weightings) = match (&self.tight, self.best) {
            (Some(tight), Some(best)) if damage <= best[0] + EPSILON => {
                (&tight.rest[depth], &tight.weightings)
            }
            _ => (&self.rest[depth], &self.weightings),
        };
        let counted: f32 = (0..self.value.len())
            .map(|r| {
                (self.value[r] + rest.gain[r] + sets.gain[r])
                    .min(self.cap[r] + rest.cap_gain[r] + sets.cap_gain[r])
            })
            .sum();
        // Capping only takes away, so the plain sum of all points is a bound too.
        let uncapped = self.value.iter().sum::<f32>() + rest.total + sets.total;
        let mut counted = counted.min(uncapped);
        for weighting in weightings {
            let weighted: f32 = (0..self.value.len())
                .map(|r| {
                    let weight = weighting.weights[r];
                    weight * (self.value[r] + sets.gain[r])
                        + (1.0 - weight) * (self.cap[r] + rest.cap_gain[r] + sets.cap_gain[r])
                })
                .sum();
            counted = counted.min(weighted + weighting.rest[depth]);
        }
        // The skills are bounded one by one, with all steps: each can take
        // the best levels still to come, up to its highest level.
        let levels: Vec<f32> = (0..self.skill.len())
            .map(|s| self.skill[s] + self.rest[depth].skill[s] + sets.skill[s])
            .collect();
        self.problem
            .order(counted, damage, self.problem.skills.score(&levels))
    }

    /// False when the picked items ask for more of an attribute than the
    /// wearer can reach even with the best items still to come.
    fn can_wear(&self, depth: usize, sets: &Rest) -> bool {
        let rest = &self.rest[depth].bonus;
        (0..3).all(|n| {
            let reachable = (self.bonus.flat[n] + rest.flat[n] + sets.bonus.flat[n])
                * (1.0 + (self.bonus.percent[n] + rest.percent[n] + sets.bonus.percent[n]) / 100.0);
            self.needs[n] <= reachable + ATTRIBUTE_SLACK
        })
    }

    fn run(&mut self) {
        self.descend(0);
    }

    fn descend(&mut self, depth: usize) {
        if self.timed_out {
            return;
        }
        self.nodes += 1;
        if self.nodes.is_multiple_of(4096) && self.started.elapsed() >= self.problem.time_limit {
            self.timed_out = true;
            return;
        }
        let sets = self.set_extra(depth);
        if !self.can_wear(depth, &sets) {
            return;
        }
        let bound = self.bound(depth, &sets);
        if self.best.is_some_and(|best| !better(bound, best)) {
            return;
        }
        if depth == self.steps.len() {
            // Nothing is left to add, so the bound is the score of this set.
            self.best = Some(bound);
            self.best_picks.clone_from(&self.picks);
            return;
        }

        let candidates = self.steps[depth].candidates;
        // Slots of one group take their items in list order, so the same pair
        // is not tried twice and no item is used twice.
        let from = match (self.steps[depth].follows_same_group, depth.checked_sub(1)) {
            (true, Some(previous)) => match self.positions[previous] {
                Some(position) => position + 1,
                None => candidates.len(),
            },
            _ => 0,
        };
        for (position, candidate) in candidates.iter().enumerate().skip(from) {
            let needs = self.needs;
            self.apply(candidate, 1.0);
            self.needs = [0, 1, 2].map(|n| needs[n].max(candidate.needs[n]));
            self.picks[depth] = Some(candidate.index);
            self.positions[depth] = Some(position);
            self.descend(depth + 1);
            self.apply(candidate, -1.0);
            self.needs = needs;
        }
        self.picks[depth] = None;
        self.positions[depth] = None;
        self.descend(depth + 1);
    }

    fn apply(&mut self, candidate: &Candidate, sign: f32) {
        for r in 0..self.value.len() {
            self.value[r] += sign * candidate.gain[r];
            self.cap[r] += sign * candidate.cap_gain[r];
        }
        self.damage += sign * candidate.damage;
        for s in 0..self.skill.len() {
            self.skill[s] += sign * candidate.skill[s];
        }
        for n in 0..3 {
            self.bonus.flat[n] += sign * candidate.bonus.flat[n];
            self.bonus.percent[n] += sign * candidate.bonus.percent[n];
        }
        if let Some((set, piece)) = candidate.piece {
            if sign > 0.0 {
                self.pieces[set].push(piece);
            } else {
                self.pieces[set].pop();
            }
        }
    }
}
