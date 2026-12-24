//! Everything the optimizer may choose from, and where each item lies.

use std::fmt;

use crate::character::{Character, PlacedItem};
use crate::game::GameData;
use crate::item::{Item, Slot};
use crate::stash::SharedStash;
use crate::{Error, Result};

/// Where an item was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// Worn by the chosen character.
    Equipped(Slot),
    /// In the weapon set the chosen character does not hold right now.
    WeaponSwap,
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
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Location::Equipped(slot) => write!(f, "equipped ({slot})"),
            Location::WeaponSwap => write!(f, "second weapon set"),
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
}

impl Pool {
    /// Collects the pool for `chosen`: what that character wears, carries and
    /// stores, the shared stash, and the bags and personal stashes of the
    /// other characters. What the others wear stays out.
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
        let active = hero.active_weapon_set.min(1);
        for (index, set) in hero.weapon_sets.iter().enumerate() {
            let hands = [(Slot::MainHand, &set.main_hand), (Slot::OffHand, &set.off_hand)];
            for (slot, saved) in hands {
                let location = if index == active {
                    Location::Equipped(slot)
                } else {
                    Location::WeaponSwap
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

    fn add(&mut self, data: &GameData, saved: &crate::save::SavedItem, location: Location) -> Result<()> {
        if saved.is_empty() {
            return Ok(());
        }
        match data.resolve(saved)? {
            Some(item) => self.items.push(PoolItem { item, location }),
            None if !data.db.contains(&saved.base) => self.unknown += 1,
            None => {}
        }
        Ok(())
    }

    /// What the chosen character wears in `slot`.
    pub fn equipped(&self, slot: Slot) -> Option<&PoolItem> {
        self.items.iter().find(|i| i.location == Location::Equipped(slot))
    }
}
