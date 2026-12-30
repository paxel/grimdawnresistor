//! The devotion shrines of the game and which of them a character has
//! restored. The savegame names a shrine by the id of its object in the
//! world; the world map of the level archive says which shrine that is.

use std::collections::HashMap;

use crate::character::{Character, ObjectId};
use crate::game::GameData;
use crate::paths::GamePaths;
use crate::world::{Spot, World};
use crate::{Error, Result};

/// The names of the three difficulties, in the order of the savegame.
pub const DIFFICULTIES: [&str; 3] = ["Normal", "Elite", "Ultimate"];

const RECORD_START: &str = "records/interactive/devotionshrine";
/// The records of the riftgates start like this.
const GATE_START: &str = "records/ui/riftgatemap/locations/riftgate";

/// A shrine of the game and what the character has done with it.
#[derive(Debug, Clone, PartialEq)]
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
    /// Where the shrine stands, when the world map says it.
    pub spot: Option<Spot>,
    /// The way to it, when the world map knows a riftgate for it.
    pub route: Option<Route>,
}

/// A riftgate of the game.
#[derive(Debug, Clone, PartialEq)]
pub struct Gate {
    pub name: String,
    pub spot: Spot,
}

/// The way to a shrine: a straight line from a riftgate. Walls, doors and
/// the entrances of caves are not known.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// The name of the riftgate: the nearest one above the ground, or
    /// for a shrine below the ground the one of its area.
    pub gate: String,
    /// The metres from the riftgate and the direction; nothing for a
    /// shrine below the ground, where a straight line says nothing.
    pub far: Option<(u32, &'static str)>,
    /// The riftgate the game counts the area of the shrine to, when that
    /// is another one than the nearest.
    pub area: Option<String>,
}

/// The shrines of the game with what a character has done with them.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    /// In the order of the story.
    pub shrines: Vec<Shrine>,
    /// Per difficulty: restored shrines the world map does not place, so
    /// that the list cannot name them.
    pub unplaced: [usize; 3],
    /// The riftgates of the game that the world map places.
    pub gates: Vec<Gate>,
}

impl Listing {
    /// The difficulties the character plays on: the first one, and every
    /// one it has restored a shrine on.
    pub fn started(&self) -> [bool; 3] {
        [0, 1, 2].map(|d| d == 0 || self.shrines.iter().any(|shrine| shrine.restored[d]))
    }

    /// True when the shrine is open on a difficulty the character plays on.
    pub fn is_open(&self, shrine: &Shrine) -> bool {
        let started = self.started();
        (0..3).any(|d| started[d] && !shrine.restored[d])
    }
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
    let world = World::open(paths)?;
    let mut objects: HashMap<String, Vec<ObjectId>> = HashMap::new();
    let mut spots: HashMap<String, Spot> = HashMap::new();
    for object in world.objects(RECORD_START) {
        if let Some(spot) = world.place(&object) {
            spots.entry(object.record.clone()).or_insert(spot);
        }
        objects.entry(object.record).or_default().push(object.id);
    }
    if objects.is_empty() {
        return Err(Error::format(
            paths.game_dir.display().to_string(),
            "the world map has no list of shrines",
        ));
    }
    // The riftgates, each with the tag of its name: the area of a piece
    // of the world names its riftgate by that tag.
    let mut gates: Vec<(String, Gate)> = Vec::new();
    for object in world.objects(GATE_START) {
        let Some(spot) = world.place(&object) else {
            continue;
        };
        let Some(fields) = game.db.record(&object.record)? else {
            continue;
        };
        let Some(tag) = fields.text("description") else {
            continue;
        };
        if fields.text("Class") != Some("StaticTeleporter") || gates.iter().any(|(have, _)| have == tag) {
            continue;
        }
        let name = game.text(tag);
        gates.push((tag.to_string(), Gate { name, spot }));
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
        let spot = spots.remove(&record);
        let route = match &spot {
            Some(spot) => route(game, spot, &gates)?,
            None => None,
        };
        list.push(Shrine {
            part: part(&record),
            record,
            area,
            offerings,
            restored: done,
            missed: [false; 3],
            spot,
            route,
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
        gates: gates.into_iter().map(|(_, gate)| gate).collect(),
    })
}

/// The way to a shrine at that place. Above the ground it starts at the
/// nearest riftgate above the ground; below, only the riftgate of the
/// area is named.
fn route(game: &GameData, spot: &Spot, gates: &[(String, Gate)]) -> Result<Option<Route>> {
    let tag = match game.db.record(&spot.zone)? {
        Some(zone) => zone.text("TeleportNameTag").map(str::to_string),
        None => None,
    };
    let area = gates
        .iter()
        .find(|(have, _)| Some(have) == tag.as_ref())
        .map(|(_, gate)| gate.name.clone());
    if !spot.surface {
        return Ok(area.map(|gate| Route {
            gate,
            far: None,
            area: None,
        }));
    }
    let nearest = gates
        .iter()
        .map(|(_, gate)| gate)
        .filter(|gate| gate.spot.surface)
        .min_by(|a, b| spot.metres_from(&a.spot).total_cmp(&spot.metres_from(&b.spot)));
    Ok(nearest.map(|gate| Route {
        gate: gate.name.clone(),
        // To ten metres: a straight line is no more exact than that.
        far: Some((
            (spot.metres_from(&gate.spot) / 10.0).round() as u32 * 10,
            spot.direction_from(&gate.spot),
        )),
        area: area.filter(|area| *area != gate.name),
    }))
}

/// What a dot of a sketch stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotKind {
    Gate,
    /// A shrine that is open on a difficulty the character plays on.
    Open,
    Restored,
}

