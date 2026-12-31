//! The item database: every epic and legendary item and set of the game,
//! to search by what it gives, and to look at. What the savegames hold of
//! it is marked with where it lies.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "places in the list of entries this module filters"
)]

use std::collections::BTreeMap;

use crate::character::Character;
use crate::damage::{DamageType, PET_PREFIX};
use crate::game::GameData;
use crate::item::{Attributes, ItemKind, Rarity, Stats};
use crate::paths::GamePaths;
use crate::resist::{ResistGoal, Resistance};
use crate::save::SavedItem;
use crate::stash::SharedStash;
use crate::{Error, Result};

/// An item or a set of the database.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The name as the game shows it.
    pub name: String,
    pub rarity: Rarity,
    /// What kind of item it is; `None` for a set.
    pub kind: Option<ItemKind>,
    /// The level it takes to wear it; for a set, the highest of its pieces.
    pub level: u32,
    /// Physique, cunning and spirit it takes; for a set, the most of each.
    pub attributes: Attributes,
    /// What it gives; for a set, all pieces with the whole bonus.
    pub stats: Stats,
    /// What it gives in words, a line each, with the names of the skills
    /// it raises.
    pub shown: Vec<String>,
    /// The set an item belongs to, by name.
    pub set: Option<String>,
    /// For a set: its pieces by name.
    pub pieces: Vec<String>,
    /// For a set: the bonus with two pieces, three, and so on.
    pub tiers: Vec<Stats>,
    /// Where the copies lie that the savegames hold; for a set, where one
    /// copy of each piece lies, and nothing when a piece is missing.
    pub owned: Vec<String>,
}

impl Entry {
    /// True for a set.
    pub fn is_set(&self) -> bool {
        self.kind.is_none()
    }

    /// The kind in words: `ring`, `two-hand`, or `set`.
    pub fn kind_name(&self) -> &'static str {
        self.kind.map_or("set", kind_name)
    }
}

/// The kinds of items in the words the filter takes.
pub const KINDS: [ItemKind; 17] = [
    ItemKind::Head,
    ItemKind::Shoulders,
    ItemKind::Chest,
    ItemKind::Hands,
    ItemKind::Waist,
    ItemKind::Legs,
    ItemKind::Feet,
    ItemKind::Amulet,
    ItemKind::Ring,
    ItemKind::Medal,
    ItemKind::Relic,
    ItemKind::OneHand,
    ItemKind::TwoHand,
    ItemKind::Ranged1h,
    ItemKind::Ranged2h,
    ItemKind::Shield,
    ItemKind::Focus,
];

/// A kind of item in words.
pub fn kind_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Head => "head",
        ItemKind::Amulet => "amulet",
        ItemKind::Chest => "chest",
        ItemKind::Legs => "legs",
        ItemKind::Feet => "feet",
        ItemKind::Hands => "hands",
        ItemKind::Ring => "ring",
        ItemKind::Waist => "waist",
        ItemKind::Shoulders => "shoulders",
        ItemKind::Medal => "medal",
        ItemKind::Relic => "relic",
        ItemKind::OneHand => "one-hand",
        ItemKind::Ranged1h => "ranged-one-hand",
        ItemKind::TwoHand => "two-hand",
        ItemKind::Ranged2h => "ranged-two-hand",
        ItemKind::Shield => "shield",
        ItemKind::Focus => "off-hand",
    }
}

/// Something an item can give, to filter and to sort by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    Resistance(Resistance),
    Damage(DamageType),
    Pets,
    Life,
    Armor,
    AttackSpeed,
    /// Bonus levels to skills: to one, to those of a mastery, or to all.
    Skills,
}

impl Feature {
    /// Every feature, in the order the front ends list them.
    pub fn all() -> Vec<Feature> {
        let mut all: Vec<Feature> = Resistance::DEFAULT.into_iter().map(Feature::Resistance).collect();
        all.extend(
            DamageType::ALL
                .into_iter()
                .filter(|kind| *kind != DamageType::Pets)
                .map(Feature::Damage),
        );
        all.extend([
            Feature::Pets,
            Feature::Life,
            Feature::Armor,
            Feature::AttackSpeed,
            Feature::Skills,
        ]);
        all
    }

    /// The name the filter takes: `fire-resistance`, `fire-damage`, `pets`.
    pub fn name(self) -> String {
        match self {
            Self::Resistance(resistance) => format!("{}-resistance", resistance.name()),
            Self::Damage(kind) => format!("{}-damage", kind.name()),
            Self::Pets => "pets".to_string(),
            Self::Life => "life".to_string(),
            Self::Armor => "armor".to_string(),
            Self::AttackSpeed => "attack-speed".to_string(),
            Self::Skills => "skills".to_string(),
        }
    }

