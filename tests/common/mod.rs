//! Writers for small game files in the real formats, used by the tests
//! instead of game data.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use grimdawnresistor::paths::{Environment, Os, PathSettings};

/// A fresh, empty directory for one test.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gdr-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// The game installation to test against, when one is around.
pub fn real_game_dir() -> Option<PathBuf> {
    std::env::var_os("GDR_GAME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
}

/// The savegame folder to test against, when one is around.
pub fn real_save_dir() -> Option<PathBuf> {
    std::env::var_os("GDR_SAVE_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
}

/// A field value of a database record.
#[derive(Clone)]
pub enum Field {
    Int(Vec<i32>),
    Float(Vec<f32>),
    Text(Vec<String>),
}

pub fn num(value: f32) -> Field {
    Field::Float(vec![value])
}

pub fn int(value: i32) -> Field {
    Field::Int(vec![value])
}

pub fn text(value: &str) -> Field {
    Field::Text(vec![value.to_string()])
}

/// Builds a database file record by record.
#[derive(Default)]
pub struct ArzBuilder {
    strings: Vec<String>,
    lookup: HashMap<String, u32>,
    records: Vec<(u32, Vec<u8>)>,
}

impl ArzBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    fn string(&mut self, value: &str) -> u32 {
        if let Some(index) = self.lookup.get(value) {
            return *index;
        }
        let index = self.strings.len() as u32;
        self.strings.push(value.to_string());
        self.lookup.insert(value.to_string(), index);
        index
    }

    pub fn record(&mut self, name: &str, fields: &[(&str, Field)]) -> &mut Self {
        let mut data = Vec::new();
        for (key, field) in fields {
            let key = self.string(key);
            let (kind, values): (u16, Vec<u32>) = match field {
                Field::Int(values) => (0, values.iter().map(|v| *v as u32).collect()),
                Field::Float(values) => (1, values.iter().map(|v| v.to_bits()).collect()),
                Field::Text(values) => (2, values.iter().map(|v| self.string(v)).collect()),
            };
            data.extend(kind.to_le_bytes());
            data.extend((values.len() as u16).to_le_bytes());
            data.extend(key.to_le_bytes());
            for value in values {
                data.extend(value.to_le_bytes());
            }
        }
        let name = self.string(name);
        self.records.push((name, data));
        self
    }

    pub fn write(&self, path: &Path) {
        let mut blocks = Vec::new();
        let mut table = Vec::new();
        for (name, data) in &self.records {
            let compressed = lz4_flex::block::compress(data);
            table.extend(name.to_le_bytes());
            table.extend(4u32.to_le_bytes());
            table.extend(b"test");
            table.extend((blocks.len() as u32).to_le_bytes());
            table.extend((compressed.len() as u32).to_le_bytes());
            table.extend((data.len() as u32).to_le_bytes());
            table.extend([0u8; 8]);
            blocks.extend(compressed);
        }
        let mut strings = Vec::new();
        strings.extend((self.strings.len() as u32).to_le_bytes());
        for value in &self.strings {
            strings.extend((value.len() as u32).to_le_bytes());
            strings.extend(value.as_bytes());
        }
        let record_start = 24 + blocks.len() as u32;
        let string_start = record_start + table.len() as u32;
        let mut out = Vec::new();
        out.extend(2u16.to_le_bytes());
        out.extend(3u16.to_le_bytes());
        out.extend(record_start.to_le_bytes());
        out.extend((table.len() as u32).to_le_bytes());
        out.extend((self.records.len() as u32).to_le_bytes());
        out.extend(string_start.to_le_bytes());
        out.extend((strings.len() as u32).to_le_bytes());
        out.extend(blocks);
        out.extend(table);
        out.extend(strings);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(path, out).expect("write arz");
    }
}

/// Writes an archive with the given files; `compress` stores them as LZ4 parts.
pub fn write_arc(path: &Path, files: &[(&str, &str)], compress: bool) {
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .collect();
    write_arc_bytes(path, &files, compress);
}

pub fn write_arc_bytes(path: &Path, files: &[(&str, &[u8])], compress: bool) {
    let mut body = Vec::new();
    let mut parts = Vec::new();
    let mut names = Vec::new();
    let mut entries = Vec::new();
    for (index, (name, content)) in files.iter().enumerate() {
        let stored = if compress {
            lz4_flex::block::compress(content)
        } else {
            content.to_vec()
        };
        // A file that does not shrink would be mistaken for a stored one.
        let stored = if stored.len() == content.len() {
            content.to_vec()
        } else {
            stored
        };
        let offset = 28 + body.len() as u32;
        parts.extend(offset.to_le_bytes());
        parts.extend((stored.len() as u32).to_le_bytes());
        parts.extend((content.len() as u32).to_le_bytes());
        entries.extend(3u32.to_le_bytes());
        entries.extend(offset.to_le_bytes());
        entries.extend((stored.len() as u32).to_le_bytes());
        entries.extend((content.len() as u32).to_le_bytes());
        entries.extend([0u8; 12]);
        entries.extend(1u32.to_le_bytes());
        entries.extend((index as u32).to_le_bytes());
        entries.extend((name.len() as u32).to_le_bytes());
        entries.extend((names.len() as u32).to_le_bytes());
        names.extend(name.as_bytes());
        names.push(0);
        body.extend(stored);
    }
    let mut out = Vec::new();
    out.extend(0x0043_5241u32.to_le_bytes());
    out.extend(3u32.to_le_bytes());
    out.extend((files.len() as u32).to_le_bytes());
    out.extend((files.len() as u32).to_le_bytes());
    out.extend((parts.len() as u32).to_le_bytes());
    out.extend((names.len() as u32).to_le_bytes());
    out.extend((28 + body.len() as u32).to_le_bytes());
    out.extend(body);
    out.extend(parts);
    out.extend(names);
    out.extend(entries);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent");
    }
    std::fs::write(path, out).expect("write arc");
}

/// Writes savegame files with the game's stream cipher.
pub struct SaveWriter {
    out: Vec<u8>,
    state: u32,
    table: [u32; 256],
    blocks: Vec<(usize, u32)>,
}

