//! The [`TextFile`] type.

use std::{fs, path::Path};

use rustide_text::{LineEnding, TextEdit, TextEncoding, apply_edits};

use crate::{KnownText, SolutionSaves, TextFileError};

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

/// One of the changes that [`SolutionSaves::change`] makes to a file.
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
        Self::read_with_bytes(path).map(|(file, _)| file)
    }

    /// Reads the file at `path` as [`Self::read`] does, and returns its bytes too.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::read`] returns.
    pub(crate) fn read_with_bytes(path: &Path) -> Result<(Self, Vec<u8>), TextFileError> {
        let bytes = fs::read(path).map_err(|error| TextFileError::Unreadable { path: path.to_path_buf(), reason: error.to_string() })?;
        let decoded = TextEncoding::decode(&bytes).map_err(|source| TextFileError::NotText { path: path.to_path_buf(), source })?;
        let line_ending = LineEnding::detect(&decoded.text);
        Ok((Self { text: decoded.text, encoding: decoded.encoding, line_ending }, bytes))
    }

    /// Writes `text` to the file at `path` in `encoding`, or creates it, as [`SolutionSaves::write`] does it without a solution.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unwritable`] when the file cannot be written. Then it is as it was.
    pub fn write(path: &Path, text: &str, encoding: TextEncoding) -> Result<(), TextFileError> {
        SolutionSaves::default().write(path, text, encoding)
    }

    /// Makes `changes`, one after another, to the file at `path`, as [`SolutionSaves::change`] does it without a solution.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Changed`] when the file holds another text, and what [`Self::read`] and [`Self::write`] return. Then it is as it was.
    pub fn change(path: &Path, changes: &[FileChange<'_>]) -> Result<(), TextFileError> {
        SolutionSaves::default().change(path, changes)
    }

    /// Returns the file, which was read from `path`, with `changes` made to its text, one after another.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Changed`] when it does not hold the text that one of them expects.
    pub(crate) fn with_changes(self, path: &Path, changes: &[FileChange<'_>]) -> Result<Self, TextFileError> {
        let refusal = || TextFileError::Changed { path: path.to_path_buf() };
        let mut text = self.text;
        for change in changes {
            if !change.expected.is(&text) {
                return Err(refusal());
            }
            text = apply_edits(&text, change.edits).map_err(|_| refusal())?;
        }
        Ok(Self { text, ..self })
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
