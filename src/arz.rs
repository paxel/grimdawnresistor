//! The game database (`.arz`): records with named fields.
//!
//! A database file holds a string table, a table of record headers and one
//! LZ4 block per record. Records are decoded on demand.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::bytes::Cursor;
use crate::{Error, Result};

/// Size of the file header; record offsets are relative to its end.
const HEADER_SIZE: usize = 24;

/// The values of one field of a record.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(Vec<i32>),
    Float(Vec<f32>),
    Text(Vec<Arc<str>>),
}

/// One database record: field name to values.
#[derive(Debug, Clone, Default)]
pub struct Record {
    fields: HashMap<Arc<str>, Value>,
}

impl Record {
    /// The raw values of a field.
    pub fn get(&self, field: &str) -> Option<&Value> {
        self.fields.get(field)
    }

    /// All values of a numeric field as floats; empty when the field is missing or text.
    pub fn numbers(&self, field: &str) -> Vec<f32> {
        match self.fields.get(field) {
            Some(Value::Float(values)) => values.clone(),
            Some(Value::Int(values)) => values.iter().map(|v| *v as f32).collect(),
            _ => Vec::new(),
        }
    }

    /// The first value of a numeric field, 0 when missing.
    pub fn number(&self, field: &str) -> f32 {
        match self.fields.get(field) {
            Some(Value::Float(values)) => values.first().copied().unwrap_or(0.0),
            Some(Value::Int(values)) => values.first().map(|v| *v as f32).unwrap_or(0.0),
            _ => 0.0,
        }
    }

    /// The first value of a text field; `None` when missing or empty.
    pub fn text(&self, field: &str) -> Option<&str> {
        match self.fields.get(field) {
            Some(Value::Text(values)) => values.first().map(|v| &**v).filter(|v| !v.is_empty()),
            _ => None,
        }
    }

    /// All values of a text field.
    pub fn texts(&self, field: &str) -> Vec<&str> {
        match self.fields.get(field) {
            Some(Value::Text(values)) => values.iter().map(|v| &**v).collect(),
            _ => Vec::new(),
        }
    }

    /// The field names of the record.
    pub fn field_names(&self) -> impl Iterator<Item = &str> {
        self.fields.keys().map(|k| &**k)
    }
}

struct Entry {
    offset: u64,
    compressed: usize,
    decompressed: usize,
}

struct ArzFile {
    path: PathBuf,
    file: Mutex<File>,
    strings: Vec<Arc<str>>,
    entries: Vec<Entry>,
}

/// The records of the base game and its expansions, later files winning.
pub struct Database {
    files: Vec<ArzFile>,
    index: HashMap<String, (usize, usize)>,
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database")
            .field("files", &self.files.iter().map(|a| &a.path).collect::<Vec<_>>())
            .field("records", &self.index.len())
            .finish()
    }
}

/// Record names are compared in lower case with forward slashes.
pub fn normalize(name: &str) -> String {
    name.replace('\\', "/").to_ascii_lowercase()
}

impl Database {
    /// Opens the given database files. A record in a later file replaces the
    /// record of the same name in an earlier one.
    pub fn open<P: AsRef<Path>>(paths: &[P]) -> Result<Self> {
        let mut files = Vec::new();
        let mut index = HashMap::new();
        for (file_no, path) in paths.iter().enumerate() {
            let path = path.as_ref();
            let (arz, names) = ArzFile::open(path)?;
            for (entry_no, name) in names.into_iter().enumerate() {
                index.insert(name, (file_no, entry_no));
            }
            files.push(arz);
        }
        Ok(Self { files, index })
    }

    /// Number of distinct records.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// True when no record was found.
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// The names of all records, normalized.
    pub fn record_names(&self) -> impl Iterator<Item = &str> {
        self.index.keys().map(String::as_str)
    }

    /// True when a record of that name exists.
    pub fn contains(&self, name: &str) -> bool {
        self.index.contains_key(&normalize(name))
    }

    /// Reads one record; `None` when the database has no record of that name.
    pub fn record(&self, name: &str) -> Result<Option<Record>> {
        match self.index.get(&normalize(name)) {
            Some((file_no, entry_no)) => match self.files.get(*file_no) {
                Some(file) => file.read(*entry_no).map(Some),
                None => Ok(None),
            },
            None => Ok(None),
        }
    }
}