impl SaveWriter {
    pub fn new(key: u32) -> Self {
        let mut table = [0u32; 256];
        let mut value = key;
        for slot in table.iter_mut() {
            value = value.rotate_right(1).wrapping_mul(39_916_801);
            *slot = value;
        }
        Self {
            out: (key ^ 0x5555_5555).to_le_bytes().to_vec(),
            state: key,
            table,
            blocks: Vec::new(),
        }
    }

    fn push(&mut self, encrypted: &[u8]) {
        for byte in encrypted {
            self.state ^= self.table[*byte as usize];
        }
        self.out.extend(encrypted);
    }

    pub fn u32(&mut self, value: u32) -> &mut Self {
        self.push(&(value ^ self.state).to_le_bytes());
        self
    }

    pub fn f32(&mut self, value: f32) -> &mut Self {
        self.u32(value.to_bits())
    }

    pub fn u8(&mut self, value: u8) -> &mut Self {
        self.push(&[value ^ self.state as u8]);
        self
    }

    pub fn string(&mut self, value: &str) -> &mut Self {
        self.u32(value.len() as u32);
        for byte in value.bytes() {
            self.u8(byte);
        }
        self
    }

    pub fn wide_string(&mut self, value: &str) -> &mut Self {
        let units: Vec<u16> = value.encode_utf16().collect();
        self.u32(units.len() as u32);
        for unit in units {
            for byte in unit.to_le_bytes() {
                self.u8(byte);
            }
        }
        self
    }

    pub fn checksum(&mut self) -> &mut Self {
        self.out.extend(self.state.to_le_bytes());
        self
    }

    pub fn block_start(&mut self, id: u32) -> &mut Self {
        self.u32(id);
        self.blocks.push((self.out.len(), self.state));
        self.out.extend([0u8; 4]);
        self
    }

    pub fn block_end(&mut self) -> &mut Self {
        let (at, state) = self.blocks.pop().expect("open block");
        let len = (self.out.len() - at - 4) as u32;
        self.out[at..at + 4].copy_from_slice(&(len ^ state).to_le_bytes());
        self.checksum()
    }

    /// An item in the short layout of older game versions.
    pub fn old_item(&mut self, item: &TestItem) -> &mut Self {
        self.string(&item.base)
            .string(&item.prefix)
            .string(&item.suffix)
            .string("")
            .string("")
            .u32(item.seed)
            .string(&item.component)
            .string("")
            .u32(0)
            .string(&item.augment)
            .u32(0)
            .u32(0)
            .u32(if item.component.is_empty() {
                0
            } else {
                item.component_parts
            })
            .u32(item.stack)
    }

    pub fn item(&mut self, item: &TestItem) -> &mut Self {
        self.string(&item.base)
            .string(&item.prefix)
            .string(&item.suffix)
            .string("")
            .string("")
            .u32(item.seed)
            .string(&item.component)
            .string("")
            .u32(0)
            .string(&item.augment)
            .u32(0)
            .u32(0)
            .string("")
            .string("")
            .u32(if item.component.is_empty() {
                0
            } else {
                item.component_parts
            })
            .u32(item.stack)
            .u32(0)
            .u32(0)
    }

    pub fn finish(&self) -> Vec<u8> {
        self.out.clone()
    }
}

/// An item to put into a test savegame.
#[derive(Clone)]
pub struct TestItem {
    pub base: String,
    pub prefix: String,
    pub suffix: String,
    /// What the item rolls its values from.
    pub seed: u32,
    pub component: String,
    pub component_parts: u32,
    pub augment: String,
    pub stack: u32,
    pub x: u32,
    pub y: u32,
}

pub fn item(base: &str) -> TestItem {
    TestItem {
        base: base.to_string(),
        prefix: String::new(),
        suffix: String::new(),
        seed: 77,
        component: String::new(),
        component_parts: 1,
        augment: String::new(),
        stack: 1,
        x: 0,
        y: 0,
    }
}

impl TestItem {
    pub fn prefix(mut self, record: &str) -> Self {
        self.prefix = record.to_string();
        self
    }
    pub fn suffix(mut self, record: &str) -> Self {
        self.suffix = record.to_string();
        self
    }
    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }
    pub fn component(mut self, record: &str) -> Self {
        self.component = record.to_string();
        self
    }
    pub fn augment(mut self, record: &str) -> Self {
        self.augment = record.to_string();
        self
    }
    pub fn stack(mut self, count: u32) -> Self {
        self.stack = count;
        self
    }
    pub fn at(mut self, x: u32, y: u32) -> Self {
        self.x = x;
        self.y = y;
        self
    }
}

/// A character to write as `player.gdc`.
pub struct TestCharacter {
    pub name: String,
    pub level: u32,
    pub hardcore: bool,
    pub physique: f32,
    pub cunning: f32,
    pub spirit: f32,
    /// Attribute points that are not spent.
    pub attribute_points: u32,
    /// Twelve entries; an empty base is an empty slot.
    pub gear: Vec<TestItem>,
    /// Main hand and off hand of both weapon sets.
    pub weapons: [[TestItem; 2]; 2],
    pub alternate_active: bool,
    pub bags: Vec<Vec<TestItem>>,
    pub stash: Vec<Vec<TestItem>>,
    /// Skill record, level, enabled.
    pub skills: Vec<(String, u32, bool)>,
    /// The shrines restored on normal, elite and ultimate, as the number
    /// each has in [`shrine_id`].
    pub shrines: [Vec<u8>; 3],
}

/// The id of the object of a made-up shrine.
pub fn shrine_id(number: u8) -> [u8; 16] {
    [number; 16]
}

/// The start of a world map that places these shrines, as (number, record).
/// It has no list of the pieces of the world.
pub fn world_map(shrines: &[(u8, &str)]) -> Vec<u8> {
    let objects: Vec<MapObject> = shrines
        .iter()
        .map(|(number, record)| (*number, *record, 7, [0.0; 3]))
        .collect();
    placed_world_map(&objects, &[])
}

/// An object of a made-up world: the number of its id, its record, the
/// number of its piece and its place there.
pub type MapObject<'a> = (u8, &'a str, u8, [f32; 3]);
/// A piece of a made-up world: its number, where it lies, the record of
/// its area and its file.
pub type MapLevel<'a> = (u8, [i32; 3], &'a str, &'a str);

