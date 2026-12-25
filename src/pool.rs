//! Everything the optimizer may choose from, and where each item lies.

use std::collections::BTreeMap;
use std::fmt;

use crate::character::{Character, PlacedItem};
use crate::game::GameData;
use crate::item::{Component, Item, Slot, Stats};
use crate::recipes::{Ingredient, Recipes};
use crate::stash::{Materials, SharedStash};
use crate::{Error, Result};

/// Where an item was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// Worn by the chosen character.
    Equipped(Slot),
    /// In that hand of the second weapon set of the chosen character.
    WeaponSwap(Slot),
    /// Worn by another character, in one of its two weapon sets when
    /// `weapon_set` names it.
    Mule {
        owner: String,
        slot: Slot,
        weapon_set: Option<usize>,
    },
    /// In an inventory bag; bag 1 is the main bag.
    Bag {
        owner: String,
        bag: usize,
        x: u32,
        y: u32,
    },
    /// In a tab of a personal stash.
    Stash {
        owner: String,
        tab: usize,
        x: u32,
        y: u32,
    },
    /// In a tab of the shared stash.
    SharedStash { tab: usize, x: u32, y: u32 },
    /// In the shared material storage.
    Materials,
    /// Not there yet: the smith makes it from a learned recipe.
    Craft {
        ingredients: Vec<Ingredient>,
        /// The iron bits the smith takes.
        cost: u32,
    },
}

impl Location {
    /// What taking the thing from here uses up of the material storage.
    pub fn needs(&self) -> Vec<(&str, u32)> {
        match self {
            Location::Craft { ingredients, .. } => {
                ingredients.iter().map(|i| (i.record.as_str(), i.count)).collect()
            }
            _ => Vec::new(),
        }
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Location::Equipped(slot) => write!(f, "equipped ({slot})"),
            Location::WeaponSwap(_) => write!(f, "second weapon set"),
            Location::Mule {
                owner,
                slot,
                weapon_set: None,
            } => write!(f, "{owner}, equipped ({slot})"),
            Location::Mule {
                owner,
                slot,
                weapon_set: Some(set),
            } => write!(f, "{owner}, weapon set {set} ({slot})"),
            Location::Bag { owner, bag, x, y } => {
                write!(f, "{owner}, bag {bag}, column {} row {}", x + 1, y + 1)
            }
            Location::Stash { owner, tab, x, y } => {
                write!(
                    f,
                    "{owner}, personal stash tab {tab}, column {} row {}",
                    x + 1,
                    y + 1
                )
            }
            Location::SharedStash { tab, x, y } => {
                write!(f, "shared stash tab {tab}, column {} row {}", x + 1, y + 1)
            }
            Location::Materials => write!(f, "material storage"),
            Location::Craft { ingredients, cost } => {
                let parts: Vec<String> = ingredients
                    .iter()
                    .map(|i| format!("{} {}", i.count, i.name))
                    .collect();
                write!(f, "craft from {}, {cost} iron", parts.join(", "))
            }
        }
    }
}

/// An item of the pool with its location.
#[derive(Debug, Clone, PartialEq)]
pub struct PoolItem {
    pub item: Item,
    pub location: Location,
}

/// The items the optimizer may use for one character.
#[derive(Debug, Clone, Default)]
pub struct Pool {
    pub items: Vec<PoolItem>,
    /// Stored items that are equipment by position but unknown to the database.
    pub unknown: usize,
    /// The item sets the items of the pool belong to, by set record.
    pub sets: BTreeMap<String, SetBonus>,
    /// Complete components that lie around unattached or can be crafted.
    pub components: Vec<LooseComponent>,
    /// What the shared material storage holds, by normalized record.
    pub stock: BTreeMap<String, u32>,
}

/// A stack of a complete, unattached component.
#[derive(Debug, Clone, PartialEq)]
pub struct LooseComponent {
    pub component: Component,
    pub location: Location,
    /// How many the stack holds, or how many the materials are enough for.
    pub count: u32,
    /// What one of them takes out of the material storage.
    pub needs: Vec<(String, u32)>,
}

/// What an item set gives for the number of its pieces worn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetBonus {
    pub name: String,
    /// `tiers[n - 1]` is the whole bonus with `n` different pieces worn.
    pub tiers: Vec<Stats>,
}

impl SetBonus {
    /// The bonus with `pieces` different pieces worn.
    pub fn at(&self, pieces: usize) -> Option<&Stats> {
        self.tiers.get(pieces.min(self.tiers.len()).checked_sub(1)?)
    }
}

/// The other characters whose worn items may be taken.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Mules {
    /// Nobody: what the other characters wear stays with them.
    #[default]
    None,
    /// The characters with these names.
    Named(Vec<String>),
    /// Every other character.
    All,
}