impl ArzFile {
    fn open(path: &Path) -> Result<(Self, Vec<String>)> {
        let label = path.display().to_string();
        let mut file = File::open(path).map_err(|e| Error::io(path, e))?;

        let header = read_at(&mut file, path, 0, HEADER_SIZE)?;
        let mut cursor = Cursor::new(&header, &label);
        let _unknown = cursor.u16()?;
        let version = cursor.u16()?;
        if version != 3 {
            return Err(Error::format(
                &label,
                format!("unknown database version {version}"),
            ));
        }
        let record_start = cursor.u32()? as u64;
        let record_size = cursor.usize()?;
        let record_count = cursor.usize()?;
        let string_start = cursor.u32()? as u64;
        let string_size = cursor.usize()?;

        let raw = read_at(&mut file, path, string_start, string_size)?;
        let mut cursor = Cursor::new(&raw, &label);
        let count = cursor.usize()?;
        let mut strings = Vec::with_capacity(count.min(raw.len() / 4));
        for _ in 0..count {
            strings.push(Arc::<str>::from(cursor.string()?));
        }

        let raw = read_at(&mut file, path, record_start, record_size)?;
        let mut cursor = Cursor::new(&raw, &label);
        let mut entries = Vec::with_capacity(record_count.min(raw.len() / 28));
        let mut names = Vec::with_capacity(entries.capacity());
        for _ in 0..record_count {
            let name = cursor.usize()?;
            let name = strings
                .get(name)
                .ok_or_else(|| Error::format(&label, "record name outside the string table"))?;
            names.push(normalize(name));
            let _record_type = cursor.string()?;
            let offset = u64::from(cursor.u32()?).saturating_add(HEADER_SIZE as u64);
            let compressed = cursor.usize()?;
            let decompressed = cursor.usize()?;
            cursor.bytes(8)?;
            entries.push(Entry {
                offset,
                compressed,
                decompressed,
            });
        }

        let arz = Self {
            path: path.to_path_buf(),
            file: Mutex::new(file),
            strings,
            entries,
        };
        Ok((arz, names))
    }

    fn read(&self, entry_no: usize) -> Result<Record> {
        let label = self.path.display().to_string();
        let entry = self
            .entries
            .get(entry_no)
            .ok_or_else(|| Error::format(&label, "record outside the record table"))?;
        let compressed = {
            let mut file = self
                .file
                .lock()
                .map_err(|_| Error::format(&label, "database file lock is poisoned"))?;
            read_at(&mut file, &self.path, entry.offset, entry.compressed)?
        };
        let data = crate::arc::unpack(&compressed, entry.decompressed)
            .map_err(|e| Error::format(&label, format!("cannot decompress record: {e}")))?;

        let mut cursor = Cursor::new(&data, &label);
        let mut fields = HashMap::new();
        while cursor.remaining() > 0 {
            let kind = cursor.u16()?;
            let count = cursor.u16()? as usize;
            let key = self.string(cursor.usize()?, &label)?;
            let value = match kind {
                1 => {
                    let mut values = Vec::with_capacity(count);
                    for _ in 0..count {
                        values.push(f32::from_bits(cursor.u32()?));
                    }
                    Value::Float(values)
                }
                2 => {
                    let mut values = Vec::with_capacity(count);
                    for _ in 0..count {
                        values.push(self.string(cursor.usize()?, &label)?);
                    }
                    Value::Text(values)
                }
                _ => {
                    let mut values = Vec::with_capacity(count);
                    for _ in 0..count {
                        values.push(cursor.u32()? as i32);
                    }
                    Value::Int(values)
                }
            };
            fields.insert(key, value);
        }
        Ok(Record { fields })
    }

    fn string(&self, index: usize, label: &str) -> Result<Arc<str>> {
        self.strings
            .get(index)
            .cloned()
            .ok_or_else(|| Error::format(label, "string index outside the string table"))
    }
}

fn read_at(file: &mut File, path: &Path, offset: u64, len: usize) -> Result<Vec<u8>> {
    let size = file.metadata().map_err(|e| Error::io(path, e))?.len();
    if offset.saturating_add(len as u64) > size {
        return Err(Error::format(
            path.display().to_string(),
            format!("{len} bytes at offset {offset} are outside the file"),
        ));
    }
    let mut buffer = vec![0; len];
    file.seek(SeekFrom::Start(offset))
        .map_err(|e| Error::io(path, e))?;
    file.read_exact(&mut buffer).map_err(|e| Error::io(path, e))?;
    Ok(buffer)
}
