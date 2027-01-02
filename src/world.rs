//! Where the objects of the world stand. The world map of the level
//! archive lists the pieces the world is made of, each with its place in
//! the world, and the objects of its groups, each with its piece and its
//! place in that piece. Only the start of the map is read: the pieces
//! themselves are gigabytes large.

use std::collections::HashMap;

use crate::arc::{read_pieces, read_start};
use crate::bytes::{id_at, named_objects, number_at as number};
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
        NAMES
            .get(eighth.rem_euclid(8) as usize)
            .copied()
            .unwrap_or("east")
    }
}

/// The pieces and the objects of the world map.
#[derive(Debug, Clone, Default)]
pub struct World {
    levels: HashMap<LevelId, Level>,
    groups: Vec<u8>,
}

fn float(data: &[u8], at: usize) -> Option<f32> {
    number(data, at).map(f32::from_bits)
}

/// A text with its length in front; the place behind it.
fn text(data: &[u8], at: usize) -> Option<(String, usize)> {
    let len = number(data, at)? as usize;
    let start = at.checked_add(4)?;
    let end = start.checked_add(len)?;
    let bytes = data.get(start..end)?;
    Some((String::from_utf8_lossy(bytes).to_string(), end))
}

/// The pieces of the list of a map file. Each has nine numbers, the last
/// three of them its place in the world, then its id, the record of its
/// area, two more texts, its file, and where that lies in the map.
fn levels(data: &[u8]) -> Option<HashMap<LevelId, Level>> {
    let count = number(data, 0)? as usize;
    let mut found = HashMap::new();
    let mut at = 4usize;
    for _ in 0..count {
        let mut origin = [0.0; 3];
        at = at.checked_add(24)?;
        for value in &mut origin {
            *value = number(data, at)? as i32 as f32;
            at = at.checked_add(4)?;
        }
        let id = id_at(data, at)?;
        let (zone, next) = text(data, at.checked_add(16)?)?;
        let (_, next) = text(data, next)?;
        let (_, next) = text(data, next)?;
        let (file, next) = text(data, next)?;
        let (start, len) = (
            number(data, next)? as usize,
            number(data, next.checked_add(4)?)? as usize,
        );
        at = next.checked_add(8)?;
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
        let mut seen = 0u8;
        loop {
            let Some(head) = read_start(archive, WORLD_MAP, at.saturating_add(8))? else {
                return Err(missing());
            };
            if !head.starts_with(b"MAP") {
                return Err(missing());
            }
            let (Some(kind), Some(size)) = (number(&head, at), number(&head, at.saturating_add(4))) else {
                break;
            };
            if kind == PICTURES {
                break;
            }
            at = at
                .saturating_add(8)
                .checked_add(size as usize)
                .ok_or_else(missing)?;
            if kind == GROUPS || kind == LEVELS {
                end = Some(at);
                seen = seen.saturating_add(1);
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
        while let (Some(kind), Some(size)) = (number(map, at), number(map, at.saturating_add(4))) {
            let start = at.checked_add(8)?;
            let end = start.checked_add(size as usize)?;
            let part = map.get(start..end.min(map.len()))?;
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
        named_objects(groups, start.as_bytes())
            .into_iter()
            .map(|(id, record, behind)| {
                let mut local = [0.0; 3];
                let level = id_at(groups, behind);
                if level.is_some() {
                    let mut at = behind.saturating_add(16);
                    for value in &mut local {
                        *value = float(groups, at).unwrap_or(0.0);
                        at = at.saturating_add(4);
                    }
                }
                Object {
                    id,
                    record,
                    level: level.unwrap_or_default(),
                    local,
                }
            })
            .collect()
    }

    /// The groups of the world map. A group is a number, its name, its
    /// category, its objects, its id and the ids of the groups it leads
    /// to. A list that ends early gives the groups before the end.
    pub fn groups(&self) -> Vec<Group> {
        let data = &self.groups;
        let mut found = Vec::new();
        let mut at = 8usize;
        for _ in 0..number(data, 4).unwrap_or(0) {
            let group = (|| {
                let (name, next) = text(data, at.checked_add(4)?)?;
                let (category, mut next) = text(data, next)?;
                let count = number(data, next)?;
                next = next.checked_add(4)?;
                let mut objects = Vec::new();
                for _ in 0..count {
                    let id = id_at(data, next)?;
                    let (record, behind) = text(data, next.checked_add(16)?)?;
                    let level = id_at(data, behind)?;
                    let mut local = [0.0; 3];
                    next = behind.checked_add(16)?;
                    for value in &mut local {
                        *value = float(data, next)?;
                        next = next.checked_add(4)?;
                    }
                    objects.push(Object {
                        id,
                        record: crate::arz::normalize(&record),
                        level,
                        local,
                    });
                }
                let id = id_at(data, next)?;
                next = next.checked_add(16)?;
                let count = number(data, next)? as usize;
                next = next.checked_add(4)?;
                let mut links = Vec::new();
                for _ in 0..count {
                    links.push(id_at(data, next)?);
                    next = next.checked_add(16)?;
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
            if let Some(level) = self.levels.get(*id) {
                grid.entry(cell(level)).or_default().push(n);
            }
        }
        let mut area: Vec<usize> = (0..ids.len()).collect();
        #[expect(
            clippy::indexing_slicing,
            reason = "area holds one number for every piece, and only numbers of pieces"
        )]
        fn find(area: &mut [usize], mut n: usize) -> usize {
            while area[n] != n {
                area[n] = area[area[n]];
                n = area[n];
            }
            n
        }
        for ((x, z, surface), here) in &grid {
            for (dx, dz) in [(0, 0), (1, 0), (0, 1)] {
                let Some(there) = grid.get(&(x.saturating_add(dx), z.saturating_add(dz), *surface)) else {
                    continue;
                };
                for a in here {
                    for b in there {
                        let (a, b) = (find(&mut area, *a), find(&mut area, *b));
                        // The lower number stays, so that the areas are
                        // the same on every run.
                        if let Some(higher) = area.get_mut(a.max(b)) {
                            *higher = a.min(b);
                        }
                    }
                }
            }
        }
        ids.iter()
            .enumerate()
            .map(|(n, id)| (**id, find(&mut area, n)))
            .collect()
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
                let front = stem.get(..at).unwrap_or(stem);
                let before = front.chars().last();
                match before.is_some_and(|b| b == '_' || b.is_ascii_lowercase()) {
                    true => front,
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
            base = seen.saturating_sub(kept);
            data.extend_from_slice(piece);
            seen = seen.saturating_add(piece.len());
            let mut from = kept.saturating_sub(3);
            while let Some(dot) = data
                .get(from..)
                .and_then(|rest| rest.iter().position(|byte| *byte == b'.'))
            {
                let dot = from.saturating_add(dot);
                from = dot.saturating_add(1);
                let Some(name) = data.get(..dot.saturating_add(4)) else {
                    break;
                };
                if !name
                    .last_chunk::<3>()
                    .is_some_and(|end| end.eq_ignore_ascii_case(b"dbr"))
                {
                    continue;
                }
                for (record, bytes) in &wanted {
                    let end = name.len().checked_sub(bytes.len()).and_then(|at| name.get(at..));
                    let matches = end.is_some_and(|end| {
                        end.iter().zip(bytes).all(|(have, want)| match have {
                            b'\\' => *want == b'/',
                            have => have.to_ascii_lowercase() == *want,
                        })
                    });
                    if !matches || found.contains_key(*record) {
                        continue;
                    }
                    let at = base.saturating_add(dot);
                    let index = levels.partition_point(|level| level.at <= at);
                    if let Some(level) = index.checked_sub(1).and_then(|n| levels.get(n))
                        && at < level.at.saturating_add(level.len)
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