/// The start of a world map with these objects and these pieces.
pub fn placed_world_map(objects: &[MapObject], levels: &[MapLevel]) -> Vec<u8> {
    filled_world_map(objects, levels, &[])
}

/// A group of a made-up world behind the first one: its name, its
/// category, its objects, the number of its id and the numbers of the
/// groups it leads to.
pub type MapGroup<'a> = (&'a str, &'a str, Vec<MapObject<'a>>, u8, Vec<u8>);

/// A world map with these objects and these pieces, and behind them the
/// content of some of the pieces, by their numbers.
pub fn filled_world_map(objects: &[MapObject], levels: &[MapLevel], contents: &[(u8, &[u8])]) -> Vec<u8> {
    grouped_world_map(objects, &[], levels, contents)
}

/// The same with more groups behind the first one, which holds `objects`.
pub fn grouped_world_map(
    objects: &[MapObject],
    more: &[MapGroup],
    levels: &[MapLevel],
    contents: &[(u8, &[u8])],
) -> Vec<u8> {
    let mut all: Vec<MapGroup> = vec![("Shrines", "Devotion Shrines", objects.to_vec(), 200, Vec::new())];
    all.extend(more.iter().cloned());
    let world_map_parts = |_: &[MapObject], levels: &[MapLevel], places: &[(u8, u32, u32)]| {
        world_map_parts(&all, levels, places)
    };
    // Where a content lies depends on the length of what stands before
    // it: built once without the places, then with them.
    let start = world_map_parts(objects, levels, &[]).len();
    let mut places = Vec::new();
    let mut at = start;
    for (number, content) in contents {
        places.push((*number, at as u32, content.len() as u32));
        at += content.len();
    }
    let mut map = world_map_parts(objects, levels, &places);
    for (_, content) in contents {
        map.extend(*content);
    }
    map
}

/// The list of the groups as the game writes it: a zero, the number of
/// groups, and each group as a number, its name, its category, its
/// objects, its id and the ids of the groups it leads to.
fn world_map_parts(all: &[MapGroup], levels: &[MapLevel], places: &[(u8, u32, u32)]) -> Vec<u8> {
    let mut groups = Vec::new();
    groups.extend(0u32.to_le_bytes());
    groups.extend((all.len() as u32).to_le_bytes());
    for (name, category, objects, id, links) in all {
        groups.extend(3u32.to_le_bytes());
        for text in [name, category] {
            groups.extend((text.len() as u32).to_le_bytes());
            groups.extend(text.as_bytes());
        }
        groups.extend((objects.len() as u32).to_le_bytes());
        for (number, record, level, at) in objects {
            groups.extend(shrine_id(*number));
            groups.extend((record.len() as u32).to_le_bytes());
            groups.extend(record.as_bytes());
            groups.extend([*level; 16]);
            for value in at {
                groups.extend(value.to_le_bytes());
            }
        }
        groups.extend([*id; 16]);
        groups.extend((links.len() as u32).to_le_bytes());
        for link in links {
            groups.extend([*link; 16]);
        }
    }
    let mut map = b"MAP\x09".to_vec();
    map.extend(0u32.to_le_bytes());
    // A part of another kind comes first, as in the game.
    map.extend(27u32.to_le_bytes());
    map.extend(3u32.to_le_bytes());
    map.extend([1, 2, 3]);
    map.extend(17u32.to_le_bytes());
    map.extend((groups.len() as u32).to_le_bytes());
    map.extend(groups);
    if !levels.is_empty() {
        let mut list = Vec::new();
        list.extend((levels.len() as u32).to_le_bytes());
        for (number, origin, zone, file) in levels {
            // The size of the piece, twice, then where it lies.
            for value in [64, 20, 64, 64, 24, 64].iter().chain(origin) {
                list.extend(value.to_le_bytes());
            }
            list.extend([*number; 16]);
            for text in [zone, "", "", file] {
                list.extend((text.len() as u32).to_le_bytes());
                list.extend(text.as_bytes());
            }
            let (at, len) = places
                .iter()
                .find(|(have, _, _)| have == number)
                .map_or((0, 0), |(_, at, len)| (*at, *len));
            list.extend(at.to_le_bytes());
            list.extend(len.to_le_bytes());
        }
        map.extend(1u32.to_le_bytes());
        map.extend((list.len() as u32).to_le_bytes());
        map.extend(list);
    }
    map.extend(26u32.to_le_bytes());
    map.extend(4u32.to_le_bytes());
    map.extend([0u8; 4]);
    map
}

pub fn character(name: &str) -> TestCharacter {
    TestCharacter {
        name: name.to_string(),
        level: 50,
        hardcore: false,
        physique: 300.0,
        cunning: 200.0,
        spirit: 100.0,
        attribute_points: 0,
        gear: vec![item(""); 12],
        weapons: [[item(""), item("")], [item(""), item("")]],
        alternate_active: false,
        bags: vec![Vec::new()],
        stash: vec![Vec::new()],
        skills: Vec::new(),
        shrines: Default::default(),
    }
}

