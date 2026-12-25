//! The [`CodePage`] type.

use encoding_rs::{
    BIG5, EUC_KR, EncoderResult, Encoding, GBK, SHIFT_JIS, UTF_8, WINDOWS_874, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252, WINDOWS_1253, WINDOWS_1254,
    WINDOWS_1255, WINDOWS_1256, WINDOWS_1257, WINDOWS_1258,
};

use crate::{LineIndex, TextError};

/// An encoding from before Unicode that Windows can be set up for. It has the characters of some languages only, and a file does not say that it is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CodePage(&'static Encoding);

impl CodePage {
    /// Returns the code page that Windows gives the number `number`, or `None` for one that Rustide does not know, and for UTF-8.
    pub(crate) fn of_number(number: u32) -> Option<Self> {
        let encoding = match number {
            874 => WINDOWS_874,
            932 => SHIFT_JIS,
            936 => GBK,
            949 => EUC_KR,
            950 => BIG5,
            1250 => WINDOWS_1250,
            1251 => WINDOWS_1251,
            1252 => WINDOWS_1252,
            1253 => WINDOWS_1253,
            1254 => WINDOWS_1254,
            1255 => WINDOWS_1255,
            1256 => WINDOWS_1256,
            1257 => WINDOWS_1257,
            1258 => WINDOWS_1258,
            _ => return None,
        };
        Some(Self(encoding))
    }

    /// Returns the encoding that `label` names in an XML declaration, such as "iso-8859-1", or `None` for one that is not known, for UTF-8, and for those in
    /// which the declaration itself could not be read as ASCII.
    pub(crate) fn of_label(label: &str) -> Option<Self> {
        Encoding::for_label(label.as_bytes()).filter(|encoding| encoding.is_ascii_compatible() && *encoding != UTF_8).map(Self)
    }

    /// Returns its name, such as "windows-1252".
    pub(crate) fn name(self) -> &'static str {
        self.0.name()
    }

    /// Reads `bytes` as text.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::NotInCodePage`] when some of them stand for nothing, or when writing the text would not give the same bytes (ENCODING-004).
    pub(crate) fn decode(self, bytes: &[u8]) -> Result<String, TextError> {
        self.0
            .decode_without_bom_handling_and_without_replacement(bytes)
            .filter(|text| self.bytes_of(text).is_ok_and(|written| written == bytes))
            .map(String::from)
            .ok_or_else(|| TextError::NotInCodePage { encoding: self.name() })
    }

    /// Returns `text` as bytes.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::MissingCharacter`] for the first character that the code page does not have (ENCODING-011).
    pub(crate) fn encode(self, text: &str) -> Result<Vec<u8>, TextError> {
        let bytes = self.bytes_of(text).map_err(|character| self.missing(text, character))?;
        // The tables write a few characters as similar ones, which would change the text without a word.
        let read = self.0.decode_without_bom_handling_and_without_replacement(&bytes).unwrap_or_default();
        let mut characters = read.chars();
        match text.chars().find(|character| characters.next() != Some(*character)) {
            Some(replaced) => Err(self.missing(text, replaced)),
            None => Ok(bytes),
        }
    }

    /// Returns the bytes that the tables have for `text`.
    ///
    /// # Errors
    ///
    /// Returns the first character that they do not have.
    fn bytes_of(self, text: &str) -> Result<Vec<u8>, char> {
        let mut encoder = self.0.new_encoder();
        let mut bytes = Vec::new();
        let mut rest = text;
        loop {
            // The length is only `None` for a text that no memory could hold.
            bytes.reserve(encoder.max_buffer_length_from_utf8_without_replacement(rest.len()).unwrap_or(rest.len()));
            let (result, read) = encoder.encode_from_utf8_to_vec_without_replacement(rest, &mut bytes, true);
            match result {
                EncoderResult::InputEmpty => return Ok(bytes),
                EncoderResult::OutputFull => rest = rest.get(read..).unwrap_or_default(),
                EncoderResult::Unmappable(character) => return Err(character),
            }
        }
    }

    /// Returns the error for `character`, which the code page does not have, with its first line in `text`.
    fn missing(self, text: &str, character: char) -> TextError {
        let before = text.split(character).next().unwrap_or_default();
        let breaks = before.matches(['\n', '\r']).count().saturating_sub(before.matches("\r\n").count());
        TextError::MissingCharacter { character, line: LineIndex::new(breaks), encoding: self.name() }
    }
}
