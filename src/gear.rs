//! The gear a build plan counts: what the worn items convert of the
//! damage, and the levels they add to skills.
//!
//! A weapon that turns physical damage into pierce makes a skill with
//! physical damage a skill of a pierce build; the gear search rates items
//! by what they give, the wizard has to know what they change.

use crate::Result;
use crate::arz::Record;
use crate::character::Character;
use crate::damage::DamageType;
use crate::game::GameData;
use crate::item::{Item, ItemKind, Slot, Stats};
use crate::optimize::WeaponSetup;
use crate::save::SavedItem;

/// The gear a plan is made with.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Gear {
    /// The names of the items, as worn.
    pub names: Vec<String>,
    /// What the items and their sets give, summed.
    pub stats: Stats,
    /// The percent of the damage of one type that becomes another.
    pub conversions: Vec<(DamageType, DamageType, f32)>,
    /// What the items do to single skills.
    pub changes: Vec<SkillChange>,
}

/// What an item does to one skill: the skill has it at every level.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkillChange {
    /// The record of the skill.
    pub record: String,
    /// The values it adds to the skill.
    pub stats: Stats,
    /// The seconds it adds to the wait between two uses; less than 0 for
    /// a shorter wait.
    pub cooldown: f32,
    /// The percent of the skill's damage of one type that becomes another.
    pub conversions: Vec<(DamageType, DamageType, f32)>,
}

/// The damage types a name in a conversion stands for.
fn converted(name: &str) -> Vec<DamageType> {
    match name {
        "Physical" => vec![DamageType::Physical],
        "Pierce" => vec![DamageType::Pierce],
        "Fire" => vec![DamageType::Fire],
        "Cold" => vec![DamageType::Cold],
        "Lightning" => vec![DamageType::Lightning],
        "Poison" => vec![DamageType::Acid],
        "Life" => vec![DamageType::Vitality],
        "Aether" => vec![DamageType::Aether],
        "Chaos" => vec![DamageType::Chaos],
        "Elemental" => vec![DamageType::Fire, DamageType::Cold, DamageType::Lightning],
        _ => Vec::new(),
    }
}

impl Gear {
    /// True when no item is counted.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Adds a conversion; the same one from two items adds up.
    pub fn convert(&mut self, from: DamageType, to: DamageType, percent: f32) {
        if from == to || percent <= 0.0 {
            return;
        }
        match self
            .conversions
            .iter_mut()
            .find(|(have, into, _)| *have == from && *into == to)
        {
            Some((_, _, sum)) => *sum += percent,
            None => self.conversions.push((from, to, percent)),
        }
    }

    /// The share of the damage of `from` that becomes `to`, 0 to 1. No
    /// more than all of a type is converted: what asks for more shares.
    pub fn becomes(&self, from: DamageType, to: DamageType) -> f32 {
        let all: f32 = self
            .conversions
            .iter()
            .filter(|(have, _, _)| *have == from)
            .map(|(_, _, percent)| percent)
            .sum();
        let own: f32 = self
            .conversions
            .iter()
            .filter(|(have, into, _)| *have == from && *into == to)
            .map(|(_, _, percent)| percent)
            .sum();
        own / all.max(100.0)
    }

    /// The share of the damage of `from` that becomes another type.
    pub fn leaves(&self, from: DamageType) -> f32 {
        DamageType::ALL.iter().map(|to| self.becomes(from, *to)).sum()
    }

    /// The levels the gear adds to the skill of a record.
    pub fn levels(&self, record: &str) -> u32 {
        crate::skills::bonus_levels(&self.stats, record).max(0.0) as u32
    }

    /// What the plan says about the gear it counted; `None` for none.
    pub fn text(&self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let mut parts: Vec<String> = self
            .conversions
            .iter()
            .map(|(from, to, _)| {
                format!(
                    "{:.0}% of {} damage becomes {}",
                    100.0 * self.becomes(*from, *to),
                    from.name(),
                    to.name()
                )
            })
            .collect();
        if parts.is_empty() {
            parts.push("it converts no damage".to_string());
        }
        Some(format!(
            "Gear counted ({} items): {}; its levels to skills are added.",
            self.names.len(),
            parts.join(", ")
        ))
    }
}