    /// The feature of a name, as [`Self::name`] gives it.
    pub fn parse(name: &str) -> Option<Feature> {
        let wanted = name.trim().to_ascii_lowercase().replace([' ', '_'], "-");
        Self::all().into_iter().find(|feature| feature.name() == wanted)
    }

    /// How much of the feature the values hold; nothing is 0.
    pub fn amount(self, stats: &Stats) -> f32 {
        match self {
            Self::Resistance(resistance) => ResistGoal::default().gain(resistance, stats),
            Self::Damage(kind) => kind.percent(stats) + kind.flat(stats),
            Self::Pets => stats
                .iter()
                .filter(|(field, amount)| field.starts_with(PET_PREFIX) && *amount > 0.0)
                .map(|(_, amount)| amount)
                .sum(),
            Self::Life => stats.get("characterLife") + stats.get("characterLifeModifier"),
            Self::Armor => stats.get("defensiveProtection") + stats.get("defensiveProtectionModifier"),
            Self::AttackSpeed => {
                stats.get("characterAttackSpeedModifier") + stats.get("characterTotalSpeedModifier")
            }
            Self::Skills => stats
                .iter()
                .filter(|(field, _)| field.starts_with("skill:") || field.starts_with("mastery:"))
                .map(|(_, amount)| amount)
                .sum(),
        }
    }
}

/// The order of a list of entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    /// The lowest level first.
    Level,
    /// The most of the first feature of the filter first.
    Feature,
}

impl Sort {
    pub fn parse(name: &str) -> Result<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "name" => Ok(Self::Name),
            "level" => Ok(Self::Level),
            "feature" => Ok(Self::Feature),
            other => Err(Error::Input(format!(
                "unknown order {other}; known: name, level, feature"
            ))),
        }
    }
}

/// What a search of the database asks for. Everything given must hold.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Filter {
    /// Words the name must contain, each of them.
    pub words: Vec<String>,
    /// The kinds the entry may be, by [`Entry::kind_name`]; none: any.
    pub kinds: Vec<String>,
    pub rarity: Option<Rarity>,
    /// The highest level to wear it.
    pub level: Option<u32>,
    /// Only what the savegames hold.
    pub owned: bool,
    /// Features the entry must have, each of them.
    pub features: Vec<Feature>,
    /// Groups of features of which the entry must have one: a word such
    /// as `fire` stands for the resistance or the damage.
    pub either: Vec<Vec<Feature>>,
    pub sort: Sort,
}

impl Filter {
    /// The filter of a line of words, such as `ring fire level<50 pets`:
    /// a kind, `epic`, `legendary`, `set`, `owned`, `level<N` (or `<=`),
    /// `sort:level`, a feature by its name, a damage type or resistance
    /// alone for either of the two, and anything else as a part of the name.
    pub fn parse(line: &str) -> Result<Self> {
        let mut filter = Self::default();
        for word in line.split_whitespace() {
            let low = word.to_ascii_lowercase();
            if let Some(level) = low.strip_prefix("level<").or(low.strip_prefix("lvl<")) {
                let (inclusive, number) = match level.strip_prefix('=') {
                    Some(number) => (true, number),
                    None => (false, level),
                };
                let number: u32 = number
                    .parse()
                    .map_err(|_| Error::Input(format!("{word}: no level after the <")))?;
                filter.level = Some(match inclusive {
                    true => number,
                    false => number.saturating_sub(1),
                });
            } else if let Some(order) = low.strip_prefix("sort:") {
                filter.sort = Sort::parse(order)?;
            } else if low == "owned" {
                filter.owned = true;
            } else if low == "epic" {
                filter.rarity = Some(Rarity::Epic);
            } else if low == "legendary" {
                filter.rarity = Some(Rarity::Legendary);
            } else if low == "set" || KINDS.iter().any(|kind| kind_name(*kind) == low) {
                filter.kinds.push(low);
            } else if let Some(feature) = Feature::parse(&low) {
                filter.features.push(feature);
            } else {
                let short = low.replace("-res", "-resistance").replace("-dmg", "-damage");
                let both: Vec<Feature> = Feature::all()
                    .into_iter()
                    .filter(|feature| {
                        let name = feature.name();
                        name == short
                            || name.strip_suffix("-resistance") == Some(&low)
                            || name.strip_suffix("-damage") == Some(&low)
                            || (low == "speed" && *feature == Feature::AttackSpeed)
                    })
                    .collect();
                match both.len() {
                    0 => filter.words.push(low),
                    1 => filter.features.push(both[0]),
                    _ => filter.either.push(both),
                }
            }
        }
        Ok(filter)
    }

