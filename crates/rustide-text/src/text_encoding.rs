//! The [`TextEncoding`] type.

use crate::{ByteOffset, TextError};

/// How a text file's characters are stored as bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextEncoding {
    /// UTF-8 with no byte order mark.
    Utf8,
    /// UTF-8 starting with a byte order mark.
    Utf8WithByteOrderMark,
    /// UTF-16, little-endian, starting with a byte order mark.
    Utf16LittleEndian,
    /// UTF-16, big-endian, starting with a byte order mark.
    Utf16BigEndian,
}

impl TextEncoding {
    /// Returns the name editors show for it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8WithByteOrderMark => "UTF-8 with BOM",
            Self::Utf16LittleEndian => "UTF-16 LE",
            Self::Utf16BigEndian => "UTF-16 BE",
        }
    }

    /// Reads `bytes` as text, finding the encoding from the byte order mark, or UTF-8 without one.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::InvalidUtf8`] or [`TextError::InvalidUtf16`] when the bytes are not text in that encoding.
    pub fn decode(bytes: &[u8]) -> Result<DecodedText, TextError> {
        if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
            return Ok(DecodedText { text: utf8(rest, 3)?, encoding: Self::Utf8WithByteOrderMark });
        }
        if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
            return Ok(DecodedText { text: utf16(rest, u16::from_le_bytes)?, encoding: Self::Utf16LittleEndian });
        }
        if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
            return Ok(DecodedText { text: utf16(rest, u16::from_be_bytes)?, encoding: Self::Utf16BigEndian });
        }
        Ok(DecodedText { text: utf8(bytes, 0)?, encoding: Self::Utf8 })
    }

    /// Returns `text` as bytes in this encoding, with its byte order mark.
    pub fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Self::Utf8 => text.as_bytes().to_vec(),
            Self::Utf8WithByteOrderMark => [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat(),
            Self::Utf16LittleEndian => [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
            Self::Utf16BigEndian => [0xFE, 0xFF].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect(),
        }
    }
}

/// A file's text and the encoding it was read in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedText {
    /// The text.
    pub text: String,
    /// The encoding the bytes were in, which saving keeps.
    pub encoding: TextEncoding,
}

/// Reads `bytes` as UTF-8; `skipped` bytes came before them in the file.
fn utf8(bytes: &[u8], skipped: usize) -> Result<String, TextError> {
    String::from_utf8(bytes.to_vec())
        .map_err(|error| TextError::InvalidUtf8 { offset: ByteOffset::new(error.utf8_error().valid_up_to().saturating_add(skipped)) })
}

/// Reads `bytes` as UTF-16 code units made by `to_unit` from byte pairs.
fn utf16(bytes: &[u8], to_unit: fn([u8; 2]) -> u16) -> Result<String, TextError> {
    let (pairs, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(TextError::InvalidUtf16);
    }
    char::decode_utf16(pairs.iter().map(|pair| to_unit(*pair))).collect::<Result<String, _>>().map_err(|_| TextError::InvalidUtf16)
}

#[cfg(test)]
#[path = "../tests/unit/text_encoding.rs"]
mod tests;
