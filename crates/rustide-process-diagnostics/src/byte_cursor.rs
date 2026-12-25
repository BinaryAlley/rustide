//! The [`ByteCursor`] type.

use std::{
    char::{REPLACEMENT_CHARACTER, decode_utf16},
    slice::ChunksExact,
};

use crate::trace_end::TraceEnd;

/// How many bytes a number takes at most that is written with seven bits in each byte.
const LONGEST_VARIABLE_NUMBER: u32 = 10;

/// Reads the fields of a piece of what a runtime sent, one after the other, and never past its end.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ByteCursor<'bytes> {
    /// What was not read yet.
    rest: &'bytes [u8],
}

impl<'bytes> ByteCursor<'bytes> {
    /// Creates a cursor at the start of `bytes`.
    pub(crate) const fn new(bytes: &'bytes [u8]) -> Self {
        Self { rest: bytes }
    }

    /// Returns whether everything was read.
    pub(crate) const fn is_at_end(&self) -> bool {
        self.rest.is_empty()
    }

    /// Reads `count` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when there are fewer. The same holds for every other method that reads.
    pub(crate) fn bytes(&mut self, count: usize) -> Result<&'bytes [u8], TraceEnd> {
        let (now, later) = self.rest.split_at_checked(count).ok_or(TraceEnd::Unreadable("something is cut off"))?;
        self.rest = later;
        Ok(now)
    }

    /// Reads `count` entries of `entry_length` bytes each, which is not 0. Takes no memory for them.
    pub(crate) fn entries(&mut self, count: u32, entry_length: usize) -> Result<ChunksExact<'bytes, u8>, TraceEnd> {
        let length = usize::try_from(count).ok().and_then(|count| count.checked_mul(entry_length)).ok_or(TraceEnd::Unreadable("something is cut off"))?;
        Ok(self.bytes(length)?.chunks_exact(entry_length.max(1)))
    }

    /// Reads one byte.
    pub(crate) fn byte(&mut self) -> Result<u8, TraceEnd> {
        self.array::<1>().map(|[byte]| byte)
    }

    /// Reads a number of two bytes.
    pub(crate) fn short(&mut self) -> Result<u16, TraceEnd> {
        self.array().map(u16::from_le_bytes)
    }

    /// Reads a number of four bytes.
    pub(crate) fn number(&mut self) -> Result<u32, TraceEnd> {
        self.array().map(u32::from_le_bytes)
    }

    /// Reads a number of eight bytes.
    pub(crate) fn long(&mut self) -> Result<u64, TraceEnd> {
        self.array().map(u64::from_le_bytes)
    }

    /// Reads a number that has seven bits in each byte, the lowest first, and the eighth bit set in every byte but the last.
    pub(crate) fn variable_long(&mut self) -> Result<u64, TraceEnd> {
        let mut value = 0_u64;
        for index in 0..LONGEST_VARIABLE_NUMBER {
            let byte = self.byte()?;
            let bits = u64::from(byte & 0x7F);
            let shift = index * 7;
            if bits.leading_zeros() < shift {
                break;
            }
            value |= bits << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(TraceEnd::Unreadable("a number is too long"))
    }

    /// Reads a number like [`Self::variable_long`] that has to fit into four bytes.
    pub(crate) fn variable_number(&mut self) -> Result<u32, TraceEnd> {
        u32::try_from(self.variable_long()?).map_err(|_| TraceEnd::Unreadable("a number is too large"))
    }

    /// Reads a text in UTF-16 up to the zero at its end.
    pub(crate) fn text(&mut self) -> Result<String, TraceEnd> {
        let mut units = Vec::new();
        loop {
            match self.short()? {
                0 => return Ok(decode_utf16(units).map(|character| character.unwrap_or(REPLACEMENT_CHARACTER)).collect()),
                unit => units.push(unit),
            }
        }
    }

    /// Reads `COUNT` bytes as an array.
    fn array<const COUNT: usize>(&mut self) -> Result<[u8; COUNT], TraceEnd> {
        self.bytes(COUNT)?.try_into().map_err(|_| TraceEnd::Unreadable("something is cut off"))
    }
}

#[cfg(test)]
#[path = "../tests/unit/byte_cursor.rs"]
mod tests;