impl GameData {
    /// The gear made of these items, with the bonuses of their sets.
    pub fn gear_of(&self, items: &[Item]) -> Result<Gear> {
        let mut gear = Gear::default();
        let mut sets: Vec<(String, usize)> = Vec::new();
        for item in items {
            gear.names.push(item.name.clone());
            gear.stats.add_all(&item.stats);
            for (from, to, percent) in self.conversions(&item.saved)? {
                gear.convert(from, to, percent);
            }
            gear.changes.extend(self.changes(&item.saved)?);
            if let Some(set) = &item.set {
                match sets.iter_mut().find(|(name, _)| name == set) {
                    Some((_, pieces)) => *pieces = pieces.saturating_add(1),
                    None => sets.push((set.clone(), 1)),
                }
            }
        }
        for (set, pieces) in sets {
            if let Some(bonus) = self.set_bonus(&set)?
                && let Some(stats) = bonus.at(pieces)
            {
                gear.stats.add_all(stats);
            }
        }
        Ok(gear)
    }

    /// What the character wears, with the weapons it has in hand.
    pub fn worn(&self, character: &Character) -> Result<Gear> {
        let weapons = character.weapons();
        let mut items = Vec::new();
        for saved in character
            .gear
            .iter()
            .chain([&weapons.main_hand, &weapons.off_hand])
        {
            if let Some(item) = self.resolve(saved)? {
                items.push(item);
            }
        }
        self.gear_of(&items)
    }

    /// What an item does to single skills: the modifiers its record names
    /// for them.
    fn changes(&self, saved: &SavedItem) -> Result<Vec<SkillChange>> {
        let mut all = Vec::new();
        let Some(item) = self.db.record(&saved.base)? else {
            return Ok(all);
        };
        for n in 1..=5 {
            let (Some(skill), Some(modifier)) = (
                item.text(&format!("modifiedSkillName{n}")),
                item.text(&format!("modifierSkillName{n}")),
            ) else {
                continue;
            };
            let Some(modifier) = self.db.record(modifier)? else {
                continue;
            };
            let mut stats = Stats::default();
            stats.add_record(&modifier, 0);
            all.push(SkillChange {
                record: crate::arz::normalize(skill),
                stats,
                cooldown: modifier.number("skillCooldownTime"),
                conversions: Self::converts(&modifier),
            });
        }
        Ok(all)
    }

    /// The conversions a record names.
    fn converts(record: &Record) -> Vec<(DamageType, DamageType, f32)> {
        let mut all = Vec::new();
        for n in ["", "2"] {
            let percent = record.number(&format!("conversionPercentage{n}"));
            let from = record.text(&format!("conversionInType{n}")).map(converted);
            let to = record.text(&format!("conversionOutType{n}")).map(converted);
            let (Some(from), Some(to)) = (from, to) else {
                continue;
            };
            let share = percent / to.len().max(1) as f32;
            for from in &from {
                for into in &to {
                    all.push((*from, *into, share));
                }
            }
        }
        all
    }

    /// What an item converts of the damage, by its base, its affixes and
    /// what is put into it.
    fn conversions(&self, saved: &SavedItem) -> Result<Vec<(DamageType, DamageType, f32)>> {
        let mut all = Vec::new();
        let records = [
            &saved.base,
            &saved.prefix,
            &saved.suffix,
            &saved.modifier,
            &saved.component,
            &saved.augment,
        ];
        for name in records.into_iter().filter(|name| !name.is_empty()) {
            let Some(record) = self.db.record(name)? else {
                continue;
            };
            all.extend(Self::converts(&record));
        }
        Ok(all)
    }
}

/// An item a build can be made around, by its name.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    /// The name as the game shows it.
    pub name: String,
    /// The record of the item; for a set, the records of its pieces.
    pub records: Vec<String>,
    /// The level it takes to wear it; for a set, the highest of its pieces.
    pub level: u32,
}

/// The folders of the database that hold no wearable items.
const NO_GEAR: [&str; 8] = [
    "lootaffixes",
    "loottables",
    "lootchests",
    "lootsets",
    "loreobjects",
    "enemygear",
    "transmutes",
    "questitems",
];

