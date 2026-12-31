//! Items as the optimizer sees them: a name, a kind, and summed values.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "the three attributes and points counted against each other"
)]

use std::collections::{BTreeMap, HashMap};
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

    /// True for a weapon that takes both hands.
    pub fn two_handed(self) -> bool {
        matches!(self, Self::TwoHand | Self::Ranged2h)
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

/// How rare an item is; the game shows it as the colour of the name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rarity {
    /// White.
    #[default]
    Common,
    /// Yellow.
    Magical,
    /// Green.
    Rare,
    /// Blue.
    Epic,
    /// Purple.
    Legendary,
}

impl Rarity {
    /// The rarity a record names in `itemClassification`; common when it
    /// names none of the others.
    fn of(record: &Record) -> Self {
        match record.text("itemClassification") {
            Some("Magical") => Rarity::Magical,
            Some("Rare") => Rarity::Rare,
            Some("Epic") => Rarity::Epic,
            Some("Legendary") => Rarity::Legendary,
            _ => Rarity::Common,
        }
    }
}

/// A complete component that is not attached to an item.
#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    pub name: String,
    pub stats: Stats,
    pub level_requirement: u32,
    /// The item types it can be attached to, see [`Item::component_slot`].
    pub fits: Vec<String>,
}

/// The item types a component record can name as its targets.
const COMPONENT_SLOTS: [&str; 23] = [
    "head",
    "chest",
    "legs",
    "feet",
    "hands",
    "shoulders",
    "waist",
    "amulet",
    "ring",
    "medal",
    "sword",
    "axe",
    "mace",
    "dagger",
    "scepter",
    "sword2h",
    "axe2h",
    "mace2h",
    "spear2h",
    "ranged1h",
    "ranged2h",
    "shield",
    "offhand",
];

/// The record with the requirement equations of items that name no other.
const DEFAULT_FORMULAS: &str = "records/game/itemcostformulas.dbr";

/// The item type as the requirement equations name it.
fn equation_type(class: &str) -> Option<&'static str> {
    Some(match class {
        "ArmorProtective_Head" => "head",
        "ArmorProtective_Chest" => "chest",
        "ArmorProtective_Legs" => "legs",
        "ArmorProtective_Feet" => "feet",
        "ArmorProtective_Hands" => "hands",
        "ArmorProtective_Shoulders" => "shoulders",
        "ArmorProtective_Waist" => "waist",
        "ArmorJewelry_Amulet" => "amulet",
        "ArmorJewelry_Ring" => "ring",
        "ArmorJewelry_Medal" => "medal",
        "WeaponMelee_Sword" => "sword",
        "WeaponMelee_Axe" => "axe",
        "WeaponMelee_Mace" => "mace",
        "WeaponMelee_Dagger" => "dagger",
        "WeaponMelee_Scepter" => "scepter",
        "WeaponMelee_Sword2h" | "WeaponMelee_Axe2h" | "WeaponMelee_Mace2h" | "WeaponMelee_Spear2h" => {
            "melee2h"
        }
        "WeaponHunting_Ranged1h" => "ranged1h",
        "WeaponHunting_Ranged2h" => "ranged2h",
        "WeaponArmor_Shield" => "shield",
        "WeaponArmor_Offhand" => "offhand",
        _ => return None,
    })
}

/// The fields that describe what an item gives.
/// The last one is what a skill heals; items have no such field.
const STAT_PREFIXES: [&str; 5] = ["defensive", "offensive", "character", "retaliation", "skillLife"];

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

/// Physique, cunning and spirit, in that order.
pub type Attributes = [f32; 3];

/// The database field parts of the three attributes.
const ATTRIBUTE_FIELDS: [&str; 3] = ["Strength", "Dexterity", "Intelligence"];

/// The names of the three attributes.
pub const ATTRIBUTE_NAMES: [&str; 3] = ["physique", "cunning", "spirit"];

