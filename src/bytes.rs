//! A bounds-checked little-endian reader over a byte slice.

use crate::{Error, Result};

/// The little-endian number at `at`; `None` when the data ends before it does.
pub(crate) fn number_at(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..)?.first_chunk().copied().map(u32::from_le_bytes)
}

/// The sixteen bytes of an id at `at`; `None` when the data ends before.
pub(crate) fn id_at(data: &[u8], at: usize) -> Option<[u8; 16]> {
    data.get(at..)?.first_chunk().copied()
}

/// Every record name in `data` that starts with `start`, whatever its case,
/// with the id of its object and the place behind the name. In front of a
/// name stand the id, sixteen bytes, and the length of the name.
pub(crate) fn named_objects(data: &[u8], start: &[u8]) -> Vec<([u8; 16], String, usize)> {
    let mut found = Vec::new();
    let mut from = 20usize;
    while let Some(hit) = data.get(from..).and_then(|rest| {
        rest.windows(start.len().max(1))
            .position(|window| window.eq_ignore_ascii_case(start))
    }) {
        let at = from.saturating_add(hit);
        from = at.saturating_add(start.len().max(1));
        let object = || {
            let len = number_at(data, at.checked_sub(4)?)? as usize;
            let end = at.checked_add(len)?;
            let name = data.get(at..end)?;
            (len <= 200 && name.ends_with(b".dbr")).then_some(())?;
            let id = id_at(data, at.checked_sub(20)?)?;
            Some((id, String::from_utf8_lossy(name).to_lowercase(), end))
        };
        found.extend(object());
    }
    found
}

/// Reads little-endian values from a slice and reports the file name on overrun.
pub(crate) struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
    file: &'a str,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(data: &'a [u8], file: &'a str) -> Self {
        Self { data, pos: 0, file }
    }

    pub(crate) fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub(crate) fn seek(&mut self, pos: usize) -> Result<()> {
        if pos > self.data.len() {
            return Err(Error::format(
                self.file,
                format!("offset {pos} is outside the file"),
            ));
        }
        self.pos = pos;
        Ok(())
    }

    pub(crate) fn bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let slice = self
            .data
            .get(self.pos..self.pos.saturating_add(len))
            .ok_or_else(|| Error::format(self.file, format!("unexpected end at offset {}", self.pos)))?;
        self.pos = self.pos.saturating_add(len);
        Ok(slice)
    }

    pub(crate) fn u16(&mut self) -> Result<u16> {
        let bytes = self.bytes(2)?;
        Ok(bytes.first_chunk().copied().map_or(0, u16::from_le_bytes))
    }

    pub(crate) fn u32(&mut self) -> Result<u32> {
        Ok(number_at(self.bytes(4)?, 0).unwrap_or(0))
    }

    pub(crate) fn usize(&mut self) -> Result<usize> {
        Ok(self.u32()? as usize)
    }

    /// A string with a 32-bit length in front.
    pub(crate) fn string(&mut self) -> Result<String> {
        let len = self.usize()?;
        Ok(String::from_utf8_lossy(self.bytes(len)?).into_owned())
    }
}
