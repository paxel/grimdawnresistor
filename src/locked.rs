//! The places of the game that ask for an item: a door, a lever, or a
//! spot the player walks into. The database names these things and the
//! script each one runs when it is used or entered; the scripts of the
//! game name the item that script asks the player for. The savegames
//! tell where such an item lies.

use std::collections::{BTreeMap, HashMap};

use crate::arc::read_archive;
use crate::character::Character;
use crate::game::GameData;
use crate::itemdb::places;
use crate::paths::GamePaths;
use crate::quests::plain;
use crate::stash::SharedStash;
use crate::world::{Spot, World};
use crate::{Error, Result};

/// The fields of a record that name a function of the scripts.
const HOOKS: [&str; 5] = [
    "onInteract",
    "onAddToWorld",
    "onInitialUpdate",
    "onEnter",
    "onInside",
];
/// The areas of the riftgate map: the letter of the page follows.
const AREAS: &str = "records/ui/riftgatemap/locations/riftgatemap1";
/// The records the makers of the game left over from trying things out.
const SANDBOX: &str = "records/sandbox/";
/// An item a door asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Want {
    pub name: String,
    /// True when the door takes the item away.
    pub taken: bool,
    /// Where the savegames hold it, in words.
    pub held: Vec<String>,
}

/// A door that asks for an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Which part of the game the script of the door came with: 0 is the
    /// base game, 1 the first expansion.
    pub pack: u32,
    /// The part of the story the door stands in, counted from 1: the
    /// page of the riftgate map with its area. `None` for a door whose
    /// piece of the world was not found or has no area on that map.
    pub act: Option<u32>,
    /// Where the door stands, in words; empty when its piece of the
    /// world was not found.
    pub place: String,
    /// The records of the database that are this door, one for each
    /// look of it.
    pub records: Vec<String>,
    /// The name of the door.
    pub name: String,
    /// What the game writes on the door while it is locked.
    pub sign: String,
    pub wants: Vec<Want>,
    /// What the game tells the player when the door is used.
    pub notes: Vec<String>,
}

/// A function of the scripts of the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// 0 for the base game, else the number of the expansion.
    pub pack: u32,
    pub body: String,
}

/// The part of the game a script belongs to, from its path in the
/// archive: the scripts of an expansion lie in a folder that ends with
/// `gdx` and its number.
fn pack(path: &str) -> u32 {
    path.to_lowercase()
        .split("gdx")
        .nth(1)
        .and_then(|rest| rest.chars().next()?.to_digit(10))
        .unwrap_or(0)
}

/// The functions of a script by their names in lower case, each with its
/// text: a function starts at a line that begins with `function`.
pub fn functions(path: &str, script: &str, into: &mut HashMap<String, Function>) {
    let pack = pack(path);
    let mut name: Option<String> = None;
    let mut body = String::new();
    for line in script.lines() {
        if let Some(rest) = line.strip_prefix("function ") {
            if let Some(name) = name.take() {
                into.insert(
                    name,
                    Function {
                        pack,
                        body: std::mem::take(&mut body),
                    },
                );
            }
            body.clear();
            name = rest.split('(').next().map(|name| name.trim().to_lowercase());
        }
        body.push_str(line);
        body.push('\n');
    }
    if let Some(name) = name {
        into.insert(name, Function { pack, body });
    }
}

/// The texts in quotes that follow each `call(` in the text of a function.
fn arguments<'a>(body: &'a str, call: &str) -> Vec<&'a str> {
    body.split(call)
        .skip(1)
        .filter_map(|rest| rest.strip_prefix('"')?.split('"').next())
        .collect()
}

/// The functions of all scripts of the game; a later archive wins.
fn game_functions(paths: &GamePaths) -> Result<HashMap<String, Function>> {
    let archives = paths.script_archives();
    if archives.is_empty() {
        return Err(Error::Input(format!(
            "no script archive in {}",
            paths.game_dir.display()
        )));
    }
    let mut all = HashMap::new();
    for archive in archives {
        let data = std::fs::read(&archive).map_err(|e| Error::io(&archive, e))?;
        for (path, script) in read_archive(&data, &archive.display().to_string())? {
            functions(&path, &String::from_utf8_lossy(&script), &mut all);
        }
    }
    Ok(all)
}

