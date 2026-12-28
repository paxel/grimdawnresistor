//! The devotion shrines of the game and which of them a character has
//! restored. The savegame names a shrine by the id of its object in the
//! world; the world map of the level archive says which shrine that is.

use std::collections::HashMap;

use crate::arc::read_start;
use crate::character::{Character, ObjectId};
use crate::game::GameData;
use crate::paths::GamePaths;
use crate::{Error, Result};

/// The names of the three difficulties, in the order of the savegame.
pub const DIFFICULTIES: [&str; 3] = ["Normal", "Elite", "Ultimate"];

const RECORD_START: &str = "records/interactive/devotionshrine";
const WORLD_MAP: &str = "world001.map";
/// The part of a map file that lists the objects of its groups.
const GROUPS: u32 = 17;

/// A shrine of the game and what the character has done with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shrine {
    pub record: String,
    /// The part of the story the shrine belongs to, such as "Act 1".
    pub part: String,
    /// The name of the area the shrine stands in.
    pub area: String,
    /// What the shrine wants on each difficulty; nothing is a fight.
    pub offerings: [Vec<String>; 3],
    /// Restored on normal, elite, ultimate.
    pub restored: [bool; 3],
    /// Open on that difficulty although a later shrine of the acts the
    /// character has come through is restored there: it went past it.
    pub missed: [bool; 3],
}

/// The shrines of the game with what a character has done with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// In the order of the story.
    pub shrines: Vec<Shrine>,
    /// Per difficulty: restored shrines the world map does not place, so
    /// that the list cannot name them.
    pub unplaced: [usize; 3],
}

impl Shrine {
    /// What the shrine wants on the first difficulty it is still open on.
    pub fn wants(&self) -> Option<String> {
        let open = self.restored.iter().position(|done| !done)?;
        Some(if self.offerings[open].is_empty() {
            "fight".to_string()
        } else {
            self.offerings[open].join(", ")
        })
    }
}

/// The shrines of the world map with the ids of their objects. A shrine can
/// stand for several objects: the game places some of them more than once.
pub fn world_shrines(paths: &GamePaths) -> Result<Vec<(ObjectId, String)>> {
    // Every expansion brings the whole world again; the last one has it all.
    let archives = paths.level_archives();
    let Some(archive) = archives.last() else {
        return Err(Error::Input(format!(
            "no level archive in {}",
            paths.game_dir.display()
        )));
    };
    let label = archive.display().to_string();
    let missing = || Error::format(label.clone(), "the world map has no list of shrines");
    // The parts of a map file follow its eight-byte head, each with its kind
    // and its size in front.
    let mut at = 8usize;
    loop {
        let head = read_start(archive, WORLD_MAP, at + 8)?.ok_or_else(missing)?;
        if head.len() < at + 8 || !head.starts_with(b"MAP") {
            return Err(missing());
        }
        let number =
            |from: usize| u32::from_le_bytes([head[from], head[from + 1], head[from + 2], head[from + 3]]);
        let kind = number(at);
        let size = number(at + 4) as usize;
        if kind == GROUPS {
            let all = read_start(archive, WORLD_MAP, at + 8 + size)?.ok_or_else(missing)?;
            let found = find_shrines(&all[(at + 8).min(all.len())..]);
            return if found.is_empty() {
                Err(missing())
            } else {
                Ok(found)
            };
        }
        at = at.checked_add(8 + size).ok_or_else(missing)?;
    }
}

/// Every shrine record named in a list of objects, with the id that stands
/// in front of the name: sixteen bytes, then the length of the name.
pub fn find_shrines(groups: &[u8]) -> Vec<(ObjectId, String)> {
    let needle = RECORD_START.as_bytes();
    let mut found = Vec::new();
    let mut from = 20;
    while from + needle.len() <= groups.len() {
        let Some(hit) = groups[from..]
            .windows(needle.len())
            .position(|w| w.eq_ignore_ascii_case(needle))
        else {
            break;
        };
        let start = from + hit;
        from = start + needle.len();
        let len = u32::from_le_bytes([
            groups[start - 4],
            groups[start - 3],
            groups[start - 2],
            groups[start - 1],
        ]) as usize;
        let Some(name) = groups.get(start..start + len) else {
            continue;
        };
        if len > 200 || !name.ends_with(b".dbr") {
            continue;
        }
        let mut id = [0u8; 16];
        id.copy_from_slice(&groups[start - 20..start - 4]);
        found.push((id, String::from_utf8_lossy(name).to_lowercase()));
    }
    found
}