/// A riftgate or a shrine in a sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct Dot {
    pub kind: DotKind,
    pub name: String,
    /// Metres to the east and to the south of the upper left corner.
    pub at: [f32; 2],
}

/// The shrines above the ground of one part of the story with the
/// riftgates around them, as the map of the game would show them.
#[derive(Debug, Clone, PartialEq)]
pub struct Sketch {
    pub part: String,
    /// How many metres the sketch is wide and high.
    pub size: [f32; 2],
    pub dots: Vec<Dot>,
    /// From the riftgate of its way to each open shrine.
    pub lines: Vec<([f32; 2], [f32; 2])>,
}

/// How far around the shrines of a part a riftgate is still drawn, in metres.
const MARGIN: f32 = 300.0;

/// A sketch for each part of the story that has a shrine above the
/// ground; none when the world map places no riftgate.
pub fn sketches(listing: &Listing) -> Vec<Sketch> {
    let mut parts: Vec<&str> = Vec::new();
    for shrine in &listing.shrines {
        if !parts.contains(&shrine.part.as_str()) {
            parts.push(&shrine.part);
        }
    }
    let surface = |spot: &Option<Spot>| spot.as_ref().filter(|spot| spot.surface).cloned();
    let mut found = Vec::new();
    for part in parts {
        let shrines: Vec<(&Shrine, Spot)> = listing
            .shrines
            .iter()
            .filter(|shrine| shrine.part == part)
            .filter_map(|shrine| surface(&shrine.spot).map(|spot| (shrine, spot)))
            .collect();
        if shrines.is_empty() || listing.gates.is_empty() {
            continue;
        }
        let low = |f: fn(&Spot) -> f32| shrines.iter().map(|(_, s)| f(s)).fold(f32::MAX, f32::min);
        let high = |f: fn(&Spot) -> f32| shrines.iter().map(|(_, s)| f(s)).fold(f32::MIN, f32::max);
        let (west, east) = (low(|s| s.east) - MARGIN, high(|s| s.east) + MARGIN);
        let (north, south) = (low(|s| s.south) - MARGIN, high(|s| s.south) + MARGIN);
        // The riftgates around the shrines, and those a way starts at.
        let starts = |gate: &Gate| {
            shrines.iter().any(|(shrine, _)| {
                listing.is_open(shrine)
                    && shrine
                        .route
                        .as_ref()
                        .is_some_and(|route| route.far.is_some() && route.gate == gate.name)
            })
        };
        let gates: Vec<&Gate> = listing
            .gates
            .iter()
            .filter(|gate| gate.spot.surface)
            .filter(|gate| {
                let inside =
                    (west..=east).contains(&gate.spot.east) && (north..=south).contains(&gate.spot.south);
                inside || starts(gate)
            })
            .collect();
        let left = gates.iter().map(|g| g.spot.east).fold(west + MARGIN, f32::min);
        let top = gates.iter().map(|g| g.spot.south).fold(north + MARGIN, f32::min);
        let right = gates.iter().map(|g| g.spot.east).fold(east - MARGIN, f32::max);
        let bottom = gates.iter().map(|g| g.spot.south).fold(south - MARGIN, f32::max);
        let at = |spot: &Spot| [spot.east - left, spot.south - top];
        let mut dots: Vec<Dot> = gates
            .iter()
            .map(|gate| Dot {
                kind: DotKind::Gate,
                name: gate.name.clone(),
                at: at(&gate.spot),
            })
            .collect();
        let mut lines = Vec::new();
        for (shrine, spot) in &shrines {
            let open = listing.is_open(shrine);
            dots.push(Dot {
                kind: if open { DotKind::Open } else { DotKind::Restored },
                name: shrine.area.clone(),
                at: at(spot),
            });
            let gate = shrine
                .route
                .as_ref()
                .filter(|route| open && route.far.is_some())
                .and_then(|route| gates.iter().find(|gate| gate.name == route.gate));
            if let Some(gate) = gate {
                lines.push((at(&gate.spot), at(spot)));
            }
        }
        found.push(Sketch {
            part: part.to_string(),
            size: [right - left, bottom - top],
            dots,
            lines,
        });
    }
    found
}