impl TestCharacter {
    pub fn bytes(&self) -> Vec<u8> {
        let mut w = SaveWriter::new(0x1234_5678);
        w.u32(0x5843_4447).u32(2);
        w.wide_string(&self.name)
            .u8(1)
            .string("tagSkillClassName01")
            .u32(self.level);
        w.u8(u8::from(self.hardcore)).u8(7).checksum();
        w.u32(8);
        for _ in 0..16 {
            w.u8(0);
        }
        w.block_start(1).u32(5).u8(1).u8(1).string("texture").block_end();
        w.block_start(2)
            .u32(8)
            .u32(self.level)
            .u32(1000)
            .u32(self.attribute_points)
            .u32(0)
            .u32(0)
            .u32(10);
        w.f32(self.physique)
            .f32(self.cunning)
            .f32(self.spirit)
            .f32(900.0)
            .f32(300.0)
            .block_end();
        w.block_start(3)
            .u32(11)
            .u8(1)
            .u32(self.bags.len() as u32)
            .u32(0)
            .u32(0);
        for bag in &self.bags {
            w.block_start(0).u8(0).u32(bag.len() as u32);
            for item in bag {
                w.item(item).u32(item.x).u32(item.y);
            }
            w.block_end();
        }
        w.u8(u8::from(self.alternate_active));
        for item in &self.gear {
            w.item(item).u8(u8::from(!item.base.is_empty()));
        }
        for set in &self.weapons {
            w.u8(0);
            for item in set {
                w.item(item).u8(u8::from(!item.base.is_empty()));
            }
        }
        w.block_end();
        w.block_start(4).u32(11).u32(self.stash.len() as u32);
        for tab in &self.stash {
            w.block_start(0).u32(10).u32(19).u32(tab.len() as u32);
            for item in tab {
                w.item(item).f32(item.x as f32).f32(item.y as f32);
            }
            for _ in 0..5 {
                w.u32(0);
            }
            w.block_end();
        }
        w.block_end();
        // A block the reader has no use for, then the skills.
        w.block_start(5).u32(1).u32(0).block_end();
        w.block_start(17).u32(2);
        for restored in &self.shrines {
            // The restored ones, then the ones come across: one more.
            w.u32(restored.len() as u32);
            for number in restored {
                for byte in shrine_id(*number) {
                    w.u8(byte);
                }
            }
            w.u32(restored.len() as u32 + 1);
            for number in restored.iter().chain([&200]) {
                for byte in shrine_id(*number) {
                    w.u8(byte);
                }
            }
        }
        w.block_end();
        w.block_start(8).u32(8).u32(self.skills.len() as u32);
        for (record, level, enabled) in &self.skills {
            w.string(record)
                .u32(*level)
                .u8(u8::from(*enabled))
                .u8(0)
                .u32(0)
                .u32(0)
                .u32(0)
                .u8(0)
                .u8(0);
            w.string("").string("");
        }
        w.u32(2).u32(0).u32(0).block_end();
        w.block_start(12).u32(1).u32(0).block_end();
        w.finish()
    }

    /// Writes `<save>/main/_<name>/player.gdc`.
    pub fn write(&self, save_dir: &Path) -> PathBuf {
        let dir = save_dir.join("main").join(format!("_{}", self.name));
        std::fs::create_dir_all(&dir).expect("create character dir");
        let path = dir.join("player.gdc");
        std::fs::write(&path, self.bytes()).expect("write character");
        path
    }
}

