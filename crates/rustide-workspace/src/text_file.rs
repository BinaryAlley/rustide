//! The [`TextFile`] type.

use std::{fs, path::Path};

use rustide_platform::write_whole_file;
use rustide_text::{LineEnding, TextEncoding};

use crate::TextFileError;

/// A text file as read from disk: its text, and the encoding and line ending that saving keeps.
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule
/// 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextFile {
    /// The text, with its line breaks as they are in the file.
    pub text: String,
    /// The encoding the file was in.
    pub encoding: TextEncoding,
    /// The file's line ending, the one new lines get; `None` when it has a single line.
    pub line_ending: Option<LineEnding>,
}

impl TextFile {
    /// Reads the file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unreadable`] when the file cannot be read, and [`TextFileError::NotText`] when its
    /// bytes are not text.
    pub fn read(path: &Path) -> Result<Self, TextFileError> {
        let bytes = fs::read(path).map_err(|error| TextFileError::Unreadable { path: path.to_path_buf(), reason: error.to_string() })?;
        let decoded = TextEncoding::decode(&bytes).map_err(|source| TextFileError::NotText { path: path.to_path_buf(), source })?;
        let line_ending = LineEnding::detect(&decoded.text);
        Ok(Self { text: decoded.text, encoding: decoded.encoding, line_ending })
    }

    /// Writes `text` to the file at `path` in `encoding`, or creates it. Only the text changes: [`write_whole_file`] says what that means for a save that
    /// fails, for links and for the rights and attributes of the file (FILECMD-038).
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unwritable`] when the file cannot be written. Then it is as it was.
    pub fn write(path: &Path, text: &str, encoding: TextEncoding) -> Result<(), TextFileError> {
        write_whole_file(path, &encoding.encode(text)).map_err(|error| TextFileError::Unwritable { path: path.to_path_buf(), reason: error.to_string() })
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_file.rs"]
mod tests;
