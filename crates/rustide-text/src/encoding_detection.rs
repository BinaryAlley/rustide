//! The [`EncodingDetection`] type.

use crate::{DecodedText, TextEncoding, TextError};

/// How the encoding of a file is found that does not say it with a signature (ENCODING-001 to ENCODING-005).
///
/// The default takes every file as UTF-8 and refuses the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EncodingDetection {
    /// The encoding that the operating system is set up for: UTF-8 or a code page.
    system: TextEncoding,
    /// Whether a file whose bytes are valid UTF-8 is taken as UTF-8, whatever the system has.
    detects_utf8: bool,
}

impl Default for EncodingDetection {
    fn default() -> Self {
        Self::new(TextEncoding::Utf8, true)
    }
}

impl EncodingDetection {
    /// Creates the detection for an operating system with the encoding `system`, from [`TextEncoding::of_code_page`]. With `detects_utf8` a file is looked at
    /// to find out whether it is UTF-8.
    pub const fn new(system: TextEncoding, detects_utf8: bool) -> Self {
        Self { system, detects_utf8 }
    }

    /// Returns the detection with the other choice about UTF-8.
    #[must_use]
    pub const fn switched(self) -> Self {
        Self { detects_utf8: !self.detects_utf8, ..self }
    }

    /// Reads `bytes`, which are a whole file, as text.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::InvalidUtf8`], [`TextError::InvalidUtf16`] or [`TextError::NotInCodePage`] when they are not text in the encoding that was found.
    pub fn decode(self, bytes: &[u8]) -> Result<DecodedText, TextError> {
        if let Some(decoded) = TextEncoding::decode_signed(bytes) {
            return decoded;
        }
        let as_utf8 = || TextEncoding::decode_utf8(bytes);
        match self.system {
            // A file with a zero byte is most likely no text, and every byte would be a character in most code pages (ENCODING-005).
            TextEncoding::CodePage(code_page) if !bytes.contains(&0) => {
                let detected = if self.detects_utf8 { as_utf8().ok() } else { None };
                detected.map_or_else(|| Ok(DecodedText { text: code_page.decode(bytes)?, encoding: self.system }), Ok)
            }
            TextEncoding::CodePage(_)
            | TextEncoding::Utf8
            | TextEncoding::Utf8WithByteOrderMark
            | TextEncoding::Utf16LittleEndian
            | TextEncoding::Utf16BigEndian => as_utf8(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/encoding_detection.rs"]
mod tests;
