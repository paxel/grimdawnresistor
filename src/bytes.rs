//! A bounds-checked little-endian reader over a byte slice.

use crate::{Error, Result};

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
        self.data.len() - self.pos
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
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| Error::format(self.file, format!("unexpected end at offset {}", self.pos)))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    pub(crate) fn u16(&mut self) -> Result<u16> {
        let b = self.bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub(crate) fn u32(&mut self) -> Result<u32> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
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
