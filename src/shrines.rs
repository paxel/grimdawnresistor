//! The devotion shrines of the game and which of them a character has
//! restored. The savegame names a shrine by the id of its object in the
//! world; the world map of the level archive says which shrine that is.

use std::collections::HashMap;

use crate::character::{Character, ObjectId};
use crate::game::GameData;
use crate::paths::GamePaths;
use crate::world::{Group, Object, Spot, World};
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
    /// The area of the world it stands in, as the world map numbers them.
    pub place: Option<usize>,
    /// The way to it, when the world map knows a riftgate for it.
    pub route: Option<Route>,
}

/// A riftgate of the game.
#[derive(Debug, Clone, PartialEq)]
pub struct Gate {
    pub name: String,
    pub spot: Spot,
    /// The area of the world it stands in.
    pub place: usize,
}

/// An entrance of the world: a door, a cave mouth or a rift that leads
/// from one area into another.
#[derive(Debug, Clone, PartialEq)]
pub struct Door {
    /// What the game calls it, such as "Cave Entrance".
    pub name: String,
    /// Where it stands. The game puts some entrances at one of several
    /// places; then these are all of them.
    pub at: Vec<Spot>,
    /// The area it stands in, and the one it leads to.
    pub area: usize,
    pub to: usize,
    /// Where it lets the player out, in the area it leads to; several
    /// places when the game chooses one of them.
    pub out: Vec<Spot>,
    /// What the area it leads to is called.
    pub leads: String,
    /// Locked until the story, a key or the other side opens it.
    pub locked: bool,
}

/// A step of a way: an entrance to go through.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The entrance, as its number in the list of the entrances.
    pub door: usize,
    /// The metres and the direction to each place the entrance may stand
    /// at, from the riftgate or from where the entrance before lets out;
    /// nothing when the world map does not tell where that is.
    pub far: Vec<(u32, &'static str)>,
}

/// The way to a shrine: from a riftgate through the entrances on the way,
/// each leg a straight line. Walls are not known.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// The name of the riftgate the way starts at; for a shrine no way
    /// is known to, the one of its area.
    pub gate: String,
    /// The entrances to go through, in their order.
    pub steps: Vec<Step>,
    /// The metres and the direction of the last leg, from the riftgate
    /// or from where the last entrance lets out: from each place when
    /// the game lets out at one of several, and nothing when the world
    /// map does not tell it.
    pub far: Vec<(u32, &'static str)>,
    /// The area the shrine stands in: below the ground its name, above
    /// the ground the riftgate the game counts it to. Empty when the
    /// game data names neither.
    pub place: String,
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
    /// The entrances of the world.
    pub doors: Vec<Door>,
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
    let areas = world.areas();
    let mut objects: HashMap<String, Vec<ObjectId>> = HashMap::new();
    let mut spots: HashMap<String, (Spot, Option<usize>)> = HashMap::new();
    for object in world.objects(RECORD_START) {
        if let Some(spot) = world.place(&object) {
            spots
                .entry(object.record.clone())
                .or_insert((spot, areas.get(&object.level).copied()));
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
        let place = areas.get(&object.level).copied().unwrap_or(usize::MAX);
        gates.push((tag.to_string(), Gate { name, spot, place }));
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
        let (spot, place) = spots.remove(&record).unzip();
        list.push(Shrine {
            part: part(&record),
            record,
            area,
            offerings,
            restored: done,
            missed: [false; 3],
            spot,
            place: place.flatten(),
            route: None,
        });
    }
    // An area below the ground is called like the shrine in it, or like
    // the makers of the game call its piece of the world.
    let mut names: HashMap<usize, String> = HashMap::new();
    let mut pieces: Vec<_> = areas.iter().collect();
    pieces.sort();
    for (level, area) in pieces {
        if let Some(name) = world.piece_name(level) {
            names.entry(*area).or_insert(name);
        }
    }
    for shrine in &list {
        if let (Some(place), Some(spot)) = (shrine.place, &shrine.spot)
            && !spot.surface
        {
            names.insert(place, shrine.area.clone());
        }
    }
    let doors = doors(game, &world, &areas, &names, &gates)?;
    let gate_list: Vec<Gate> = gates.iter().map(|(_, gate)| gate.clone()).collect();
    let reach = Reach::of(&gate_list, &doors);
    for shrine in &mut list {
        if let Some(spot) = &shrine.spot {
            shrine.route = route(game, spot, shrine.place, &gates, &doors, &reach, &names)?;
        }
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
        gates: gate_list,
        doors,
    })
}