/// What a character must have to wear an item.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Requirements {
    /// The highest level requirement of base item and affixes.
    pub level: u32,
    pub attributes: Attributes,
}

/// What something adds to the attributes: points, and percent on top.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AttributeBonus {
    pub flat: Attributes,
    pub percent: Attributes,
}

impl AttributeBonus {
    /// The attribute bonuses among summed item values.
    pub fn of(stats: &Stats) -> Self {
        let mut bonus = Self::default();
        for (n, part) in ATTRIBUTE_FIELDS.iter().enumerate() {
            bonus.flat[n] = stats.get(&format!("character{part}"));
            bonus.percent[n] = stats.get(&format!("character{part}Modifier"));
        }
        bonus
    }

    /// Adds another bonus.
    pub fn add(&mut self, other: &Self) {
        for n in 0..3 {
            self.flat[n] += other.flat[n];
            self.percent[n] += other.percent[n];
        }
    }

    /// The attributes these bonuses give in total.
    pub fn total(&self) -> Attributes {
        [0, 1, 2].map(|n| self.flat[n] * (1.0 + self.percent[n] / 100.0))
    }
}

/// Requirements are whole numbers; this absorbs rounding in the sums.
const POINT_SLACK: f32 = 1e-3;

/// The attribute points of a character, for a set that may ask to move them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Points {
    /// What one point adds to each attribute.
    pub step: Attributes,
    /// The points spent on each attribute.
    pub spent: [u32; 3],
    /// The points that are not spent yet.
    pub unspent: u32,
    /// What items outside the set ask of each attribute, such as the
    /// second weapon set: no point is taken away that they need.
    pub floor: Attributes,
}

impl Points {
    /// The fewest points each attribute must hold so that `needs` are met.
    /// `bonus` is everything that adds to the attributes, the points as
    /// they are spent now included.
    pub fn needed(&self, bonus: &AttributeBonus, needs: &Attributes) -> [u32; 3] {
        let set = self.points_for(bonus, needs);
        let kept = self.points_for(bonus, &self.floor);
        // What the items outside the set do not get now, they need not get.
        [0, 1, 2].map(|n| set[n].max(kept[n].min(self.spent[n])))
    }

    fn points_for(&self, bonus: &AttributeBonus, needs: &Attributes) -> [u32; 3] {
        [0, 1, 2].map(|n| {
            let factor = 1.0 + bonus.percent[n] / 100.0;
            if factor <= 0.0 || self.step[n] <= 0.0 {
                return if needs[n] <= bonus.total()[n] + POINT_SLACK {
                    self.spent[n]
                } else {
                    u32::MAX
                };
            }
            let without = bonus.flat[n] - self.spent[n] as f32 * self.step[n];
            let short = needs[n] / factor - without - POINT_SLACK;
            if short <= 0.0 {
                0
            } else {
                (short / self.step[n]).ceil() as u32
            }
        })
    }

    /// True when the points, spent or not, are enough to meet `needs`.
    pub fn fit(&self, bonus: &AttributeBonus, needs: &Attributes) -> bool {
        let needed: u64 = self.needed(bonus, needs).iter().map(|n| u64::from(*n)).sum();
        let all: u64 = self.spent.iter().map(|n| u64::from(*n)).sum::<u64>() + u64::from(self.unspent);
        needed <= all
    }

    /// The points after the fewest moves that give every attribute the
    /// points it `needed`: unspent points go first, then points of the
    /// attribute that has most to spare. The rest stays where it is.
    pub fn moved(&self, needed: [u32; 3]) -> Points {
        let mut next = *self;
        for n in 0..3 {
            while next.spent[n] < needed[n] {
                if next.unspent > 0 {
                    next.unspent -= 1;
                } else {
                    let spare = |m: &usize| next.spent[*m].saturating_sub(needed[*m]);
                    match (0..3).max_by_key(spare) {
                        Some(from) if spare(&from) > 0 => next.spent[from] -= 1,
                        _ => return next,
                    }
                }
                next.spent[n] += 1;
            }
        }
        next
    }
}

