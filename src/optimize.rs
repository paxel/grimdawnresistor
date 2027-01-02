//! The search for the best set.
//!
//! Every slot gets one item of the pool or stays empty. The goals are
//! compared lexicographically: the resistances always come first, and the
//! mode says which of damage, skills and toughness comes second. An item with a loose
//! component in its socket is a choice of its own, so items and components
//! are found together. The search
//! is a depth-first branch and bound: a branch is cut as soon as even the
//! best items still to come cannot beat the best set found so far.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "every index and count comes from the tables this module builds from the pool"
)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::damage::DamageGoal;
use crate::item::{AttributeBonus, Attributes, ItemKind, Points, Slot, Stats};
use crate::pool::{Location, Pool};
use crate::resist::{Prefer, ResistGoal, ResistValue, Resistance};
use crate::skills::SkillGoal;
use crate::tough::Toughness;
use crate::{Error, Result};

/// Which goal comes second. The resistances always come first; the mode
/// also says which goal comes third.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Resistances, then damage, then the levels of the character's skills.
    #[default]
    Damage,
    /// Resistances, then the levels of the character's skills, then damage.
    Skills,
    /// Resistances, then toughness, then damage. Skills are not rated.
    Tank,
}

impl Mode {
    /// `damage`, `skills` or `tank`.
    pub fn parse(name: &str) -> Result<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "damage" | "dps" => Ok(Self::Damage),
            "skills" | "skill" => Ok(Self::Skills),
            "tank" => Ok(Self::Tank),
            "resist" | "resistances" => Err(Error::Input(format!(
                "the mode {name} is gone: resistances come first in every mode; known: damage, skills, tank"
            ))),
            _ => Err(Error::Input(format!(
                "unknown mode {name}; known: damage, skills, tank"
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
    /// How many counted resistances are capped (see [`ResistGoal::capped_at`]).
    pub capped: usize,
    /// Points missing up to the limit of the resistance goal, over all counted resistances.
    pub missing: f32,
    /// The resistance points that count: each value up to its limit.
    /// This is what the search maximises; with equal caps it is the same as
    /// minimising `missing`, and a raised cap never makes a set look worse.
    pub counted: f32,
    /// The resistance points that come before the other goals: each value
    /// up to what the goal keeps of it (see [`ResistGoal::kept`]). The
    /// same as `counted` when the goal keeps nothing back.
    pub kept: f32,
    /// The weighted damage sum.
    pub damage: f32,
    /// The bonus levels to each skill of the skill goal, before any limit.
    pub skill_levels: Vec<f32>,
    /// The weighted sum of the bonus levels that count.
    pub skills: f32,
    /// The weighted toughness sum.
    pub toughness: f32,
}

/// The character the set is for, without any item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wearer {
    pub level: u32,
    /// Attributes from the savegame, masteries, passive skills and devotions.
    pub attributes: AttributeBonus,
    /// The attribute points, when they may be moved to make a set
    /// wearable; `None` leaves them where they are.
    pub points: Option<Points>,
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
            points: None,
        }
    }

    /// True when attributes of `bonus` in total meet `needs`, with the
    /// attribute points moved where that is allowed.
    fn meets(&self, bonus: &AttributeBonus, needs: &Attributes) -> bool {
        match &self.points {
            Some(points) => points.fit(bonus, needs),
            None => {
                let total = bonus.total();
                (0..3).all(|n| needs[n] <= total[n] + ATTRIBUTE_SLACK)
            }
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
    /// The weights of the toughness sum, for the tank mode.
    pub toughness: Toughness,
    /// The skills whose levels count.
    pub skills: &'a SkillGoal,
    /// Who has to be able to wear the set.
    pub wearer: Wearer,
    /// What each hand may hold.
    pub hands: Hands,
    /// Slots the search must leave as they are.
    pub locked: Vec<Slot>,
    /// Items the search must not choose, by their numbers in the pool. An
    /// item in a locked slot stays all the same.
    pub excluded: Vec<usize>,
    /// Set from outside to end the search early: it then returns the best
    /// set found so far, like at the time limit.
    pub stop: Option<&'a AtomicBool>,
    pub mode: Mode,
    /// Whether a loose component may take the place of an inserted one.
    pub replace_components: bool,
    /// How long the search may run before it returns the best set so far.
    pub time_limit: Duration,
    /// How many threads search; at least one does.
    pub threads: usize,
}

/// How many items and components of a kind the shortlist takes for each
/// goal. Twice as many found no better set where it was measured.
const SHORTLIST: usize = 3;
/// The share of the time limit the search on the shortlist may take: a third.
const SHORTLIST_SHARE: u32 = 3;

/// From this many copies on a loose component cannot run out: no set has
/// more sockets.
const PLENTY: u32 = Slot::ALL.len() as u32;

/// What a search leaves out because the material storage does not cover it
/// together with the rest: items and components, by their numbers in the pool.
#[derive(Debug, Clone, Default)]
struct Without {
    items: Vec<usize>,
    components: Vec<usize>,
    /// The records of the material storage that can run out; the search
    /// keeps count of them.
    tight: Vec<String>,
    /// When the tidying after a search has to be over; what is not checked
    /// by then stays as the search left it.
    until: Option<Instant>,
    /// The sets rated while tidying, so that none is searched twice.
    rated: std::cell::RefCell<Vec<Rated>>,
}

/// A set of items with what tidying found for it: its goals with the best
/// components and the points to move, `None` when it cannot be worn.
type Rated = (BTreeMap<Slot, usize>, Option<(Score, u32)>);

/// Something of a set that the material storage no longer covers.
enum Short {
    Item(usize),
    Component(usize),
}

/// What a search came up with.
struct Found {
    slots: BTreeMap<Slot, usize>,
    components: BTreeMap<Slot, usize>,
    timed_out: bool,
    /// False when no set was found at all.
    complete: bool,
    /// The first goal of the set: capped resistances, then points.
    first: [f32; 2],
}

/// How a search is to run.
#[derive(Default)]
struct Run<'a> {
    /// No slot of a group stays empty.
    must_fill: bool,
    /// Only the first goal counts.
    first_only: bool,
    /// The most the first goal can reach, when a search has proven it:
    /// the capped resistances, and the points of a set with that many.
    known_first: Option<[f32; 2]>,
    limit: Duration,
    /// Sets to start from.
    start: Vec<&'a Found>,
    /// Which branches can still reach `known_first`.
    reach: Option<&'a Reach<'a>>,
}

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
    /// The attribute points as the set needs them, when it asks to move some.
    pub points: Option<Points>,
}

/// A proposal for the two hands of weapon set 2, with
/// the rest of the gear as the main set has it.
#[derive(Debug, Clone)]
pub struct SecondSet {
    /// The set with the second weapon set as it is now.
    pub before: Evaluation,
    /// Item and component numbers are those of the pool of the main set.
    pub solution: Solution,
}

/// The values of one item in the dimensions the search works with, as it
/// is or with a loose component in its socket.
#[derive(Debug, Clone)]
struct Candidate {
    /// Index into the pool.
    index: usize,
    /// The loose component put into the item, as its number in the pool.
    component: Option<usize>,
    /// True when the loose component of the choice can run out.
    scarce: bool,
    /// What the choice takes of the materials that can run out, by their
    /// number among those.
    takes: Vec<(usize, u32)>,
    gain: Vec<f32>,
    cap_gain: Vec<f32>,
    damage: f32,
    /// The toughness of the choice in tank mode, 0 in the other modes:
    /// there it must not keep one choice from standing in for another.
    tough: f32,
    /// The bonus levels to each skill of the skill goal; none in tank mode.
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

/// In the program of the resistances: a capped resistance is worth more
/// than all resistance points together.
const CAPPED: f64 = 10_000.0;
const LOWEST: f64 = -10_000.0;
/// What a worn item that stays adds to the count: less than any point.
const WORN: f64 = 1e-4;
/// Two counts closer than this are the same.
const TIE: f64 = 0.005;
type Row = Vec<(microlp::Variable, f64)>;

/// A lock, also after a thread died holding it.
fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A choice of the program of the resistances: an item, a loose component
/// for the item of its group, or an item with its component in one.
struct Pick {
    choice: microlp::Variable,
    /// The number of its group.
    group: usize,
    item: Option<usize>,
    component: Option<usize>,
}

/// The program of the resistances and what its rows are made of.
struct Drawn {
    program: microlp::Problem,
    picks: Vec<Pick>,
    /// Per group and candidate, in their order, the choices that stand
    /// for the candidate: one, or its item and its component.
    places: Vec<Vec<Vec<microlp::Variable>>>,
    flats: Vec<Row>,
    percents: Vec<Row>,
    /// Per attribute, how far the choices can move it: the flat bonus
    /// down and up, the percent bonus down and up.
    span: [[f64; 4]; 3],
    flat: [f64; 3],
    percent: [f64; 3],
    spent: Vec<Option<microlp::Variable>>,
    listed: bool,
}

/// Tells which branches of a search can still reach the resistances that
/// were proven: the others hold no set worth finding.
struct Reach<'a> {
    program: microlp::Problem,
    places: Vec<Vec<Vec<microlp::Variable>>>,
    /// Every choice of each group.
    all: Vec<Vec<microlp::Variable>>,
    /// Per step of the search, its group and the number of its slot there.
    of_step: Vec<(usize, usize)>,
    until: Instant,
    stop: Option<&'a AtomicBool>,
}