/// A text of the game without its marks; empty when the game has no
/// text for the tag.
fn shown(game: &GameData, tag: Option<&str>) -> String {
    let Some(tag) = tag else {
        return String::new();
    };
    let text = game.text(tag);
    if text == tag {
        return String::new();
    }
    plain(text.trim_start_matches('~'))
}

/// The doors that ask for an item, without their places: the base game
/// first, then the expansions, by name. `held` tells where the savegames hold an item,
/// by its record.
pub fn doors(
    game: &GameData,
    scripts: &HashMap<String, Function>,
    held: &BTreeMap<String, Vec<String>>,
) -> Result<Vec<Place>> {
    let mut found: Vec<Place> = Vec::new();
    let names: Vec<String> = game.db.record_names().map(str::to_string).collect();
    for name in names {
        if name.starts_with(SANDBOX) {
            continue;
        }
        let Some(record) = game.db.record(&name)? else {
            continue;
        };
        // What the scripts of the door ask for; an item that is taken is
        // also asked for, and is named once.
        let mut items: Vec<(String, bool)> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let mut pack = None;
        for hook in HOOKS {
            let Some(function) = record.text(hook) else {
                continue;
            };
            let Some(Function { pack: from, body }) = scripts.get(&function.to_lowercase()) else {
                continue;
            };
            for (call, taken) in [("TakeItem(", true), ("HasItem(", false)] {
                for item in arguments(body, call) {
                    let item = crate::arz::normalize(item);
                    if !items.iter().any(|(have, _)| *have == item) {
                        items.push((item, taken));
                        pack = pack.or(Some(*from));
                    }
                }
            }
            if !items.is_empty() {
                for tag in arguments(body, "UI.Notify(") {
                    let note = shown(game, Some(tag));
                    if !note.is_empty() && !notes.contains(&note) {
                        notes.push(note);
                    }
                }
            }
        }
        if items.is_empty() {
            continue;
        }
        let sign = shown(game, record.text("lockedTag").or(record.text("lockedTextTag")));
        let mut title = shown(game, record.text("description"));
        if title.is_empty() {
            // Without a name in the texts: what the makers of the game
            // wrote about the record, or the name of its file.
            title = match record.text("FileDescription") {
                Some(note) => note.to_string(),
                None => {
                    let file = name.rsplit('/').next().unwrap_or_default();
                    format!("Spot without a name ({})", file.trim_end_matches(".dbr"))
                }
            };
        }
        let mut wants = Vec::new();
        for (item, taken) in items {
            let label = match game.db.record(&item)? {
                // Gear has its name in another field.
                Some(fields) => Some(shown(game, fields.text("description")))
                    .filter(|label| !label.is_empty())
                    .unwrap_or_else(|| shown(game, fields.text("itemNameTag"))),
                None => String::new(),
            };
            wants.push(Want {
                name: if label.is_empty() { item.clone() } else { label },
                taken,
                held: held.get(&item).cloned().unwrap_or_default(),
            });
        }
        // The same door stands in the database once for each look of it.
        match found
            .iter_mut()
            .find(|have| have.name == title && have.wants == wants)
        {
            Some(have) => have.records.push(name),
            None => found.push(Place {
                pack: pack.unwrap_or(0),
                act: None,
                place: String::new(),
                records: vec![name],
                name: title,
                sign,
                wants,
                notes,
            }),
        }
    }
    found.sort_by(|a, b| (a.pack, &a.name).cmp(&(b.pack, &b.name)));
    Ok(found)
}