    /// Both filters at once: what each of them asks for. The order is
    /// that of `other` when it names one.
    pub fn and(mut self, other: Filter) -> Filter {
        self.words.extend(other.words);
        self.kinds.extend(other.kinds);
        self.rarity = other.rarity.or(self.rarity);
        self.level = match (self.level, other.level) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.owned |= other.owned;
        self.features.extend(other.features);
        self.either.extend(other.either);
        if other.sort != Sort::Name {
            self.sort = other.sort;
        }
        self
    }

    /// True when the entry is what the filter asks for.
    pub fn takes(&self, entry: &Entry) -> bool {
        let name = entry.name.to_lowercase();
        self.words.iter().all(|word| name.contains(word))
            && (self.kinds.is_empty() || self.kinds.iter().any(|kind| kind == entry.kind_name()))
            && self.rarity.is_none_or(|rarity| rarity == entry.rarity)
            && self.level.is_none_or(|level| entry.level <= level)
            && (!self.owned || !entry.owned.is_empty())
            && self
                .features
                .iter()
                .all(|feature| feature.amount(&entry.stats) > 0.0)
            && self
                .either
                .iter()
                .all(|group| group.iter().any(|feature| feature.amount(&entry.stats) > 0.0))
    }

    /// The feature the list is sorted by, when there is one.
    fn first_feature(&self) -> Option<Vec<Feature>> {
        self.features
            .first()
            .map(|feature| vec![*feature])
            .or_else(|| self.either.first().cloned())
    }

    /// The entries the filter takes, in its order.
    pub fn find<'a>(&self, entries: &'a [Entry]) -> Vec<&'a Entry> {
        self.positions(entries)
            .into_iter()
            .map(|at| &entries[at])
            .collect()
    }

    /// The entries the filter takes, in its order, by their places in `entries`.
    pub fn positions(&self, entries: &[Entry]) -> Vec<usize> {
        let mut found: Vec<usize> = (0..entries.len())
            .filter(|at| self.takes(&entries[*at]))
            .collect();
        let name = |at: &usize| entries[*at].name.to_lowercase();
        match (self.sort, self.first_feature()) {
            (Sort::Level, _) => found.sort_by_key(|at| (entries[*at].level, name(at))),
            (Sort::Feature, Some(features)) => {
                let amount = |at: &usize| {
                    features
                        .iter()
                        .map(|feature| feature.amount(&entries[*at].stats))
                        .fold(0.0, f32::max)
                };
                found.sort_by(|a, b| amount(b).total_cmp(&amount(a)).then(name(a).cmp(&name(b))));
            }
            _ => found.sort_by_key(name),
        }
        found
    }
}