/// A step of a made-up quest: its name, what the journal says, and what
/// it lists to do.
pub type TestStep<'a> = (&'a str, &'a str, &'a [&'a str]);

/// A quest file: its id, whether it belongs to the main story, the
/// number of its steps, and its texts: the heading, the title, then the
/// name and the text of each step that has them. The steps have no goals.
pub fn quest_file(id: u32, main: bool, steps: u32, texts: &[&str]) -> Vec<u8> {
    let named: Vec<TestStep> = (0..steps as usize)
        .map(|n| match texts.get(2 + 2 * n..4 + 2 * n) {
            Some(pair) => (pair[0], pair[1], &[][..]),
            None => ("", "", &[][..]),
        })
        .collect();
    quest_file_with(id, main, texts[0], texts[1], &named)
}

/// A quest file with these steps, built as the game builds them: a step
/// has a block that gives a token when it is taken, its goals with a
/// condition each (the first goal also with an action of its own), and
/// two blocks for when it is done, one with a condition.
pub fn quest_file_with(id: u32, main: bool, heading: &str, title: &str, steps: &[TestStep]) -> Vec<u8> {
    fn number(out: &mut Vec<u8>, values: &[u32]) {
        for value in values {
            out.extend(value.to_le_bytes());
        }
    }
    fn text(out: &mut Vec<u8>, value: &str) {
        number(out, &[value.len() as u32]);
        out.extend(value.as_bytes());
    }
    let mut body = Vec::new();
    let mut texts = vec![heading, title];
    number(&mut body, &[id, u32::from(main), steps.len() as u32]);
    for (n, (name, journal, goals)) in steps.iter().enumerate() {
        texts.extend([*name, *journal]);
        // The step, and one block when it is taken: no condition, one
        // action that gives a token.
        number(&mut body, &[id + 1 + n as u32, 0, 1, 0, 0, 1, 9]);
        body.push(0);
        text(&mut body, "A_TOKEN");
        texts.push("");
        number(&mut body, &[goals.len() as u32]);
        for (g, goal) in goals.iter().enumerate() {
            // A goal: two conditions joined, a token and creatures to kill.
            number(&mut body, &[id + 100 + g as u32, 0, 2, 1, 7]);
            body.push(0);
            number(&mut body, &[2]);
            text(&mut body, "A_TOKEN");
            body.push(1);
            number(&mut body, &[10]);
            body.push(1);
            number(&mut body, &[3, 2]);
            text(&mut body, "records/creatures/rat.dbr");
            text(&mut body, "records/creatures/bat.dbr");
            number(&mut body, &[3]);
            // The first goal runs a script with one value when it is met.
            if g == 0 {
                number(&mut body, &[1, 11]);
                body.push(1);
                text(&mut body, "QuestEvent(event)");
                number(&mut body, &[1, 4, 0]);
                body.push(0);
                text(&mut body, "AN_EVENT");
            } else {
                number(&mut body, &[0]);
            }
            texts.push(goal);
        }
        // Two blocks when the step is done: one that names the quest,
        // one that pays on a difficulty.
        number(&mut body, &[2, 0, 0, 1, 2]);
        body.push(0);
        text(&mut body, "quests/a.qst");
        number(&mut body, &[0, 1, 0, 4]);
        body.push(0);
        number(&mut body, &[2, 0, 1, 8]);
        body.push(0);
        number(&mut body, &[100]);
        body.extend([0, 1]);
        texts.extend(["", ""]);
    }
    let mut file = b"QST2".to_vec();
    number(&mut file, &[9, 12 + body.len() as u32]);
    file.extend(body);
    number(&mut file, &[1, 4]);
    file.extend(b"enUS");
    number(&mut file, &[texts.len() as u32]);
    for value in texts {
        text(&mut file, value);
    }
    file
}

/// The quests of a savegame: the id of each with the states of its steps
/// (1 not started, 2 active, 3 done).
pub fn saved_quests(quests: &[(u32, &[u32])]) -> Vec<u8> {
    let mut w = SaveWriter::new(0x0dd_ba11);
    w.u32(0x5854_5351).u32(0);
    for _ in 0..16 {
        w.u8(0);
    }
    w.block_start(10).u32(2).u32(1).string("A_TOKEN").block_end();
    w.block_start(11).u32(4).u32(quests.len() as u32);
    for (id, steps) in quests {
        w.u32(*id);
        for _ in 0..16 {
            w.u8(1);
        }
        w.block_start(0).u32(steps.len() as u32);
        for (n, state) in steps.iter().enumerate() {
            w.u32(*id + 1 + n as u32);
            for _ in 0..16 {
                w.u8(2);
            }
            // The state, two marks and the count of one goal.
            w.block_start(0).u32(*state).u8(0).u8(1).u32(7).block_end();
        }
        w.block_end();
    }
    w.block_end();
    w.finish()
}

/// Writes the quests of a character on a difficulty next to its savegame.
pub fn write_quests(character: &Path, difficulty: &str, quests: &[(u32, &[u32])]) {
    let dir = character.with_file_name("levels_world001.map").join(difficulty);
    std::fs::create_dir_all(&dir).expect("create quest dir");
    std::fs::write(dir.join("quests.gdd"), saved_quests(quests)).expect("write quests");
}

/// The bytes of a shared stash file; `version` 5 writes the short item layout.
pub fn shared_stash_bytes(tabs: &[Vec<TestItem>], version: u32) -> Vec<u8> {
    let mut w = SaveWriter::new(0x0bad_cafe);
    w.u32(2).block_start(18).u32(version);
    // A field that is encrypted without advancing the key.
    let state = w.state;
    w.out.extend(state.to_le_bytes());
    w.string("").u8(7).u32(tabs.len() as u32);
    for tab in tabs {
        w.block_start(0).u32(10).u32(19).u32(tab.len() as u32);
        for item in tab {
            if version <= 5 {
                w.old_item(item);
            } else {
                w.item(item);
            }
            w.f32(item.x as f32).f32(item.y as f32);
        }
        if version > 5 {
            for _ in 0..5 {
                w.u32(0);
            }
        }
        w.block_end();
    }
    w.block_end();
    w.finish()
}

/// Writes `<save>/transfer.gst`.
pub fn write_shared_stash(save_dir: &Path, tabs: &[Vec<TestItem>]) -> PathBuf {
    std::fs::create_dir_all(save_dir).expect("create save dir");
    let path = save_dir.join("transfer.gst");
    std::fs::write(&path, shared_stash_bytes(tabs, 11)).expect("write stash");
    path
}

/// The bytes of a material storage file.
pub fn materials_bytes(entries: &[(&str, u32)]) -> Vec<u8> {
    let mut w = SaveWriter::new(0x0bad_cafe);
    w.u32(1).block_start(20).u32(1);
    // A field that is encrypted without advancing the key.
    let state = w.state;
    w.out.extend(state.to_le_bytes());
    w.string("").u32(entries.len() as u32);
    for (record, stored) in entries {
        w.block_start(0).string(record).u32(*stored).block_end();
    }
    w.block_end();
    w.finish()
}

/// The bytes of a recipe file with the given learned blueprints.
pub fn recipes_bytes(blueprints: &[&str]) -> Vec<u8> {
    fn key(out: &mut Vec<u8>, name: &str) {
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.as_bytes());
    }
    let mut out = Vec::new();
    for (name, value) in [("begin_block", 0xb01d_face_u32), ("formulasVersion", 3)] {
        key(&mut out, name);
        out.extend(value.to_le_bytes());
    }
    key(&mut out, "numEntries");
    out.extend((blueprints.len() as u32).to_le_bytes());
    key(&mut out, "expansionStatus");
    out.push(7);
    for blueprint in blueprints {
        key(&mut out, "itemName");
        key(&mut out, blueprint);
        key(&mut out, "formulaRead");
        out.extend(1u32.to_le_bytes());
    }
    key(&mut out, "end_block");
    out.extend(0xdead_c0de_u32.to_le_bytes());
    out
}

/// A made-up installation: database, text archive and an empty save folder.
pub struct TestGame {
    pub dir: PathBuf,
    pub arz: ArzBuilder,
    pub texts: String,
}

pub fn game(name: &str) -> TestGame {
    TestGame {
        dir: temp_dir(name),
        arz: ArzBuilder::new(),
        texts: String::new(),
    }
}

impl TestGame {
    pub fn game_dir(&self) -> PathBuf {
        self.dir.join("game")
    }

    pub fn save_dir(&self) -> PathBuf {
        self.dir.join("save")
    }

    /// Adds a wearable item: record `records/items/<id>.dbr`, named `name`.
    pub fn gear(&mut self, id: &str, class: &str, name: &str, fields: &[(&str, Field)]) -> String {
        let record = format!("records/items/{id}.dbr");
        let tag = format!("tag_{id}");
        let mut all: Vec<(&str, Field)> = vec![("Class", text(class)), ("itemNameTag", text(&tag))];
        all.extend(fields.iter().cloned());
        self.arz.record(&record, &all);
        self.texts.push_str(&format!("{tag}={name}\n"));
        record
    }

    /// Adds a prefix or suffix.
    pub fn affix(&mut self, id: &str, name: &str, fields: &[(&str, Field)]) -> String {
        let record = format!("records/items/lootaffixes/{id}.dbr");
        let tag = format!("tag_{id}");
        let mut all: Vec<(&str, Field)> = vec![
            ("Class", text("LootRandomizer")),
            ("lootRandomizerName", text(&tag)),
        ];
        all.extend(fields.iter().cloned());
        self.arz.record(&record, &all);
        self.texts.push_str(&format!("{tag}={name}\n"));
        record
    }

    /// Adds a component (`ItemRelic`) or augment (`ItemEnchantment`).
    pub fn attachment(&mut self, id: &str, class: &str, name: &str, fields: &[(&str, Field)]) -> String {
        let record = format!("records/items/attach/{id}.dbr");
        let tag = format!("tag_{id}");
        let mut all: Vec<(&str, Field)> = vec![("Class", text(class)), ("description", text(&tag))];
        all.extend(fields.iter().cloned());
        self.arz.record(&record, &all);
        self.texts.push_str(&format!("{tag}={name}\n"));
        record
    }

