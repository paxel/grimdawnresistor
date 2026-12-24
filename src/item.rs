//! Items as the optimizer sees them: a name, a kind, and summed values.

use std::collections::BTreeMap;
use std::fmt;

use crate::Result;
use crate::arz::{Record, Value};
use crate::game::GameData;
use crate::save::SavedItem;

/// The places a character wears equipment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    Head,
    Amulet,
    Chest,
    Legs,
    Feet,
    Hands,
    Ring1,
    Ring2,
    Waist,
    Shoulders,
    Medal,
    Relic,
    MainHand,
    OffHand,
}

impl Slot {
    /// Every slot; the first twelve in the order a savegame stores them.
    pub const ALL: [Slot; 14] = [
        Slot::Head,
        Slot::Amulet,
        Slot::Chest,
        Slot::Legs,
        Slot::Feet,
        Slot::Hands,
        Slot::Ring1,
        Slot::Ring2,
        Slot::Waist,
        Slot::Shoulders,
        Slot::Medal,
        Slot::Relic,
        Slot::MainHand,
        Slot::OffHand,
    ];

    /// The name used in options and output.
    pub fn name(self) -> &'static str {
        match self {
            Slot::Head => "head",
            Slot::Amulet => "amulet",
            Slot::Chest => "chest",
            Slot::Legs => "legs",
            Slot::Feet => "feet",
            Slot::Hands => "hands",
            Slot::Ring1 => "ring1",
            Slot::Ring2 => "ring2",
            Slot::Waist => "waist",
            Slot::Shoulders => "shoulders",
            Slot::Medal => "medal",
            Slot::Relic => "relic",
            Slot::MainHand => "mainhand",
            Slot::OffHand => "offhand",
        }
    }

    /// The slot of that name.
    pub fn parse(name: &str) -> Option<Slot> {
        let name = name.trim().to_ascii_lowercase().replace(['-', '_', ' '], "");
        Slot::ALL.into_iter().find(|slot| slot.name() == name)
    }
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What kind of equipment an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemKind {
    Head,
    Amulet,
    Chest,
    Legs,
    Feet,
    Hands,
    Ring,
    Waist,
    Shoulders,
    Medal,
    Relic,
    /// A melee weapon or scepter for one hand.
    OneHand,
    /// A pistol or other ranged weapon for one hand.
    Ranged1h,
    /// A melee weapon for two hands.
    TwoHand,
    /// A rifle or other ranged weapon for two hands.
    Ranged2h,
    Shield,
    /// A caster off-hand.
    Focus,
}

impl ItemKind {
    /// The kind behind the `Class` of a database record; `None` for anything not worn.
    pub fn from_class(class: &str) -> Option<Self> {
        Some(match class {
            "ArmorProtective_Head" => Self::Head,
            "ArmorProtective_Chest" => Self::Chest,
            "ArmorProtective_Legs" => Self::Legs,
            "ArmorProtective_Feet" => Self::Feet,
            "ArmorProtective_Hands" => Self::Hands,
            "ArmorProtective_Shoulders" => Self::Shoulders,
            "ArmorProtective_Waist" => Self::Waist,
            "ArmorJewelry_Amulet" => Self::Amulet,
            "ArmorJewelry_Ring" => Self::Ring,
            "ArmorJewelry_Medal" => Self::Medal,
            "ItemArtifact" => Self::Relic,
            "WeaponMelee_Sword"
            | "WeaponMelee_Axe"
            | "WeaponMelee_Mace"
            | "WeaponMelee_Dagger"
            | "WeaponMelee_Scepter" => Self::OneHand,
            "WeaponHunting_Ranged1h" => Self::Ranged1h,
            "WeaponMelee_Sword2h" | "WeaponMelee_Axe2h" | "WeaponMelee_Mace2h" | "WeaponMelee_Spear2h" => {
                Self::TwoHand
            }
            "WeaponHunting_Ranged2h" => Self::Ranged2h,
            "WeaponArmor_Shield" => Self::Shield,
            "WeaponArmor_Offhand" => Self::Focus,
            _ => return None,
        })
    }

    /// True for everything held in a hand.
    pub fn is_hand(self) -> bool {
        matches!(
            self,
            Self::OneHand | Self::Ranged1h | Self::TwoHand | Self::Ranged2h | Self::Shield | Self::Focus
        )
    }

    /// The armour and jewellery slots this kind goes into; empty for hand items.
    pub fn gear_slots(self) -> &'static [Slot] {
        match self {
            Self::Head => &[Slot::Head],
            Self::Amulet => &[Slot::Amulet],
            Self::Chest => &[Slot::Chest],
            Self::Legs => &[Slot::Legs],
            Self::Feet => &[Slot::Feet],
            Self::Hands => &[Slot::Hands],
            Self::Ring => &[Slot::Ring1, Slot::Ring2],
            Self::Waist => &[Slot::Waist],
            Self::Shoulders => &[Slot::Shoulders],
            Self::Medal => &[Slot::Medal],
            Self::Relic => &[Slot::Relic],
            _ => &[],
        }
    }
}