/// A field of the game database in words: `defensiveFire` is "defensive fire".
pub fn words(field: &str) -> String {
    let mut out = String::new();
    for c in field.chars() {
        if c.is_uppercase() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}

fn number(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    match rounded.fract() == 0.0 {
        true => format!("{rounded:.0}"),
        false => format!("{rounded:.1}"),
    }
}

fn stat_lines(stats: &Stats, indent: &str) -> Vec<String> {
    stats
        .iter()
        .filter(|(_, amount)| *amount != 0.0)
        .map(|(field, amount)| format!("{indent}{}: {}", words(field), number(amount)))
        .collect()
}

/// One line of a list for an entry: name, kind, level, and a mark for
/// what is owned.
pub fn row(entry: &Entry) -> String {
    let rarity = match entry.rarity {
        Rarity::Legendary => "legendary",
        _ => "epic",
    };
    let owned = match entry.owned.is_empty() {
        true => "",
        false => "  * owned",
    };
    format!(
        "{}  ({rarity} {}, level {}){owned}",
        entry.name,
        entry.kind_name(),
        entry.level
    )
}

/// Everything about an entry, a line each: what it takes, what it gives,
/// its set, and where the copies lie.
pub fn card(entry: &Entry) -> Vec<String> {
    let mut lines = vec![row(entry)];
    let [physique, cunning, spirit] = entry.attributes;
    let needs: Vec<String> = [("physique", physique), ("cunning", cunning), ("spirit", spirit)]
        .into_iter()
        .filter(|(_, amount)| *amount > 0.0)
        .map(|(name, amount)| format!("{name} {}", number(amount)))
        .collect();
    lines.push(match needs.is_empty() {
        true => format!("Requires level {}", entry.level),
        false => format!("Requires level {}, {}", entry.level, needs.join(", ")),
    });
    if let Some(set) = &entry.set {
        lines.push(format!("Part of the set {set}"));
    }
    if entry.is_set() {
        lines.push(format!("Pieces: {}", entry.pieces.join(", ")));
        for (n, tier) in entry.tiers.iter().enumerate().skip(1) {
            let bonus = stat_lines(tier, "");
            if !bonus.is_empty() {
                lines.push(format!("With {} pieces: {}", n + 1, bonus.join(", ")));
            }
        }
        lines.push("All pieces and the whole bonus together:".to_string());
    }
    lines.extend(entry.shown.iter().map(|line| format!("  {line}")));
    match entry.owned.is_empty() {
        true => lines.push("Not owned.".to_string()),
        false => {
            lines.push("Owned:".to_string());
            lines.extend(entry.owned.iter().map(|place| format!("  {place}")));
        }
    }
    lines
}

/// Where the savegames hold each base item: by its record, the places.
pub(crate) fn places(characters: &[Character], stashes: &[SharedStash]) -> BTreeMap<String, Vec<String>> {
    let mut held: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut hold = |item: &SavedItem, place: String| {
        if !item.base.is_empty() {
            held.entry(crate::arz::normalize(&item.base))
                .or_default()
                .push(place);
        }
    };
    for hero in characters {
        let name = &hero.name;
        for item in &hero.gear {
            hold(item, format!("worn by {name}"));
        }
        for set in &hero.weapon_sets {
            for item in [&set.main_hand, &set.off_hand] {
                hold(item, format!("worn by {name}"));
            }
        }
        for (n, bag) in hero.bags.iter().enumerate() {
            for placed in bag {
                hold(&placed.item, format!("{name}, bag {}", n + 1));
            }
        }
        for (n, tab) in hero.stash.iter().enumerate() {
            for placed in tab {
                hold(&placed.item, format!("{name}, own stash tab {}", n + 1));
            }
        }
    }
    for stash in stashes {
        for (n, tab) in stash.tabs.iter().enumerate() {
            for placed in tab {
                hold(&placed.item, format!("shared stash, tab {}", n + 1));
            }
        }
    }
    held
}

/// The names of what the values raise: skills by their records, and the
/// masteries by the folders of their skills.
struct Names<'a> {
    data: &'a GameData,
    masteries: BTreeMap<String, String>,
}

impl<'a> Names<'a> {
    fn of(data: &'a GameData) -> Result<Self> {
        let mut masteries = BTreeMap::new();
        for name in data.db.record_names() {
            if !name.starts_with("records/skills/playerclass") || !name.contains("_classtraining") {
                continue;
            }
            let Some(record) = data.db.record(name)? else {
                continue;
            };
            if let (Some((folder, _)), Some(tag)) = (name.rsplit_once('/'), record.text("skillDisplayName")) {
                masteries.insert(folder.to_string(), data.text(tag));
            }
        }
        Ok(Self { data, masteries })
    }

    /// The name of a skill; a buff or a pet skill has it in the record it
    /// points to.
    fn skill(&self, record: &str) -> Result<Option<String>> {
        let mut name = record.to_string();
        for _ in 0..4 {
            let Some(skill) = self.data.db.record(&name)? else {
                return Ok(None);
            };
            if let Some(tag) = skill.text("skillDisplayName") {
                return Ok(Some(self.data.text(tag)));
            }
            match skill.text("buffSkillName").or(skill.text("petSkillName")) {
                Some(next) => name = next.to_string(),
                None => return Ok(None),
            }
        }
        Ok(None)
    }

    /// The values in words, a line each.
    fn shown(&self, stats: &Stats) -> Result<Vec<String>> {
        let mut lines = Vec::new();
        for (field, amount) in stats.iter().filter(|(_, amount)| *amount != 0.0) {
            let amount = number(amount);
            lines.push(if field == "skill:*" {
                format!("+{amount} to all skills")
            } else if let Some(record) = field.strip_prefix("skill:") {
                match self.skill(record)? {
                    Some(name) => format!("+{amount} to {name}"),
                    None => format!("+{amount} to a skill"),
                }
            } else if let Some(folder) = field.strip_prefix("mastery:") {
                match self.masteries.get(folder) {
                    Some(name) => format!("+{amount} to all skills of {name}"),
                    None => format!("+{amount} to all skills of a mastery"),
                }
            } else if let Some(pets) = field.strip_prefix(PET_PREFIX) {
                format!("pets: {}: {amount}", words(pets))
            } else {
                format!("{}: {amount}", words(field))
            });
        }
        Ok(lines)
    }
}

