//! Text archives (`.arc`): the display names behind the `tag…` keys of the database.
//!
//! An archive holds files cut into LZ4 parts. The text archives contain
//! plain text files with one `tag=Text` line per name.

use std::collections::HashMap;
use std::path::Path;

use crate::bytes::Cursor;
use crate::{Error, Result};

const MAGIC: u32 = 0x0043_5241;
const PART_SIZE: usize = 12;
/// The most bytes LZ4 can make of one.
const LZ4_MOST: usize = 255;

/// Unpacks an LZ4 block that says it holds `size` bytes. The size is held
/// against what the block can hold before that much memory is taken.
pub(crate) fn unpack(packed: &[u8], size: usize) -> std::result::Result<Vec<u8>, String> {
    if size > packed.len().saturating_mul(LZ4_MOST) {
        return Err(format!("{size} bytes cannot come from {}", packed.len()));
    }
    lz4_flex::block::decompress(packed, size).map_err(|error| error.to_string())
}

/// Display texts by tag, from the base game and its expansions.
#[derive(Debug, Default, Clone)]
pub struct Texts {
    texts: HashMap<String, String>,
}

impl Texts {
    /// Reads the given text archives. A tag in a later archive replaces the
    /// same tag of an earlier one.
    pub fn open<P: AsRef<Path>>(paths: &[P]) -> Result<Self> {
        let mut texts = Self::default();
        for path in paths {
            let path = path.as_ref();
            let data = std::fs::read(path).map_err(|e| Error::io(path, e))?;
            for (_, content) in read_archive(&data, &path.display().to_string())? {
                texts.add_file(&content);
            }
        }
        Ok(texts)
    }

    /// Texts given directly, for callers that have no archive.
    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        Self {
            texts: pairs
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    fn add_file(&mut self, content: &[u8]) {
        let content = String::from_utf8_lossy(content);
        for line in content.lines() {
            let line = line.trim_start_matches('\u{feff}');
            if let Some((tag, text)) = line.split_once('=') {
                let tag = tag.trim();
                if !tag.is_empty() {
                    self.texts.insert(tag.to_string(), clean(text));
                }
            }
        }
    }

    /// The text of a tag.
    pub fn get(&self, tag: &str) -> Option<&str> {
        self.texts.get(tag).map(String::as_str)
    }

    /// Number of known tags.
    pub fn len(&self) -> usize {
        self.texts.len()
    }

    /// True when no tag is known.
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }
}

