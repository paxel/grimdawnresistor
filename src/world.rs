//! Where the objects of the world stand. The world map of the level
//! archive lists the pieces the world is made of, each with its place in
//! the world, and the objects of its groups, each with its piece and its
//! place in that piece. Only the start of the map is read: the pieces
//! themselves are gigabytes large.

use std::collections::HashMap;

use crate::arc::{read_pieces, read_start};
use crate::character::ObjectId;
use crate::paths::GamePaths;
use crate::{Error, Result};

const WORLD_MAP: &str = "world001.map";
/// How much of a piece of the map file is kept for a name that the
/// next piece ends.
const KEPT: usize = 512;
/// The part of a map file that lists the objects of its groups.
const GROUPS: u32 = 17;
/// The part of a map file that lists the pieces of the world.
const LEVELS: u32 = 1;
/// The part with the pictures of the map: it is large and comes after
/// everything that is read here.
const PICTURES: u32 = 26;
/// The map of the game is the world turned by this angle: measured on the
/// riftgate map of the first four acts, whose places follow the places of
/// the riftgates in the world to a few points.
const TURN_DEGREES: f32 = 40.0;

/// The id of a piece of the world.
pub type LevelId = [u8; 16];

/// A piece of the world.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    /// Where the piece lies in the world, in metres.
    pub origin: [f32; 3],
    /// The record of the area on the riftgate map; empty when it has none.
    pub zone: String,
    /// The file of the piece.
    pub file: String,
    /// Where the content of the piece starts in the map file, and its
    /// length.
    pub at: usize,
    pub len: usize,
}

/// An object of a group of the world map.
#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub id: ObjectId,
    /// The database record, in lower case.
    pub record: String,
    pub level: LevelId,
    /// The place in its piece, in metres.
    pub local: [f32; 3],
}

/// A group of the world map: objects that belong together, such as the
/// two ends of an entrance.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: ObjectId,
    pub name: String,
    /// What the group is for, such as "Dungeon Entrances".
    pub category: String,
    pub objects: Vec<Object>,
    /// The groups this one leads to.
    pub links: Vec<ObjectId>,
}

/// How wide a piece of the world is, in metres: pieces lie on a grid of
/// this width.
const PIECE: f32 = 128.0;

/// A place on the map of the game.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    /// Metres to the east and to the south, as the map of the game shows
    /// the world.
    pub east: f32,
    pub south: f32,
    /// False below the ground and in other places that lie apart: where
    /// such a piece is put in the world says nothing about the way there.
    pub surface: bool,
    /// The record of the area on the riftgate map; empty when it has none.
    pub zone: String,
}

impl Spot {
    /// The metres from another place, in a straight line.
    pub fn metres_from(&self, other: &Spot) -> f32 {
        (self.east - other.east).hypot(self.south - other.south)
    }

    /// The direction from another place, as one of eight.
    pub fn direction_from(&self, other: &Spot) -> &'static str {
        const NAMES: [&str; 8] = [
            "east",
            "north-east",
            "north",
            "north-west",
            "west",
            "south-west",
            "south",
            "south-east",
        ];
        let angle = (other.south - self.south).atan2(self.east - other.east);
        let eighth = (angle / std::f32::consts::FRAC_PI_4).round() as i32;
        NAMES[eighth.rem_euclid(8) as usize]
    }
}

/// The pieces and the objects of the world map.
#[derive(Debug, Clone, Default)]
pub struct World {
    levels: HashMap<LevelId, Level>,
    groups: Vec<u8>,
}

