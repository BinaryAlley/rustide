//! The [`TextEncoding`] type.

use crate::{ByteOffset, CodePage, EncodingDetection, TextError, TextSnapshot};

/// The signature of UTF-8, which some programs write at the start of a file.
const UTF8_MARK: [u8; 3] = [0xEF, 0xBB, 0xBF];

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
    /// The code page that a computer is set up for, which a file does not say.
    CodePage(CodePage),
}

impl TextEncoding {
    /// Returns the encoding of an operating system whose active code page has the number `number`: UTF-8 for its number and for those that Rustide does not
    /// know.
    pub fn of_code_page(number: u32) -> Self {
        CodePage::of_number(number).map_or(Self::Utf8, Self::CodePage)
    }

    /// Returns the encoding whose [`Self::name`] is `name`, or `None` when there is none.
    pub fn of_name(name: &str) -> Option<Self> {
        let marked = [Self::Utf8, Self::Utf8WithByteOrderMark, Self::Utf16LittleEndian, Self::Utf16BigEndian];
        marked.into_iter().chain(CodePage::of_label(name).map(Self::CodePage)).find(|encoding| encoding.name() == name)
    }

    /// Returns the name editors show for it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8WithByteOrderMark => "UTF-8 with BOM",
            Self::Utf16LittleEndian => "UTF-16 LE",
            Self::Utf16BigEndian => "UTF-16 BE",
            Self::CodePage(code_page) => code_page.name(),
        }
    }

    /// Reads `bytes` as text, finding the encoding from the byte order mark, or UTF-8 without one. For the user's own files [`EncodingDetection::decode`]
    /// does it, which knows the encoding of the system and the user's choice.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::InvalidUtf8`] or [`TextError::InvalidUtf16`] when the bytes are not text in that encoding.
    pub fn decode(bytes: &[u8]) -> Result<DecodedText, TextError> {
        EncodingDetection::default().decode(bytes)
    }

    /// Reads `bytes` as text when a byte order mark says their encoding, and returns `None` when there is none.
    pub(crate) fn decode_signed(bytes: &[u8]) -> Option<Result<DecodedText, TextError>> {
        let (text, encoding) = if let Some(rest) = bytes.strip_prefix(&UTF8_MARK) {
            (utf8(rest, UTF8_MARK.len()), Self::Utf8WithByteOrderMark)
        } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
            (utf16(rest, u16::from_le_bytes), Self::Utf16LittleEndian)
        } else {
            (utf16(bytes.strip_prefix(&[0xFE, 0xFF])?, u16::from_be_bytes), Self::Utf16BigEndian)
        };
        Some(text.map(|read| DecodedText { text: read, encoding }))
    }

    /// Reads `bytes`, which have no byte order mark, as UTF-8.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::InvalidUtf8`] when they are something else.
    pub(crate) fn decode_utf8(bytes: &[u8]) -> Result<DecodedText, TextError> {
        Ok(DecodedText { text: utf8(bytes, 0)?, encoding: Self::Utf8 })
    }

    /// Returns the encoding that a file with `text` in this one gets when lines of a file in `source` come into it. Without a character outside of ASCII the
    /// bytes of a file say nothing of its encoding, so it is that of the lines, unless one of both files is one with a byte order mark (COMPARE-086).
    #[must_use]
    pub fn with_lines_from(self, text: &TextSnapshot, source: Self) -> Self {
        let has_no_mark = |encoding| matches!(encoding, Self::Utf8 | Self::CodePage(_));
        if has_no_mark(self) && has_no_mark(source) && text.is_ascii() { source } else { self }
    }

    /// Returns `text` as bytes in this encoding, with its byte order mark. This is what a file gets.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::MissingCharacter`] when this is a code page that lacks a character of the text (ENCODING-011).
    pub fn try_encode(self, text: &str) -> Result<Vec<u8>, TextError> {
        match self {
            Self::Utf8 => Ok(text.as_bytes().to_vec()),
            Self::Utf8WithByteOrderMark => Ok(marked_utf8(text)),
            Self::Utf16LittleEndian => Ok([0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect()),
            Self::Utf16BigEndian => Ok([0xFE, 0xFF].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect()),
            Self::CodePage(code_page) => code_page.encode(text),
        }
    }

    /// Returns `text` as bytes in this encoding, as [`Self::try_encode`] does, or as UTF-8 with its byte order mark when a character is missing in it. This is
    /// for bytes that do not go into a file of the user, which would change its encoding.
    pub fn encode(self, text: &str) -> Vec<u8> {
        self.try_encode(text).unwrap_or_else(|_| marked_utf8(text))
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

/// Returns `text` as UTF-8 with its byte order mark.
fn marked_utf8(text: &str) -> Vec<u8> {
    [&UTF8_MARK, text.as_bytes()].concat()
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