/// The category of the groups of the world map that hold the two ends
/// of an entrance.
const ENTRANCES: &str = "Dungeon Entrances";

/// The entrances of the world. A group of two objects is an entrance
/// with its two ends; a group that leads to another group is one end,
/// at one of the places of its objects, and the other group is the
/// other end. An end without a name only lets the player out.
fn doors(
    game: &GameData,
    world: &World,
    areas: &HashMap<crate::world::LevelId, usize>,
    names: &HashMap<usize, String>,
    gates: &[(String, Gate)],
) -> Result<Vec<Door>> {
    let groups = world.groups();
    let by_id: HashMap<ObjectId, &Group> = groups.iter().map(|group| (group.id, group)).collect();
    // What an end is called and whether it is locked; `None` when it is
    // no way in.
    let end = |object: &Object| -> Result<Option<(String, bool)>> {
        let Some(fields) = game.db.record(&object.record)? else {
            return Ok(None);
        };
        Ok(match fields.text("Class") {
            Some("DungeonEntrance" | "DynamicTeleporter") => fields
                .text("description")
                .map(|tag| (game.text(tag), fields.number("locked") > 0.0)),
            // A cave mouth the game puts at one of several places.
            Some("SetPiece") => Some((String::new(), false)),
            _ => None,
        })
    };
    let placed = |object: &Object| Some((world.place(object)?, *areas.get(&object.level)?));
    // What the area is called that an end at `spot` lets out into.
    let leads = |area: usize, spot: &Spot| -> Result<String> {
        if !spot.surface {
            return Ok(names
                .get(&area)
                .cloned()
                .unwrap_or_else(|| "an area without a name".to_string()));
        }
        let tag = match game.db.record(&spot.zone)? {
            Some(zone) => zone.text("TeleportNameTag").map(str::to_string),
            None => None,
        };
        let gate = gates
            .iter()
            .find(|(have, _)| Some(have) == tag.as_ref())
            .map(|(_, gate)| gate.name.as_str());
        Ok(match gate {
            Some(gate) => format!("the open land of {gate}"),
            None => "the open land".to_string(),
        })
    };
    let mut doors = Vec::new();
    for group in &groups {
        let far: Vec<&Object> = group
            .links
            .iter()
            .filter_map(|id| by_id.get(id))
            .flat_map(|group| &group.objects)
            .collect();
        // The ends of this side, each with the ends it leads to.
        let mut sides: Vec<(Vec<&Object>, Vec<&Object>)> = Vec::new();
        if !far.is_empty() {
            sides.push((group.objects.iter().collect(), far));
        } else if group.category == ENTRANCES && group.objects.len() == 2 {
            sides.push((vec![&group.objects[0]], vec![&group.objects[1]]));
            sides.push((vec![&group.objects[1]], vec![&group.objects[0]]));
        }
        for (here, there) in sides {
            let mut at = Vec::new();
            let mut from = None;
            let mut named: Option<(String, bool)> = None;
            for object in here {
                let (Some(found), Some((spot, area))) = (end(object)?, placed(object)) else {
                    continue;
                };
                // The ends of one side stand in one area.
                if from.is_some_and(|from| from != area) {
                    continue;
                }
                from = Some(area);
                at.push(spot);
                named.get_or_insert(found);
            }
            let out: Vec<(Spot, usize)> = there.iter().filter_map(|object| placed(object)).collect();
            let (Some(area), Some((name, locked)), Some((first, to))) = (from, named, out.first().cloned())
            else {
                continue;
            };
            if to == area {
                continue;
            }
            // A cave mouth has no name of its own: it is called like its
            // other end.
            let name = match name.is_empty() {
                false => name,
                true => {
                    let mut other = None;
                    for object in &there {
                        if let Some((name, _)) = end(object)?.filter(|(name, _)| !name.is_empty()) {
                            other = Some(name);
                            break;
                        }
                    }
                    other.unwrap_or_else(|| "Entrance".to_string())
                }
            };
            doors.push(Door {
                name,
                at,
                area,
                to,
                leads: leads(to, &first)?,
                out: out
                    .into_iter()
                    .filter(|(_, area)| *area == to)
                    .map(|(spot, _)| spot)
                    .collect(),
                locked,
            });
        }
    }
    Ok(doors)
}

/// What a locked entrance counts on a way, in entrances: a way around it
/// is taken when it is not that much longer.
const LOCKED: u64 = 50;
/// What an entrance counts against the metres of a way: the way with the
/// fewest entrances is told, and among those the shortest.
const ENTRANCE: u64 = 10_000_000;