impl GameData {
    /// Every epic and legendary item and every set of the game, by name.
    /// Of items with the same name the one of the highest level counts.
    pub fn catalogue(&self) -> Result<Vec<Named>> {
        let mut items: Vec<Named> = Vec::new();
        let mut sets: Vec<(String, Named)> = Vec::new();
        let mut names: Vec<String> = self
            .db
            .record_names()
            .filter(|name| {
                name.strip_prefix("records/items/")
                    .is_some_and(|rest| !NO_GEAR.iter().any(|folder| rest.starts_with(folder)))
            })
            .map(str::to_string)
            .collect();
        // The database lists its records in no order; the pieces of a set
        // come in the same order every time.
        names.sort_unstable();
        for record in names {
            let Some(base) = self.db.record(&record)? else {
                continue;
            };
            let worn = base
                .text("Class")
                .and_then(crate::item::ItemKind::from_class)
                .is_some();
            let rare = matches!(base.text("itemClassification"), Some("Epic" | "Legendary"));
            if !worn || !rare {
                continue;
            }
            let tag = base.text("itemNameTag").or(base.text("description"));
            let Some(name) = tag.map(|tag| self.text(tag)).filter(|name| !name.is_empty()) else {
                continue;
            };
            let level = base.number("levelRequirement") as u32;
            if let Some(set) = base.text("itemSetName").map(crate::arz::normalize) {
                match sets.iter_mut().find(|(have, _)| *have == set) {
                    Some((_, named)) => {
                        named.records.push(record.clone());
                        named.level = named.level.max(level);
                    }
                    None => {
                        let shown = self
                            .db
                            .record(&set)?
                            .and_then(|set| set.text("setName").map(|tag| self.text(tag)))
                            .unwrap_or_default();
                        if !shown.is_empty() {
                            sets.push((
                                set,
                                Named {
                                    name: shown,
                                    records: vec![record.clone()],
                                    level,
                                },
                            ));
                        }
                    }
                }
            }
            match items
                .iter_mut()
                .find(|have| have.name.eq_ignore_ascii_case(&name))
            {
                Some(have) if have.level >= level => {}
                Some(have) => {
                    have.records = vec![record];
                    have.level = level;
                }
                None => items.push(Named {
                    name,
                    records: vec![record],
                    level,
                }),
            }
        }
        // A set and an item of the same name: the item keeps the name.
        for (_, set) in sets {
            if !items.iter().any(|have| have.name.eq_ignore_ascii_case(&set.name)) {
                items.push(set);
            }
        }
        items.sort_by_key(|named| named.name.to_lowercase());
        Ok(items)
    }
}

/// What a character wears and what the build is made around, slot by slot.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outfit {
    /// What the character wears now.
    pub worn: Vec<(Slot, Item)>,
    /// The items the player named, in the slots they take.
    pub named: Vec<(Slot, Item)>,
}

impl Outfit {
    /// The items in use at `level`: a named item from the level it can be
    /// worn, the worn item of its slot before that.
    pub fn items(&self, level: u32) -> Vec<&Item> {
        let ready: Vec<&(Slot, Item)> = self
            .named
            .iter()
            .filter(|(_, item)| item.requirements.level <= level)
            .collect();
        // A weapon for two hands leaves no room for what the other holds.
        let both = ready
            .iter()
            .any(|(slot, item)| *slot == Slot::MainHand && item.kind.two_handed());
        let mut items: Vec<&Item> = ready.iter().map(|(_, item)| item).collect();
        for (slot, item) in &self.worn {
            let taken = ready.iter().any(|(named, _)| named == slot) || (both && *slot == Slot::OffHand);
            if !taken {
                items.push(item);
            }
        }
        items
    }

    /// The levels above `level` at which a named item comes in, lowest first.
    pub fn turns(&self, level: u32) -> Vec<u32> {
        let mut turns: Vec<u32> = self
            .named
            .iter()
            .map(|(_, item)| item.requirements.level)
            .filter(|needs| *needs > level)
            .collect();
        turns.sort_unstable();
        turns.dedup();
        turns
    }

    /// The names of the named items that come in at exactly `level`.
    pub fn arriving(&self, level: u32) -> Vec<&str> {
        self.named
            .iter()
            .filter(|(_, item)| item.requirements.level == level)
            .map(|(_, item)| item.name.as_str())
            .collect()
    }

