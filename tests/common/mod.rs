//! Writers for small game files in the real formats, used by the tests
//! instead of game data.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
    let mut body = Vec::new();
    let mut parts = Vec::new();
    let mut names = Vec::new();
    let mut entries = Vec::new();
    for (index, (name, content)) in files.iter().enumerate() {
        let stored = if compress {
            lz4_flex::block::compress(content.as_bytes())
        } else {
            content.as_bytes().to_vec()
        };
        // A file that does not shrink would be mistaken for a stored one.
        let stored = if stored.len() == content.len() {
            content.as_bytes().to_vec()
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