    /// Adds what the build wizard reads: two masteries with a skill each,
    /// the points of the levels, and a constellation that ends in a power.
    pub fn wizard_records(&mut self) {
        let masteries = [
            (
                "01",
                "Soldier",
                "swing",
                "Swing",
                "Skill_AttackWeapon",
                "offensivePhysicalMin",
            ),
            (
                "02",
                "Rogue",
                "skin",
                "Thick Skin",
                "Skill_Passive",
                "defensiveProtectionModifier",
            ),
        ];
        for (number, name, id, skill, class, field) in masteries {
            let folder = format!("records/skills/playerclass{number}");
            let training = format!("{folder}/_classtraining_class{number}.dbr");
            let record = format!("{folder}/{id}.dbr");
            self.arz.record(
                &format!("{folder}/_classtree_class{number}.dbr"),
                &[
                    ("Class", text("SkillTree")),
                    ("skillName1", text(&training)),
                    ("skillName2", text(&record)),
                    // The game's trees name some records twice.
                    ("skillName3", text(&record)),
                ],
            );
            self.arz.record(
                &training,
                &[
                    ("Class", text("Skill_Mastery")),
                    ("skillDisplayName", text(&format!("tagClass{number}"))),
                    ("skillMaxLevel", int(50)),
                    ("characterLife", num(20.0)),
                ],
            );
            self.arz.record(
                &record,
                &[
                    ("Class", text(class)),
                    ("skillDisplayName", text(&format!("tag_{id}"))),
                    ("skillTier", int(1)),
                    ("skillMaxLevel", int(10)),
                    ("weaponDamagePct", num(120.0)),
                    (
                        field,
                        Field::Float((1..=10).map(|level| 10.0 * level as f32).collect()),
                    ),
                ],
            );
            self.texts
                .push_str(&format!("tagClass{number}={name}\ntag_{id}={skill}\n"));
        }
        self.arz.record(
            "records/creatures/pc/playerlevels.dbr",
            &[
                ("skillModifierPoints", Field::Int(vec![3; 99])),
                ("maxDevotionPoints", int(55)),
            ],
        );
        let stars = [
            ("a", "Skill_Passive", None),
            ("b", "Skill_AttackProjectile", Some("Twin Fangs")),
        ];
        let mut constellation = vec![
            ("constellationDisplayTag", text("tagBat")),
            ("devotionLinks2", int(1)),
        ];
        let buttons: Vec<String> = stars
            .iter()
            .map(|(id, _, _)| format!("records/ui/skills/devotion/bat_{id}.dbr"))
            .collect();
        constellation.push(("devotionButton1", text(&buttons[0])));
        constellation.push(("devotionButton2", text(&buttons[1])));
        self.arz.record(
            "records/ui/skills/devotion/constellations/constellation01.dbr",
            &constellation,
        );
        self.texts.push_str("tagBat=Bat\n");
        for ((id, class, power), button) in stars.iter().zip(&buttons) {
            let star = format!("records/skills/devotion/bat_{id}.dbr");
            self.arz.record(button, &[("skillName", text(&star))]);
            let mut fields = vec![("Class", text(class)), ("offensivePhysicalModifier", num(20.0))];
            if let Some(name) = power {
                fields.push((
                    "templateAutoCast",
                    text("records/controllers/itemskills/cast_@enemyonattack_20%.dbr"),
                ));
                fields.push(("skillDisplayName", text("tagFangs")));
                fields.push(("offensivePhysicalMin", num(100.0)));
                self.texts.push_str(&format!("tagFangs={name}\n"));
            }
            self.arz.record(&star, &fields);
        }
    }

