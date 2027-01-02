//! A character savegame (`player.gdc`): what the character wears and carries.

use std::path::Path;

use crate::save::{SaveReader, SavedItem};
use crate::{Error, Result};

const MAGIC: u32 = 0x5843_4447; // "GDCX"
const SKILL_BLOCK: u32 = 8;
const SHRINE_BLOCK: u32 = 17;

/// The id the game gives an object of its world, such as a shrine.
pub type ObjectId = [u8; 16];

/// Number of armour and jewellery slots; the weapon slots are stored apart.
pub const GEAR_SLOTS: usize = 12;

/// An item with its position in a bag or stash tab.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedItem {
    pub item: SavedItem,
    pub x: u32,
    pub y: u32,
}

/// The two hands of one weapon set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WeaponSet {
    pub main_hand: SavedItem,
    pub off_hand: SavedItem,
}

/// What a character savegame says about the character and its items.
#[derive(Debug, Clone, Default)]
pub struct Character {
    pub name: String,
    /// Text tag of the class name.
    pub class_tag: String,
    pub level: u32,
    pub hardcore: bool,
    pub physique: f32,
    pub cunning: f32,
    pub spirit: f32,
    /// Attribute points that are not spent yet.
    pub attribute_points: u32,
    /// Skill points that are not spent yet.
    pub skill_points: u32,
    /// Devotion points that are not spent yet.
    pub devotion_points: u32,
    /// Head, necklace, chest, legs, feet, hands, ring, ring, waist, shoulders, medal, relic.
    pub gear: Vec<SavedItem>,
    /// Both weapon sets; `active_weapon_set` says which one is in hand.
    pub weapon_sets: [WeaponSet; 2],
    pub active_weapon_set: usize,
    /// The inventory bags, the main bag first.
    pub bags: Vec<Vec<PlacedItem>>,
    /// The tabs of the personal stash.
    pub stash: Vec<Vec<PlacedItem>>,
    /// Masteries, skills and devotion stars with points in them. `None` when
    /// the savegame stores them in a layout this tool does not know.
    pub skills: Option<Vec<Skill>>,
    /// The shrines the character has restored on normal, elite and ultimate.
    /// `None` when the savegame stores them in a layout this tool does not know.
    pub shrines: Option<[Vec<ObjectId>; 3]>,
}

/// A skill, mastery or devotion star the character has points in.
#[derive(Debug, Clone, PartialEq)]
pub struct Skill {
    /// The database record of the skill.
    pub record: String,
    pub level: u32,
    /// The record of the celestial power bound to the skill; empty for none.
    pub power: String,
}

impl Character {
    /// Reads a `player.gdc` file.
    pub fn open(path: &Path) -> Result<Self> {
        let data = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        Self::parse(&data, &path.display().to_string())
    }

    /// Reads the content of a `player.gdc` file.
    pub fn parse(data: &[u8], file: &str) -> Result<Self> {
        let mut reader = SaveReader::new(data, file)?;
        if reader.u32()? != MAGIC {
            return Err(Error::format(file, "not a character savegame"));
        }
        let _header_version = reader.u32()?;
        let mut character = Character {
            name: reader.wide_string()?,
            ..Character::default()
        };
        let _male = reader.bool()?;
        character.class_tag = reader.string()?;
        character.level = reader.u32()?;
        character.hardcore = reader.bool()?;
        let _expansion = reader.u8()?;
        reader.checksum()?;
        let _data_version = reader.u32()?;
        reader.bytes(16)?;

        // Blocks come in a fixed order: attributes, inventory and stash first,
        // the skills a few blocks later.
        let mut seen = [false; 3];
        while !reader.at_end() {
            let (id, end) = reader.block_start()?;
            match id {
                2 => {
                    read_attributes(&mut reader, &mut character)?;
                    seen[0] = true;
                }
                3 => {
                    read_inventory(&mut reader, &mut character)?;
                    seen[1] = true;
                }
                4 => {
                    read_stash(&mut reader, &mut character)?;
                    seen[2] = true;
                }
                SHRINE_BLOCK => {
                    character.shrines = read_shrines(&mut reader).ok();
                }
                SKILL_BLOCK => {
                    let version = reader.u32()?;
                    character.skills = reader
                        .either_layout(version, |r, extended| read_skills(r, extended, end))
                        .ok();
                    break;
                }
                _ => {}
            }
            if id != 3 && id != 4 {
                // Everything else is skipped; a block with blocks inside cannot
                // be skipped, and then the skills stay unknown.
                if reader.skip_to(end).is_err() || reader.block_end(end).is_err() {
                    break;
                }
                continue;
            }
            reader.block_end(end)?;
        }
        if seen.contains(&false) {
            return Err(Error::format(file, "attributes, inventory or stash are missing"));
        }
        Ok(character)
    }

    /// The weapon set in hand.
    pub fn weapons(&self) -> &WeaponSet {
        let [first, second] = &self.weapon_sets;
        match self.active_weapon_set {
            0 => first,
            _ => second,
        }
    }
}

/// A list of ids with its length in front.
fn read_ids(reader: &mut SaveReader) -> Result<Vec<ObjectId>> {
    let mut ids = Vec::new();
    for _ in 0..reader.u32()? {
        ids.extend(reader.bytes(16)?.first_chunk::<16>().copied());
    }
    Ok(ids)
}