/// The database: every epic and legendary item and set of the game, by
/// name, with what `characters` and `stashes` hold of them.
pub fn entries(data: &GameData, characters: &[Character], stashes: &[SharedStash]) -> Result<Vec<Entry>> {
    let held = places(characters, stashes);
    let names = Names::of(data)?;
    let mut entries = Vec::new();
    for named in data.catalogue()? {
        let mut pieces = Vec::new();
        for record in &named.records {
            let saved = SavedItem {
                base: record.clone(),
                ..SavedItem::default()
            };
            if let Some(item) = data.resolve(&saved)? {
                pieces.push((record, item));
            }
        }
        let Some((record, first)) = pieces.first() else {
            continue;
        };
        // A name with one record is an item; a set has a record for each piece.
        if named.records.len() == 1 {
            let set = match &first.set {
                Some(set) => data.set_bonus(set)?.map(|bonus| bonus.name),
                None => None,
            };
            entries.push(Entry {
                name: named.name.clone(),
                rarity: first.rarity,
                kind: Some(first.kind),
                level: first.requirements.level,
                attributes: first.requirements.attributes,
                stats: first.stats.clone(),
                shown: names.shown(&first.stats)?,
                set: set.filter(|name| !name.is_empty()),
                pieces: Vec::new(),
                tiers: Vec::new(),
                owned: held
                    .get(&crate::arz::normalize(record))
                    .cloned()
                    .unwrap_or_default(),
            });
            continue;
        }
        // A set: all its pieces and the whole bonus.
        let tiers = match &first.set {
            Some(set) => data.set_bonus(set)?.map(|bonus| bonus.tiers).unwrap_or_default(),
            None => Vec::new(),
        };
        let mut stats = tiers.last().cloned().unwrap_or_default();
        let mut attributes = [0.0f32; 3];
        let mut owned = Vec::new();
        let mut complete = true;
        for (record, item) in &pieces {
            stats.add_all(&item.stats);
            for (most, asked) in attributes.iter_mut().zip(item.requirements.attributes) {
                *most = most.max(asked);
            }
            match held
                .get(&crate::arz::normalize(record))
                .and_then(|places| places.first())
            {
                Some(place) => owned.push(format!("{}: {place}", item.name)),
                None => complete = false,
            }
        }
        entries.push(Entry {
            name: named.name.clone(),
            rarity: pieces
                .iter()
                .map(|(_, item)| item.rarity)
                .max()
                .unwrap_or(Rarity::Epic),
            kind: None,
            level: named.level,
            attributes,
            shown: names.shown(&stats)?,
            stats,
            set: None,
            pieces: pieces.iter().map(|(_, item)| item.name.clone()).collect(),
            tiers,
            owned: match complete {
                true => owned,
                false => Vec::new(),
            },
        });
    }
    Ok(entries)
}

/// The database with what the savegames of `paths` hold, softcore and
/// hardcore alike.
pub fn load(paths: &GamePaths) -> Result<Vec<Entry>> {
    let data = GameData::open(paths)?;
    let mut characters = Vec::new();
    for file in paths.character_files() {
        if let Ok(hero) = Character::open(&file) {
            characters.push(hero);
        }
    }
    let mut stashes = Vec::new();
    for hardcore in [false, true] {
        let file = paths.save_dir.join(SharedStash::file_name(hardcore));
        if let Ok(stash) = SharedStash::open(&file) {
            stashes.push(stash);
        }
    }
    entries(&data, &characters, &stashes)
}

/// The level of every character of the save folder, by its name.
pub fn levels(paths: &GamePaths) -> Vec<(String, u32)> {
    paths
        .character_files()
        .iter()
        .filter_map(|file| Character::open(file).ok())
        .map(|hero| (hero.name, hero.level))
        .collect()
}

/// The answer to a query on the command line: the list of what it finds,
/// and the card when it is one entry.
pub fn report(entries: &[Entry], query: &str) -> Result<String> {
    let found = Filter::parse(query)?.find(entries);
    let mut out = format!("Items and sets: {} found\n", found.len());
    match found.as_slice() {
        [one] => {
            for line in card(one) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        many => {
            for entry in many {
                out.push_str(&row(entry));
                out.push('\n');
            }
        }
    }
    Ok(out)
}

/// Reads game and savegames and answers a query.
pub fn run(paths: &GamePaths, query: &str) -> Result<String> {
    report(&load(paths)?, query)
}