/// The list of the character with that name, with the name as the
/// savegame writes it.
pub fn read(paths: &GamePaths, name: &str) -> Result<(String, Listing)> {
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
    Ok((hero.name.clone(), listing))
}

/// The list of the character with that name, as text.
pub fn run(paths: &GamePaths, name: &str) -> Result<String> {
    let (name, listing) = read(paths, name)?;
    Ok(report(&name, &listing))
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
    out += &ways(listing);
    out
}

/// The ways to the open shrines, those of one riftgate together: one trip
/// clears several. Nothing when the world map places no riftgate.
fn ways(listing: &Listing) -> String {
    let open: Vec<&Shrine> = listing
        .shrines
        .iter()
        .filter(|shrine| listing.is_open(shrine))
        .collect();
    if listing.gates.is_empty() || open.is_empty() {
        return String::new();
    }
    let started = listing.started();
    // The riftgates in the order of their first shrine; what has none last.
    let mut gates: Vec<Option<&str>> = Vec::new();
    for shrine in &open {
        let gate = shrine.route.as_ref().map(|route| route.gate.as_str());
        if gate.is_some() && !gates.contains(&gate) {
            gates.push(gate);
        }
    }
    gates.push(None);
    let wide = open.iter().map(|s| s.area.chars().count()).max().unwrap_or(0);
    let mut out = "\nWays to the open shrines, by riftgate\n".to_string();
    for gate in gates {
        let rows: Vec<&&Shrine> = open
            .iter()
            .filter(|shrine| shrine.route.as_ref().map(|route| route.gate.as_str()) == gate)
            .collect();
        if rows.is_empty() {
            continue;
        }
        out += &format!("\n{}\n", gate.unwrap_or("No riftgate known"));
        for shrine in rows {
            let marks: Vec<&str> = (0..3)
                .map(|d| match started[d] && !shrine.restored[d] {
                    true => ["N", "E", "U"][d],
                    false => "-",
                })
                .collect();
            let way = match &shrine.route {
                Some(Route {
                    far: Some((metres, direction)),
                    area,
                    ..
                }) => match area {
                    Some(area) => format!("{metres} m {direction}; the area belongs to {area}"),
                    None => format!("{metres} m {direction}"),
                },
                Some(_) => "below the ground, in the area of this riftgate".to_string(),
                None => String::new(),
            };
            let row = format!(
                "   {}  {:6}  {:wide$}  {way}",
                marks.join(" "),
                shrine.part,
                shrine.area
            );
            out += row.trim_end();
            out.push('\n');
        }
    }
    out += "\nN, E, U: open on normal, elite, ultimate. The metres are a straight line from the\n";
    out += "riftgate: walls, doors and the entrances of caves are not known.\n";
    out
}
