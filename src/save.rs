//! The shared layout of savegame files: the byte stream cipher, blocks with
//! checksums and stored items.

use crate::{Error, Result};

/// An item as a savegame stores it: database record names plus seeds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavedItem {
    /// Record of the base item; empty for an empty slot.
    pub base: String,
    pub prefix: String,
    pub suffix: String,
    pub modifier: String,
    /// Record of the illusion; only changes the look.
    pub transmute: String,
    pub seed: u32,
    /// Record of the inserted component.
    pub component: String,
    /// Record of the completion bonus of the component or relic.
    pub component_bonus: String,
    pub component_seed: u32,
    /// Record of the applied augment.
    pub augment: String,
    pub augment_seed: u32,
    /// How many parts of the component are combined.
    pub component_parts: u32,
    /// How many items lie on this spot.
    pub stack: u32,
}

impl SavedItem {
    /// True for the placeholder of an empty equipment slot.
    pub fn is_empty(&self) -> bool {
        self.base.is_empty()
    }
}

/// Reads a savegame: every value is XORed with a running key that the
/// encrypted bytes themselves advance.
pub(crate) struct SaveReader<'a> {
    data: &'a [u8],
    pos: usize,
    state: u32,
    table: [u32; 256],
    file: &'a str,
}

impl<'a> SaveReader<'a> {
    /// Starts reading; the first four bytes are the key.
    pub(crate) fn new(data: &'a [u8], file: &'a str) -> Result<Self> {
        let mut reader = Self {
            data,
            pos: 0,
            state: 0,
            table: [0; 256],
            file,
        };
        let key = reader.raw_u32()? ^ 0x5555_5555;
        reader.state = key;
        let mut value = key;
        for slot in reader.table.iter_mut() {
            value = value.rotate_right(1).wrapping_mul(39_916_801);
            *slot = value;
        }
        Ok(reader)
    }

    fn error(&self, message: impl Into<String>) -> Error {
        Error::format(self.file, message)
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| self.error(format!("unexpected end at offset {}", self.pos)))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn raw_u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn advance(&mut self, encrypted: &[u8]) {
        for byte in encrypted {
            self.state ^= self.table[*byte as usize];
        }
    }

    pub(crate) fn u32(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        let value = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) ^ self.state;
        self.advance(bytes);
        Ok(value)
    }

    pub(crate) fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    pub(crate) fn u8(&mut self) -> Result<u8> {
        let bytes = self.take(1)?;
        let value = bytes[0] ^ (self.state as u8);
        self.advance(bytes);
        Ok(value)
    }

    pub(crate) fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }

    pub(crate) fn bytes(&mut self, len: usize) -> Result<Vec<u8>> {
        if len > self.data.len() - self.pos {
            return Err(self.error(format!("unexpected end at offset {}", self.pos)));
        }
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(self.u8()?);
        }
        Ok(out)
    }

    /// A single-byte string with its length in front.
    pub(crate) fn string(&mut self) -> Result<String> {
        let len = self.u32()? as usize;
        Ok(String::from_utf8_lossy(&self.bytes(len)?).into_owned())
    }

    /// A UTF-16 string with its length in characters in front.
    pub(crate) fn wide_string(&mut self) -> Result<String> {
        let len = self.u32()? as usize;
        let bytes = self.bytes(len.saturating_mul(2))?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }

    /// The checksum that closes the file header and every block.
    pub(crate) fn checksum(&mut self) -> Result<()> {
        let stored = self.raw_u32()?;
        if stored != self.state {
            return Err(self.error(format!("checksum mismatch at offset {}", self.pos - 4)));
        }
        Ok(())
    }

    /// Opens a block: returns its id and the offset where its content ends.
    pub(crate) fn block_start(&mut self) -> Result<(u32, usize)> {
        let id = self.u32()?;
        // The length is encrypted but does not advance the key.
        let len = (self.raw_u32()? ^ self.state) as usize;
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| self.error(format!("block {id} runs past the end of the file")))?;
        Ok((id, end))
    }

    /// Closes a block opened with [`Self::block_start`].
    pub(crate) fn block_end(&mut self, end: usize) -> Result<()> {
        if self.pos != end {
            return Err(self.error(format!(
                "block content ends at offset {} instead of {end}; the savegame layout is not known",
                self.pos
            )));
        }
        self.checksum()
    }

    /// Reads on to the end of a block that holds no blocks itself.
    pub(crate) fn skip_to(&mut self, end: usize) -> Result<()> {
        if end < self.pos {
            return Err(self.error(format!("read past the end of a block at offset {}", self.pos)));
        }
        self.bytes(end - self.pos).map(|_| ())
    }

    pub(crate) fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }

    /// The part of an item that every container stores.
    pub(crate) fn item(&mut self) -> Result<SavedItem> {
        let base = self.string()?;
        let prefix = self.string()?;
        let suffix = self.string()?;
        let modifier = self.string()?;
        let transmute = self.string()?;
        let seed = self.u32()?;
        let component = self.string()?;
        let component_bonus = self.string()?;
        let component_seed = self.u32()?;
        let augment = self.string()?;
        let _unknown = self.u32()?;
        let augment_seed = self.u32()?;
        // Two record names added by a later game version; empty in every savegame seen.
        let _ = self.string()?;
        let _ = self.string()?;
        let component_parts = self.u32()?;
        let stack = self.u32()?;
        let _ = self.u32()?;
        let _ = self.u32()?;
        Ok(SavedItem {
            base,
            prefix,
            suffix,
            modifier,
            transmute,
            seed,
            component,
            component_bonus,
            component_seed,
            augment,
            augment_seed,
            component_parts,
            stack,
        })
    }
}