/// How every entrance is reached from the riftgates: the best way to
/// the place it lets out at.
struct Reach {
    /// For each entrance what the way through it costs, and where the
    /// way comes from: an entrance before it, or a riftgate.
    best: Vec<Option<(u64, From)>>,
}

#[derive(Clone, Copy)]
enum From {
    Gate(usize),
    Door(usize),
}

/// The metres from a place to the nearest place of an entrance; nothing
/// when the place is not told.
fn leg(from: Option<&Spot>, to: &[Spot]) -> u64 {
    let Some(from) = from else {
        return 0;
    };
    to.iter()
        .map(|spot| spot.metres_from(from).round() as u64)
        .min()
        .unwrap_or(0)
}

impl Door {
    /// Where the player stands behind the entrance, when it lets out at
    /// one place only.
    fn lets_out(&self) -> Option<&Spot> {
        match self.out.as_slice() {
            [spot] => Some(spot),
            _ => None,
        }
    }

    fn cost(&self) -> u64 {
        ENTRANCE * if self.locked { LOCKED } else { 1 }
    }
}

impl Reach {
    fn of(gates: &[Gate], doors: &[Door]) -> Reach {
        let mut best: Vec<Option<(u64, From)>> = vec![None; doors.len()];
        let mut done = vec![false; doors.len()];
        for (n, door) in doors.iter().enumerate() {
            for (g, gate) in gates.iter().enumerate() {
                if gate.place != door.area {
                    continue;
                }
                let cost = door.cost() + leg(Some(&gate.spot), &door.at);
                if best[n].is_none_or(|(have, _)| cost < have) {
                    best[n] = Some((cost, From::Gate(g)));
                }
            }
        }
        // The nearest entrance that is not done yet is done next.
        loop {
            let next = (0..doors.len())
                .filter(|n| !done[*n])
                .filter_map(|n| best[n].map(|(cost, _)| (cost, n)))
                .min();
            let Some((cost, at)) = next else {
                break;
            };
            done[at] = true;
            let here = &doors[at];
            for (n, door) in doors.iter().enumerate() {
                if done[n] || door.area != here.to {
                    continue;
                }
                let cost = cost + door.cost() + leg(here.lets_out(), &door.at);
                if best[n].is_none_or(|(have, _)| cost < have) {
                    best[n] = Some((cost, From::Door(at)));
                }
            }
        }
        Reach { best }
    }
}

/// To ten metres and with its direction: a straight line is no more
/// exact than that.
fn far(to: &Spot, from: &Spot) -> (u32, &'static str) {
    (
        (to.metres_from(from) / 10.0).round() as u32 * 10,
        to.direction_from(from),
    )
}

