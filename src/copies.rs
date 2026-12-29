//! The copies of blue items a player owns more than once, with where each
//! lies and how it ranks among the others. Nothing is changed: the player
//! drops what is too much in the game.

use std::collections::BTreeMap;

use crate::character::Character;
use crate::game::GameData;
use crate::item::Rarity;
use crate::paths::GamePaths;
use crate::roll::Roll;
use crate::save::SavedItem;
use crate::stash::SharedStash;
use crate::{Error, Result};

/// Whether the list ranks by the computed rolls. They were compared with
/// the tooltips of the game on three items, all values the same.
pub const ROLLS_CHECKED: bool = true;

/// One copy of an item.
#[derive(Debug, Clone, PartialEq)]
pub struct Copy {
    /// Where it lies, in words.
    pub place: String,
    pub worn: bool,
    pub shared: bool,
    /// The component and the augment in it, by name.
    pub holds: Vec<String>,
    /// What it rolled; `None` when that cannot be computed for it.
    pub roll: Option<Roll>,
    /// The number in the list of a copy that is at least as good in every
    /// stat.
    pub beaten_by: Option<usize>,
}

/// An item with all its copies, the best first.
#[derive(Debug, Clone, PartialEq)]
pub struct Copies {
    pub name: String,
    pub copies: Vec<Copy>,
}

impl Copy {
    fn quality(&self) -> Option<f64> {
        self.roll.as_ref().and_then(Roll::quality)
    }

    /// True when `self` is at least as good as `other` in every stat.
    fn covers(&self, other: &Copy) -> bool {
        let (Some(own), Some(theirs)) = (&self.roll, &other.roll) else {
            return false;
        };
        own.quality().is_some()
            && theirs.quality().is_some()
            && own.stats.len() == theirs.stats.len()
            && own
                .stats
                .iter()
                .zip(&theirs.stats)
                .all(|(a, b)| a.field == b.field && a.value >= b.value)
    }
}