    /// Writes database and text archive; call after the last record was added.
    /// Adds three shrines and the world map that places them: one that
    /// wants an offering, one that wants a fight, one that stands twice.
    pub fn shrine_records(&mut self) {
        self.arz.record(
            "records/items/crystal.dbr",
            &[("description", text("tagCrystal"))],
        );
        self.arz
            .record("records/items/shard.dbr", &[("description", text("tagShard"))]);
        self.arz.record(
            "records/interactive/devotionshrinea01.dbr",
            &[
                ("journalTag", text("tagShrineA01")),
                ("normalOffering1", text("records/items/crystal.dbr")),
                ("epicOffering1", text("records/items/shard.dbr")),
                ("legendaryOffering1", text("records/items/shard.dbr")),
                ("legendaryOffering2", text("records/items/shard.dbr")),
                ("devotionPoints", int(1)),
            ],
        );
        self.arz.record(
            "records/interactive/devotionshrinea02.dbr",
            &[("journalTag", text("tagShrineA02")), ("devotionPoints", int(1))],
        );
        self.arz.record(
            "records/interactive/devotionshrineb01.dbr",
            &[
                ("journalTag", text("tagShrineB01")),
                ("FileDescription", text("Old Town")),
                ("devotionPoints", int(1)),
            ],
        );
        // A shrine of a late act that can be entered early.
        self.arz.record(
            "records/interactive/devotionshrineg01.dbr",
            &[("journalTag", text("tagShrineG01")), ("devotionPoints", int(1))],
        );
        // The shrine of a quest: placed, but it gives no point.
        self.arz.record(
            "records/interactive/devotionshrine_quest.dbr",
            &[("journalTag", text("tagShrineA02"))],
        );
        self.texts.push_str(
            "tagCrystal=Crystal\ntagShard=Shard\ntagShrineA01=Burial Hill\ntagShrineA02=Foggy Bank\ntagShrineB01=???\ntagShrineG01=Far Realm\n",
        );
        // Two riftgates, and the areas of the riftgate map they stand for.
        for (name, tag) in [("town", "tagRiftTown"), ("hill", "tagRiftHill")] {
            self.arz.record(
                &format!("records/ui/riftgatemap/locations/riftgatea_{name}.dbr"),
                &[("Class", text("StaticTeleporter")), ("description", text(tag))],
            );
            self.arz.record(
                &format!("records/ui/riftgatemap/locations/riftgatemap1a_{name}.dbr"),
                &[("TeleportNameTag", text(tag))],
            );
        }
        self.texts
            .push_str("tagRiftTown=Town Rift\ntagRiftHill=Hill Rift\n");
        let town = "Records/UI/RiftgateMap/Locations/riftgatemap1a_town.dbr";
        let hill = "records/ui/riftgatemap/locations/riftgatemap1a_hill.dbr";
        // Foggy Bank stands 640 m from the riftgate of the town, to whose
        // area it belongs, and 300 m from the one of the hill. Old Town
        // lies below the ground, and the piece of Far Realm is not listed.
        // The cave holds the second look of the vault of the locked
        // places, the far piece their cellar.
        let far = "records/ui/riftgatemap/locations/riftgatemap1c_far.dbr";
        self.arz.record(far, &[("TeleportNameTag", text("tagRiftFar"))]);
        self.texts.push_str("tagRiftFar=Far Rift\n");
        // A cave mouth 50 m from the riftgate of the town leads below
        // the ground, 40 m from the shrine of Old Town. The way back
        // out ends at a place that is no way in.
        self.arz.record(
            "records/doors/cave.dbr",
            &[
                ("Class", text("DungeonEntrance")),
                ("description", text("tagCave")),
            ],
        );
        self.arz
            .record("records/doors/exit.dbr", &[("Class", text("DungeonEntrance"))]);
        self.texts.push_str("tagCave=Cave Entrance\n");
        let entrances = [
            (
                "Door_Cave",
                "Dungeon Entrances",
                vec![
                    (30, "Records/Doors/Cave.dbr", 10, [30.0, 0.0, 40.0]),
                    (31, "records/doors/exit.dbr", 12, [5.0, 0.0, 45.0]),
                ],
                201,
                Vec::new(),
            ),
            // Not an entrance: one end only.
            (
                "Door_Half",
                "Dungeon Entrances",
                vec![(32, "records/doors/cave.dbr", 12, [50.0, 0.0, 50.0])],
                202,
                Vec::new(),
            ),
        ];
        let map = grouped_world_map(
            &[
                (
                    1,
                    "records/interactive/devotionshrinea01.dbr",
                    10,
                    [10.0, 0.0, 10.0],
                ),
                (
                    2,
                    "Records/Interactive/DevotionShrineA02.dbr",
                    11,
                    [0.0, 2.0, 0.0],
                ),
                (
                    3,
                    "records/interactive/devotionshrineb01.dbr",
                    12,
                    [5.0, 0.0, 5.0],
                ),
                (
                    4,
                    "records/interactive/devotionshrineb01.dbr",
                    12,
                    [9.0, 0.0, 9.0],
                ),
                (
                    5,
                    "records/interactive/devotionshrine_quest.dbr",
                    10,
                    [1.0, 0.0, 1.0],
                ),
                (6, "records/interactive/devotionshrineg01.dbr", 99, [0.0; 3]),
                (
                    20,
                    "records/ui/riftgatemap/locations/riftgatea_town.dbr",
                    10,
                    [0.0; 3],
                ),
                (
                    21,
                    "Records/UI/RiftgateMap/Locations/RiftgateA_Hill.dbr",
                    13,
                    [44.0, 0.0, 0.0],
                ),
            ],
            &entrances,
            &[
                (10, [0, 0, 0], town, "Levels/Region0A001.lvl"),
                (11, [640, 0, 0], town, "Levels/Region0A002.lvl"),
                (
                    12,
                    [5000, 0, 5000],
                    town,
                    "Levels/Undergrounds/RegionUG_Cave_A01.lvl",
                ),
                (13, [896, 0, 0], hill, "Levels/Region0A003.lvl"),
                (14, [9000, 0, 9000], far, "Levels/Region0C001.lvl"),
            ],
            &[
                (12, b"LVL\x0e\x1c\0\0\0Records/Doors/Vault_B.dbr\x04\0\0\0rest"),
                (14, b"\x18\0\0\0records/doors/cellar.dbr"),
            ],
        );
        write_arc_bytes(
            &self.game_dir().join("resources/Levels.arc"),
            &[("mainmenu/mainmenu.map", b"MAP"), ("world001.map", &map)],
            true,
        );
    }