/// The way to a shrine at that place: from the nearest riftgate of its
/// area, or else through the fewest entrances. Where the world map
/// knows no such way, a shrine above the ground gets the straight line
/// from the nearest riftgate above the ground, and one below only the
/// riftgate of its area.
fn route(
    game: &GameData,
    spot: &Spot,
    place: Option<usize>,
    gates: &[(String, Gate)],
    doors: &[Door],
    reach: &Reach,
    names: &HashMap<usize, String>,
) -> Result<Option<Route>> {
    let tag = match game.db.record(&spot.zone)? {
        Some(zone) => zone.text("TeleportNameTag").map(str::to_string),
        None => None,
    };
    let area = gates
        .iter()
        .find(|(have, _)| Some(have) == tag.as_ref())
        .map(|(_, gate)| gate.name.clone());
    let place_name = match spot.surface {
        true => area
            .as_ref()
            .map(|gate| format!("the area of {gate}"))
            .unwrap_or_default(),
        false => match place.and_then(|place| names.get(&place)) {
            Some(name) => format!("below the ground in {name}"),
            None => "below the ground".to_string(),
        },
    };
    let nearest = |same: bool| {
        gates
            .iter()
            .map(|(_, gate)| gate)
            .filter(|gate| match same {
                true => Some(gate.place) == place,
                false => gate.spot.surface,
            })
            .min_by(|a, b| spot.metres_from(&a.spot).total_cmp(&spot.metres_from(&b.spot)))
    };
    let straight = |gate: &Gate| Route {
        gate: gate.name.clone(),
        steps: Vec::new(),
        far: vec![far(spot, &gate.spot)],
        place: place_name.clone(),
    };
    if let Some(gate) = nearest(true) {
        return Ok(Some(straight(gate)));
    }
    // The entrance into the area of the shrine that is reached best.
    let last = (0..doors.len())
        .filter(|n| Some(doors[*n].to) == place)
        .filter_map(|n| {
            let (cost, _) = reach.best[n]?;
            Some((cost + leg(doors[n].lets_out(), std::slice::from_ref(spot)), n))
        })
        .min();
    if let Some((_, last)) = last {
        let mut chain = vec![last];
        let mut gate = None;
        while let Some((_, from)) = chain.last().and_then(|n| reach.best[*n]) {
            match from {
                From::Door(n) => chain.push(n),
                From::Gate(g) => {
                    gate = gates.get(g).map(|(_, gate)| gate);
                    break;
                }
            }
        }
        chain.reverse();
        if let Some(gate) = gate {
            let mut stand = Some(&gate.spot);
            let mut steps = Vec::new();
            let mut out = std::slice::from_ref(&gate.spot);
            for n in chain {
                let mut legs: Vec<(u32, &'static str)> = match stand {
                    Some(stand) => doors[n].at.iter().map(|at| far(at, stand)).collect(),
                    None => Vec::new(),
                };
                legs.sort();
                legs.dedup();
                steps.push(Step { door: n, far: legs });
                stand = doors[n].lets_out();
                out = &doors[n].out;
            }
            let mut last: Vec<(u32, &'static str)> = out.iter().map(|out| far(spot, out)).collect();
            last.sort();
            last.dedup();
            return Ok(Some(Route {
                gate: gate.name.clone(),
                steps,
                far: last,
                place: place_name,
            }));
        }
    }
    if !spot.surface {
        return Ok(area.map(|gate| Route {
            gate,
            steps: Vec::new(),
            far: Vec::new(),
            place: place_name.clone(),
        }));
    }
    Ok(nearest(false).map(straight))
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
                    && shrine.route.as_ref().is_some_and(|route| {
                        !route.far.is_empty() && route.steps.is_empty() && route.gate == gate.name
                    })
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
                .filter(|route| open && !route.far.is_empty() && route.steps.is_empty())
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
            let steps = shrine.route.as_ref().map_or(&[][..], |route| &route.steps);
            let way = match &shrine.route {
                Some(route) if !steps.is_empty() => match steps.len() {
                    1 => "through 1 entrance:".to_string(),
                    n => format!("through {n} entrances:"),
                },
                Some(Route { far, place, .. }) if !far.is_empty() => {
                    let (metres, direction) = far[0];
                    match place.is_empty() {
                        false => format!("{metres} m {direction}, in {place}"),
                        true => format!("{metres} m {direction}"),
                    }
                }
                Some(route) => format!("{}; the way is not told", route.place),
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
            for line in chain(listing, shrine) {
                out += &format!("            {line}\n");
            }
        }
    }
    out += "\nN, E, U: open on normal, elite, ultimate. The metres are a straight line from the\n";
    out += "riftgate, and behind an entrance from where it lets out: walls are not known.\n";
    out
}

/// The steps of the way to a shrine behind entrances, one line for each
/// entrance and one for the last leg; nothing for a way without entrances.
pub fn chain(listing: &Listing, shrine: &Shrine) -> Vec<String> {
    let Some(route) = shrine.route.as_ref().filter(|route| !route.steps.is_empty()) else {
        return Vec::new();
    };
    let said = |(metres, direction): &(u32, &'static str)| format!("{metres} m {direction}");
    let mut lines = Vec::new();
    for step in &route.steps {
        let Some(door) = listing.doors.get(step.door) else {
            continue;
        };
        let place = match step.far.as_slice() {
            [] => "where the game data does not tell".to_string(),
            [one] => said(one),
            several => format!(
                "at one of {} places, {}",
                several.len(),
                several.iter().map(said).collect::<Vec<_>>().join(" or ")
            ),
        };
        let locked = match door.locked {
            true => " (locked: the story, a key or the other side opens it)",
            false => "",
        };
        lines.push(format!("{place}: {} -> to {}{locked}", door.name, door.leads));
    }
    let place = match route.place.is_empty() {
        false => format!(", in {}", route.place.trim_start_matches("below the ground in ")),
        true => String::new(),
    };
    lines.push(match route.far.as_slice() {
        [] => format!("the shrine{place}: the game data does not tell where the entrance lets out"),
        [one] => format!("{}: the shrine{place}", said(one)),
        several => format!(
            "the entrance lets out at one of {} places; from there {}: the shrine{place}",
            several.len(),
            several.iter().map(said).collect::<Vec<_>>().join(" or ")
        ),
    });
    lines
}