/// The shrines of the game in the order of the story, with what the
/// character has restored.
pub fn shrines(paths: &GamePaths, game: &GameData, character: &Character) -> Result<Listing> {
    let Some(restored) = &character.shrines else {
        return Err(Error::Input(format!(
            "the savegame of {} stores its shrines in a layout this tool does not know",
            character.name
        )));
    };
    let mut objects: HashMap<String, Vec<ObjectId>> = HashMap::new();
    for (id, record) in world_shrines(paths)? {
        objects.entry(record).or_default().push(id);
    }
    let mut list = Vec::new();
    let mut placed: Vec<ObjectId> = Vec::new();
    for (record, ids) in objects {
        let Some(fields) = game.db.record(&record)? else {
            continue;
        };
        placed.extend(&ids);
        // A shrine of a quest gives no devotion point.
        if fields.number("devotionPoints") <= 0.0 {
            continue;
        }
        let name = game.text(fields.text("journalTag").unwrap_or_default());
        let area = if name.is_empty() || name.starts_with("tag") || name.contains("???") {
            fields
                .text("FileDescription")
                .unwrap_or("unknown area")
                .to_string()
        } else {
            name
        };
        let offerings = ["normal", "epic", "legendary"].map(|difficulty| {
            // An item that fills several of the three places is wanted
            // that many times.
            let mut items: Vec<(String, u32)> = Vec::new();
            for n in 1..=3 {
                for item in fields.texts(&format!("{difficulty}Offering{n}")) {
                    let tag = game.db.record(item).ok().flatten();
                    let tag = tag.as_ref().and_then(|r| r.text("description")).unwrap_or(item);
                    let text = game.text(tag);
                    match items.iter_mut().find(|(name, _)| *name == text) {
                        Some((_, count)) => *count += 1,
                        None => items.push((text, 1)),
                    }
                }
            }
            items
                .into_iter()
                .map(|(name, count)| format!("{count} {name}"))
                .collect()
        });
        let done = [0, 1, 2].map(|d| ids.iter().any(|id| restored[d].contains(id)));
        list.push(Shrine {
            part: part(&record),
            record,
            area,
            offerings,
            restored: done,
            missed: [false; 3],
        });
    }
    list.sort_by(|a, b| order(&a.record).cmp(&order(&b.record)));
    // Only the acts come one after the other, and only as far as the
    // character has restored a shrine in every act on the way: some places
    // of late acts can be entered early.
    for d in 0..3 {
        let mut reached = 'a';
        while reached < 'h' {
            let next = (reached as u8 + 1) as char;
            if !list
                .iter()
                .any(|s| letter(&s.record) == Some(next) && s.restored[d])
            {
                break;
            }
            reached = next;
        }
        let act = |shrine: &Shrine| matches!(letter(&shrine.record), Some(c) if ('a'..=reached).contains(&c));
        let last = list.iter().rposition(|shrine| act(shrine) && shrine.restored[d]);
        for shrine in list.iter_mut().take(last.unwrap_or(0)) {
            shrine.missed[d] = !shrine.restored[d];
        }
    }
    let unplaced = [0, 1, 2].map(|d| restored[d].iter().filter(|id| !placed.contains(id)).count());
    Ok(Listing {
        shrines: list,
        unplaced,
    })
}

/// The list of the character with that name, as text.
pub fn run(paths: &GamePaths, name: &str) -> Result<String> {
    let mut characters = Vec::new();
    for file in paths.character_files() {
        characters.push(Character::open(&file)?);
    }
    let Some(hero) = characters.iter().find(|c| c.name.eq_ignore_ascii_case(name)) else {
        let names: Vec<&str> = characters.iter().map(|c| c.name.as_str()).collect();
        return Err(Error::Input(format!(
            "no character named {name}; found: {}",
            names.join(", ")
        )));
    };
    let listing = shrines(paths, &GameData::open(paths)?, hero)?;
    Ok(report(&hero.name, &listing))
}

/// The letter behind "devotionshrine" names the part of the story.
fn letter(record: &str) -> Option<char> {
    record[RECORD_START.len().min(record.len())..].chars().next()
}

fn part(record: &str) -> String {
    match letter(record) {
        Some(c @ 'a'..='h') => format!("Act {}", c as u32 - 'a' as u32 + 1),
        Some('n') => "Later".to_string(),
        Some('s') => "Secret".to_string(),
        _ => "Quest".to_string(),
    }
}

fn order(record: &str) -> (u32, &str) {
    let rank = match letter(record) {
        Some(c @ 'a'..='h') => c as u32,
        Some('n') => 200,
        Some('s') => 201,
        _ => 202,
    };
    (rank, record)
}

/// The list as text: one row for each shrine, a mark for each difficulty.
pub fn report(name: &str, listing: &Listing) -> String {
    let list = &listing.shrines;
    let mut out = format!("Shrines of {name}\n\n");
    for (d, difficulty) in DIFFICULTIES.iter().enumerate() {
        let count = list.iter().filter(|s| s.restored[d]).count();
        let missed = list.iter().filter(|s| s.missed[d]).count();
        out += &format!("{difficulty}: {count} of {} restored", list.len());
        if missed > 0 {
            out += &format!(", {missed} missed");
        }
        if listing.unplaced[d] > 0 {
            out += &format!(
                ", and {} more that the world map does not place",
                listing.unplaced[d]
            );
        }
        out.push('\n');
    }
    let wide = list.iter().map(|s| s.area.chars().count()).max().unwrap_or(0);
    out += &format!("\n N E U  {:6}  {:wide$}  wants\n", "part", "area");
    for shrine in list {
        let marks: Vec<&str> = (0..3)
            .map(|d| match (shrine.restored[d], shrine.missed[d]) {
                (true, _) => "x",
                (false, true) => "!",
                (false, false) => ".",
            })
            .collect();
        let row = format!(
            " {}  {:6}  {:wide$}  {}",
            marks.join(" "),
            shrine.part,
            shrine.area,
            shrine.wants().unwrap_or_default()
        );
        out += row.trim_end();
        out.push('\n');
    }
    out += "\nx restored, . open, ! missed: open although a later shrine is restored.\n";
    out += "\"wants\" is for the first difficulty the shrine is open on.\n";
    out
}
