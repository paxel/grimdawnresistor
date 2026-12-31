//! Everything the optimizer may choose from, and where each item lies.

#![expect(
    clippy::arithmetic_side_effects,
    reason = "places counted from one for the player"
)]

use std::collections::BTreeMap;
use std::fmt;

use crate::character::{Character, PlacedItem};
use crate::game::GameData;
use crate::item::{Component, Item, Slot, Stats};
use crate::recipes::{Ingredient, Recipe, Recipes};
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
    /// Not there yet: the smith makes it from a recipe.
    Craft {
        ingredients: Vec<Ingredient>,
        /// The iron bits the smith takes, the crafts before it included.
        cost: u32,
        /// Ingredients the storage lacks and the smith makes first, in the
        /// order to make them.
        steps: Vec<CraftStep>,
        /// What all of it takes out of the material storage.
        takes: Vec<(String, u32)>,
    },
}

/// An ingredient the smith makes before the craft that uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftStep {
    pub name: String,
    /// How many of it to make.
    pub count: u32,
    /// What that many take.
    pub ingredients: Vec<Ingredient>,
}

impl Location {
    /// What taking the thing from here uses up of the material storage.
    pub fn needs(&self) -> Vec<(&str, u32)> {
        match self {
            Location::Craft { takes, .. } => takes
                .iter()
                .map(|(record, count)| (record.as_str(), *count))
                .collect(),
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
            Location::Craft {
                ingredients,
                cost,
                steps,
                ..
            } => {
                let list = |ingredients: &[Ingredient]| {
                    let parts: Vec<String> = ingredients
                        .iter()
                        .map(|i| format!("{} {}", i.count, i.name))
                        .collect();
                    parts.join(", ")
                };
                for step in steps {
                    write!(
                        f,
                        "craft {} {} from {}, then ",
                        step.count,
                        step.name,
                        list(&step.ingredients)
                    )?;
                }
                write!(f, "craft from {}, {cost} iron", list(ingredients))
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

/// How one piece of a recipe comes about: what it takes out of the storage
/// and what is made on the way.
struct Plan {
    takes: Vec<(String, u32)>,
    steps: Vec<CraftStep>,
    cost: u32,
    /// True when ingredients with a recipe are made and not taken.
    make: bool,
}

/// No chain of crafts is longer than this.
const LONGEST_CHAIN: usize = 5;

impl Plan {
    /// The plan for one piece of `recipe` with all of `stock` at hand;
    /// `None` when an ingredient is neither there nor can be made. With
    /// `make` every ingredient that has a recipe is made, even when some
    /// of it lies there.
    fn of(
        recipe: &Recipe,
        book: &BTreeMap<&str, &Recipe>,
        stock: &BTreeMap<String, u32>,
        make: bool,
    ) -> Option<Self> {
        let mut plan = Plan {
            takes: Vec::new(),
            steps: Vec::new(),
            cost: recipe.cost,
            make,
        };
        let mut left = stock.clone();
        let mut chain = vec![recipe.result.as_str()];
        plan.use_up(recipe, 1, book, &mut left, &mut chain)
            .then_some(plan)
    }

    /// Takes the ingredients of `pieces` pieces from `left`, and makes what
    /// is not there.
    fn use_up<'a>(
        &mut self,
        recipe: &'a Recipe,
        pieces: u32,
        book: &BTreeMap<&'a str, &'a Recipe>,
        left: &mut BTreeMap<String, u32>,
        chain: &mut Vec<&'a str>,
    ) -> bool {
        for ingredient in &recipe.ingredients {
            let wanted = ingredient.count.saturating_mul(pieces);
            let stored = left
                .get_mut(&ingredient.record)
                .filter(|_| !(self.make && book.contains_key(ingredient.record.as_str())));
            let taken = stored.as_ref().map_or(0, |stored| wanted.min(**stored));
            if let Some(stored) = stored {
                *stored = stored.saturating_sub(taken);
            }
            if taken > 0 {
                match self
                    .takes
                    .iter_mut()
                    .find(|(record, _)| *record == ingredient.record)
                {
                    Some((_, count)) => *count = count.saturating_add(taken),
                    None => self.takes.push((ingredient.record.clone(), taken)),
                }
            }
            let short = wanted.saturating_sub(taken);
            if short == 0 {
                continue;
            }
            let Some(part) = book.get(ingredient.record.as_str()) else {
                return false;
            };
            if chain.contains(&ingredient.record.as_str()) || chain.len() >= LONGEST_CHAIN {
                return false;
            }
            chain.push(ingredient.record.as_str());
            let made = self.use_up(part, short, book, left, chain);
            chain.pop();
            if !made {
                return false;
            }
            self.cost = self.cost.saturating_add(part.cost.saturating_mul(short));
            self.steps.push(CraftStep {
                name: ingredient.name.clone(),
                count: short,
                ingredients: part
                    .ingredients
                    .iter()
                    .map(|i| Ingredient {
                        count: i.count.saturating_mul(short),
                        ..i.clone()
                    })
                    .collect(),
            });
        }
        true
    }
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
            let count = self.stock.entry(record.clone()).or_default();
            *count = count.saturating_add(*stored);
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

    /// Adds what the smith can make with the materials of the storage, from
    /// the learned recipes and from those every smith knows from the start;
    /// call after [`Self::add_materials`]. An ingredient the storage lacks
    /// is made first when a recipe for it is known.
    pub fn add_recipes(&mut self, data: &GameData, recipes: &Recipes) -> Result<()> {
        let mut blueprints: Vec<String> = Vec::new();
        for blueprint in recipes.learned.iter().cloned().chain(data.start_recipes()?) {
            let blueprint = crate::arz::normalize(&blueprint);
            if !blueprints.contains(&blueprint) {
                blueprints.push(blueprint);
            }
        }
        let mut known: Vec<Recipe> = Vec::new();
        for blueprint in &blueprints {
            if let Some(recipe) = data.recipe(blueprint)? {
                known.push(recipe);
            }
        }
        let mut book: BTreeMap<&str, &Recipe> = BTreeMap::new();
        for recipe in &known {
            book.entry(recipe.result.as_str()).or_insert(recipe);
        }
        for recipe in &known {
            // How often the materials are enough for this recipe alone.
            let times = |plan: &Plan| {
                plan.takes
                    .iter()
                    .map(|(record, count)| {
                        let stock = self.stock.get(record).copied().unwrap_or(0);
                        stock.checked_div(*count).unwrap_or(stock)
                    })
                    .min()
                    .unwrap_or(0)
            };
            // An ingredient that lies there is taken, or it is made all the
            // same: the few that lie there would end the crafting after one
            // piece. The way that gives more pieces is the one proposed.
            let plans = [false, true].map(|make| Plan::of(recipe, &book, &self.stock, make));
            let Some(plan) = plans.into_iter().flatten().reduce(|stored, made| {
                if times(&made) > times(&stored) {
                    made
                } else {
                    stored
                }
            }) else {
                continue;
            };
            let times = times(&plan);
            if times == 0 {
                continue;
            }
            let location = Location::Craft {
                ingredients: recipe.ingredients.clone(),
                cost: plan.cost,
                steps: plan.steps,
                takes: plan.takes.clone(),
            };
            let saved = crate::save::SavedItem {
                base: recipe.result.clone(),
                component_parts: u32::MAX,
                ..Default::default()
            };
            if let Some(component) = data.loose_component(&saved)? {
                self.components.push(LooseComponent {
                    component,
                    location,
                    count: times,
                    needs: plan.takes,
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
            None if !data.db.contains(&saved.base) => self.unknown = self.unknown.saturating_add(1),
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
            let Some(item) = self.items.get(*index).map(|placed| &placed.item) else {
                continue;
            };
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