/// Removes the game's markup: colour codes (`^k`, `{^E}`) and gender markers (`[ms]`).
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.trim().chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '^' => {
                chars.next();
            }
            '{' | '}' => {}
            '[' => {
                let mut marker = String::new();
                let mut closed = false;
                for m in chars.by_ref() {
                    if m == ']' {
                        closed = true;
                        break;
                    }
                    marker.push(m);
                }
                let is_gender = closed && marker.len() <= 2 && marker.chars().all(|m| m.is_ascii_lowercase());
                if !is_gender {
                    out.push('[');
                    out.push_str(&marker);
                    if closed {
                        out.push(']');
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out.trim().to_string()
}

/// All files of an archive as (name, content).
pub fn read_archive(data: &[u8], label: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let mut cursor = Cursor::new(data, label);
    let magic = cursor.u32()?;
    let version = cursor.u32()?;
    if magic != MAGIC || version != 3 {
        return Err(Error::format(label, "not a version 3 archive"));
    }
    let file_count = cursor.usize()?;
    let _part_count = cursor.usize()?;
    let part_table_size = cursor.usize()?;
    let string_table_size = cursor.usize()?;
    let part_table = cursor.usize()?;
    let string_table = part_table.saturating_add(part_table_size);

    cursor.seek(string_table.saturating_add(string_table_size))?;
    let mut files = Vec::with_capacity(file_count.min(data.len() / 44));
    // LZ4 makes of a byte 255 at most: more than that for the whole file is
    // a damaged table that reads the same part again and again.
    let most = data.len().saturating_mul(LZ4_MOST);
    let mut total = 0usize;
    for _ in 0..file_count {
        let kind = cursor.u32()?;
        let _offset = cursor.u32()?;
        let _compressed = cursor.u32()?;
        let decompressed = cursor.usize()?;
        cursor.bytes(12)?;
        let parts = cursor.usize()?;
        let first_part = cursor.usize()?;
        let name_len = cursor.usize()?;
        let name_offset = cursor.usize()?;
        if kind == 0 || parts == 0 {
            continue;
        }

        let mut name = Cursor::new(data, label);
        name.seek(string_table.saturating_add(name_offset))?;
        let name = String::from_utf8_lossy(name.bytes(name_len)?).into_owned();

        let mut content = Vec::with_capacity(decompressed.min(data.len().saturating_mul(16)));
        for part in first_part..first_part.saturating_add(parts) {
            let mut header = Cursor::new(data, label);
            header.seek(part_table.saturating_add(part.saturating_mul(PART_SIZE)))?;
            let offset = header.usize()?;
            let compressed = header.usize()?;
            let size = header.usize()?;
            total = total.saturating_add(size);
            if total > most {
                return Err(Error::format(label, format!("{name} is larger than it can be")));
            }
            let mut body = Cursor::new(data, label);
            body.seek(offset)?;
            let bytes = body.bytes(compressed)?;
            if compressed == size {
                content.extend_from_slice(bytes);
            } else {
                let plain = unpack(bytes, size)
                    .map_err(|e| Error::format(label, format!("cannot decompress {name}: {e}")))?;
                content.extend(plain);
            }
        }
        files.push((name, content));
    }
    Ok(files)
}

/// The first `len` bytes of one file of an archive, read from disk without
/// loading the archive: level archives are several gigabytes large. The file
/// is named by the end of its path; `None` when the archive has no such file.
pub fn read_start(path: &Path, name_end: &str, len: usize) -> Result<Option<Vec<u8>>> {
    let mut content = Vec::new();
    let found = read_pieces(path, name_end, |piece| {
        content.extend_from_slice(piece);
        content.len() < len
    })?;
    content.truncate(len);
    Ok(found.then_some(content))
}

/// One file of an archive piece by piece, as the archive stores it, read
/// from disk without loading the archive or the file as a whole. `each`
/// gets the pieces in their order and says whether it wants the next.
/// The file is named by the end of its path; false when the archive has
/// no such file.
pub fn read_pieces(path: &Path, name_end: &str, mut each: impl FnMut(&[u8]) -> bool) -> Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let label = path.display().to_string();
    let io = |e| Error::io(path, e);
    let mut file = std::fs::File::open(path).map_err(io)?;
    let length = file.metadata().map_err(io)?.len();
    let mut head = [0u8; 28];
    file.read_exact(&mut head).map_err(io)?;
    let mut cursor = Cursor::new(&head, &label);
    let magic = cursor.u32()?;
    let version = cursor.u32()?;
    if magic != MAGIC || version != 3 {
        return Err(Error::format(label, "not a version 3 archive"));
    }
    let file_count = cursor.usize()?;
    let _part_count = cursor.usize()?;
    let part_table_size = cursor.usize()?;
    let string_table_size = cursor.usize()?;
    let part_table = cursor.usize()?;

    // The tables sit behind the content, at the end of the archive.
    let mut tables = Vec::new();
    file.seek(SeekFrom::Start(part_table as u64)).map_err(io)?;
    file.read_to_end(&mut tables).map_err(io)?;
    let strings = part_table_size;
    let mut entries = Cursor::new(&tables, &label);
    entries.seek(strings.saturating_add(string_table_size))?;
    for _ in 0..file_count {
        let kind = entries.u32()?;
        entries.bytes(24)?;
        let parts = entries.usize()?;
        let first_part = entries.usize()?;
        let name_len = entries.usize()?;
        let name_offset = entries.usize()?;
        if kind == 0 || parts == 0 {
            continue;
        }
        let mut name = Cursor::new(&tables, &label);
        name.seek(strings.saturating_add(name_offset))?;
        let name = String::from_utf8_lossy(name.bytes(name_len)?).to_lowercase();
        if !name.ends_with(name_end) {
            continue;
        }
        for part in first_part..first_part.saturating_add(parts) {
            let mut header = Cursor::new(&tables, &label);
            header.seek(part.saturating_mul(PART_SIZE))?;
            let offset = header.usize()?;
            let compressed = header.usize()?;
            let size = header.usize()?;
            if (offset as u64).saturating_add(compressed as u64) > length {
                return Err(Error::format(
                    label,
                    format!("{name} runs past the end of the file"),
                ));
            }
            let mut bytes = vec![0u8; compressed];
            file.seek(SeekFrom::Start(offset as u64)).map_err(io)?;
            file.read_exact(&mut bytes).map_err(io)?;
            let more = if compressed == size {
                each(&bytes)
            } else {
                let plain = unpack(&bytes, size)
                    .map_err(|e| Error::format(label.clone(), format!("cannot decompress {name}: {e}")))?;
                each(&plain)
            };
            if !more {
                break;
            }
        }
        return Ok(true);
    }
    Ok(false)
}