    /// The weapons the named items ask for; `None` when they name none
    /// or leave it open.
    pub fn weapons(&self) -> Option<WeaponSetup> {
        let hand = |slot: Slot| {
            self.named
                .iter()
                .find(|(named, _)| *named == slot)
                .map(|(_, item)| item.kind)
        };
        match (hand(Slot::MainHand), hand(Slot::OffHand)) {
            (Some(main), _) if main.two_handed() => Some(WeaponSetup::TwoHand),
            (_, Some(ItemKind::Shield)) => Some(WeaponSetup::Shield),
            (_, Some(ItemKind::Focus)) => Some(WeaponSetup::OffHand),
            (Some(_), Some(_)) => Some(WeaponSetup::Dual),
            _ => None,
        }
    }
}

impl GameData {
    /// The outfit of a build: what `character` wears, and the items
    /// named in `around`. A set name stands for its pieces; a weapon for
    /// one hand named alone fills both hands of a build with two.
    pub fn outfit(&self, character: Option<&Character>, around: &[String], dual: bool) -> Result<Outfit> {
        let mut outfit = Outfit::default();
        if let Some(character) = character {
            let weapons = character.weapons();
            let saved = character
                .gear
                .iter()
                .chain([&weapons.main_hand, &weapons.off_hand]);
            for (slot, saved) in Slot::ALL.into_iter().zip(saved) {
                if let Some(item) = self.resolve(saved)? {
                    outfit.worn.push((slot, item));
                }
            }
        }
        if around.is_empty() {
            return Ok(outfit);
        }
        let catalogue = self.catalogue()?;
        // A name may hold a comma itself, and the list is split at commas:
        // names are compared without them, the longest run of parts first.
        let plain = |name: &str| {
            name.replace(',', " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        };
        let mut at = 0usize;
        while let Some(name) = around.get(at) {
            let next = at.saturating_add(1);
            let found = (next..=around.len().min(at.saturating_add(3)))
                .rev()
                .find_map(|end| {
                    let wanted = plain(&around.get(at..end)?.join(" "));
                    catalogue
                        .iter()
                        .find(|named| plain(&named.name) == wanted)
                        .map(|named| (named, end))
                });
            at = found.map_or(next, |(_, end)| end);
            let Some((named, _)) = found else {
                let wanted = name.to_lowercase();
                let close: Vec<&str> = catalogue
                    .iter()
                    .filter(|named| named.name.to_lowercase().contains(&wanted))
                    .map(|named| named.name.as_str())
                    .take(8)
                    .collect();
                return Err(crate::Error::Input(match close.is_empty() {
                    true => format!("build around: no epic or legendary item or set is named {name}"),
                    false => format!(
                        "build around: no item or set is named {name}; did you mean: {}",
                        close.join(", ")
                    ),
                }));
            };
            for record in &named.records {
                let saved = SavedItem {
                    base: record.clone(),
                    ..SavedItem::default()
                };
                let Some(item) = self.resolve(&saved)? else {
                    continue;
                };
                let free = |slot: &Slot| !outfit.named.iter().any(|(taken, _)| taken == slot);
                let slots: &[Slot] = match item.kind {
                    ItemKind::Shield | ItemKind::Focus => &[Slot::OffHand],
                    kind if kind.two_handed() => &[Slot::MainHand],
                    kind if kind.is_hand() => &[Slot::MainHand, Slot::OffHand],
                    kind => kind.gear_slots(),
                };
                if let Some(slot) = slots.iter().find(|slot| free(slot)) {
                    outfit.named.push((*slot, item));
                }
            }
        }
        let held = |slot: Slot| outfit.named.iter().find(|(named, _)| *named == slot);
        if dual
            && held(Slot::OffHand).is_none()
            && let Some((_, item)) = held(Slot::MainHand)
            && !item.kind.two_handed()
        {
            let second = item.clone();
            outfit.named.push((Slot::OffHand, second));
        }
        Ok(outfit)
    }

    /// The gear of an outfit at a level.
    pub fn gear_at(&self, outfit: &Outfit, level: u32) -> Result<Gear> {
        let items: Vec<Item> = outfit.items(level).into_iter().cloned().collect();
        self.gear_of(&items)
    }
}
