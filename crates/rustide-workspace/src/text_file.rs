//! The [`TextFile`] type.

use std::{fs, path::Path};

use rustide_platform::write_whole_file;
use rustide_text::{LineEnding, TextEdit, TextEncoding, apply_edits};

use crate::{KnownText, TextFileError};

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

/// One of the changes that [`TextFile::change`] makes to a file.
#[derive(Debug, Clone, Copy)]
pub struct FileChange<'change> {
    /// The text that the file has to hold before it.
    pub expected: &'change KnownText,
    /// The edits, in that text.
    pub edits: &'change [TextEdit],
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

    /// Makes `changes`, one after another, to the file at `path`, which is written once, as [`Self::write`] does it. A file that does not hold the text that
    /// each change expects is left alone, so that nothing is lost that another program has written.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Changed`] when the file holds another text, and what [`Self::read`] and [`Self::write`] return. Then it is as it was.
    pub fn change(path: &Path, changes: &[FileChange<'_>]) -> Result<(), TextFileError> {
        let file = Self::read(path)?;
        let refusal = || TextFileError::Changed { path: path.to_path_buf() };
        let mut text = file.text;
        for change in changes {
            if !change.expected.is(&text) {
                return Err(refusal());
            }
            text = apply_edits(&text, change.edits).map_err(|_| refusal())?;
        }
        if changes.is_empty() { Ok(()) } else { Self::write(path, &text, file.encoding) }
    }

    /// Checks that the file at `path` holds the text `expected`.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Changed`] when it holds another one, and what [`Self::read`] returns.
    pub fn check(path: &Path, expected: &KnownText) -> Result<(), TextFileError> {
        if expected.is(&Self::read(path)?.text) { Ok(()) } else { Err(TextFileError::Changed { path: path.to_path_buf() }) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_file.rs"]
mod tests;