/// Puts the doors where the world has them, and into the order of the
/// story: by the page of the riftgate map, then by the area, then by
/// name; the doors without an area come last. `pieces` tells the file
/// and the place of the piece of the world that holds a record.
pub fn locate(doors: &mut [Place], game: &GameData, pieces: &HashMap<String, (String, Spot)>) -> Result<()> {
    // The pages of the riftgate map follow the story: the letter of a
    // page stands in the names of its areas.
    let mut pages: Vec<char> = game
        .db
        .record_names()
        .filter_map(|name| name.strip_prefix(AREAS)?.chars().next())
        .collect();
    pages.sort_unstable();
    pages.dedup();
    for door in doors.iter_mut() {
        let Some((file, spot)) = door.records.iter().find_map(|record| pieces.get(record)) else {
            continue;
        };
        let depth = if spot.surface {
            "above the ground"
        } else {
            "below the ground"
        };
        let area = match game.db.record(&spot.zone)? {
            Some(fields) if !spot.zone.is_empty() => shown(game, fields.text("TeleportNameTag")),
            _ => String::new(),
        };
        if area.is_empty() {
            let piece = file.rsplit(['/', '\\']).next().unwrap_or_default();
            let piece = piece.strip_suffix(".lvl").unwrap_or(piece);
            door.place = format!("{depth}, in the piece {piece} of the world, which has no riftgate area");
            continue;
        }
        door.place = format!("{depth}, in the area of the {area}");
        door.act = spot
            .zone
            .strip_prefix(AREAS)
            .and_then(|rest| rest.chars().next())
            .and_then(|page| pages.iter().position(|have| *have == page))
            .map(|at| (at as u32).saturating_add(1));
    }
    doors.sort_by(|a, b| {
        let key = |door: &Place| {
            (
                door.act.is_none(),
                door.act.unwrap_or(door.pack),
                door.act.map(|_| door.place.clone()),
                door.name.clone(),
            )
        };
        key(a).cmp(&key(b))
    });
    Ok(())
}

/// The doors of the game that ask for an item, in the order of the
/// story, with where the items lie in the savegames of all characters
/// and in the shared stashes. Finding the doors in the world reads the
/// whole map of the game, which takes seconds.
pub fn listing(paths: &GamePaths) -> Result<Vec<Place>> {
    let game = GameData::open(paths)?;
    let mut characters = Vec::new();
    for file in paths.character_files() {
        characters.push(Character::open(&file)?);
    }
    let mut stashes = Vec::new();
    for hardcore in [false, true] {
        let file = paths.save_dir.join(SharedStash::file_name(hardcore));
        if file.is_file() {
            stashes.push(SharedStash::open(&file)?);
        }
    }
    let mut doors = doors(&game, &game_functions(paths)?, &places(&characters, &stashes))?;
    // Without the map of the world the doors have no places.
    if let Ok(world) = World::open(paths) {
        let records: Vec<String> = doors.iter().flat_map(|door| door.records.clone()).collect();
        locate(&mut doors, &game, &world.pieces_with(paths, &records)?)?;
    }
    Ok(doors)
}

/// The list as text: the doors by the part of the story.
pub fn report(doors: &[Place]) -> String {
    let mut out = "Locked places: what asks for an item\n".to_string();
    let mut part = None;
    for (n, door) in doors.iter().enumerate() {
        if n == 0 || part != door.act {
            part = door.act;
            out += &match part {
                Some(act) => format!("\nAct {act}\n"),
                None => "\nNo area of the riftgate map\n".to_string(),
            };
        }
        out += &format!("  {}\n", door.name);
        if !door.place.is_empty() {
            out += &format!("     where: {}\n", door.place);
        }
        if !door.sign.is_empty() {
            out += &format!("     on the door: {}\n", door.sign);
        }
        for want in &door.wants {
            let verb = if want.taken { "takes" } else { "needs" };
            let held = match want.held.is_empty() {
                true => "not owned".to_string(),
                false => format!("owned: {}", want.held.join("; ")),
            };
            out += &format!("     {verb} {} - {held}\n", want.name);
        }
        for note in &door.notes {
            out += &format!("     the game says: {note}\n");
        }
    }
    if doors.is_empty() {
        out += "\nThe game data names nothing that asks for an item.\n";
    } else {
        out += "\nListed is what asks for an item when it is used or walked into. What a conversation\n\
                or a quest asks for, and a door that opens by a quest alone, is not listed.\n";
    }
    out
}

/// The list of the locked places, as text.
pub fn run(paths: &GamePaths) -> Result<String> {
    Ok(report(&listing(paths)?))
}
