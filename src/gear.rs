//! The gear a build plan counts: what the worn items convert of the
//! damage, and the levels they add to skills.
//!
//! A weapon that turns physical damage into pierce makes a skill with
//! physical damage a skill of a pierce build; the gear search rates items
//! by what they give, the wizard has to know what they change.

use crate::Result;
use crate::character::Character;
use crate::damage::DamageType;
use crate::game::GameData;
use crate::item::{Item, Stats};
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
            if let Some(set) = &item.set {
                match sets.iter_mut().find(|(name, _)| name == set) {
                    Some((_, pieces)) => *pieces += 1,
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
        }
        Ok(all)
    }
}