fn number(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn float(data: &[u8], at: usize) -> Option<f32> {
    number(data, at).map(f32::from_bits)
}

/// A text with its length in front; the place behind it.
fn text(data: &[u8], at: usize) -> Option<(String, usize)> {
    let len = number(data, at)? as usize;
    let end = at.checked_add(4)?.checked_add(len)?;
    let bytes = data.get(at + 4..end)?;
    Some((String::from_utf8_lossy(bytes).to_string(), end))
}

/// The pieces of the list of a map file. Each has nine numbers, the last
/// three of them its place in the world, then its id, the record of its
/// area, two more texts, its file, and where that lies in the map.
fn levels(data: &[u8]) -> Option<HashMap<LevelId, Level>> {
    let count = number(data, 0)? as usize;
    let mut found = HashMap::new();
    let mut at = 4;
    for _ in 0..count {
        let mut origin = [0.0; 3];
        for (n, value) in origin.iter_mut().enumerate() {
            *value = number(data, at + 24 + 4 * n)? as i32 as f32;
        }
        at += 36;
        let mut id = [0u8; 16];
        id.copy_from_slice(data.get(at..at + 16)?);
        let (zone, next) = text(data, at + 16)?;
        let (_, next) = text(data, next)?;
        let (_, next) = text(data, next)?;
        let (file, next) = text(data, next)?;
        let (start, len) = (number(data, next)? as usize, number(data, next + 4)? as usize);
        at = next + 8;
        found.insert(
            id,
            Level {
                origin,
                zone: crate::arz::normalize(&zone),
                file,
                at: start,
                len,
            },
        );
    }
    Some(found)
}

impl World {
    /// Reads the world map of the game.
    pub fn open(paths: &GamePaths) -> Result<World> {
        // Every expansion brings the whole world again; the last one has it all.
        let archives = paths.level_archives();
        let Some(archive) = archives.last() else {
            return Err(Error::Input(format!(
                "no level archive in {}",
                paths.game_dir.display()
            )));
        };
        let label = archive.display().to_string();
        let missing = || Error::format(label.clone(), "the world map has no list of its objects");
        // The parts of a map file follow its eight-byte head, each with its
        // kind and its size in front.
        let mut at = 8usize;
        let mut end = None;
        let mut seen = 0;
        loop {
            let Some(head) = read_start(archive, WORLD_MAP, at + 8)? else {
                return Err(missing());
            };
            if !head.starts_with(b"MAP") {
                return Err(missing());
            }
            let (Some(kind), Some(size)) = (number(&head, at), number(&head, at + 4)) else {
                break;
            };
            if kind == PICTURES {
                break;
            }
            at = at.checked_add(8 + size as usize).ok_or_else(missing)?;
            if kind == GROUPS || kind == LEVELS {
                end = Some(at);
                seen += 1;
            }
            if seen == 2 {
                break;
            }
        }
        let start = read_start(archive, WORLD_MAP, end.ok_or_else(missing)?)?.ok_or_else(missing)?;
        Self::parse(&start).ok_or_else(missing)
    }

    /// The world of the start of a map file; `None` when it has no list of
    /// objects. A list of pieces that cannot be read leaves the objects
    /// without a place.
    pub fn parse(map: &[u8]) -> Option<World> {
        let mut world = World::default();
        let mut found = false;
        let mut at = 8usize;
        while let (Some(kind), Some(size)) = (number(map, at), number(map, at + 4)) {
            let end = (at + 8).checked_add(size as usize)?;
            let part = map.get(at + 8..end.min(map.len()))?;
            match kind {
                GROUPS => {
                    world.groups = part.to_vec();
                    found = true;
                }
                LEVELS => world.levels = levels(part).unwrap_or_default(),
                _ => {}
            }
            at = end;
        }
        found.then_some(world)
    }

    /// Every object whose record starts with `start`. In the list of a
    /// group an object is its id, the record with its length in front,
    /// the id of its piece and its place there.
    pub fn objects(&self, start: &str) -> Vec<Object> {
        let groups = &self.groups;
        let needle = start.as_bytes();
        let mut found = Vec::new();
        let mut from = 20;
        while from + needle.len() <= groups.len() {
            let Some(hit) = groups[from..]
                .windows(needle.len())
                .position(|w| w.eq_ignore_ascii_case(needle))
            else {
                break;
            };
            let at = from + hit;
            from = at + needle.len();
            let Some(len) = number(groups, at - 4).map(|len| len as usize) else {
                continue;
            };
            let Some(name) = groups.get(at..at + len) else {
                continue;
            };
            if len > 200 || !name.ends_with(b".dbr") {
                continue;
            }
            let mut id = [0u8; 16];
            id.copy_from_slice(&groups[at - 20..at - 4]);
            let behind = at + len;
            let mut level = [0u8; 16];
            let mut local = [0.0; 3];
            if let Some(bytes) = groups.get(behind..behind + 16) {
                level.copy_from_slice(bytes);
                for (n, value) in local.iter_mut().enumerate() {
                    *value = float(groups, behind + 16 + 4 * n).unwrap_or(0.0);
                }
            }
            found.push(Object {
                id,
                record: String::from_utf8_lossy(name).to_lowercase(),
                level,
                local,
            });
        }
        found
    }

    /// The groups of the world map. A group is a number, its name, its
    /// category, its objects, its id and the ids of the groups it leads
    /// to. A list that ends early gives the groups before the end.
    pub fn groups(&self) -> Vec<Group> {
        let data = &self.groups;
        let mut found = Vec::new();
        let mut at = 8;
        for _ in 0..number(data, 4).unwrap_or(0) {
            let group = (|| {
                let (name, next) = text(data, at + 4)?;
                let (category, mut next) = text(data, next)?;
                let count = number(data, next)?;
                next += 4;
                let mut objects = Vec::new();
                for _ in 0..count {
                    let mut id = [0u8; 16];
                    id.copy_from_slice(data.get(next..next + 16)?);
                    let (record, behind) = text(data, next + 16)?;
                    let mut level = [0u8; 16];
                    level.copy_from_slice(data.get(behind..behind + 16)?);
                    let mut local = [0.0; 3];
                    for (n, value) in local.iter_mut().enumerate() {
                        *value = float(data, behind + 16 + 4 * n)?;
                    }
                    next = behind + 28;
                    objects.push(Object {
                        id,
                        record: crate::arz::normalize(&record),
                        level,
                        local,
                    });
                }
                let mut id = [0u8; 16];
                id.copy_from_slice(data.get(next..next + 16)?);
                let count = number(data, next + 16)? as usize;
                next += 20;
                let mut links = Vec::new();
                for _ in 0..count {
                    let mut link = [0u8; 16];
                    link.copy_from_slice(data.get(next..next + 16)?);
                    links.push(link);
                    next += 16;
                }
                Some((
                    Group {
                        id,
                        name,
                        category,
                        objects,
                        links,
                    },
                    next,
                ))
            })();
            let Some((group, next)) = group else {
                break;
            };
            found.push(group);
            at = next;
        }
        found
    }

    /// The area of every piece of the world, as a number: pieces that
    /// touch are one area. The pieces above the ground and the others lie
    /// in the same grid without touching, so they are kept apart.
    pub fn areas(&self) -> HashMap<LevelId, usize> {
        let mut ids: Vec<&LevelId> = self.levels.keys().collect();
        ids.sort();
        let cell = |level: &Level| {
            (
                (level.origin[0] / PIECE).floor() as i32,
                (level.origin[2] / PIECE).floor() as i32,
                Self::surface(level),
            )
        };
        let mut grid: HashMap<(i32, i32, bool), Vec<usize>> = HashMap::new();
        for (n, id) in ids.iter().enumerate() {
            grid.entry(cell(&self.levels[*id])).or_default().push(n);
        }
        let mut area: Vec<usize> = (0..ids.len()).collect();
        fn find(area: &mut [usize], mut n: usize) -> usize {
            while area[n] != n {
                area[n] = area[area[n]];
                n = area[n];
            }
            n
        }
        for ((x, z, surface), here) in &grid {
            for (dx, dz) in [(0, 0), (1, 0), (0, 1)] {
                let Some(there) = grid.get(&(x + dx, z + dz, *surface)) else {
                    continue;
                };
                for a in here {
                    for b in there {
                        let (a, b) = (find(&mut area, *a), find(&mut area, *b));
                        // The lower number stays, so that the areas are
                        // the same on every run.
                        area[a.max(b)] = a.min(b);
                    }
                }
            }
        }
        (0..ids.len()).map(|n| (*ids[n], find(&mut area, n))).collect()
    }

    /// What the makers of the game call the piece: the name of its file
    /// without what tells the pieces of one place apart, in words.
    pub fn piece_name(&self, level: &LevelId) -> Option<String> {
        let file = &self.levels.get(level)?.file;
        let stem = file.rsplit(['/', '\\']).next()?.split('.').next()?;
        let mut stem = stem;
        for start in ["RegionUG_", "RegionVoid_", "Region", "UG_"] {
            if let Some(rest) = stem.strip_prefix(start) {
                stem = rest;
                break;
            }
        }
        // The end counts the pieces: a letter and digits, or digits.
        let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        let stem = match stem.char_indices().last() {
            Some((at, c)) if c.is_ascii_uppercase() && at > 0 => {
                let before = stem[..at].chars().last();
                match before.is_some_and(|b| b == '_' || b.is_ascii_lowercase()) {
                    true => &stem[..at],
                    false => stem,
                }
            }
            _ => stem,
        };
        let mut name = String::new();
        let mut last = ' ';
        for c in stem.trim_matches('_').chars() {
            if c == '_' {
                name.push(' ');
            } else {
                if c.is_ascii_uppercase() && last.is_ascii_lowercase() {
                    name.push(' ');
                }
                name.push(c);
            }
            last = c;
        }
        (!name.is_empty()).then_some(name)
    }

    /// True for a piece above the ground.
    fn surface(level: &Level) -> bool {
        let file = level.file.rsplit(['/', '\\']).next().unwrap_or_default();
        file.to_ascii_lowercase().starts_with("region0")
    }

    /// Where an object stands on the map of the game; `None` when its
    /// piece is not in the list.
    pub fn place(&self, object: &Object) -> Option<Spot> {
        let level = self.levels.get(&object.level)?;
        Some(Self::spot(level, object.local))
    }

    /// The place of a point of a piece on the map of the game.
    fn spot(level: &Level, local: [f32; 3]) -> Spot {
        let x = level.origin[0] + local[0];
        let z = level.origin[2] + local[2];
        let (sin, cos) = TURN_DEGREES.to_radians().sin_cos();
        Spot {
            east: x * cos - z * sin,
            south: x * sin + z * cos,
            surface: Self::surface(level),
            zone: level.zone.clone(),
        }
    }

    /// The pieces of the world that hold these records, by the records:
    /// for each the file of the first piece that names it and the place
    /// of that piece. A piece lists the records of the things that stand
    /// in it; where in the piece a thing stands is not read. This reads
    /// the whole map file, which takes seconds.
    pub fn pieces_with(
        &self,
        paths: &GamePaths,
        records: &[String],
    ) -> Result<HashMap<String, (String, Spot)>> {
        let mut found = HashMap::new();
        let Some(archive) = paths.level_archives().pop() else {
            return Ok(found);
        };
        let mut levels: Vec<&Level> = self.levels.values().filter(|level| level.len > 0).collect();
        levels.sort_by_key(|level| level.at);
        let wanted: Vec<(&String, Vec<u8>)> = records
            .iter()
            .map(|record| (record, crate::arz::normalize(record).into_bytes()))
            .collect();
        // The end of the piece before, so that a name cut in two is seen.
        let mut data: Vec<u8> = Vec::new();
        let mut seen = 0usize;
        let mut base = 0usize;
        read_pieces(&archive, WORLD_MAP, |piece| {
            data.drain(..data.len().saturating_sub(KEPT));
            let kept = data.len();
            base = seen - kept;
            data.extend_from_slice(piece);
            seen += piece.len();
            let mut from = kept.saturating_sub(3);
            while let Some(dot) = data[from..].iter().position(|byte| *byte == b'.') {
                let dot = from + dot;
                from = dot + 1;
                let Some(end) = data.get(dot + 1..dot + 4) else {
                    break;
                };
                if !end.eq_ignore_ascii_case(b"dbr") {
                    continue;
                }
                let name = &data[..dot + 4];
                for (record, bytes) in &wanted {
                    let matches = name.len() >= bytes.len()
                        && name[name.len() - bytes.len()..].iter().zip(bytes).all(
                            |(have, want)| match have {
                                b'\\' => *want == b'/',
                                have => have.to_ascii_lowercase() == *want,
                            },
                        );
                    if !matches || found.contains_key(*record) {
                        continue;
                    }
                    let at = base + dot;
                    let index = levels.partition_point(|level| level.at <= at);
                    if let Some(level) = index.checked_sub(1).map(|n| levels[n])
                        && at < level.at + level.len
                    {
                        found.insert(
                            (*record).clone(),
                            (level.file.clone(), Self::spot(level, [0.0; 3])),
                        );
                    }
                }
            }
            true
        })?;
        Ok(found)
    }
}