impl Reach<'_> {
    /// Out of time or stopped: no branch is told apart any more.
    fn over(&self) -> bool {
        Instant::now() >= self.until || self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed))
    }

    /// False when no set with these first choices reaches the proven
    /// resistances. Out of time, stopped or failed, the branch stays.
    fn open(&self, prefix: &[Option<usize>]) -> bool {
        use microlp::ComparisonOp;
        if self.over() {
            return true;
        }
        let mut program = self.program.clone();
        // Per group: the slots the prefix decides, and the choices it takes.
        let mut by_group: BTreeMap<usize, (usize, Vec<microlp::Variable>)> = BTreeMap::new();
        for (choice, (group, _)) in prefix.iter().zip(&self.of_step) {
            let entry = by_group.entry(*group).or_default();
            entry.0 += 1;
            for taken in choice.iter().flat_map(|position| &self.places[*group][*position]) {
                if !entry.1.contains(taken) {
                    entry.1.push(*taken);
                }
            }
        }
        for (group, (decided, taken)) in by_group {
            for choice in &taken {
                program.add_constraint(&[(*choice, 1.0)][..], ComparisonOp::Ge, 1.0);
            }
            let slots = self.of_step.iter().filter(|(of, _)| *of == group).count();
            if decided == slots {
                // Nothing else of the group comes.
                let row: Row = self.all[group].iter().map(|choice| (*choice, 1.0)).collect();
                program.add_constraint(&row[..], ComparisonOp::Le, taken.len() as f64);
            }
        }
        !matches!(program.solve(), Err(microlp::Error::Infeasible))
    }

    /// The branches that are still open, in their order, told apart on
    /// `threads` threads.
    fn sifted(&self, tasks: Vec<Vec<Option<usize>>>, threads: usize) -> Vec<Vec<Option<usize>>> {
        let next = AtomicUsize::new(0);
        let shut: Vec<AtomicBool> = tasks.iter().map(|_| AtomicBool::new(false)).collect();
        std::thread::scope(|scope| {
            for _ in 0..threads.clamp(1, tasks.len().max(1)) {
                scope.spawn(|| {
                    loop {
                        let number = next.fetch_add(1, Ordering::Relaxed);
                        let (Some(prefix), Some(shut)) = (tasks.get(number), shut.get(number)) else {
                            break;
                        };
                        if !self.open(prefix) {
                            shut.store(true, Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        tasks
            .into_iter()
            .zip(shut)
            .filter(|(_, shut)| !shut.load(Ordering::Relaxed))
            .map(|(task, _)| task)
            .collect()
    }
}

/// Slots that take the same items, such as the two rings.
#[derive(Debug, Clone)]
struct Group {
    slots: Vec<Slot>,
    candidates: Vec<Candidate>,
}

impl<'a> Problem<'a> {
    fn candidate(&self, index: usize, without: &Without, sets: &mut Sets<'a>) -> Candidate {
        let item = &self.pool.items[index].item;
        let mut candidate = self.values(&item.stats);
        candidate.index = index;
        candidate.needs = item.requirements.attributes;
        candidate.takes = takes(without, self.pool.items[index].location.needs());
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

    /// The choices one item gives the search: the item as it is, and once
    /// with each loose component that may go into it. A socket that holds a
    /// component is only touched when replacing is allowed.
    fn variants(&self, index: usize, without: &Without, sets: &mut Sets<'a>) -> Vec<Candidate> {
        let plain = self.candidate(index, without, sets);
        let item = &self.pool.items[index].item;
        let mut all = vec![plain];
        if item.saved.component.is_empty() || self.replace_components {
            for (number, loose) in self.pool.components.iter().enumerate() {
                let component = &loose.component;
                if loose.count == 0
                    || without.components.contains(&number)
                    || component.level_requirement > self.wearer.level
                    || !component.fits.contains(&item.component_slot)
                {
                    continue;
                }
                let mut takes = takes(
                    without,
                    loose
                        .needs
                        .iter()
                        .map(|(record, count)| (record.as_str(), *count))
                        .collect(),
                );
                for take in &all[0].takes {
                    add_take(&mut takes, *take);
                }
                all.push(Candidate {
                    index,
                    component: Some(number),
                    scarce: loose.count < PLENTY,
                    takes,
                    needs: all[0].needs,
                    piece: all[0].piece,
                    ..self.values(&self.with_component(index, number))
                });
            }
        }
        // A choice that another one of the same item matches in everything
        // is never needed, as long as the other one takes no more of what
        // can run out.
        let keep: Vec<bool> = all
            .iter()
            .enumerate()
            .map(|(i, c)| {
                !all.iter()
                    .enumerate()
                    .any(|(j, d)| j != i && beats(d, c, false) && (!beats(c, d, false) || j < i))
            })
            .collect();
        let mut keep = keep.into_iter();
        all.retain(|_| keep.next().unwrap_or(true));
        all
    }

    /// Summed item values in the dimensions of the search.
    fn values(&self, stats: &Stats) -> Candidate {
        let tank = self.mode == Mode::Tank;
        Candidate {
            index: usize::MAX,
            component: None,
            scarce: false,
            takes: Vec::new(),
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
            tough: if tank { self.toughness.score(stats) } else { 0.0 },
            skill: if tank {
                vec![0.0; self.skills.skills.len()]
            } else {
                self.skills.levels(stats)
            },
            needs: [0.0; 3],
            bonus: AttributeBonus::of(stats),
            piece: None,
        }
    }

    /// True when the wearer meets the level and attribute requirements of
    /// every item of the set, the attributes the set itself gives counted in.
    pub fn wearable(&self, chosen: &[usize]) -> bool {
        self.wearable_with(chosen, &[])
    }

    /// Like [`Self::wearable`]; `socketed` gives the values of the items
    /// that get a loose component.
    fn wearable_with(&self, chosen: &[usize], socketed: &[(usize, Stats)]) -> bool {
        let (bonus, needs) = self.attributes_of(chosen, socketed);
        chosen
            .iter()
            .all(|i| self.pool.items[*i].item.requirements.level <= self.wearer.level)
            && self.wearer.meets(&bonus, &needs)
    }

    /// What adds to the attributes of the wearer of a set, and the most
    /// the items of the set ask of each attribute.
    fn attributes_of(&self, chosen: &[usize], socketed: &[(usize, Stats)]) -> (AttributeBonus, Attributes) {
        let mut needs: Attributes = [0.0; 3];
        let mut bonus = self.wearer.attributes;
        for index in chosen {
            let stats = match socketed.iter().find(|(item, _)| item == index) {
                Some((_, stats)) => stats,
                None => &self.pool.items[*index].item.stats,
            };
            bonus.add(&AttributeBonus::of(stats));
            let asked = &self.pool.items[*index].item.requirements.attributes;
            needs = [0, 1, 2].map(|n| needs[n].max(asked[n]));
        }
        bonus.add(&AttributeBonus::of(&self.pool.set_stats(chosen)));
        (bonus, needs)
    }

    /// The slots the search decides, grouped, and the items that stay as they are.
    fn plan(&self, without: &Without) -> (Vec<Group>, Vec<Candidate>, Sets<'a>) {
        let mut sets = Sets::default();
        let mut groups: Vec<Group> = Vec::new();
        for (index, entry) in self.pool.items.iter().enumerate() {
            if without.items.contains(&index) {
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
            // An item in a locked slot stays as it is, socket included.
            let locked = self
                .locked
                .iter()
                .any(|slot| entry.location == Location::Equipped(*slot));
            let candidates = if locked {
                vec![self.candidate(index, without, &mut sets)]
            } else {
                self.variants(index, without, &mut sets)
            };
            match groups.iter_mut().find(|g| g.slots == slots) {
                Some(group) => group.candidates.extend(candidates),
                None => groups.push(Group { slots, candidates }),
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
                fixed.push(self.candidate(index, without, &mut sets));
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

    /// Rates a set given as pool indices, with loose components put into
    /// some of its items: pairs of pool index and number of the component.
    pub fn evaluate_with(&self, chosen: &[usize], components: &[(usize, usize)]) -> Evaluation {
        let socketed: Vec<(usize, Stats)> = components
            .iter()
            .map(|(item, number)| (*item, self.with_component(*item, *number)))
            .collect();
        self.rate(chosen, &socketed)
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
        let limit = |v: &ResistValue| self.resist.limit(v.cap);
        let mut skill_levels = vec![0.0; self.skills.skills.len()];
        for item in &items {
            for (sum, level) in skill_levels.iter_mut().zip(self.skills.levels(item)) {
                *sum += level;
            }
        }
        let capped_at = self.resist.capped_at() - EPSILON;
        Evaluation {
            capped: resistances.iter().filter(|v| v.value >= capped_at).count(),
            missing: resistances.iter().map(|v| (limit(v) - v.value).max(0.0)).sum(),
            counted: resistances.iter().map(|v| v.value.min(limit(v))).sum(),
            kept: resistances
                .iter()
                .map(|v| v.value.min(self.resist.kept(v.resistance, v.cap)))
                .sum(),
            damage: items.iter().map(|i| self.damage.score(i)).sum(),
            toughness: items.iter().map(|i| self.toughness.score(i)).sum(),
            skills: self.skills.score(&skill_levels),
            skill_levels,
            resistances,
        }
    }

    /// The scores of a set by goal, the first goal of the mode first.
    pub fn ordered(&self, evaluation: &Evaluation) -> Score {
        self.order(
            evaluation.capped as f32,
            evaluation.kept,
            evaluation.damage,
            evaluation.skills,
            evaluation.toughness,
            evaluation.counted,
        )
    }

    /// The resistances of what the character wears now, for
    /// [`ResistGoal::keep`].
    pub fn worn_values(&self) -> BTreeMap<Resistance, f32> {
        let worn = self.evaluate_current().resistances;
        worn.iter().map(|v| (v.resistance, v.value)).collect()
    }

    fn order(&self, capped: f32, kept: f32, damage: f32, skills: f32, tough: f32, points: f32) -> Score {
        // The balanced way does not look at how many are capped.
        let capped = match self.resist.prefer {
            Prefer::Capped => capped,
            Prefer::Balanced => 0.0,
        };
        let (second, next) = match self.mode {
            Mode::Damage => (damage, skills),
            Mode::Skills => (skills, damage),
            Mode::Tank => (tough, damage),
        };
        match self.resist.floored() {
            // Up to the floor the second goal comes first, then the points
            // that were kept back, then what the second goal has above it.
            Some(floor) => [capped, kept, second.min(floor), points, second, next],
            // The points that were kept back decide last.
            None if self.resist.keeps() => [capped, kept, second, next, points, 0.0],
            None => [capped, kept, second, next, 0.0, 0.0],
        }
    }

    /// What is worn now reaches of the second goal, less the share that
    /// may be given up, for [`ResistGoal::floor`].
    pub fn worn_floor(&self) -> Option<f32> {
        let share = self.resist.sacrifice?;
        let worn = self.evaluate_current();
        let second = match self.mode {
            Mode::Damage => worn.damage,
            Mode::Skills => worn.skills,
            Mode::Tank => worn.toughness,
        };
        Some(second * (1.0 - share / 100.0))
    }

    /// What a choice adds to the second goal at most: its damage, or its
    /// bonus levels by their weight, without the limit of each skill.
    fn second(&self, candidate: &Candidate) -> f32 {
        match self.mode {
            Mode::Damage => candidate.damage,
            Mode::Skills => self.weighted_levels(&candidate.skill),
            Mode::Tank => candidate.tough,
        }
    }

    fn weighted_levels(&self, levels: &[f32]) -> f32 {
        self.skills
            .skills
            .iter()
            .zip(levels)
            .map(|(skill, level)| skill.weight * level)
            .sum()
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

    /// Searches the best set: first among a shortlist of the pool, the
    /// best few items and components for each goal, then in the whole
    /// pool from the set that gave. The shortlist finds a good set much
    /// sooner; only the whole pool can prove one.
    pub fn solve(&self) -> Solution {
        let started = Instant::now();
        let first = self.beyond_shortlist().map(|(items, components)| {
            let mut excluded = self.excluded.clone();
            excluded.extend(items);
            Problem {
                excluded,
                time_limit: self.time_limit / SHORTLIST_SHARE,
                ..self.clone()
            }
            .solve_staged(None, &components)
        });
        Problem {
            time_limit: self.time_limit.saturating_sub(started.elapsed()),
            ..self.clone()
        }
        .solve_staged(first.as_ref(), &[])
    }

    /// What is not on the shortlist: the items and the loose components
    /// that are not among the best few of their kind for any goal. Worn
    /// items are always on it. `None` when the shortlist is the whole pool.
    fn beyond_shortlist(&self) -> Option<(Vec<usize>, Vec<usize>)> {
        // The best few of each kind per goal, by what each brings alone.
        fn best<K: Ord + Clone>(rated: &[(K, usize, Vec<f32>)]) -> Vec<usize> {
            let mut kept = Vec::new();
            let mut kinds: Vec<&K> = rated.iter().map(|(kind, ..)| kind).collect();
            kinds.sort();
            kinds.dedup();
            for kind in kinds {
                let of_kind: Vec<&(K, usize, Vec<f32>)> =
                    rated.iter().filter(|(other, ..)| other == kind).collect();
                let goals = of_kind.iter().map(|(.., goals)| goals.len()).max().unwrap_or(0);
                for goal in 0..goals {
                    let at = |entry: &&(K, usize, Vec<f32>)| entry.2.get(goal).copied().unwrap_or(0.0);
                    let mut ranked: Vec<&(K, usize, Vec<f32>)> =
                        of_kind.iter().copied().filter(|entry| at(entry) > 0.0).collect();
                    ranked.sort_by(|a, b| at(b).total_cmp(&at(a)));
                    kept.extend(ranked.iter().take(SHORTLIST).map(|(_, number, _)| *number));
                }
            }
            kept
        }
        let goals = |stats: &Stats| {
            let values = self.values(stats);
            let mut goals = values.gain;
            goals.push(values.damage);
            goals.push(values.tough);
            goals.push(values.skill.iter().sum());
            goals
        };
        let items: Vec<(ItemKind, usize, Vec<f32>)> = self
            .pool
            .items
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.excluded.contains(index))
            .map(|(index, entry)| (entry.item.kind, index, goals(&entry.item.stats)))
            .collect();
        let mut on_list = best(&items);
        on_list.extend(
            self.pool
                .items
                .iter()
                .enumerate()
                .filter(|(_, entry)| matches!(entry.location, Location::Equipped(_)))
                .map(|(index, _)| index),
        );
        let components: Vec<(&[String], usize, Vec<f32>)> = self
            .pool
            .components
            .iter()
            .enumerate()
            .map(|(number, loose)| {
                (
                    loose.component.fits.as_slice(),
                    number,
                    goals(&loose.component.stats),
                )
            })
            .collect();
        let sockets = best(&components);
        let beyond = |all: usize, listed: &[usize]| -> Vec<usize> {
            (0..all).filter(|number| !listed.contains(number)).collect()
        };
        let items: Vec<usize> = beyond(self.pool.items.len(), &on_list)
            .into_iter()
            .filter(|index| !self.excluded.contains(index))
            .collect();
        let components = beyond(self.pool.components.len(), &sockets);
        match items.is_empty() && components.is_empty() {
            true => None,
            false => Some((items, components)),
        }
    }

    /// One stage of the search: on the pool without `cut`, the loose
    /// components left out, starting from `start` when there is one.
    fn solve_staged(&self, start: Option<&Solution>, cut: &[usize]) -> Solution {
        if !self.resist.keeps() {
            return self.solve_after(start, cut);
        }
        // Where points are kept back for the end, far more sets are equal
        // in the resistances, and the search for the other goals is seldom
        // through in time. So the set with every point first is searched
        // before, for half the time at most: the search then starts from
        // it and gives no set that is worse.
        let started = Instant::now();
        let every_point = ResistGoal {
            keep: BTreeMap::new(),
            floor: None,
            ..self.resist.clone()
        };
        let first = Problem {
            resist: &every_point,
            time_limit: self.time_limit / 2,
            ..self.clone()
        }
        .solve_after(start, cut);
        Problem {
            time_limit: self.time_limit.saturating_sub(started.elapsed()),
            ..self.clone()
        }
        .solve_after(Some(&first), cut)
    }

    /// Searches the best set, starting from `start` when there is one.
    fn solve_after(&self, start: Option<&Solution>, cut: &[usize]) -> Solution {
        if self.wearer.points.is_none() {
            return self.solve_from(start, &self.excluded, cut);
        }
        // First the best set with the attribute points where they are, for
        // half the time at most: a set that asks to move points must beat it.
        let started = Instant::now();
        let settled = Problem {
            wearer: Wearer {
                points: None,
                ..self.wearer
            },
            time_limit: self.time_limit / 2,
            ..self.clone()
        }
        .solve_from(start, &self.excluded, cut);
        Problem {
            time_limit: self.time_limit.saturating_sub(started.elapsed()),
            ..self.clone()
        }
        .solve_from(Some(&settled), &self.excluded, cut)
    }

    /// Searches the best hands for the weapon set that is not in use, by
    /// `mode`, once the advice of `main` is followed: the rest of the gear
    /// stays as it is then, and what the main set holds or uses up is gone.
    /// `weapons` names the kind of weapons; `None` keeps the kind the set
    /// holds now.
    pub fn second_set(&self, main: &Solution, mode: Mode, weapons: Option<WeaponSetup>) -> SecondSet {
        const HANDS: [Slot; 2] = [Slot::MainHand, Slot::OffHand];
        // Any place that is neither worn nor made: only the search reads it.
        let aside = Location::SharedStash { tab: 0, x: 0, y: 0 };
        let mut pool = self.pool.clone();
        // Gone for the second set: what is ruled out, and the main set's hands.
        let mut in_main_hands = self.excluded.clone();
        for (index, entry) in pool.items.iter_mut().enumerate() {
            let slot = main
                .slots
                .iter()
                .find(|(_, chosen)| **chosen == index)
                .map(|(slot, _)| *slot);
            match (slot, &entry.location) {
                (Some(slot), place) => {
                    for (record, count) in place.needs() {
                        if let Some(stored) = pool.stock.get_mut(record) {
                            *stored = stored.saturating_sub(count);
                        }
                    }
                    if HANDS.contains(&slot) {
                        in_main_hands.push(index);
                        entry.location = aside.clone();
                    } else {
                        entry.location = Location::Equipped(slot);
                    }
                }
                (None, Location::WeaponSwap(slot)) => entry.location = Location::Equipped(*slot),
                (None, Location::Equipped(_)) => entry.location = aside.clone(),
                (None, _) => {}
            }
        }
        for (slot, number) in &main.components {
            let Some(index) = main.slots.get(slot) else {
                continue;
            };
            let loose = &mut pool.components[*number];
            loose.count = loose.count.saturating_sub(1);
            for (record, count) in &loose.needs {
                if let Some(stored) = pool.stock.get_mut(record) {
                    *stored = stored.saturating_sub(*count);
                }
            }
            let component = loose.component.clone();
            let item = &mut pool.items[*index].item;
            item.stats = self.with_component(*index, *number);
            item.inserted = component.stats;
            item.saved.component = component.name.clone();
            item.component = Some(component.name);
        }
        // The points stay where the main set put them.
        let mut wearer = Wearer {
            points: None,
            ..self.wearer
        };
        if let (Some(now), Some(then)) = (&self.wearer.points, &main.points) {
            for n in 0..3 {
                wearer.attributes.flat[n] += (then.spent[n] as f32 - now.spent[n] as f32) * now.step[n];
            }
        }
        let second = Problem {
            pool: &pool,
            mode,
            hands: Hands::of(weapons, &pool),
            locked: Slot::ALL
                .iter()
                .copied()
                .filter(|slot| !HANDS.contains(slot))
                .collect(),
            wearer,
            ..self.clone()
        };
        // What is kept is what this set has before its hands change.
        let resist = ResistGoal {
            keep: if self.resist.keeps() {
                second.worn_values()
            } else {
                BTreeMap::new()
            },
            floor: second.worn_floor(),
            ..self.resist.clone()
        };
        let second = Problem {
            resist: &resist,
            ..second
        };
        SecondSet {
            before: second.evaluate_current(),
            solution: second.solve_from(None, &in_main_hands, &[]),
        }
    }

    /// Searches the best set, starting from `start` when there is one;
    /// the items `excluded` are not there to choose from.
    fn solve_from(&self, start: Option<&Solution>, excluded: &[usize], cut: &[usize]) -> Solution {
        // Each thing that comes out of the material storage fits it on its
        // own. When the chosen ones do not fit together, one is left out and
        // the search starts again.
        // A stored component the smith can make as often as wanted is
        // never short: the search takes the made one for it, and the stored
        // ones are handed out afterwards.
        let all = self.tight(&[]);
        let spare: Vec<usize> = (0..self.pool.components.len())
            .filter(|number| self.made_twin(*number, &all).is_some())
            .collect();
        // What the stage leaves out of the loose components, with the spare ones.
        let mut left_out = spare.clone();
        left_out.extend(cut.iter().copied().filter(|number| !spare.contains(number)));
        let mut without = Without {
            items: excluded.to_vec(),
            tight: self.tight(&spare),
            components: left_out.clone(),
            ..Without::default()
        };
        // A search that starts again has what is left of the time.
        let started = Instant::now();
        loop {
            let left = Problem {
                time_limit: self.time_limit.saturating_sub(started.elapsed()),
                ..self.clone()
            };
            let mut solution = left.solve_without(&without, start);
            match self.unaffordable(&solution) {
                Some(Short::Item(index)) => without.items.push(index),
                Some(Short::Component(number)) => without.components.push(number),
                None => {
                    // The stored ones first, as far as they go.
                    for (slot, number) in solution.components.clone() {
                        let Some(stored) = spare
                            .iter()
                            .copied()
                            .find(|stored| self.made_twin(*stored, &all) == Some(number))
                        else {
                            continue;
                        };
                        let mut tried = solution.clone();
                        tried.components.insert(slot, stored);
                        let used = tried.components.values().filter(|n| **n == stored).count();
                        if used as u32 <= self.pool.components[stored].count
                            && self.unaffordable(&tried).is_none()
                        {
                            solution = tried;
                        }
                    }
                    if without.items.len() > excluded.len() || without.components.len() > left_out.len() {
                        solution.proven_optimal = false;
                        solution.materials_short = true;
                    }
                    return solution;
                }
            }
        }
    }

    /// The records of the material storage that crafts and sockets can use
    /// up: those that hold less than a set could take at most, with a made
    /// item in every slot and a component in every socket.
    fn tight(&self, spare: &[usize]) -> Vec<String> {
        // A set has one item in each slot: per record, the most a made
        // item of each slot takes.
        let mut by_slot: BTreeMap<Slot, BTreeMap<&str, u32>> = BTreeMap::new();
        for entry in &self.pool.items {
            let needs = entry.location.needs();
            if needs.is_empty() {
                continue;
            }
            let kind = entry.item.kind;
            let slots = if kind.is_hand() {
                self.hands.slots(kind)
            } else {
                kind.gear_slots().to_vec()
            };
            for slot in slots {
                let most = by_slot.entry(slot).or_default();
                for (record, count) in &needs {
                    let most = most.entry(record).or_default();
                    *most = (*most).max(*count);
                }
            }
        }
        let mut demand: BTreeMap<&str, u32> = BTreeMap::new();
        for most in by_slot.values() {
            for (record, count) in most {
                *demand.entry(record).or_default() += count;
            }
        }
        // And one component in each slot: per record, the most a component
        // takes that fits an item of the slot.
        let mut types: BTreeMap<Slot, Vec<&str>> = BTreeMap::new();
        for entry in &self.pool.items {
            let kind = entry.item.kind;
            let slots = if kind.is_hand() {
                self.hands.slots(kind)
            } else {
                kind.gear_slots().to_vec()
            };
            for slot in slots {
                let types = types.entry(slot).or_default();
                if !types.contains(&entry.item.component_slot.as_str()) {
                    types.push(&entry.item.component_slot);
                }
            }
        }
        for types in types.values() {
            let mut most: BTreeMap<&str, u32> = BTreeMap::new();
            for (number, loose) in self.pool.components.iter().enumerate() {
                if spare.contains(&number)
                    || !loose
                        .component
                        .fits
                        .iter()
                        .any(|fit| types.contains(&fit.as_str()))
                {
                    continue;
                }
                for (record, count) in &loose.needs {
                    let most = most.entry(record).or_default();
                    *most = (*most).max(*count);
                }
            }
            for (record, count) in most {
                *demand.entry(record).or_default() += count;
            }
        }
        demand
            .into_iter()
            .filter(|(record, wanted)| self.pool.stock.get(*record).copied().unwrap_or(0) < *wanted)
            .map(|(record, _)| record.to_string())
            .collect()
    }

    /// For a component of the material storage: the same component as the
    /// smith makes it, when there is enough for every socket and it takes
    /// nothing that is `tight`.
    fn made_twin(&self, number: usize, tight: &[String]) -> Option<usize> {
        let stored = &self.pool.components[number];
        if stored.location != Location::Materials {
            return None;
        }
        self.pool.components.iter().position(|made| {
            matches!(made.location, Location::Craft { .. })
                && made.component == stored.component
                && made.count >= PLENTY
                && !made.needs.iter().any(|(record, _)| tight.contains(record))
        })
    }

    /// The first crafted item or component of a set that the material
    /// storage no longer covers after what was taken before it. The search
    /// keeps the budget itself; this is the check on its result.
    fn unaffordable(&self, solution: &Solution) -> Option<Short> {
        self.affordable(&solution.slots, &solution.components)
    }

    /// Like [`Self::unaffordable`], for a set given by its slots.
    fn affordable(&self, slots: &BTreeMap<Slot, usize>, components: &BTreeMap<Slot, usize>) -> Option<Short> {
        let mut stock = self.pool.stock.clone();
        let mut take = |needs: Vec<(&str, u32)>| {
            needs
                .into_iter()
                .all(|(record, count)| match stock.get_mut(record) {
                    Some(stored) if *stored >= count => {
                        *stored -= count;
                        true
                    }
                    _ => false,
                })
        };
        for index in slots.values() {
            if !take(self.pool.items[*index].location.needs()) {
                return Some(Short::Item(*index));
            }
        }
        for number in components.values() {
            let needs = &self.pool.components[*number].needs;
            if !take(
                needs
                    .iter()
                    .map(|(record, count)| (record.as_str(), *count))
                    .collect(),
            ) {
                return Some(Short::Component(*number));
            }
        }
        None
    }

    fn solve_without(&self, without: &Without, start: Option<&Solution>) -> Solution {
        let start = start.map(|solution| Found {
            slots: solution.slots.clone(),
            components: solution.components.clone(),
            timed_out: false,
            complete: true,
            first: [0.0; 2],
        });
        let (mut groups, fixed, sets) = self.plan(without);
        // What is worn in a slot the search decides, before anything is dropped.
        let mut worn: Vec<(Slot, usize)> = Vec::new();
        for group in &groups {
            for candidate in &group.candidates {
                if let Location::Equipped(slot) = self.pool.items[candidate.index].location
                    && group.slots.contains(&slot)
                    && !worn.contains(&(slot, candidate.index))
                    && !without.items.contains(&candidate.index)
                {
                    worn.push((slot, candidate.index));
                }
            }
        }
        let as_worn = Found {
            slots: worn.iter().copied().collect(),
            components: BTreeMap::new(),
            timed_out: false,
            complete: true,
            first: [0.0; 2],
        };
        let arrange = |groups: &mut Vec<Group>, first_only: bool| {
            for group in groups.iter_mut() {
                // What brings nothing is left out: the slot may stay empty.
                group.candidates.retain(|c| !idle(c, first_only));
                drop_dominated(group, first_only);
                // Promising items first: the earlier a good set is found, the more is cut.
                group.candidates.sort_by(|a, b| key(b).total_cmp(&key(a)));
            }
            // The slots where most is at stake come first: their items decide
            // early what the rest can still reach and what the character can wear.
            let stake = |g: &Group| g.candidates.first().map_or(0.0, key);
            groups.sort_by(|a, b| stake(b).total_cmp(&stake(a)));
        };
        // The resistances come first, so they are searched first and alone:
        // far fewer choices matter for them. The search for the other goals
        // then knows what the resistances can reach, and cuts every set
        // that pays for more of the second goal with resistance points.
        let started = Instant::now();
        // The tidying at the end has a fifth of the time for itself.
        let whole = self.time_limit;
        let time_limit = whole - whole / 5;
        let mut first = groups.clone();
        arrange(&mut first, true);
        // A solver for integer programs has the first try, for a quarter
        // of the time: it proves most of them far sooner than the search.
        let solved = self.solved_lead(&first, &fixed, &sets.tiers, without, time_limit / 4);
        let lead = match solved {
            Some(lead) if !lead.timed_out => lead,
            // Not proven: the search goes on from what the solver has, up
            // to half the time, so that the other goals get their turn
            // when the resistances cannot be proven.
            unproven => {
                let run = Run {
                    first_only: true,
                    limit: (time_limit / 2).saturating_sub(started.elapsed()),
                    start: start.iter().chain(&unproven).collect(),
                    ..Run::default()
                };
                self.search(&first, &fixed, sets.tiers.clone(), without, &run)
            }
        };
        arrange(&mut groups, false);
        let known_first = (lead.complete && !lead.timed_out).then_some(lead.first);
        let limit = time_limit.saturating_sub(started.elapsed());
        // With the resistances proven, the branches that cannot reach them
        // are told apart before the search enters them, for an eighth of
        // the time at most.
        let reach = known_first.map(|known| {
            let drawn = self.drawn(&groups, &fixed, &sets.tiers, without, Some(known));
            Reach {
                program: drawn.program,
                places: drawn.places,
                all: (0..groups.len())
                    .map(|group| {
                        let of_group = drawn.picks.iter().filter(|pick| pick.group == group);
                        of_group.map(|pick| pick.choice).collect()
                    })
                    .collect(),
                of_step: groups
                    .iter()
                    .enumerate()
                    .flat_map(|(number, group)| (0..group.slots.len()).map(move |slot| (number, slot)))
                    .collect(),
                until: Instant::now() + limit / 8,
                stop: self.stop,
            }
        });
        let run = Run {
            known_first,
            limit,
            reach: reach.as_ref(),
            // The first one stays when the later one is no better, and no
            // set comes out that is worse than what is worn.
            start: start
                .iter()
                .chain(lead.complete.then_some(&lead))
                .chain(std::iter::once(&as_worn))
                .collect(),
            ..Run::default()
        };
        let found = self.search(&groups, &fixed, sets.tiers, without, &run);
        // The tidying has what the search left of the time: each of its
        // checks is a search for the best components. The last of them
        // fills the sockets of the set as it then stands, and a tenth of
        // the time is kept for it.
        let last = started + whole;
        let tidy = &Without {
            until: Some(last - whole / 10),
            ..without.clone()
        };
        // The components as the search put them in, by item.
        let searched: BTreeMap<usize, usize> = found
            .components
            .iter()
            .filter_map(|(slot, number)| Some((*found.slots.get(slot)?, *number)))
            .collect();
        let mut slots = found.slots;
        keep_worn_in_place(self.pool, &groups, &mut slots);
        self.keep_equal_worn(&worn, tidy, &mut slots);
        self.prefer_owned(tidy, &mut slots);
        let without = &Without {
            until: Some(last),
            ..without.clone()
        };
        // What the search itself put into the items that stayed.
        let kept: BTreeMap<Slot, usize> = slots
            .iter()
            .filter_map(|(slot, index)| Some((*slot, *searched.get(index)?)))
            .collect();
        let chosen: Vec<usize> = slots.values().copied().collect();
        let score = |components: &BTreeMap<Slot, usize>| {
            let socketed = self.socketed(&slots, components);
            self.wearable_with(&chosen, &socketed)
                .then(|| self.ordered(&self.rate(&chosen, &socketed)))
        };
        // The sockets of the set as it stands now, without any component
        // that brings nothing.
        let components = match self.assign(&slots, without) {
            // Out of time before the best was sure: what the search had
            // found stays when it is the better of the two.
            Some(assigned) if assigned.timed_out => match (score(&assigned.components), score(&kept)) {
                (Some(new), Some(old)) if better(old, new) => kept,
                (None, Some(_)) => kept,
                _ => self.without_idle(&slots, assigned.components),
            },
            Some(assigned) => self.without_idle(&slots, assigned.components),
            // Out of time, or stopped: the components the search itself
            // found stay with their items.
            None => kept,
        };
        let chosen: Vec<usize> = slots.values().copied().collect();
        let socketed = self.socketed(&slots, &components);
        let points = self.wearer.points.and_then(|points| {
            let (bonus, needs) = self.attributes_of(&chosen, &socketed);
            let moved = points.moved(points.needed(&bonus, &needs));
            (moved != points).then_some(moved)
        });
        Solution {
            evaluation: self.rate(&chosen, &socketed),
            slots,
            components,
            proven_optimal: !found.timed_out,
            materials_short: false,
            points,
        }
    }

    /// Runs the search over the given groups.
    fn search(
        &self,
        groups: &[Group],
        fixed: &[Candidate],
        tiers: Vec<Vec<Candidate>>,
        without: &Without,
        run: &Run,
    ) -> Found {
        let mut search = Search::new(self, groups, fixed, tiers, &without.tight, run);
        for start in &run.start {
            search.start_from(fixed, start);
        }
        search.run(self.threads, run.reach);
        let mut found = Found {
            slots: BTreeMap::new(),
            components: BTreeMap::new(),
            timed_out: search.timed_out,
            complete: search.best.is_some(),
            first: search.best.map_or([0.0; 2], |best| [best[0], best[1]]),
        };
        for item in fixed {
            if let Location::Equipped(slot) = self.pool.items[item.index].location {
                found.slots.insert(slot, item.index);
            }
        }
        for (n, step) in search.steps.iter().enumerate() {
            if let Some(index) = search.best_picks[n] {
                found.slots.insert(step.slot, index);
                if let Some(number) = search.best_components[n] {
                    found.components.insert(step.slot, number);
                }
            }
        }
        found
    }

    /// The best loose components for the sockets of a set whose items are
    /// given. `None` when the character cannot wear the set.
    fn assign(&self, slots: &BTreeMap<Slot, usize>, without: &Without) -> Option<Found> {
        let mut sets = Sets::default();
        let mut groups = Vec::new();
        let mut fixed = Vec::new();
        for (slot, index) in slots {
            if self.locked.contains(slot) {
                fixed.push(self.candidate(*index, without, &mut sets));
            } else {
                let mut candidates = self.variants(*index, without, &mut sets);
                candidates.sort_by(|a, b| key(b).total_cmp(&key(a)));
                groups.push(Group {
                    slots: vec![*slot],
                    candidates,
                });
            }
        }
        let limit = match without.until {
            Some(until) => until
                .saturating_duration_since(Instant::now())
                .min(self.time_limit),
            None => self.time_limit,
        };
        if limit.is_zero() {
            return None;
        }
        let run = Run {
            must_fill: true,
            limit,
            ..Run::default()
        };
        let found = self.search(&groups, &fixed, sets.tiers, without, &run);
        found.complete.then_some(found)
    }

    /// The goals of a set of items with the best components in its
    /// sockets, and the attribute points it asks to move: a new item with a
    /// free socket may be the better one for that alone. `None` when the
    /// character cannot wear the set.
    fn socketed_score(&self, slots: &BTreeMap<Slot, usize>, without: &Without) -> Option<(Score, u32)> {
        let known = without
            .rated
            .borrow()
            .iter()
            .find(|(rated, _)| rated == slots)
            .map(|(_, score)| *score);
        if let Some(score) = known {
            return score;
        }
        let score = self.socketed_score_of(slots, without);
        // Out of time is no answer about the set.
        if score.is_some() || without.until.is_none_or(|until| Instant::now() < until) {
            without.rated.borrow_mut().push((slots.clone(), score));
        }
        score
    }

    fn socketed_score_of(&self, slots: &BTreeMap<Slot, usize>, without: &Without) -> Option<(Score, u32)> {
        let assigned = self.assign(slots, without)?;
        let chosen: Vec<usize> = slots.values().copied().collect();
        let socketed = self.socketed(slots, &assigned.components);
        let moved = match &self.wearer.points {
            Some(points) => {
                let (bonus, needs) = self.attributes_of(&chosen, &socketed);
                let needed = points.needed(&bonus, &needs);
                (0..3).map(|n| needed[n].saturating_sub(points.spent[n])).sum()
            }
            None => 0,
        };
        Some((self.ordered(&self.rate(&chosen, &socketed)), moved))
    }

    /// Leaves out every component that brings no goal forward, alone or
    /// as one of two: putting it in is work, and it may destroy the one
    /// it replaces.
    fn without_idle(
        &self,
        slots: &BTreeMap<Slot, usize>,
        mut components: BTreeMap<Slot, usize>,
    ) -> BTreeMap<Slot, usize> {
        let chosen: Vec<usize> = slots.values().copied().collect();
        let score = |components: &BTreeMap<Slot, usize>| {
            let socketed = self.socketed(slots, components);
            self.wearable_with(&chosen, &socketed)
                .then(|| self.ordered(&self.rate(&chosen, &socketed)))
        };
        loop {
            let Some(now) = score(&components) else {
                return components;
            };
            let idle = components.keys().copied().find(|slot| {
                let mut fewer = components.clone();
                fewer.remove(slot);
                score(&fewer).is_some_and(|s| no_worse(s, now))
            });
            if let Some(slot) = idle {
                components.remove(&slot);
                continue;
            }
            // Two components that only change places with what the items
            // hold: neither is idle alone, and both together are.
            let places: Vec<Slot> = components.keys().copied().collect();
            let pair = places.iter().enumerate().find_map(|(n, first)| {
                places[n + 1..].iter().find_map(|second| {
                    let mut fewer = components.clone();
                    fewer.remove(first);
                    fewer.remove(second);
                    score(&fewer)
                        .is_some_and(|s| no_worse(s, now))
                        .then_some((*first, *second))
                })
            });
            match pair {
                Some((first, second)) => {
                    components.remove(&first);
                    components.remove(&second);
                }
                None => return components,
            }
        }
    }
}

impl Problem<'_> {
    /// The integer program of the resistances. With `known`, the capped
    /// resistances and points a set has to reach, it is the program of the
    /// sets that reach them instead, with every choice free to be taken
    /// in part: what does not fit that program fits no set.
    fn drawn(
        &self,
        groups: &[Group],
        fixed: &[Candidate],
        tiers: &[Vec<Candidate>],
        without: &Without,
        known: Option<[f32; 2]>,
    ) -> Drawn {
        use microlp::{ComparisonOp, OptimizationDirection, Problem as Program, Variable};
        // A choice that is taken or not; in part as well when `whole` is false.
        fn switch(program: &mut Program, whole: bool, worth: f64) -> Variable {
            if whole {
                program.add_binary_var(worth)
            } else {
                program.add_var(0.0, (0.0, 1.0))
            }
        }
        // Enters what a choice brings into the rows of the sums.
        fn enter(
            choice: Variable,
            brings: &Candidate,
            gains: &mut [Row],
            caps: &mut [Row],
            flats: &mut [Row],
            percents: &mut [Row],
            materials: &mut [Row],
        ) {
            for (record, count) in &brings.takes {
                materials[*record].push((choice, f64::from(*count)));
            }
            for (r, (gain, cap)) in brings.gain.iter().zip(&brings.cap_gain).enumerate() {
                if *gain != 0.0 {
                    gains[r].push((choice, f64::from(*gain)));
                }
                if *cap != 0.0 {
                    caps[r].push((choice, f64::from(*cap)));
                }
            }
            for n in 0..3 {
                if brings.bonus.flat[n] != 0.0 {
                    flats[n].push((choice, f64::from(brings.bonus.flat[n])));
                }
                if brings.bonus.percent[n] != 0.0 {
                    percents[n].push((choice, f64::from(brings.bonus.percent[n])));
                }
            }
        }
        let whole = known.is_none();
        let resist = self.resist;
        let dims = resist.resistances.len();
        let mut program = Program::new(OptimizationDirection::Maximize);

        // What the fixed items bring.
        let mut value: Vec<f64> = resist
            .resistances
            .iter()
            .map(|r| f64::from(resist.start(*r)))
            .collect();
        let mut cap = vec![f64::from(crate::resist::BASE_CAP + resist.overcap); dims];
        let mut flat = self.wearer.attributes.flat.map(f64::from);
        let mut percent = self.wearer.attributes.percent.map(f64::from);
        let mut stock: Vec<f64> = without
            .tight
            .iter()
            .map(|record| f64::from(self.pool.stock.get(record).copied().unwrap_or(0)))
            .collect();
        let mut owned: Vec<Vec<usize>> = vec![Vec::new(); tiers.len()];
        for fixed in fixed {
            for r in 0..dims {
                value[r] += f64::from(fixed.gain[r]);
                cap[r] += f64::from(fixed.cap_gain[r]);
            }
            for n in 0..3 {
                flat[n] += f64::from(fixed.bonus.flat[n]);
                percent[n] += f64::from(fixed.bonus.percent[n]);
            }
            for (record, count) in &fixed.takes {
                stock[*record] -= f64::from(*count);
            }
            if let Some((set, piece)) = fixed.piece
                && !owned[set].contains(&piece)
            {
                owned[set].push(piece);
            }
        }

        // One choice per candidate. The rows of the sums it is part of:
        let mut gains: Vec<Row> = vec![Vec::new(); dims];
        let mut caps: Vec<Row> = vec![Vec::new(); dims];
        let mut flats: Vec<Row> = vec![Vec::new(); 3];
        let mut percents: Vec<Row> = vec![Vec::new(); 3];
        // Per attribute, how far the choices can move it: the flat bonus
        // down and up, the percent bonus down and up.
        let mut span = [[0.0f64; 4]; 3];
        let mut materials: Vec<Row> = vec![Vec::new(); stock.len()];
        let mut components: BTreeMap<usize, Row> = BTreeMap::new();
        let mut pieces: BTreeMap<(usize, usize), Row> = BTreeMap::new();
        // The lowest value each resistance can have, and the highest percent bonus.
        let mut lowest = value.clone();
        let mut picks: Vec<Pick> = Vec::new();
        let mut places: Vec<Vec<Vec<Variable>>> = Vec::new();
        let mut asking: Vec<(Row, Attributes)> = Vec::new();
        for (number, group) in groups.iter().enumerate() {
            let mut of_group = Vec::new();
            let mut all: Row = Vec::new();
            let mut by_item: BTreeMap<usize, Row> = BTreeMap::new();
            let count = group.slots.len() as f64;
            // What the choices of the group bring, and how often each kind
            // of them can be taken.
            let mut brought: Vec<(Vec<Candidate>, f64)> = Vec::new();
            // In a group of one slot an item and the loose component in it
            // are two choices: what they bring adds up, and the program is
            // far smaller than with one choice per pair. Not where a
            // component may replace the one in the socket: there the item
            // loses what the old one brought.
            if group.slots.len() == 1 && !self.replace_components {
                let mut items: Vec<(usize, Variable)> = Vec::new();
                let mut loose: Vec<(usize, Variable)> = Vec::new();
                let (mut of_items, mut of_loose) = (Vec::new(), Vec::new());
                for candidate in &group.candidates {
                    let known = items.iter().find(|(index, _)| *index == candidate.index);
                    let item = match known {
                        Some((_, choice)) => *choice,
                        None => {
                            let entry = &self.pool.items[candidate.index];
                            // Among equal sets the one that keeps most of what is worn.
                            let worn = matches!(entry.location, Location::Equipped(slot) if group.slots.contains(&slot));
                            let choice = switch(&mut program, whole, if worn { WORN } else { 0.0 });
                            let brings = Candidate {
                                takes: takes(without, entry.location.needs()),
                                ..self.values(&entry.item.stats)
                            };
                            enter(
                                choice,
                                &brings,
                                &mut gains,
                                &mut caps,
                                &mut flats,
                                &mut percents,
                                &mut materials,
                            );
                            all.push((choice, 1.0));
                            if let Some(piece) = candidate.piece {
                                pieces.entry(piece).or_default().push((choice, 1.0));
                            }
                            picks.push(Pick {
                                choice,
                                group: number,
                                item: Some(candidate.index),
                                component: None,
                            });
                            items.push((candidate.index, choice));
                            of_items.push(brings);
                            choice
                        }
                    };
                    let mut stands = vec![item];
                    if let Some(component) = candidate.component {
                        let known = loose.iter().find(|(other, _)| *other == component);
                        stands.push(match known {
                            Some((_, choice)) => *choice,
                            None => {
                                let entry = &self.pool.components[component];
                                // Among equal sets the one with fewer sockets to fill.
                                let choice = switch(&mut program, whole, -WORN / 4.0);
                                let needs = entry.needs.iter();
                                let brings = Candidate {
                                    takes: takes(
                                        without,
                                        needs.map(|(record, count)| (record.as_str(), *count)).collect(),
                                    ),
                                    ..self.values(&entry.component.stats)
                                };
                                enter(
                                    choice,
                                    &brings,
                                    &mut gains,
                                    &mut caps,
                                    &mut flats,
                                    &mut percents,
                                    &mut materials,
                                );
                                components.entry(component).or_default().push((choice, 1.0));
                                picks.push(Pick {
                                    choice,
                                    group: number,
                                    item: None,
                                    component: Some(component),
                                });
                                loose.push((component, choice));
                                of_loose.push(brings);
                                choice
                            }
                        });
                    }
                    of_group.push(stands);
                }
                // Components go into the items they fit, one into each: no
                // more of them than the items that take them. Said for the
                // items of each component and for all of them together,
                // so that parts of an item hold no more than parts of one
                // component either.
                let takers: Vec<Vec<Variable>> = loose
                    .iter()
                    .map(|(component, _)| {
                        let fits = &self.pool.components[*component].component.fits;
                        let fitting = items.iter().filter(|(index, _)| {
                            let of = &self.pool.items[*index].item;
                            of.saved.component.is_empty() && fits.contains(&of.component_slot)
                        });
                        fitting.map(|(_, item)| *item).collect()
                    })
                    .collect();
                let mut every: Vec<Variable> = Vec::new();
                for item in takers.iter().flatten() {
                    if !every.contains(item) {
                        every.push(*item);
                    }
                }
                let mut said: Vec<&Vec<Variable>> = Vec::new();
                for of in takers.iter().chain([&every]) {
                    if loose.is_empty() || said.contains(&of) {
                        continue;
                    }
                    said.push(of);
                    let within = loose
                        .iter()
                        .zip(&takers)
                        .filter(|(_, other)| other.iter().all(|item| of.contains(item)));
                    let mut row: Row = within.map(|((_, choice), _)| (*choice, 1.0)).collect();
                    row.extend(of.iter().map(|item| (*item, -1.0)));
                    program.add_constraint(&row[..], ComparisonOp::Le, 0.0);
                }
                brought.push((of_items, 1.0));
                brought.push((of_loose, 1.0));
            } else {
                for candidate in &group.candidates {
                    // Among equal sets the one that keeps most of what is worn.
                    let worn = candidate.component.is_none()
                        && matches!(self.pool.items[candidate.index].location, Location::Equipped(slot) if group.slots.contains(&slot));
                    let choice = switch(&mut program, whole, if worn { WORN } else { 0.0 });
                    of_group.push(vec![choice]);
                    picks.push(Pick {
                        choice,
                        group: number,
                        item: Some(candidate.index),
                        component: candidate.component,
                    });
                    all.push((choice, 1.0));
                    by_item.entry(candidate.index).or_default().push((choice, 1.0));
                    if let Some(number) = candidate.component {
                        components.entry(number).or_default().push((choice, 1.0));
                    }
                    if let Some(piece) = candidate.piece {
                        pieces.entry(piece).or_default().push((choice, 1.0));
                    }
                    enter(
                        choice,
                        candidate,
                        &mut gains,
                        &mut caps,
                        &mut flats,
                        &mut percents,
                        &mut materials,
                    );
                }
                brought.push((group.candidates.clone(), count));
            }
            for (brings, count) in &brought {
                for r in 0..dims {
                    let least = brings.iter().map(|c| c.gain[r]).fold(0.0f32, f32::min);
                    lowest[r] += f64::from(least) * count;
                }
                for n in 0..3 {
                    let of = |pick: &dyn Fn(&Candidate) -> f32| {
                        let values = brings.iter().map(pick);
                        let low = values.clone().fold(0.0f32, f32::min);
                        let high = values.fold(0.0f32, f32::max);
                        [f64::from(low) * count, f64::from(high) * count]
                    };
                    let (flat, percent) = (of(&|c| c.bonus.flat[n]), of(&|c| c.bonus.percent[n]));
                    for (sum, add) in span[n].iter_mut().zip(flat.into_iter().chain(percent)) {
                        *sum += add;
                    }
                }
            }
            program.add_constraint(&all[..], ComparisonOp::Le, count);
            places.push(of_group);
            for (index, variants) in by_item {
                if variants.len() > 1 {
                    program.add_constraint(&variants[..], ComparisonOp::Le, 1.0);
                }
                let needs = self.pool.items[index].item.requirements.attributes;
                if needs.iter().any(|need| *need > 0.0) {
                    asking.push((variants, needs));
                }
            }
        }
        for (number, uses) in &components {
            let count = self.pool.components[*number].count;
            if (count as usize) < uses.len() {
                program.add_constraint(&uses[..], ComparisonOp::Le, f64::from(count));
            }
        }
        for (uses, stock) in materials.iter().zip(&stock) {
            if !uses.is_empty() {
                program.add_constraint(&uses[..], ComparisonOp::Le, *stock);
            }
        }

        // The sets: per set one tier is on, the one for the number of its
        // different pieces among the choices.
        for (set, tiers) in tiers.iter().enumerate() {
            let matters = |tier: &Candidate| {
                tier.gain.iter().chain(&tier.cap_gain).any(|v| *v != 0.0)
                    || tier
                        .bonus
                        .flat
                        .iter()
                        .chain(&tier.bonus.percent)
                        .any(|v| *v != 0.0)
            };
            if !tiers.iter().any(matters) {
                continue;
            }
            // Row of the piece count: the pieces picked, minus the tier's number.
            let mut count: Row = Vec::new();
            let mut open = 0usize;
            for ((of, piece), uses) in &pieces {
                if *of != set || owned[set].contains(piece) {
                    continue;
                }
                let held = switch(&mut program, whole, 0.0);
                let mut least = uses.clone();
                least.push((held, -1.0));
                program.add_constraint(&least[..], ComparisonOp::Ge, 0.0);
                let mut most = uses.clone();
                most.push((held, -(uses.len() as f64)));
                program.add_constraint(&most[..], ComparisonOp::Le, 0.0);
                count.push((held, 1.0));
                open += 1;
            }
            let mut one: Row = Vec::new();
            let top = tiers.len() - 1;
            for (number, tier) in tiers.iter().enumerate() {
                let on = switch(&mut program, whole, 0.0);
                one.push((on, 1.0));
                if number > 0 {
                    count.push((on, -(number as f64)));
                }
                if number == top && owned[set].len() + open > top {
                    // More pieces than tiers: the highest tier stays on.
                    let above = program.add_var(0.0, (0.0, (owned[set].len() + open - top) as f64));
                    count.push((above, -1.0));
                    program.add_constraint(
                        &[(above, 1.0), (on, -((owned[set].len() + open - top) as f64))][..],
                        ComparisonOp::Le,
                        0.0,
                    );
                }
                for r in 0..dims {
                    if tier.gain[r] != 0.0 {
                        gains[r].push((on, f64::from(tier.gain[r])));
                    }
                    if tier.cap_gain[r] != 0.0 {
                        caps[r].push((on, f64::from(tier.cap_gain[r])));
                    }
                }
                for n in 0..3 {
                    if tier.bonus.flat[n] != 0.0 {
                        flats[n].push((on, f64::from(tier.bonus.flat[n])));
                    }
                    if tier.bonus.percent[n] != 0.0 {
                        percents[n].push((on, f64::from(tier.bonus.percent[n])));
                    }
                }
            }
            program.add_constraint(&one[..], ComparisonOp::Eq, 1.0);
            program.add_constraint(&count[..], ComparisonOp::Eq, -(owned[set].len() as f64));
            for r in 0..dims {
                let least = tiers.iter().map(|t| t.gain[r]).fold(0.0f32, f32::min);
                lowest[r] += f64::from(least);
            }
            for n in 0..3 {
                let of = |pick: &dyn Fn(&Candidate) -> f32| {
                    let values = tiers.iter().map(pick);
                    let low = values.clone().fold(0.0f32, f32::min);
                    let high = values.fold(0.0f32, f32::max);
                    [f64::from(low), f64::from(high)]
                };
                let (flat, percent) = (of(&|t| t.bonus.flat[n]), of(&|t| t.bonus.percent[n]));
                for (sum, add) in span[n].iter_mut().zip(flat.into_iter().chain(percent)) {
                    *sum += add;
                }
            }
        }

        // The goal: the capped resistances first, then the points that count.
        let capped = resist.prefer == Prefer::Capped;
        let at = f64::from(resist.capped_at() - EPSILON);
        let target = resist.target.map_or(f64::INFINITY, f64::from);
        let mut all_points: Row = Vec::new();
        let mut all_reached: Row = Vec::new();
        for r in 0..dims {
            // No more than the value, no more than the limit.
            let kept = resist.kept(resist.resistances[r], f32::INFINITY);
            let points = program.add_var(
                if whole { 1.0 } else { 0.0 },
                (LOWEST, target.min(f64::from(kept))),
            );
            all_points.push((points, 1.0));
            let mut row = vec![(points, 1.0)];
            row.extend(gains[r].iter().map(|(choice, gain)| (*choice, -gain)));
            program.add_constraint(&row[..], ComparisonOp::Le, value[r]);
            let mut row = vec![(points, 1.0)];
            row.extend(caps[r].iter().map(|(choice, gain)| (*choice, -gain)));
            program.add_constraint(&row[..], ComparisonOp::Le, cap[r]);
            if capped {
                // On only when the value reaches the cap.
                let reached = switch(&mut program, whole, CAPPED);
                all_reached.push((reached, 1.0));
                let slack = (at - lowest[r]).max(0.0);
                let mut row = gains[r].clone();
                row.push((reached, -slack));
                program.add_constraint(&row[..], ComparisonOp::Ge, at - slack - value[r]);
            }
        }

        if let Some([capped, points]) = known {
            program.add_constraint(&all_points[..], ComparisonOp::Ge, f64::from(points) - TIE);
            if !all_reached.is_empty() {
                program.add_constraint(&all_reached[..], ComparisonOp::Ge, f64::from(capped) - TIE);
            }
        }
        // What the items ask of the wearer is not in the program: the
        // solver is slow with it. A set that cannot be worn splits the
        // program in two instead, on an item of the set that asks most of
        // an attribute: one program without the item, one with it and with
        // a row that asks for the attribute, in a weaker form than it is
        // (every percent bonus that could be there is taken as there, the
        // attribute points go wherever they help).
        let listed = flat.iter().all(|f| f.is_finite());
        let mut spent: Vec<Option<Variable>> = vec![None; 3];
        if listed && let Some(points) = &self.wearer.points {
            let all = points.spent.iter().sum::<u32>() + points.unspent;
            let mut row: Row = Vec::new();
            for n in 0..3 {
                let moved = program.add_var(0.0, (0.0, f64::from(all)));
                row.push((moved, 1.0));
                spent[n] = Some(moved);
                flat[n] -= f64::from(points.spent[n]) * f64::from(points.step[n]);
            }
            program.add_constraint(&row[..], ComparisonOp::Le, f64::from(all));
        }
        Drawn {
            program,
            picks,
            places,
            flats,
            percents,
            span,
            flat,
            percent,
            spent,
            listed,
        }
    }

    /// The best set for the resistances alone, found and proven by a solver
    /// for integer programs instead of the search. Out of time or failed,
    /// it gives the best set it has with `timed_out` set, or `None`; `None`
    /// as well when the rating of this module does not confirm its count.
    ///
    /// Items, components, scarce materials, raised caps and set bonuses are
    /// in the program as they are. What the wearer can wear is not linear;
    /// the program holds a weaker form of it, and a set that still cannot
    /// be worn is ruled out and the program solved again.
    fn solved_lead(
        &self,
        groups: &[Group],
        fixed: &[Candidate],
        tiers: &[Vec<Candidate>],
        without: &Without,
        limit: Duration,
    ) -> Option<Found> {
        use microlp::{ComparisonOp, Problem as Program};
        // How long the solver runs before it is asked again.
        const STRETCH: Duration = Duration::from_millis(250);
        // How many programs are solved side by side.
        const BATCH: usize = 4;
        // A program, what it can reach at most, and the items that have their row.
        type Open = (Program, f64, Vec<(usize, usize)>);
        // What came of a program.
        enum Solved {
            /// No set that beats the best one.
            Nothing,
            /// Out of time, stopped or failed.
            Late,
            /// The rating does not confirm the solver's count.
            Wrong,
            /// A set the character can wear, and its count.
            Set(Found, f64),
            /// Programs to solve in its place.
            More(Vec<Open>),
        }

        let started = Instant::now();
        let Drawn {
            program,
            picks,
            flats,
            percents,
            span,
            flat,
            percent,
            spent,
            listed,
            ..
        } = self.drawn(groups, fixed, tiers, without, None);
        // The programs still to solve: what they can reach at most, and the
        // items that have their row.
        let mut open: Vec<Open> = vec![(program, f64::INFINITY, Vec::new())];
        let mut best: Option<(Found, f64)> = None;
        let mut options = microlp::SolveOptions::default();
        options.time_limit = Some(STRETCH);
        // Far below what a worn item adds, so that none of them is missed.
        options.tolerances.prune_epsilon = 1e-11;
        // In short stretches, to see a stop and the end of the time.
        let over =
            || started.elapsed() >= limit || self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed));
        // Solves one program. `settled` says that a program before it in
        // the order has a set that this one cannot beat any more.
        let solve = |open: Open, reached: f64, settled: &dyn Fn() -> bool| -> Solved {
            let (mut program, _, mut rowed) = open;
            if over() {
                return Solved::Late;
            }
            let mut outcome = program.solve_with(options.clone());
            // The solution, or `Some(None)` when nothing fits this program.
            let solution = loop {
                match outcome {
                    Ok(solved) if solved.is_optimal() => break solved.into_solution().ok().map(Some),
                    Ok(_) if over() => break None,
                    Ok(_) if settled() => return Solved::Nothing,
                    Ok(solved) => outcome = solved.resume(),
                    Err(microlp::Error::Infeasible) => break Some(None),
                    Err(_) => break None,
                }
            };
            let solution = match solution {
                Some(Some(solution)) => solution,
                Some(None) => return Solved::Nothing,
                None => return Solved::Late,
            };
            let objective = solution.objective();
            if objective <= reached + TIE {
                return Solved::Nothing;
            }
            let taken: Vec<&Pick> = picks
                .iter()
                .filter(|pick| solution.var_value(pick.choice) > 0.5)
                .collect();
            let mut found = Found {
                slots: BTreeMap::new(),
                components: BTreeMap::new(),
                timed_out: false,
                complete: true,
                first: [0.0; 2],
            };
            for item in fixed {
                if let Location::Equipped(slot) = self.pool.items[item.index].location {
                    found.slots.insert(slot, item.index);
                }
            }
            for (number, group) in groups.iter().enumerate() {
                let of_group = || taken.iter().filter(|pick| pick.group == number);
                // A component that is a choice of its own goes into the item of its group.
                let loose = of_group().find(|pick| pick.item.is_none());
                let items = of_group().filter_map(|pick| Some((pick.item?, pick.component)));
                for (slot, (index, component)) in group.slots.iter().zip(items) {
                    found.slots.insert(*slot, index);
                    if let Some(number) = component.or(loose.and_then(|pick| pick.component)) {
                        found.components.insert(*slot, number);
                    }
                }
            }
            let chosen: Vec<usize> = found.slots.values().copied().collect();
            let socketed = self.socketed(&found.slots, &found.components);
            let affordable = self.affordable(&found.slots, &found.components).is_none();
            if affordable && self.wearable_with(&chosen, &socketed) {
                let score = self.ordered(&self.rate(&chosen, &socketed));
                found.first = [score[0], score[1]];
                // The solver's own count has to be what the rating says.
                let own = f64::from(score[0]) * CAPPED + f64::from(score[1]);
                if (objective - own).abs() >= TIE {
                    return Solved::Wrong;
                }
                return Solved::Set(found, own);
            }
            // An item of the set that asks most of an attribute and has no row yet.
            let (_, needs) = self.attributes_of(&chosen, &socketed);
            let asks = taken.iter().filter_map(|pick| pick.item).find_map(|index| {
                let own = self.pool.items[index].item.requirements.attributes;
                (0..3)
                    .find(|n| own[*n] > 0.0 && own[*n] >= needs[*n] && !rowed.contains(&(index, *n)))
                    .map(|n| (index, n, own[n]))
            });
            let Some((index, n, need)) = asks.filter(|_| affordable && listed) else {
                // Not this set: one of its choices has to go, or another to come.
                let row: Row = picks
                    .iter()
                    .map(|pick| {
                        let part = taken.iter().any(|other| other.choice == pick.choice);
                        (pick.choice, if part { 1.0 } else { -1.0 })
                    })
                    .collect();
                program.add_constraint(&row[..], ComparisonOp::Le, taken.len() as f64 - 1.0);
                return Solved::More(vec![(program, objective, rowed)]);
            };
            let variants: Row = picks
                .iter()
                .filter(|pick| pick.item == Some(index))
                .map(|pick| (pick.choice, 1.0))
                .collect();
            let mut out = program.clone();
            out.add_constraint(&variants[..], ComparisonOp::Le, 0.0);
            let out = (out, objective, rowed.clone());
            program.add_constraint(&variants[..], ComparisonOp::Ge, 1.0);
            // The attribute is flat × (100 + percent) / 100. With both
            // between their bounds, it is at most what these two rows say.
            let [flat_low, flat_high, percent_low, percent_high] = span[n];
            let points = self.wearer.points.as_ref().zip(spent[n]);
            let step = points.map_or(0.0, |(points, _)| f64::from(points.step[n]));
            let all = self.wearer.points.as_ref().map_or(0.0, |points| {
                f64::from(points.spent.iter().sum::<u32>() + points.unspent)
            });
            let (flat_low, flat_high) = (flat[n] + flat_low, flat[n] + flat_high + step * all);
            let (percent_low, percent_high) = (percent[n] + percent_low, percent[n] + percent_high);
            let need = f64::from(need) - f64::from(ATTRIBUTE_SLACK);
            for (by_flat, by_percent) in [(percent_low, flat_high), (percent_high, flat_low)] {
                // (100 + by_flat) × flat + by_percent × percent ≥ 100 × need + by_flat × by_percent
                let mut row: Row = flats[n]
                    .iter()
                    .map(|(choice, bonus)| (*choice, (100.0 + by_flat) * bonus))
                    .collect();
                if let Some((_, moved)) = points {
                    row.push((moved, (100.0 + by_flat) * step));
                }
                for (choice, bonus) in &percents[n] {
                    match row.iter_mut().find(|(other, _)| other == choice) {
                        Some(entry) => entry.1 += by_percent * bonus,
                        None => row.push((*choice, by_percent * bonus)),
                    }
                }
                let fixed = (100.0 + by_flat) * flat[n] + by_percent * percent[n];
                program.add_constraint(
                    &row[..],
                    ComparisonOp::Ge,
                    100.0 * need + by_flat * by_percent - fixed,
                );
            }
            rowed.push((index, n));
            Solved::More(vec![out, (program, objective, rowed)])
        };
        let unproven = |best: Option<(Found, f64)>| {
            best.map(|(found, _)| Found {
                timed_out: true,
                ..found
            })
        };
        loop {
            let reached = best.as_ref().map_or(f64::NEG_INFINITY, |(_, own)| *own);
            open.retain(|(_, bound, _)| *bound > reached + TIE);
            if open.is_empty() {
                return best.map(|(found, _)| found);
            }
            // The most promising programs, side by side on the threads.
            // Their number does not depend on the threads, and what comes
            // of them is taken in their order: the answer is the same
            // whichever of them is done first.
            open.sort_by(|a, b| b.1.total_cmp(&a.1));
            let batch: Vec<Open> = open.drain(..BATCH.min(open.len())).collect();
            let bounds: Vec<f64> = batch.iter().map(|(_, bound, _)| *bound).collect();
            let count = batch.len();
            let waiting: Mutex<Vec<Option<Open>>> = Mutex::new(batch.into_iter().map(Some).collect());
            // Per program of the batch, the count of the set it found.
            let sets: Mutex<Vec<Option<f64>>> = Mutex::new(vec![None; count]);
            let done: Mutex<Vec<Option<Solved>>> = Mutex::new((0..count).map(|_| None).collect());
            let next = AtomicUsize::new(0);
            std::thread::scope(|scope| {
                for _ in 0..self.threads.clamp(1, count) {
                    scope.spawn(|| {
                        loop {
                            let number = next.fetch_add(1, Ordering::Relaxed);
                            let taken = locked(&waiting).get_mut(number).and_then(Option::take);
                            let Some(open) = taken else {
                                break;
                            };
                            let settled = || {
                                locked(&sets)[..number]
                                    .iter()
                                    .flatten()
                                    .any(|own| own + TIE >= bounds[number])
                            };
                            let solved = if settled() {
                                Solved::Nothing
                            } else {
                                solve(open, reached, &settled)
                            };
                            if let Solved::Set(_, own) = &solved {
                                locked(&sets)[number] = Some(*own);
                            }
                            locked(&done)[number] = Some(solved);
                        }
                    });
                }
            });
            let solved: Vec<Solved> = done
                .into_inner()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .into_iter()
                .map(|solved| solved.unwrap_or(Solved::Late))
                .collect();
            let mut late = false;
            for solved in solved {
                match solved {
                    Solved::Nothing => {}
                    Solved::Late => late = true,
                    Solved::Wrong => return None,
                    Solved::Set(found, own) => {
                        if best.as_ref().is_none_or(|(_, reached)| own > reached + TIE) {
                            best = Some((found, own));
                        }
                    }
                    Solved::More(programs) => open.extend(programs),
                }
            }
            if late {
                return unproven(best);
            }
        }
    }

    /// Puts a worn item back wherever that costs nothing: a swap or an empty
    /// slot that brings no goal forward is no advice worth following.
    fn keep_equal_worn(&self, worn: &[(Slot, usize)], without: &Without, slots: &mut BTreeMap<Slot, usize>) {
        let score = |slots: &BTreeMap<Slot, usize>| self.socketed_score(slots, without);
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
                // Not when it takes more attribute points to move.
                if score(&with).is_some_and(|s| no_worse(s.0, now.0) && s.1 <= now.1) {
                    *slots = with;
                    changed = true;
                }
            }
            if !changed {
                return;
            }
        }
    }

    /// Replaces a crafted item by one that is there already wherever that
    /// costs nothing: crafting takes materials and iron.
    fn prefer_owned(&self, without: &Without, slots: &mut BTreeMap<Slot, usize>) {
        let crafted = |index: usize| matches!(self.pool.items[index].location, Location::Craft { .. });
        let places: Vec<(Slot, usize)> = slots
            .iter()
            .map(|(slot, index)| (*slot, *index))
            .filter(|(_, index)| crafted(*index))
            .collect();
        for (slot, index) in places {
            let Some(now) = self.socketed_score(slots, without) else {
                return;
            };
            let kind = self.pool.items[index].item.kind;
            for (other, entry) in self.pool.items.iter().enumerate() {
                if entry.item.kind != kind
                    || crafted(other)
                    || without.items.contains(&other)
                    || entry.item.requirements.level > self.wearer.level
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
                if self
                    .socketed_score(&with, without)
                    .is_some_and(|s| no_worse(s.0, now.0) && s.1 <= now.1)
                {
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
}

/// What `needs` takes of the materials that can run out.
fn takes(without: &Without, needs: Vec<(&str, u32)>) -> Vec<(usize, u32)> {
    let mut all: Vec<(usize, u32)> = Vec::new();
    for (record, count) in needs {
        if let Some(number) = without.tight.iter().position(|t| t == record) {
            add_take(&mut all, (number, count));
        }
    }
    all
}

/// Adds to a list of materials taken, one entry per material.
fn add_take(all: &mut Vec<(usize, u32)>, (number, count): (usize, u32)) {
    match all.iter_mut().find(|(n, _)| *n == number) {
        Some((_, sum)) => *sum += count,
        None => all.push((number, count)),
    }
}

/// What the search sorts the choices of a slot by: the resistance points.
fn key(candidate: &Candidate) -> f32 {
    candidate.gain.iter().sum()
}

/// The scores of a set by goal, the first goal first, all to be maximised.
pub type Score = [f32; 6];

/// True when the scores `a` are better than `b`: first goal first.
pub fn better(a: Score, b: Score) -> bool {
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
/// at; with `first_only` damage and skills are left out, as for a search
/// that is after the resistances alone. A piece of a set is only matched by
/// another copy of the same piece.
fn at_least(a: &Candidate, b: &Candidate, first_only: bool) -> bool {
    (b.piece.is_none() || a.piece == b.piece)
        && (first_only || (a.damage >= b.damage && a.tough >= b.tough))
        && (0..3).all(|n| {
            a.needs[n] <= b.needs[n]
                && a.bonus.flat[n] >= b.bonus.flat[n]
                && a.bonus.percent[n] >= b.bonus.percent[n]
        })
        && a.gain.iter().zip(&b.gain).all(|(x, y)| x >= y)
        && a.cap_gain.iter().zip(&b.cap_gain).all(|(x, y)| x >= y)
        && (first_only || a.skill.iter().zip(&b.skill).all(|(x, y)| x >= y))
}

/// True when `a` can stand in for `b` in any set: it is at least as good
/// and takes no more of anything that can run out.
fn beats(a: &Candidate, b: &Candidate, first_only: bool) -> bool {
    at_least(a, b, first_only)
        && (!a.scarce || a.component == b.component)
        && a.takes.iter().all(|(record, count)| {
            b.takes
                .iter()
                .any(|(other, most)| other == record && most >= count)
        })
}

/// True when a choice brings nothing that an empty slot does not have.
fn idle(c: &Candidate, first_only: bool) -> bool {
    c.piece.is_none()
        && c.gain.iter().chain(&c.cap_gain).all(|v| *v <= 0.0)
        && c.bonus.flat.iter().chain(&c.bonus.percent).all(|v| *v <= 0.0)
        && (first_only || (c.damage <= 0.0 && c.tough <= 0.0 && c.skill.iter().all(|v| *v <= 0.0)))
}

/// Removes choices that are never needed: one that another choice of the
/// same item beats or equals, and one that as many other items beat or equal
/// as the group has slots, because it can always be swapped for one of them
/// without loss. A choice only beats one that takes at least as much of
/// what can run out: another slot may have taken the last of it.
fn drop_dominated(group: &mut Group, first_only: bool) {
    let slots = group.slots.len();
    let candidates = &group.candidates;
    let keep: Vec<bool> = candidates
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut better: Vec<usize> = Vec::new();
            for (j, d) in candidates.iter().enumerate() {
                if j == i || !beats(d, c, first_only) || (beats(c, d, first_only) && j > i) {
                    continue;
                }
                if d.index == c.index {
                    return false;
                }
                if !better.contains(&d.index) {
                    better.push(d.index);
                }
            }
            better.len() < slots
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
#[derive(Clone)]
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
    /// The least each resistance can end up with from these steps: what
    /// the worst choice takes away, 0 or less.
    loss: Vec<f32>,
    cap_gain: Vec<f32>,
    damage: f32,
    tough: f32,
    skill: Vec<f32>,
    bonus: AttributeBonus,
}

/// A weighting of the resistances, each weight between 0 and 1. A value is
/// never worth more than `weight * value + (1 - weight) * cap`, whatever the
/// weight, and that sum can be maximised slot by slot. Weights that fit the
/// pool give a much sharper bound than looking at each resistance alone.
/// What a point of each resistance counts in a weighting, and what a
/// choice pays there for the things that can run out.
#[derive(Clone, PartialEq)]
struct Weights {
    resist: Vec<f32>,
    /// Per material that can run out, the price of one.
    stock: Vec<f32>,
    /// Per loose component, the price of one.
    parts: Vec<f32>,
}

#[derive(Clone)]
struct Weighting {
    weights: Weights,
    /// `rest[d]`: the most weighted points the steps `d..` can add.
    rest: Vec<f32>,
    /// Per price of [`PRICES`], by depth: the most the steps `d..` can add
    /// to the second goal when every weighted point is worth that price on
    /// top. A set that keeps up with the best resistances found cannot give
    /// points away for the second goal, and this says how much that costs.
    second: Vec<Vec<f32>>,
    /// The materials and components with a price, by number.
    stock_priced: Vec<(usize, f32)>,
    parts_priced: Vec<(usize, f32)>,
}

/// What a weighted resistance point is worth in units of the second goal,
/// tried side by side; the lowest bound counts.
const PRICES: [f32; 4] = [0.5, 2.0, 8.0, 32.0];

impl Weighting {
    fn new(weights: Weights, steps: &[Step], second: &dyn Fn(&Candidate) -> f32) -> Self {
        let mut rest = vec![0.0; steps.len() + 1];
        let mut priced = vec![vec![0.0; steps.len() + 1]; PRICES.len()];
        for depth in (0..steps.len()).rev() {
            let step = &steps[depth];
            rest[depth] = rest[depth + 1] + Self::best(&weights, step).1;
            for (price, rest) in PRICES.iter().zip(&mut priced) {
                let worth = |c: &Candidate| second(c) + price * Self::points(&weights, c);
                rest[depth] = rest[depth + 1] + ranked(step.candidates.iter().map(worth), step.later);
            }
        }
        let priced_only = |prices: &[f32]| -> Vec<(usize, f32)> {
            prices
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, price)| *price > 0.0)
                .collect()
        };
        Self {
            stock_priced: priced_only(&weights.stock),
            parts_priced: priced_only(&weights.parts),
            weights,
            rest,
            second: priced,
        }
    }

    /// The weighted points of a choice, less what it pays for the things
    /// it takes. Without the prices every slot would be granted the same
    /// last component or the same last materials.
    fn points(weights: &Weights, candidate: &Candidate) -> f32 {
        let points: f32 = weights
            .resist
            .iter()
            .zip(&candidate.gain)
            .map(|(w, g)| w * g)
            .sum();
        let materials: f32 = candidate
            .takes
            .iter()
            .map(|(record, count)| weights.stock[*record] * *count as f32)
            .sum();
        points - materials - candidate.component.map_or(0.0, |number| weights.parts[number])
    }

    /// What the things that are left are worth at the prices of the weighting.
    fn left(&self, stock: &[u32], counts: &[u32], used: &[u32]) -> f32 {
        let materials: f32 = self
            .stock_priced
            .iter()
            .map(|(record, price)| price * stock[*record] as f32)
            .sum();
        let parts: f32 = self
            .parts_priced
            .iter()
            .map(|(number, price)| price * (counts[*number] - used[*number]) as f32)
            .sum();
        materials + parts
    }

    /// The candidate a step is granted (see [`Step::later`]) and its
    /// weighted points; an empty slot gives 0.
    fn best(weights: &Weights, step: &Step) -> (Option<usize>, f32) {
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
    /// from "every point counts, nothing costs" towards the weights and
    /// prices with the lowest bound. `stock` and `counts` say how much
    /// there is of the materials and loose components.
    fn fitted(
        steps: &[Step],
        start: &[f32],
        cap: &[f32],
        stock: &[u32],
        counts: &[u32],
        second: &dyn Fn(&Candidate) -> f32,
    ) -> Vec<Self> {
        const ROUNDS: usize = 300;
        const KEPT: usize = 16;
        let dims = start.len();
        let mut weights = Weights {
            resist: vec![1.0f32; dims],
            stock: vec![0.0; stock.len()],
            parts: vec![0.0; counts.len()],
        };
        let mut found: Vec<(f32, Weights)> = Vec::new();
        for round in 0..ROUNDS {
            let mut value = start.to_vec();
            let mut taken = vec![0.0f32; stock.len()];
            let mut used = vec![0.0f32; counts.len()];
            let mut bound = 0.0;
            for step in steps {
                let (position, points) = Self::best(&weights, step);
                bound += points;
                if let Some(position) = position {
                    let candidate = &step.candidates[position];
                    for r in 0..dims {
                        value[r] += candidate.gain[r];
                    }
                    for (record, count) in &candidate.takes {
                        taken[*record] += *count as f32;
                    }
                    if let Some(number) = candidate.component {
                        used[number] += 1.0;
                    }
                }
            }
            for r in 0..dims {
                bound += weights.resist[r] * start[r] + (1.0 - weights.resist[r]) * cap[r];
            }
            for (price, stored) in weights.stock.iter().zip(stock) {
                bound += price * *stored as f32;
            }
            for (price, count) in weights.parts.iter().zip(counts) {
                bound += price * *count as f32;
            }
            found.push((bound, weights.clone()));
            // Where the best picks overshoot the cap, the points count
            // less; what they take too much of gets dearer.
            let pace = 1.0 / (1.0 + round as f32).sqrt();
            for r in 0..dims {
                weights.resist[r] = (weights.resist[r] - 0.002 * pace * (value[r] - cap[r])).clamp(0.0, 1.0);
            }
            for (n, price) in weights.stock.iter_mut().enumerate() {
                *price = (*price + 2.0 * pace * (taken[n] - stock[n] as f32)).max(0.0);
            }
            for (n, price) in weights.parts.iter_mut().enumerate() {
                *price = (*price + 2.0 * pace * (used[n] - counts[n] as f32)).max(0.0);
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.dedup_by(|a, b| a.1 == b.1);
        found.truncate(KEPT);
        found
            .into_iter()
            .map(|(_, weights)| Self::new(weights, steps, second))
            .collect()
    }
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
            loss: vec![0.0; dims],
            cap_gain: vec![0.0; dims],
            damage: 0.0,
            tough: 0.0,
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
            here.loss[r] += steps[depth]
                .candidates
                .iter()
                .map(|c| c.gain[r])
                .fold(0.0, f32::min);
            here.cap_gain[r] += best(&|c| c.cap_gain[r]);
        }
        here.damage += best(&|c| c.damage);
        here.tough += best(&|c| c.tough);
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

/// The best set the threads of a search have found so far.
struct Lead {
    score: Score,
    /// The number of the branch that found it; 0 for a set the search
    /// started from.
    task: usize,
    picks: Vec<Option<usize>>,
    components: Vec<Option<usize>>,
}

/// What the threads of one search share.
struct Shared {
    lead: Mutex<Option<Lead>>,
    /// The next branch to hand out.
    next: AtomicUsize,
    /// Set when a thread ran out of time or was stopped.
    stop: AtomicBool,
}

impl Shared {
    fn lead(&self) -> std::sync::MutexGuard<'_, Option<Lead>> {
        self.lead
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// How many slots deep a search is cut into branches for its threads.
const SPLIT: usize = 2;
/// How many slots deep the branches that cannot reach the proven
/// resistances are left out: each slot more leaves out more of them.
const SIFTED: usize = 3;
/// With more branches than this, they are not cut finer.
const MANY: usize = 10_000;

#[derive(Clone)]
struct Search<'a> {
    problem: &'a Problem<'a>,
    steps: Vec<Step<'a>>,
    /// `rest[d]` covers the steps `d..`.
    rest: Vec<Rest>,
    weightings: Vec<Weighting>,
    value: Vec<f32>,
    cap: Vec<f32>,
    damage: f32,
    tough: f32,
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
    /// The loose component of each pick.
    components: Vec<Option<usize>>,
    /// Position of each pick in its candidate list, to keep a group's picks apart.
    positions: Vec<Option<usize>>,
    best_picks: Vec<Option<usize>>,
    best_components: Vec<Option<usize>>,
    /// How many copies the pool holds of each loose component, and how many the picks use.
    counts: Vec<u32>,
    used: Vec<u32>,
    /// What is left of each material that can run out.
    stock: Vec<u32>,
    /// True when no slot may stay empty.
    must_fill: bool,
    first_only: bool,
    known_first: Option<[f32; 2]>,
    limit: Duration,
    /// Up to where the points of each resistance come before the other
    /// goals, whatever its cap.
    most: Vec<f32>,
    /// True when every resistance value of the search is a whole number:
    /// then so is the first goal of every set, and a bound on it can be
    /// rounded down.
    whole: bool,
    /// The best score this thread prunes with: its own, or that of a
    /// branch before its own.
    best: Option<Score>,
    /// The best score of a branch after this one. Only a set that is truly
    /// worse is cut with it: among equal sets the earlier branch wins, so
    /// that the answer does not depend on which thread was faster.
    ahead: Option<Score>,
    /// The number of the branch this thread works on, from 1.
    task: usize,
    shared: Option<Arc<Shared>>,
    started: Instant,
    nodes: u64,
    timed_out: bool,
}

impl<'a> Search<'a> {
    fn new(
        problem: &'a Problem<'a>,
        groups: &'a [Group],
        fixed: &[Candidate],
        sets: Vec<Vec<Candidate>>,
        tight: &[String],
        run: &Run,
    ) -> Self {
        let steps = steps_of(groups);
        let dims = problem.resist.resistances.len();
        let skills = problem.skills.skills.len();
        let rest = rest_of(&steps, dims, skills);

        let resist = problem.resist;
        let mut value: Vec<f32> = resist.resistances.iter().map(|r| resist.start(*r)).collect();
        let mut cap = vec![crate::resist::BASE_CAP + resist.overcap; dims];
        let mut damage = 0.0;
        let mut tough = 0.0;
        let mut skill = vec![0.0; skills];
        let mut bonus = problem.wearer.attributes;
        let mut needs: Attributes = [0.0; 3];
        let mut stock: Vec<u32> = tight
            .iter()
            .map(|record| problem.pool.stock.get(record).copied().unwrap_or(0))
            .collect();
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
            tough += fixed.tough;
            for s in 0..skills {
                skill[s] += fixed.skill[s];
            }
            bonus.add(&fixed.bonus);
            needs = [0, 1, 2].map(|n| needs[n].max(fixed.needs[n]));
            for (record, count) in &fixed.takes {
                stock[*record] = stock[*record].saturating_sub(*count);
            }
        }
        let count = steps.len();
        let is_whole = |c: &Candidate| c.gain.iter().chain(&c.cap_gain).all(|v| v.fract() == 0.0);
        let whole = steps.iter().flat_map(|s| s.candidates).all(is_whole)
            && fixed.iter().all(is_whole)
            && sets.iter().flatten().all(is_whole)
            && value.iter().chain(&cap).all(|v| v.fract() == 0.0)
            && resist.target.is_none_or(|t| t.fract() == 0.0)
            && resist.keep.values().all(|v| v.fract() == 0.0);
        let most: Vec<f32> = resist
            .resistances
            .iter()
            .map(|r| resist.kept(*r, f32::INFINITY))
            .collect();
        let cap_upper: Vec<f32> = (0..dims)
            .map(|r| (cap[r] + rest[0].cap_gain[r]).min(most[r]))
            .collect();
        let counts: Vec<u32> = problem.pool.components.iter().map(|c| c.count).collect();
        let weightings = Weighting::fitted(&steps, &value, &cap_upper, &stock, &counts, &|c| {
            problem.second(c)
        });
        let mut search = Self {
            problem,
            steps,
            rest,
            weightings,
            value,
            cap,
            damage,
            tough,
            skill,
            bonus,
            needs,
            sets,
            pieces,
            set_rest,
            picks: vec![None; count],
            components: vec![None; count],
            positions: vec![None; count],
            best_picks: vec![None; count],
            best_components: vec![None; count],
            counts,
            used: vec![0; problem.pool.components.len()],
            stock,
            must_fill: run.must_fill,
            first_only: run.first_only,
            known_first: run.known_first,
            limit: run.limit,
            most,
            whole,
            best: None,
            ahead: None,
            task: 0,
            shared: None,
            started: Instant::now(),
            nodes: 0,
            timed_out: false,
        };
        // The seeds leave slots empty where nothing helps.
        if !run.must_fill {
            search.seed(fixed);
        }
        search
    }

    /// Starts the search with good sets already known: for each weighting
    /// the set that takes the best items by weighted points.
    fn seed(&mut self, fixed: &[Candidate]) {
        let (steps, weightings) = (&self.steps, &self.weightings);
        let mut found: Option<(Score, Vec<Option<&Candidate>>)> = None;
        for weighting in weightings {
            let weights = &weighting.weights;
            let mut picks: Vec<Option<&Candidate>> = vec![None; steps.len()];
            // What the set has taken of the components and materials that can run out.
            let mut used = vec![0u32; self.counts.len()];
            let mut stock = self.stock.clone();
            let mut depth = 0;
            while depth < steps.len() {
                let candidates = steps[depth].candidates;
                let slots = steps[depth].later + 1;
                let mut order: Vec<usize> = (0..candidates.len())
                    .filter(|p| Weighting::points(weights, &candidates[*p]) > 0.0)
                    .collect();
                order.sort_by(|a, b| {
                    Weighting::points(weights, &candidates[*b])
                        .total_cmp(&Weighting::points(weights, &candidates[*a]))
                });
                // One choice per item, and none that asks for more than is there.
                let mut taken: Vec<usize> = Vec::new();
                for position in order {
                    let candidate = &candidates[position];
                    if taken.len() == slots
                        || taken.iter().any(|t| candidates[*t].index == candidate.index)
                        || candidate.component.is_some_and(|n| used[n] >= self.counts[n])
                        || candidate
                            .takes
                            .iter()
                            .any(|(record, count)| stock[*record] < *count)
                    {
                        continue;
                    }
                    if let Some(number) = candidate.component {
                        used[number] += 1;
                    }
                    for (record, count) in &candidate.takes {
                        stock[*record] -= count;
                    }
                    taken.push(position);
                }
                // Slots of one group take their items in list order.
                taken.sort_unstable();
                for (n, position) in taken.iter().enumerate() {
                    picks[depth + n] = Some(&candidates[*position]);
                }
                depth += slots;
            }
            let chosen: Vec<usize> = fixed
                .iter()
                .map(|c| c.index)
                .chain(picks.iter().flatten().map(|c| c.index))
                .collect();
            let components: Vec<(usize, usize)> = picks
                .iter()
                .flatten()
                .filter_map(|c| Some((c.index, c.component?)))
                .collect();
            // With the components in: one that is replaced may take
            // attribute points with it.
            let socketed: Vec<(usize, Stats)> = components
                .iter()
                .map(|(item, number)| (*item, self.problem.with_component(*item, *number)))
                .collect();
            if !self.problem.wearable_with(&chosen, &socketed) {
                continue;
            }
            let score = self.rated(&chosen, &components);
            if found.as_ref().is_none_or(|(best, _)| better(score, *best)) {
                found = Some((score, picks));
            }
        }
        if let Some((score, picks)) = found {
            self.best_picks = picks.iter().map(|c| c.map(|c| c.index)).collect();
            self.best_components = picks.iter().map(|c| c.and_then(|c| c.component)).collect();
            self.best = Some(score);
        }
    }

    /// The score of a set as this search counts it.
    fn rated(&self, chosen: &[usize], components: &[(usize, usize)]) -> Score {
        let score = self
            .problem
            .ordered(&self.problem.evaluate_with(chosen, components));
        if self.first_only {
            [score[0], score[1], 0.0, 0.0, 0.0, 0.0]
        } else {
            score
        }
    }

    /// Takes a set that an earlier search found as the one to beat.
    fn start_from(&mut self, fixed: &[Candidate], start: &Found) {
        let picks: Vec<Option<usize>> = self
            .steps
            .iter()
            .map(|step| start.slots.get(&step.slot).copied())
            .collect();
        let parts: Vec<Option<usize>> = self
            .steps
            .iter()
            .map(|step| start.components.get(&step.slot).copied())
            .collect();
        let chosen: Vec<usize> = fixed
            .iter()
            .map(|c| c.index)
            .chain(picks.iter().flatten().copied())
            .collect();
        let components: Vec<(usize, usize)> = picks
            .iter()
            .zip(&parts)
            .filter_map(|(item, number)| Some(((*item)?, (*number)?)))
            .collect();
        let score = self.rated(&chosen, &components);
        if self.best.is_none_or(|best| better(score, best)) {
            self.best = Some(score);
            self.best_picks = picks;
            self.best_components = parts;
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
            loss: vec![0.0; dims],
            cap_gain: vec![0.0; dims],
            damage: 0.0,
            tough: 0.0,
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
                extra.loss[r] += reachable.iter().map(|c| c.gain[r]).fold(f32::MAX, f32::min);
                extra.cap_gain[r] += best(&|c| c.cap_gain[r]);
            }
            extra.damage += best(&|c| c.damage);
            extra.tough += best(&|c| c.tough);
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
        let tough = self.tough + self.rest[depth].tough + sets.tough;
        let (rest, weightings) = (&self.rest[depth], &self.weightings);
        // A resistance counts up to its cap, or to a lower target.
        let target = self.problem.resist.target.unwrap_or(f32::INFINITY);
        let upper = |r: usize| {
            (self.value[r] + rest.gain[r] + sets.gain[r])
                .min(self.cap[r] + rest.cap_gain[r] + sets.cap_gain[r])
        };
        let counted: f32 = (0..self.value.len()).map(|r| upper(r).min(self.most[r])).sum();
        // Capping only takes away, so the plain sum of all points is a bound too.
        let uncapped = self.value.iter().sum::<f32>() + rest.total + sets.total;
        let mut counted = counted.min(uncapped);
        // All the points, with those that are kept back for the end.
        let points = (0..self.value.len())
            .map(|r| upper(r).min(target))
            .sum::<f32>()
            .min(uncapped);
        // How many resistances can still get capped: each one that the
        // best items to come lift over the line, taken alone.
        let capped_at = self.problem.resist.capped_at() - EPSILON;
        let within_reach: Vec<usize> = (0..self.value.len())
            .filter(|r| self.value[*r] + rest.gain[*r] + sets.gain[*r] >= capped_at)
            .collect();
        let mut capped = within_reach.len() as f32;
        // Together they cost more than each alone: the points that all
        // resistances can still get, plain or by a weighting, have to pay
        // for every one that is to be lifted over the line.
        if self.problem.resist.prefer == Prefer::Capped && capped > 0.0 {
            let least: Vec<f32> = (0..self.value.len())
                .map(|r| self.value[r] + rest.loss[r] + sets.loss[r])
                .collect();
            let fit = |weight: &dyn Fn(usize) -> f32, most: f32| -> f32 {
                let spare = most - (0..least.len()).map(|r| weight(r) * least[r]).sum::<f32>();
                let mut needs: Vec<f32> = within_reach
                    .iter()
                    .map(|r| weight(*r) * (capped_at - least[*r]).max(0.0))
                    .collect();
                needs.sort_by(f32::total_cmp);
                let mut paid = 0.0;
                needs
                    .iter()
                    .take_while(|need| {
                        paid += **need;
                        paid <= spare + EPSILON
                    })
                    .count() as f32
            };
            let plain = self.value.iter().sum::<f32>() + rest.total + sets.total;
            capped = capped.min(fit(&|_| 1.0, plain));
            for weighting in weightings {
                let weights = &weighting.weights.resist;
                let most = (0..self.value.len())
                    .map(|r| weights[r] * (self.value[r] + sets.gain[r]))
                    .sum::<f32>()
                    + weighting.left(&self.stock, &self.counts, &self.used)
                    + weighting.rest[depth];
                capped = capped.min(fit(&|r| weights[r], most));
            }
        }
        // No set gets past what the resistances were proven to reach, so
        // from there on the other goals decide. The proven points hold for
        // the sets with as many capped resistances as were proven.
        if let Some([known_capped, known]) = self.known_first {
            capped = capped.min(known_capped);
            if capped >= known_capped {
                counted = counted.min(known);
            }
        }
        let mut second = f32::INFINITY;
        for weighting in weightings {
            let weighted: f32 = (0..self.value.len())
                .map(|r| {
                    let weight = weighting.weights.resist[r];
                    weight * (self.value[r] + sets.gain[r])
                        + (1.0 - weight)
                            * (self.cap[r] + rest.cap_gain[r] + sets.cap_gain[r]).min(self.most[r])
                })
                .sum::<f32>()
                + weighting.left(&self.stock, &self.counts, &self.used);
            counted = counted.min(weighted + weighting.rest[depth]);
            // A set that is to keep up with the best resistances found
            // needs at least that many weighted points.
            // A set with more capped resistances may win with fewer points.
            if let Some(best) = self.best.filter(|best| capped <= best[0]) {
                let spare = weighted - best[1] + EPSILON;
                for (price, rest) in PRICES.iter().zip(&weighting.second) {
                    second = second.min(price * spare + rest[depth]);
                }
            }
        }
        if self.whole {
            counted = (counted + EPSILON).floor();
        }
        if self.first_only {
            return self.problem.order(capped, counted, 0.0, 0.0, 0.0, 0.0);
        }
        // The skills are bounded one by one, with all steps: each can take
        // the best levels still to come, up to its highest level.
        let levels: Vec<f32> = (0..self.skill.len())
            .map(|s| self.skill[s] + self.rest[depth].skill[s] + sets.skill[s])
            .collect();
        let mut bound = self.problem.order(
            capped,
            counted,
            damage,
            self.problem.skills.score(&levels),
            tough,
            points,
        );
        // With nothing left to add the bound is the score of the set itself.
        if depth < self.steps.len() {
            let now = match self.problem.mode {
                Mode::Damage => self.damage + sets.damage,
                Mode::Tank => self.tough + sets.tough,
                Mode::Skills => {
                    self.problem.weighted_levels(&self.skill) + self.problem.weighted_levels(&sets.skill)
                }
            };
            bound[2] = bound[2].min(now + second);
            if self.problem.resist.floored().is_some() {
                bound[4] = bound[4].min(now + second);
            }
        }
        bound
    }

    /// False when the picked items ask for more of an attribute than the
    /// wearer can reach even with the best items still to come.
    fn can_wear(&self, depth: usize, sets: &Rest) -> bool {
        let mut reachable = self.bonus;
        reachable.add(&self.rest[depth].bonus);
        reachable.add(&sets.bonus);
        self.problem.wearer.meets(&reachable, &self.needs)
    }

    /// Searches on `threads` threads. The tree is cut into branches at its
    /// first slots; the threads take them in order and tell each other the
    /// best set found. The answer is the same for any number of threads
    /// when the search ends on its own.
    fn run(&mut self, threads: usize, reach: Option<&Reach>) {
        let tasks = self.tasks(threads, reach);
        let shared = Arc::new(Shared {
            lead: Mutex::new(self.best.map(|score| Lead {
                score,
                task: 0,
                picks: self.best_picks.clone(),
                components: self.best_components.clone(),
            })),
            next: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
        });
        self.shared = Some(shared.clone());
        let workers = threads.clamp(1, tasks.len().max(1));
        if workers == 1 {
            self.work(&tasks);
        } else {
            std::thread::scope(|scope| {
                for _ in 1..workers {
                    let mut worker = self.clone();
                    let tasks = &tasks;
                    scope.spawn(move || worker.work(tasks));
                }
                self.work(&tasks);
            });
        }
        self.shared = None;
        self.timed_out = shared.stop.load(Ordering::Relaxed);
        if let Some(lead) = shared.lead().take() {
            self.best = Some(lead.score);
            self.best_picks = lead.picks;
            self.best_components = lead.components;
        }
    }

    /// The branches of the tree, in the order one thread would walk them:
    /// each is the choice for the first slots.
    fn tasks(&mut self, threads: usize, reach: Option<&Reach>) -> Vec<Vec<Option<usize>>> {
        if self.steps.len() < SPLIT {
            return vec![Vec::new()];
        }
        let Some(reach) = reach else {
            let mut tasks = Vec::new();
            self.split(0, &mut Vec::new(), &mut tasks);
            return tasks;
        };
        // Slot by slot: the choices that cannot reach the proven
        // resistances go, the others are cut up by the next slot. One slot
        // more than is sifted, so that the branches are small enough for
        // no thread to run out of them while another still has a big one.
        let mut tasks = vec![Vec::new()];
        for depth in 0..(SIFTED + 1).min(self.steps.len()) {
            // Out of time nothing is sifted any more, and every slot more
            // multiplies the branches: they stay as fine as they are then,
            // and so do branches that are many enough already.
            if depth >= SPLIT && (reach.over() || tasks.len() > MANY) {
                break;
            }
            tasks = self.grown(&tasks);
            if depth < SIFTED {
                tasks = reach.sifted(tasks, threads);
            }
        }
        tasks
    }

    fn split(&mut self, depth: usize, prefix: &mut Vec<Option<usize>>, tasks: &mut Vec<Vec<Option<usize>>>) {
        if depth == SPLIT {
            tasks.push(prefix.clone());
            return;
        }
        let (from, taken) = self.range(depth);
        for position in from..self.steps[depth].candidates.len() {
            let Some(needs) = self.enter(depth, position, taken) else {
                continue;
            };
            prefix.push(Some(position));
            self.split(depth + 1, prefix, tasks);
            prefix.pop();
            self.leave(depth, position, needs);
        }
        self.clear(depth);
        if !self.must_fill {
            prefix.push(None);
            self.split(depth + 1, prefix, tasks);
            prefix.pop();
        }
    }

    /// Every branch with each choice for its next slot, in the order one
    /// thread would walk them.
    fn grown(&mut self, tasks: &[Vec<Option<usize>>]) -> Vec<Vec<Option<usize>>> {
        let mut grown = Vec::new();
        for prefix in tasks {
            let mut entered = Vec::new();
            let mut open = true;
            for (depth, choice) in prefix.iter().enumerate() {
                let Some(position) = choice else {
                    continue;
                };
                let (_, taken) = self.range(depth);
                match self.enter(depth, *position, taken) {
                    Some(needs) => entered.push((depth, *position, needs)),
                    None => {
                        open = false;
                        break;
                    }
                }
            }
            let depth = prefix.len();
            if open {
                let (from, taken) = self.range(depth);
                for position in from..self.steps[depth].candidates.len() {
                    if let Some(needs) = self.enter(depth, position, taken) {
                        self.leave(depth, position, needs);
                        grown.push(prefix.iter().copied().chain([Some(position)]).collect());
                    }
                }
                self.clear(depth);
                if !self.must_fill {
                    grown.push(prefix.iter().copied().chain([None]).collect());
                }
            }
            for (depth, position, needs) in entered.into_iter().rev() {
                self.leave(depth, position, needs);
            }
            for depth in 0..prefix.len() {
                self.clear(depth);
            }
        }
        grown
    }

    /// Takes branch after branch until none is left or the time is up.
    fn work(&mut self, tasks: &[Vec<Option<usize>>]) {
        let Some(shared) = self.shared.clone() else {
            return;
        };
        loop {
            let number = shared.next.fetch_add(1, Ordering::Relaxed);
            let Some(prefix) = tasks.get(number) else {
                break;
            };
            if shared.stop.load(Ordering::Relaxed) {
                break;
            }
            self.task = number + 1;
            self.ahead = None;
            self.learn();
            let mut entered = Vec::new();
            let mut open = true;
            for (depth, choice) in prefix.iter().enumerate() {
                let Some(position) = choice else {
                    continue;
                };
                let (_, taken) = self.range(depth);
                match self.enter(depth, *position, taken) {
                    Some(needs) => entered.push((depth, *position, needs)),
                    None => {
                        open = false;
                        break;
                    }
                }
            }
            if open {
                self.descend(prefix.len());
            }
            for (depth, position, needs) in entered.into_iter().rev() {
                self.leave(depth, position, needs);
            }
            for depth in 0..prefix.len() {
                self.clear(depth);
            }
            if self.timed_out {
                shared.stop.store(true, Ordering::Relaxed);
                break;
            }
        }
    }

    /// Takes in what the other threads found.
    fn learn(&mut self) {
        let Some(shared) = &self.shared else {
            return;
        };
        let Some((score, task)) = shared.lead().as_ref().map(|lead| (lead.score, lead.task)) else {
            return;
        };
        if task < self.task {
            if self.best.is_none_or(|best| better(score, best)) {
                self.best = Some(score);
            }
        } else if task > self.task && self.ahead.is_none_or(|ahead| better(score, ahead)) {
            self.ahead = Some(score);
        }
    }

    /// Tells the other threads about the set just found.
    fn offer(&self, score: Score) {
        let Some(shared) = &self.shared else {
            return;
        };
        let mut lead = shared.lead();
        let wins = lead.as_ref().is_none_or(|lead| {
            better(score, lead.score) || (!better(lead.score, score) && self.task < lead.task)
        });
        if wins {
            *lead = Some(Lead {
                score,
                task: self.task,
                picks: self.picks.clone(),
                components: self.components.clone(),
            });
        }
    }

    /// Where the choices of a slot start, and the item the slot before it
    /// took: slots of one group take their items in list order, so the same
    /// pair is not tried twice, and an item fills one slot only, whatever
    /// sits in its socket.
    fn range(&self, depth: usize) -> (usize, Option<usize>) {
        match (self.steps[depth].follows_same_group, depth.checked_sub(1)) {
            (true, Some(previous)) => (
                match self.positions[previous] {
                    Some(position) => position + 1,
                    None => self.steps[depth].candidates.len(),
                },
                self.picks[previous],
            ),
            _ => (0, None),
        }
    }

    /// Picks a choice for a slot; `None` when it cannot be had. Returns the
    /// requirements as they were before, for [`Self::leave`].
    fn enter(&mut self, depth: usize, position: usize, taken: Option<usize>) -> Option<Attributes> {
        let candidates = self.steps[depth].candidates;
        let candidate = &candidates[position];
        if taken == Some(candidate.index)
            || candidate
                .takes
                .iter()
                .any(|(record, count)| self.stock[*record] < *count)
            || candidate
                .component
                .is_some_and(|number| self.used[number] >= self.counts[number])
        {
            return None;
        }
        for (record, count) in &candidate.takes {
            self.stock[*record] -= count;
        }
        if let Some(number) = candidate.component {
            self.used[number] += 1;
        }
        let needs = self.needs;
        self.apply(candidate, 1.0);
        self.needs = [0, 1, 2].map(|n| needs[n].max(candidate.needs[n]));
        self.picks[depth] = Some(candidate.index);
        self.components[depth] = candidate.component;
        self.positions[depth] = Some(position);
        Some(needs)
    }

    /// Takes back what [`Self::enter`] picked.
    fn leave(&mut self, depth: usize, position: usize, needs: Attributes) {
        let candidates = self.steps[depth].candidates;
        let candidate = &candidates[position];
        self.apply(candidate, -1.0);
        self.needs = needs;
        for (record, count) in &candidate.takes {
            self.stock[*record] += count;
        }
        if let Some(number) = candidate.component {
            self.used[number] -= 1;
        }
    }

    /// Leaves a slot empty.
    fn clear(&mut self, depth: usize) {
        self.picks[depth] = None;
        self.components[depth] = None;
        self.positions[depth] = None;
    }

    fn descend(&mut self, depth: usize) {
        if self.timed_out {
            return;
        }
        self.nodes += 1;
        if self.nodes.is_multiple_of(1024) {
            self.learn();
        }
        let stopped = || {
            self.problem.stop.is_some_and(|stop| stop.load(Ordering::Relaxed))
                || self
                    .shared
                    .as_ref()
                    .is_some_and(|shared| shared.stop.load(Ordering::Relaxed))
        };
        if self.nodes.is_multiple_of(4096) && (self.started.elapsed() >= self.limit || stopped()) {
            self.timed_out = true;
            return;
        }
        let sets = self.set_extra(depth);
        if !self.can_wear(depth, &sets) {
            return;
        }
        let bound = self.bound(depth, &sets);
        if self.best.is_some_and(|best| !better(bound, best))
            || self.ahead.is_some_and(|ahead| better(ahead, bound))
        {
            return;
        }
        if depth == self.steps.len() {
            // Nothing is left to add, so the bound is the score of this set.
            self.best = Some(bound);
            self.best_picks.clone_from(&self.picks);
            self.best_components.clone_from(&self.components);
            self.offer(bound);
            return;
        }

        let (from, taken) = self.range(depth);
        for position in from..self.steps[depth].candidates.len() {
            let Some(needs) = self.enter(depth, position, taken) else {
                continue;
            };
            self.descend(depth + 1);
            self.leave(depth, position, needs);
        }
        self.clear(depth);
        if !self.must_fill {
            self.descend(depth + 1);
        }
    }

    fn apply(&mut self, candidate: &Candidate, sign: f32) {
        for r in 0..self.value.len() {
            self.value[r] += sign * candidate.gain[r];
            self.cap[r] += sign * candidate.cap_gain[r];
        }
        self.damage += sign * candidate.damage;
        self.tough += sign * candidate.tough;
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