/// A wearable item with everything attached to it counted in.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The full display name, affixes included.
    pub name: String,
    /// The rarest of base item and affixes: a rare affix makes the item rare.
    pub rarity: Rarity,
    pub kind: ItemKind,
    /// Base item, affixes, inserted component and augment, summed.
    pub stats: Stats,
    /// What it takes to wear the item.
    pub requirements: Requirements,
    /// Record of the item set this item belongs to.
    pub set: Option<String>,
    /// Name of the inserted component.
    pub component: Option<String>,
    /// What the inserted component and its completion bonus add to `stats`.
    pub inserted: Stats,
    /// Name of the applied augment.
    pub augment: Option<String>,
    /// Records of the skills that the item or its affixes change without raising them.
    pub modifies: Vec<String>,
    /// The item type as components name it: `head`, `ring`, `sword`, `shield`, …
    pub component_slot: String,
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
        self.add_stats(&mut stats, &base, 0)?;
        let mut level_requirement = base.number("levelRequirement") as u32;

        let prefix = self.optional(&saved.prefix)?;
        let suffix = self.optional(&saved.suffix)?;
        for affix in [&prefix, &suffix].into_iter().flatten() {
            self.add_stats(&mut stats, affix, 0)?;
            level_requirement = level_requirement.max(affix.number("levelRequirement") as u32);
        }
        let component = self.optional(&saved.component)?;
        let augment = self.optional(&saved.augment)?;
        for record in [self.optional(&saved.modifier)?, augment.clone()]
            .iter()
            .flatten()
        {
            self.add_stats(&mut stats, record, 0)?;
        }
        let mut modifies = Vec::new();
        for record in [Some(&base), prefix.as_ref(), suffix.as_ref()]
            .into_iter()
            .flatten()
        {
            for n in 1..=6 {
                if let Some(skill) = record.text(&format!("modifiedSkillName{n}")) {
                    modifies.push(crate::arz::normalize(skill));
                }
            }
        }
        let mut inserted = Stats::default();
        for record in [self.optional(&saved.component_bonus)?, component.clone()]
            .iter()
            .flatten()
        {
            self.add_stats(&mut inserted, record, 0)?;
        }
        stats.add_all(&inserted);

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

        let requirements = Requirements {
            level: level_requirement,
            attributes: self.attribute_requirements(&base)?,
        };
        let rarity = [Some(&base), prefix.as_ref(), suffix.as_ref()]
            .into_iter()
            .flatten()
            .map(Rarity::of)
            .max()
            .unwrap_or_default();
        Ok(Some(Item {
            name,
            rarity,
            kind,
            stats,
            requirements,
            set: base.text("itemSetName").map(crate::arz::normalize),
            component: component.as_ref().and_then(|r| tag(r, "description")),
            inserted,
            augment: augment.as_ref().and_then(|r| tag(r, "description")),
            modifies,
            component_slot: base
                .text("Class")
                .and_then(|class| class.rsplit('_').next())
                .unwrap_or_default()
                .to_ascii_lowercase(),
            saved: saved.clone(),
        }))
    }

    /// A stored item as a component that can go into a socket. `None` when
    /// it is no component or lacks parts.
    pub fn loose_component(&self, saved: &SavedItem) -> Result<Option<Component>> {
        let Some(record) = self.optional(&saved.base)? else {
            return Ok(None);
        };
        if record.text("Class") != Some("ItemRelic") {
            return Ok(None);
        }
        let parts_needed = record.number("completedRelicLevel") as u32;
        if parts_needed > 1 && saved.component_parts < parts_needed {
            return Ok(None);
        }
        let mut stats = Stats::default();
        self.add_stats(&mut stats, &record, 0)?;
        let name = record
            .text("description")
            .map(|tag| self.text(tag))
            .unwrap_or_default();
        Ok(Some(Component {
            name: if name.is_empty() { saved.base.clone() } else { name },
            stats,
            level_requirement: record.number("levelRequirement") as u32,
            fits: COMPONENT_SLOTS
                .iter()
                .filter(|slot| record.number(slot) >= 1.0)
                .map(|slot| slot.to_string())
                .collect(),
        }))
    }

    /// The physique, cunning and spirit a base item asks for. The game does
    /// not store them; it computes them from equations per item type.
    fn attribute_requirements(&self, base: &Record) -> Result<Attributes> {
        let mut required = [0.0; 3];
        let Some(type_name) = base.text("Class").and_then(equation_type) else {
            return Ok(required);
        };
        let formulas = match base.text("itemCostName") {
            Some(name) => self.db.record(name)?,
            None => None,
        };
        let formulas = match formulas {
            Some(record) => record,
            None => match self.db.record(DEFAULT_FORMULAS)? {
                Some(record) => record,
                None => return Ok(required),
            },
        };
        let level = base.number("levelRequirement").max(1.0) as f64;
        let variables = HashMap::from([
            ("itemLevel", base.number("itemLevel") as f64),
            ("totalAttCount", level - 1.0),
        ]);
        for (n, part) in ATTRIBUTE_FIELDS.iter().enumerate() {
            if let Some(equation) = formulas.text(&format!("{type_name}{part}Equation")) {
                required[n] = crate::expr::evaluate(equation, &variables)?.round().max(0.0) as f32;
            }
        }
        Ok(required)
    }

    /// What masteries, passive skills and devotion stars add to the
    /// attributes the savegame stores. Items are not counted.
    pub fn attribute_base(&self, character: &crate::character::Character) -> Result<AttributeBonus> {
        let mut bonus = AttributeBonus {
            flat: [character.physique, character.cunning, character.spirit],
            percent: [0.0; 3],
        };
        for skill in character.skills.iter().flatten() {
            let Some(record) = self.db.record(&skill.record)? else {
                continue;
            };
            if !matches!(record.text("Class"), Some("Skill_Mastery" | "Skill_Passive")) {
                continue;
            }
            let mut stats = Stats::default();
            stats.add_record(&record, skill.level.saturating_sub(1) as usize);
            bonus.add(&AttributeBonus::of(&stats));
        }
        Ok(bonus)
    }

    /// The attribute points of a character: how many it spent on each
    /// attribute and how many are left, by the rules of the game files.
    pub fn attribute_points(&self, character: &crate::character::Character) -> Result<Points> {
        const LEVELS: &str = "records/creatures/pc/playerlevels.dbr";
        const PLAYER: &str = "records/creatures/pc/malepc01.dbr";
        let missing = |record: &str| crate::Error::Input(format!("the game database has no record {record}"));
        let levels = self.db.record(LEVELS)?.ok_or_else(|| missing(LEVELS))?;
        let player = self.db.record(PLAYER)?.ok_or_else(|| missing(PLAYER))?;
        let saved = [character.physique, character.cunning, character.spirit];
        let mut points = Points {
            step: [0.0; 3],
            spent: [0; 3],
            unspent: character.attribute_points,
            floor: [0.0; 3],
        };
        for (n, part) in ATTRIBUTE_FIELDS.iter().enumerate() {
            let step = levels.number(&format!("{}Increment", part.to_lowercase()));
            let start = player.number(&format!("character{part}"));
            let spent = if step > 0.0 {
                (saved[n] - start) / step
            } else {
                -1.0
            };
            if spent < 0.0 || (spent - spent.round()).abs() > POINT_SLACK {
                return Err(crate::Error::Input(format!(
                    "the {} of {} in the savegame, {}, is not the start value of {start} plus whole points of {step}",
                    ATTRIBUTE_NAMES[n], character.name, saved[n]
                )));
            }
            points.step[n] = step;
            points.spent[n] = spent.round() as u32;
        }
        Ok(points)
    }

    fn optional(&self, record: &str) -> Result<Option<Record>> {
        if record.is_empty() {
            Ok(None)
        } else {
            self.db.record(record)
        }
    }
}