/// Two lists of shrines for each difficulty: the restored ones, then the
/// ones the character has come across.
fn read_shrines(reader: &mut SaveReader) -> Result<[Vec<ObjectId>; 3]> {
    let _version = reader.u32()?;
    let mut restored: [Vec<ObjectId>; 3] = Default::default();
    for list in &mut restored {
        *list = read_ids(reader)?;
        read_ids(reader)?;
    }
    Ok(restored)
}

fn read_attributes(reader: &mut SaveReader, character: &mut Character) -> Result<()> {
    let _version = reader.u32()?;
    let _level = reader.u32()?;
    let _experience = reader.u32()?;
    character.attribute_points = reader.u32()?;
    character.skill_points = reader.u32()?;
    character.devotion_points = reader.u32()?;
    let _total_devotion = reader.u32()?;
    character.physique = reader.f32()?;
    character.cunning = reader.f32()?;
    character.spirit = reader.f32()?;
    Ok(())
}

/// The skill list of the skill block. `extended` is the layout of newer game
/// versions with one more field per skill.
fn read_skills(reader: &mut SaveReader, extended: bool, end: usize) -> Result<Vec<Skill>> {
    let count = reader.u32()?;
    let mut skills = Vec::new();
    for _ in 0..count {
        let record = reader.string()?;
        if !record.to_ascii_lowercase().starts_with("records/") {
            return Err(Error::format("skills", "a skill without a record name"));
        }
        let level = reader.u32()?;
        let enabled = reader.bool()?;
        if extended {
            let _ = reader.u8()?;
        }
        let _devotion_level = reader.u32()?;
        let _devotion_experience = reader.u32()?;
        let _sublevel = reader.u32()?;
        let _active = reader.bool()?;
        let _transition = reader.bool()?;
        let power = reader.string()?;
        let _controller = reader.string()?;
        // The game keeps a devotion power switched off at times, also one
        // that is bound to a skill; its star is held all the same.
        let star = record
            .to_ascii_lowercase()
            .starts_with("records/skills/devotion/");
        if (enabled || star) && level > 0 {
            skills.push(Skill { record, level, power });
        }
    }
    // Three counters follow the list; anything before the end of the block is fine.
    reader.skip_to(end)?;
    Ok(skills)
}

fn read_inventory(reader: &mut SaveReader, character: &mut Character) -> Result<()> {
    let version = reader.u32()?;
    if !reader.bool()? {
        character.gear = vec![SavedItem::default(); GEAR_SLOTS];
        return Ok(());
    }
    let inventory = reader.either_layout(version, read_inventory_items)?;
    character.bags = inventory.bags;
    character.gear = inventory.gear;
    character.weapon_sets = inventory.weapon_sets;
    character.active_weapon_set = inventory.active_weapon_set;
    Ok(())
}

struct Inventory {
    bags: Vec<Vec<PlacedItem>>,
    gear: Vec<SavedItem>,
    weapon_sets: [WeaponSet; 2],
    active_weapon_set: usize,
}

fn read_inventory_items(reader: &mut SaveReader, extended: bool) -> Result<Inventory> {
    let bag_count = reader.u32()?;
    let _focused = reader.u32()?;
    let _selected = reader.u32()?;
    let mut bags = Vec::new();
    for _ in 0..bag_count {
        let (_, end) = reader.block_start()?;
        let _unused = reader.bool()?;
        let count = reader.u32()?;
        let mut bag = Vec::new();
        for _ in 0..count {
            let item = reader.item(extended)?;
            let x = reader.u32()?;
            let y = reader.u32()?;
            bag.push(PlacedItem { item, x, y });
        }
        reader.block_end(end)?;
        bags.push(bag);
    }
    let alternate_active = reader.bool()?;
    let mut gear = Vec::with_capacity(GEAR_SLOTS);
    for _ in 0..GEAR_SLOTS {
        let item = reader.item(extended)?;
        let _attached = reader.bool()?;
        gear.push(item);
    }
    let mut weapon_sets = [WeaponSet::default(), WeaponSet::default()];
    for set in weapon_sets.iter_mut() {
        let _unused = reader.bool()?;
        set.main_hand = reader.item(extended)?;
        let _attached = reader.bool()?;
        set.off_hand = reader.item(extended)?;
        let _attached = reader.bool()?;
    }
    Ok(Inventory {
        bags,
        gear,
        weapon_sets,
        active_weapon_set: usize::from(alternate_active),
    })
}

fn read_stash(reader: &mut SaveReader, character: &mut Character) -> Result<()> {
    let version = reader.u32()?;
    character.stash = reader.either_layout(version, read_stash_tabs)?;
    Ok(())
}

/// The tabs of a stash, personal or shared: a count, then one block per tab.
pub(crate) fn read_stash_tabs(reader: &mut SaveReader, extended: bool) -> Result<Vec<Vec<PlacedItem>>> {
    let tab_count = reader.u32()?;
    let mut tabs = Vec::new();
    for _ in 0..tab_count {
        let (_, end) = reader.block_start()?;
        let _width = reader.u32()?;
        let _height = reader.u32()?;
        let count = reader.u32()?;
        let mut tab = Vec::new();
        for _ in 0..count {
            let item = reader.item(extended)?;
            let x = reader.f32()? as u32;
            let y = reader.f32()? as u32;
            tab.push(PlacedItem { item, x, y });
        }
        reader.zero_tail(end)?;
        reader.block_end(end)?;
        tabs.push(tab);
    }
    Ok(tabs)
}