    /// Adds the quests of a made-up game: two of the main story and a
    /// side quest under "Old Town", a side quest under "Far Hills", a
    /// bounty, and a file of another layout.
    pub fn quest_records(&self) {
        let files = [
            (
                "mq_gate.qst",
                quest_file(
                    100,
                    true,
                    2,
                    &[
                        "Old Town",
                        "The Gate",
                        "Find the key",
                        "The gate is {^n}shut. ^yAsk the smith.",
                    ],
                ),
            ),
            (
                "mq_road.qst",
                quest_file_with(
                    200,
                    true,
                    "Old Town",
                    "The Road",
                    &[
                        ("Leave town", "Go north.", &["Open the gate"]),
                        (
                            "Cross the river",
                            "The bridge is {^n}down.",
                            &["Find planks", "", "Mend the bridge"],
                        ),
                        ("Arrive", "You made it.", &[]),
                    ],
                ),
            ),
            (
                "sq_well.qst",
                quest_file(
                    300,
                    false,
                    1,
                    &["Old Town", "The Well", "Clean the well", "It stinks."],
                ),
            ),
            (
                "sq_hill.qst",
                quest_file(400, false, 1, &["Far Hills", "The Hill", "Climb", "It is high."]),
            ),
            (
                "bounties/bq_rats.qst",
                quest_file(500, false, 1, &["Bounties", "Rats", "Kill rats", "Ten of them."]),
            ),
            ("old.qst", b"QST1\x01\0\0\0".to_vec()),
        ];
        let files: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(name, data)| (*name, data.as_slice()))
            .collect();
        write_arc_bytes(&self.game_dir().join("resources/Quests.arc"), &files, true);
    }

    /// Adds the doors of a made-up game: a vault of the base game that
    /// takes a key, in two looks and once more among the leftovers of
    /// its makers; a cellar of the first expansion that needs a bone and
    /// has no name; a door that asks for nothing; and a lever.
    pub fn locked_records(&mut self) {
        let vault = [
            ("Class", text("FixedDoor")),
            ("description", text("tagVaultDoor")),
            ("lockedTag", text("tagVaultLocked")),
            ("onInteract", text("gd.quests.areaBVault.doorOnInteract")),
        ];
        for name in ["doors/vault", "doors/vault_b", "sandbox/vault"] {
            self.arz.record(&format!("records/{name}.dbr"), &vault);
        }
        self.arz.record(
            "records/doors/cellar.dbr",
            &[
                ("Class", text("DungeonEntrance")),
                ("description", text("tagCellarHatch")),
                ("FileDescription", text("Cellar hatch")),
                ("onAddToWorld", text("gd.quests.areaECellar.hatchOnAddToWorld")),
            ],
        );
        self.arz.record(
            "records/doors/plain.dbr",
            &[
                ("Class", text("FixedDoor")),
                ("description", text("tagVaultDoor")),
                ("onInteract", text("gd.quests.areaBVault.plainOnInteract")),
            ],
        );
        self.arz.record(
            "records/doors/lever.dbr",
            &[
                ("Class", text("FixedLever")),
                ("onInteract", text("gd.quests.areaBVault.doorOnInteract")),
            ],
        );
        self.arz.record(
            "records/items/vaultkey.dbr",
            &[("description", text("tagVaultKey"))],
        );
        self.arz
            .record("records/items/bone.dbr", &[("description", text("tagBone"))]);
        self.texts.push_str(
            "tagVaultDoor=Vault Door\ntagVaultLocked=~ Sealed (Needs a Vault Key)\ntagVaultKey=Vault Key\ntagBone=Old Bone\ntagVaultOpen=The vault is {^n}open.\n",
        );
        let vault = "-- The vault.\n\
            function gd.quests.areaBVault.plainOnInteract(objectId, userId)\n\
            \tdoor:Open()\n\
            end\n\
            \n\
            function gd.quests.areaBVault.doorOnInteract(objectId, userId)\n\
            \tif player:HasItem(\"Records/Items/VaultKey.dbr\", 1, false) then\n\
            \t\tplayer:TakeItem(\"Records/Items/VaultKey.dbr\", 1, false)\n\
            \t\tUI.Notify(\"tagVaultOpen\")\n\
            \t\tUI.Notify(\"tagNoSuchText\")\n\
            \tend\n\
            end\n";
        let cellar = "function gd.quests.areaECellar.hatchOnAddToWorld(objectId)\n\
            \tif player:HasItem(\"records/items/bone.dbr\", 1, false) then\n\
            \tend\n\
            end\n";
        write_arc(
            &self.game_dir().join("resources/Scripts.arc"),
            &[
                ("game/quests/areabvault.lua", vault),
                ("game/questsgdx1/areaecellar.lua", cellar),
            ],
            true,
        );
    }

    pub fn write(&self) {
        self.arz.write(&self.game_dir().join("database/database.arz"));
        write_arc(
            &self.game_dir().join("resources/Text_EN.arc"),
            &[("tags_items.txt", &self.texts)],
            true,
        );
        std::fs::create_dir_all(self.save_dir().join("main")).expect("create save dir");
    }
}

/// A game with a hero that wears an old helm, a second character, and two
/// better helms in the shared stash. Returns the folders and a
/// configuration folder of its own.
pub fn machine(name: &str) -> (PathSettings, Environment) {
    let mut g = game(name);
    let old = g.gear(
        "oldhelm",
        "ArmorProtective_Head",
        "Old Helm",
        &[("defensiveFire", num(5.0))],
    );
    let fire = g.gear(
        "firehelm",
        "ArmorProtective_Head",
        "Fire Helm",
        &[("defensiveFire", num(40.0))],
    );
    let warm = g.gear(
        "warmhelm",
        "ArmorProtective_Head",
        "Warm Helm",
        &[("defensiveFire", num(20.0))],
    );
    // In the game, and in nobody's hands yet: loot for a test to drop.
    g.gear(
        "greathelm",
        "ArmorProtective_Head",
        "Great Helm",
        &[("defensiveFire", num(60.0))],
    );
    // What the item database lists: a ring to wear now and one for later, in nobody's hands.
    g.gear(
        "emberband",
        "ArmorJewelry_Ring",
        "Ember Band",
        &[
            ("itemClassification", text("Legendary")),
            ("levelRequirement", int(20)),
            ("defensiveFire", num(20.0)),
        ],
    );
    g.gear(
        "stormband",
        "ArmorJewelry_Ring",
        "Storm Band",
        &[
            ("itemClassification", text("Legendary")),
            ("levelRequirement", int(60)),
            ("defensiveLightning", num(30.0)),
        ],
    );
    g.wizard_records();
    g.shrine_records();
    g.quest_records();
    g.locked_records();
    g.write();
    let mut hero = character("Hero");
    hero.bags = vec![vec![item("records/items/vaultkey.dbr")]];
    hero.shrines = [vec![1, 4], vec![1], Vec::new()];
    hero.level = 30;
    hero.gear[0] = item(&old);
    let file = hero.write(&g.save_dir());
    // The gate is done, the road is at its second step, the well waits.
    write_quests(
        &file,
        "Normal",
        &[
            (100, &[3, 3]),
            (200, &[3, 2, 1]),
            (300, &[1]),
            (400, &[1]),
            (500, &[1]),
        ],
    );
    character("Second Hero").write(&g.save_dir());
    write_shared_stash(&g.save_dir(), &[vec![item(&fire), item(&warm).at(3, 0)]]);
    let folders = PathSettings {
        game_dir: Some(g.game_dir()),
        save_dir: Some(g.save_dir()),
    };
    let env = Environment {
        os: Os::Linux,
        home: None,
        config_dir: Some(temp_dir(&format!("{name}-config"))),
        program_dirs: Vec::new(),
    };
    (folders, env)
}

/// Waits until the open page of the session has its content.
#[allow(dead_code)]
pub fn settle(session: &mut grimdawnresistor::session::Session) {
    let started = std::time::Instant::now();
    while session.loading().is_some() {
        session.poll();
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "the page does not get its content"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// A session whose character has been read.
#[allow(dead_code)]
pub fn started(
    env: grimdawnresistor::paths::Environment,
    given: grimdawnresistor::paths::PathSettings,
) -> grimdawnresistor::session::Session {
    let mut session = grimdawnresistor::session::Session::start(env, given);
    settle(&mut session);
    session
}