impl Mules {
    /// A list of names split at commas; blanks around a name do not count.
    pub fn parse(list: &str) -> Result<Self> {
        let names: Vec<String> = list
            .split(',')
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .collect();
        if names.is_empty() {
            return Err(Error::Input(
                "--mules needs at least one character name".to_string(),
            ));
        }
        Ok(Self::Named(names))
    }
}

impl Pool {
    /// Adds what the mules among `characters` wear, both weapon sets
    /// included. `chosen` is never a mule.
    pub fn add_mules(
        &mut self,
        data: &GameData,
        characters: &[Character],
        chosen: &str,
        mules: &Mules,
    ) -> Result<()> {
        let others = || characters.iter().filter(|c| !c.name.eq_ignore_ascii_case(chosen));
        let picked: Vec<&Character> = match mules {
            Mules::None => Vec::new(),
            Mules::All => others().collect(),
            Mules::Named(names) => {
                let mut picked: Vec<&Character> = Vec::new();
                for name in names {
                    if name.eq_ignore_ascii_case(chosen) {
                        return Err(Error::Input(format!(
                            "{name} is the character to equip and cannot be a mule"
                        )));
                    }
                    let mule = others()
                        .find(|c| c.name.eq_ignore_ascii_case(name))
                        .ok_or_else(|| {
                            let known: Vec<&str> = others().map(|c| c.name.as_str()).collect();
                            Error::Input(format!(
                                "no other character named {name}; found: {}",
                                known.join(", ")
                            ))
                        })?;
                    if !picked.iter().any(|c| std::ptr::eq(*c, mule)) {
                        picked.push(mule);
                    }
                }
                picked
            }
        };
        for mule in picked {
            for (slot, saved) in Slot::ALL.iter().zip(&mule.gear) {
                let location = Location::Mule {
                    owner: mule.name.clone(),
                    slot: *slot,
                    weapon_set: None,
                };
                self.add(data, saved, location)?;
            }
            for (index, set) in mule.weapon_sets.iter().enumerate() {
                let hands = [(Slot::MainHand, &set.main_hand), (Slot::OffHand, &set.off_hand)];
                for (slot, saved) in hands {
                    let location = Location::Mule {
                        owner: mule.name.clone(),
                        slot,
                        weapon_set: Some(index + 1),
                    };
                    self.add(data, saved, location)?;
                }
            }
        }
        Ok(())
    }

    /// Collects the pool for `chosen`: what that character wears, carries and
    /// stores, the shared stash, and the bags and personal stashes of the
    /// other characters. What the others wear stays out, see
    /// [`Pool::add_mules`].
    pub fn build(
        data: &GameData,
        characters: &[Character],
        shared: &SharedStash,
        chosen: &str,
    ) -> Result<Self> {
        let hero = characters
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(chosen))
            .ok_or_else(|| Error::Input(format!("no character named {chosen}")))?;
        let mut pool = Pool::default();

        for (slot, saved) in Slot::ALL.iter().zip(&hero.gear) {
            pool.add(data, saved, Location::Equipped(*slot))?;
        }
        // Weapon set 1 is the main set whichever one is in hand: a switch
        // in a fight must not turn the proposal around.
        for (index, set) in hero.weapon_sets.iter().enumerate() {
            let hands = [(Slot::MainHand, &set.main_hand), (Slot::OffHand, &set.off_hand)];
            for (slot, saved) in hands {
                let location = if index == 0 {
                    Location::Equipped(slot)
                } else {
                    Location::WeaponSwap(slot)
                };
                pool.add(data, saved, location)?;
            }
        }