/// Summed item values, by the field name the database uses.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats(BTreeMap<String, f32>);

/// The fields that describe what an item gives.
const STAT_PREFIXES: [&str; 4] = ["defensive", "offensive", "character", "retaliation"];

impl Stats {
    /// The value of a field, 0 when the item does not have it.
    pub fn get(&self, field: &str) -> f32 {
        self.0.get(field).copied().unwrap_or(0.0)
    }

    /// Adds `amount` to a field.
    pub fn add(&mut self, field: &str, amount: f32) {
        if amount != 0.0 {
            *self.0.entry(field.to_string()).or_default() += amount;
        }
    }

    /// Adds every value of `other`.
    pub fn add_all(&mut self, other: &Stats) {
        for (field, amount) in &other.0 {
            self.add(field, *amount);
        }
    }

    /// Adds the stat fields of a record, taking value number `index` of each
    /// (the last one when a field has fewer).
    pub fn add_record(&mut self, record: &Record, index: usize) {
        for field in record.field_names() {
            if !STAT_PREFIXES.iter().any(|prefix| field.starts_with(prefix)) {
                continue;
            }
            let value = match record.get(field) {
                Some(Value::Float(values)) => values.get(index).or(values.last()).copied(),
                Some(Value::Int(values)) => values.get(index).or(values.last()).map(|v| *v as f32),
                _ => None,
            };
            if let Some(value) = value {
                self.add(field, value);
            }
        }
    }

    /// All fields with a value.
    pub fn iter(&self) -> impl Iterator<Item = (&str, f32)> {
        self.0.iter().map(|(k, v)| (k.as_str(), *v))
    }

    /// True when nothing was added.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A wearable item with everything attached to it counted in.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The full display name, affixes included.
    pub name: String,
    pub kind: ItemKind,
    /// Base item, affixes, inserted component and augment, summed.
    pub stats: Stats,
    /// The highest level requirement of base item and affixes.
    pub level_requirement: u32,
    /// Record of the item set this item belongs to.
    pub set: Option<String>,
    /// Name of the inserted component.
    pub component: Option<String>,
    /// Name of the applied augment.
    pub augment: Option<String>,
    /// The item as the savegame stores it.
    pub saved: SavedItem,
}

impl GameData {
    /// Turns a stored item into a wearable item. `None` when it is not
    /// equipment or the database does not know its base record.
    pub fn resolve(&self, saved: &SavedItem) -> Result<Option<Item>> {
        if saved.is_empty() {
            return Ok(None);
        }
        let Some(base) = self.db.record(&saved.base)? else {
            return Ok(None);
        };
        let Some(kind) = base.text("Class").and_then(ItemKind::from_class) else {
            return Ok(None);
        };

        let mut stats = Stats::default();
        stats.add_record(&base, 0);
        let mut level_requirement = base.number("levelRequirement") as u32;

        let prefix = self.optional(&saved.prefix)?;
        let suffix = self.optional(&saved.suffix)?;
        for affix in [&prefix, &suffix].into_iter().flatten() {
            stats.add_record(affix, 0);
            level_requirement = level_requirement.max(affix.number("levelRequirement") as u32);
        }
        let component = self.optional(&saved.component)?;
        let augment = self.optional(&saved.augment)?;
        let extras = [
            self.optional(&saved.modifier)?,
            self.optional(&saved.component_bonus)?,
            component.clone(),
            augment.clone(),
        ];
        for record in extras.iter().flatten() {
            stats.add_record(record, 0);
        }

        let tag = |record: &Record, field: &str| record.text(field).map(|tag| self.text(tag));
        let parts = [
            prefix.as_ref().and_then(|r| tag(r, "lootRandomizerName")),
            tag(&base, "itemQualityTag"),
            tag(&base, "itemStyleTag"),
            tag(&base, "itemNameTag").or_else(|| tag(&base, "description")),
            suffix.as_ref().and_then(|r| tag(r, "lootRandomizerName")),
        ];
        let name = parts
            .into_iter()
            .flatten()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let name = if name.is_empty() { saved.base.clone() } else { name };

        Ok(Some(Item {
            name,
            kind,
            stats,
            level_requirement,
            set: base.text("itemSetName").map(crate::arz::normalize),
            component: component.as_ref().and_then(|r| tag(r, "description")),
            augment: augment.as_ref().and_then(|r| tag(r, "description")),
            saved: saved.clone(),
        }))
    }

    fn optional(&self, record: &str) -> Result<Option<Record>> {
        if record.is_empty() {
            Ok(None)
        } else {
            self.db.record(record)
        }
    }
}