/// The blue items of `characters` and the shared stash that are there more
/// than once, by name. With `by_rolls` the copies of each are in the order
/// of their rolls, else worn ones first, then those that hold something,
/// then those of the shared stash.
pub fn find(
    data: &GameData,
    characters: &[Character],
    stash: Option<&SharedStash>,
    by_rolls: bool,
) -> Result<Vec<Copies>> {
    let mut found: Vec<(&SavedItem, String, bool, bool)> = Vec::new();
    for hero in characters {
        let name = &hero.name;
        for item in &hero.gear {
            found.push((item, format!("worn by {name}"), true, false));
        }
        for set in &hero.weapon_sets {
            for item in [&set.main_hand, &set.off_hand] {
                found.push((item, format!("worn by {name}"), true, false));
            }
        }
        for (n, bag) in hero.bags.iter().enumerate() {
            for placed in bag {
                found.push((&placed.item, format!("{name}, bag {}", n + 1), false, false));
            }
        }
        for (n, tab) in hero.stash.iter().enumerate() {
            for placed in tab {
                let place = format!("{name}, own stash tab {}", n + 1);
                found.push((&placed.item, place, false, false));
            }
        }
    }
    for (n, tab) in stash.iter().flat_map(|stash| stash.tabs.iter().enumerate()) {
        for placed in tab {
            let place = format!("shared stash, tab {}", n + 1);
            found.push((&placed.item, place, false, true));
        }
    }

    let mut groups: BTreeMap<(String, String, String), Copies> = BTreeMap::new();
    for (saved, place, worn, shared) in found {
        let Some(item) = data.resolve(saved)? else {
            continue;
        };
        if item.rarity != Rarity::Epic {
            continue;
        }
        let key = [&saved.base, &saved.prefix, &saved.suffix].map(|record| crate::arz::normalize(record));
        let [base, prefix, suffix] = key;
        let copy = Copy {
            place,
            worn,
            shared,
            holds: [item.component.clone(), item.augment.clone()]
                .into_iter()
                .flatten()
                .collect(),
            roll: rolled(data, saved)?,
            beaten_by: None,
        };
        groups
            .entry((base, prefix, suffix))
            .or_insert_with(|| Copies {
                name: item.name.clone(),
                copies: Vec::new(),
            })
            .copies
            .push(copy);
    }

    let mut list: Vec<Copies> = groups
        .into_values()
        .filter(|group| group.copies.len() > 1)
        .collect();
    for group in &mut list {
        if by_rolls {
            // The best roll first; a copy without a roll comes last.
            group.copies.sort_by(|a, b| {
                b.quality()
                    .unwrap_or(-1.0)
                    .total_cmp(&a.quality().unwrap_or(-1.0))
            });
            for n in 0..group.copies.len() {
                let copy = &group.copies[n];
                // An equal copy counts as better only when it stands before.
                group.copies[n].beaten_by = group
                    .copies
                    .iter()
                    .enumerate()
                    .position(|(m, other)| m != n && other.covers(copy) && (m < n || !copy.covers(other)))
                    .map(|m| m + 1);
            }
        } else {
            group
                .copies
                .sort_by_key(|copy| (!copy.worn, copy.holds.is_empty(), !copy.shared));
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(list)
}

/// What an item rolled. `None` for an item with a prefix, a suffix or a
/// bonus of the smith: the draws of those are not known here.
fn rolled(data: &GameData, saved: &SavedItem) -> Result<Option<Roll>> {
    if !(saved.prefix.is_empty() && saved.suffix.is_empty() && saved.modifier.is_empty()) {
        return Ok(None);
    }
    let Some(base) = data.db.record(&saved.base)? else {
        return Ok(None);
    };
    let pets = match base.text("petBonusName") {
        Some(name) => data.db.record(name)?,
        None => None,
    };
    Ok(Some(Roll::of(&base, pets.as_ref(), saved.seed)))
}

/// A field of the game database in words: `defensiveFire` is "defensive fire".
fn words(field: &str) -> String {
    let mut out = String::new();
    for c in field.chars() {
        if c.is_uppercase() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// The list as text: each item with its copies, the best first.
pub fn report(list: &[Copies], by_rolls: bool) -> String {
    let mut out = format!(
        "Duplicates of blue items: {} with more than one copy\n",
        list.len()
    );
    out += match by_rolls {
        true => "Best roll first; the number is how good the copy rolled, 100 % is the best there is.\n",
        false => {
            "The rolls are not compared: worn copies come first, then those that hold a component or \
             an augment, then those of the shared stash.\n"
        }
    };
    for group in list {
        out += &format!("\n{}: {} copies\n", group.name, group.copies.len());
        for (n, copy) in group.copies.iter().enumerate() {
            let mut row = format!(" {:2}. ", n + 1);
            if by_rolls {
                row += &match copy.quality() {
                    Some(quality) => format!("{:3.0} %  ", quality * 100.0),
                    None => "  ? %  ".to_string(),
                };
            }
            row += &copy.place;
            if !copy.holds.is_empty() {
                row += &format!("; holds {}", copy.holds.join(" and "));
            }
            if let Some(better) = copy.beaten_by {
                row += &format!("; no better in any stat than copy {better}");
            }
            out += &row;
            out.push('\n');
        }
        if by_rolls {
            out += &differences(group);
        }
    }
    out
}

/// The stats in which the copies of an item differ, with the value of
/// each copy in the order of the list.
fn differences(group: &Copies) -> String {
    let rolls: Vec<&Roll> = group
        .copies
        .iter()
        .filter_map(|copy| copy.roll.as_ref())
        .collect();
    let Some(first) = rolls.first() else {
        return String::new();
    };
    let mut out = String::new();
    for stat in &first.stats {
        let values: Vec<Option<f64>> = group
            .copies
            .iter()
            .map(|copy| copy.roll.as_ref().and_then(|roll| roll.value(&stat.field)))
            .collect();
        if values.iter().flatten().any(|value| *value != stat.value) {
            let values: Vec<String> = values
                .iter()
                .map(|value| value.map_or("?".to_string(), |v| format!("{}", (v * 10.0).round() / 10.0)))
                .collect();
            out += &format!("     {}: {}\n", words(&stat.field), values.join(" / "));
        }
    }
    out
}

/// The list of everything the savegames hold, as text. Characters of
/// hardcore have a shared stash and a list of their own.
pub fn run(paths: &GamePaths) -> Result<String> {
    let data = GameData::open(paths)?;
    let mut characters = Vec::new();
    for file in paths.character_files() {
        characters.push(Character::open(&file)?);
    }
    let mut out = String::new();
    for hardcore in [false, true] {
        let heroes: Vec<Character> = characters
            .iter()
            .filter(|c| c.hardcore == hardcore)
            .cloned()
            .collect();
        let file = paths.save_dir.join(SharedStash::file_name(hardcore));
        let stash = match file.is_file() {
            true => Some(SharedStash::open(&file)?),
            false => None,
        };
        if heroes.is_empty() && stash.is_none() {
            continue;
        }
        if hardcore {
            out += "\nHardcore\n\n";
        }
        out += &report(
            &find(&data, &heroes, stash.as_ref(), ROLLS_CHECKED)?,
            ROLLS_CHECKED,
        );
    }
    if out.is_empty() {
        return Err(Error::Input("no savegame to look for duplicates in".to_string()));
    }
    Ok(out)
}