        // The chosen character first, so its own spare items are listed before the mules'.
        let others = characters.iter().filter(|c| !std::ptr::eq(*c, hero));
        for character in std::iter::once(hero).chain(others) {
            for (bag, items) in character.bags.iter().enumerate() {
                for PlacedItem { item, x, y } in items {
                    let location = Location::Bag {
                        owner: character.name.clone(),
                        bag: bag + 1,
                        x: *x,
                        y: *y,
                    };
                    pool.add(data, item, location)?;
                }
            }
            for (tab, items) in character.stash.iter().enumerate() {
                for PlacedItem { item, x, y } in items {
                    let location = Location::Stash {
                        owner: character.name.clone(),
                        tab: tab + 1,
                        x: *x,
                        y: *y,
                    };
                    pool.add(data, item, location)?;
                }
            }
        }
        for (tab, items) in shared.tabs.iter().enumerate() {
            for PlacedItem { item, x, y } in items {
                let location = Location::SharedStash {
                    tab: tab + 1,
                    x: *x,
                    y: *y,
                };
                pool.add(data, item, location)?;
            }
        }
        Ok(pool)
    }

    /// Adds the components of the shared material storage; everything in
    /// there is complete.
    pub fn add_materials(&mut self, data: &GameData, materials: &Materials) -> Result<()> {
        for (record, stored) in &materials.entries {
            if *stored == 0 {
                continue;
            }
            let record = &crate::arz::normalize(record);
            *self.stock.entry(record.clone()).or_default() += stored;
            let saved = crate::save::SavedItem {
                base: record.clone(),
                component_parts: u32::MAX,
                stack: *stored,
                ..Default::default()
            };
            if let Some(component) = data.loose_component(&saved)? {
                self.components.push(LooseComponent {
                    component,
                    location: Location::Materials,
                    count: *stored,
                    needs: vec![(record.clone(), 1)],
                });
            }
        }
        Ok(())
    }

    /// Adds what the smith can make from the learned recipes with the
    /// materials of the storage; call after [`Self::add_materials`].
    pub fn add_recipes(&mut self, data: &GameData, recipes: &Recipes) -> Result<()> {
        for blueprint in &recipes.learned {
            let Some(recipe) = data.recipe(blueprint)? else {
                continue;
            };
            // How often the materials are enough for this recipe alone.
            let times = recipe
                .ingredients
                .iter()
                .map(|i| self.stock.get(&i.record).copied().unwrap_or(0) / i.count.max(1))
                .min()
                .unwrap_or(0);
            if times == 0 {
                continue;
            }
            let needs: Vec<(String, u32)> = recipe
                .ingredients
                .iter()
                .map(|i| (i.record.clone(), i.count))
                .collect();
            let location = Location::Craft {
                ingredients: recipe.ingredients,
                cost: recipe.cost,
            };
            let saved = crate::save::SavedItem {
                base: recipe.result,
                component_parts: u32::MAX,
                ..Default::default()
            };
            if let Some(component) = data.loose_component(&saved)? {
                self.components.push(LooseComponent {
                    component,
                    location,
                    count: times,
                    needs,
                });
            } else if let Some(item) = data.resolve(&saved)? {
                // Twice when the materials allow it: two rings, two weapons.
                for _ in 0..times.min(2) {
                    self.add_item(data, item.clone(), location.clone())?;
                }
            }
        }
        Ok(())
    }

    fn add_item(&mut self, data: &GameData, item: Item, location: Location) -> Result<()> {
        if let Some(set) = &item.set
            && !self.sets.contains_key(set)
            && let Some(bonus) = data.set_bonus(set)?
        {
            self.sets.insert(set.clone(), bonus);
        }
        self.items.push(PoolItem { item, location });
        Ok(())
    }

    fn add(&mut self, data: &GameData, saved: &crate::save::SavedItem, location: Location) -> Result<()> {
        if saved.is_empty() {
            return Ok(());
        }
        match data.resolve(saved)? {
            Some(item) => self.add_item(data, item, location)?,
            None if !data.db.contains(&saved.base) => self.unknown += 1,
            None => {
                if let Some(component) = data.loose_component(saved)? {
                    self.components.push(LooseComponent {
                        component,
                        location,
                        count: saved.stack.max(1),
                        needs: Vec::new(),
                    });
                }
            }
        }
        Ok(())
    }

    /// The sets with pieces among the items `chosen` (pool indices), each
    /// with the number of different pieces. Two copies of a piece count once.
    pub fn worn_sets(&self, chosen: &[usize]) -> Vec<(&SetBonus, usize)> {
        let mut pieces: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for index in chosen {
            let item = &self.items[*index].item;
            if let Some(set) = &item.set {
                let bases = pieces.entry(set).or_default();
                if !bases.iter().any(|b| b.eq_ignore_ascii_case(&item.saved.base)) {
                    bases.push(&item.saved.base);
                }
            }
        }
        pieces
            .into_iter()
            .filter_map(|(set, bases)| Some((self.sets.get(set)?, bases.len())))
            .collect()
    }

    /// The summed set bonuses of the items `chosen`.
    pub fn set_stats(&self, chosen: &[usize]) -> Stats {
        let mut stats = Stats::default();
        for (set, pieces) in self.worn_sets(chosen) {
            if let Some(bonus) = set.at(pieces) {
                stats.add_all(bonus);
            }
        }
        stats
    }

    /// What the chosen character wears in `slot`.
    pub fn equipped(&self, slot: Slot) -> Option<&PoolItem> {
        self.items.iter().find(|i| i.location == Location::Equipped(slot))
    }
}

impl GameData {
    /// The bonuses of the item set stored in `record`, per number of pieces.
    pub fn set_bonus(&self, record: &str) -> Result<Option<SetBonus>> {
        let Some(set) = self.db.record(record)? else {
            return Ok(None);
        };
        let members = set.texts("setMembers").len();
        let mut tiers = Vec::new();
        for index in 0..members {
            let mut stats = Stats::default();
            self.add_stats(&mut stats, &set, index)?;
            tiers.push(stats);
        }
        let name = set.text("setName").map(|tag| self.text(tag)).unwrap_or_default();
        Ok(Some(SetBonus { name, tiers }))
    }
}
