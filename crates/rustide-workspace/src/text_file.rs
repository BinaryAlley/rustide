//! The [`TextFile`] type.

use std::{
    fs::{self, File},
    io::{self, Read as _},
    path::Path,
};

use rustide_text::{EncodingDetection, LineEnding, TextEdit, TextEncoding, apply_edits};

use crate::{FileFingerprint, KnownText, SolutionSaves, TextFileError};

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
    /// Reads the file at `path`, whose format says that it is UTF-8 unless a signature says otherwise, such as a project. The user's own files are read with
    /// [`Self::read_as`].
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unreadable`] when the file cannot be read, and [`TextFileError::NotText`] when its
    /// bytes are not text.
    pub fn read(path: &Path) -> Result<Self, TextFileError> {
        Self::read_as(path, EncodingDetection::default())
    }

    /// Reads the file at `path`, whose encoding `detection` finds (ENCODING-001 to ENCODING-005), unless its format says it (ENCODING-021).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::read`] returns.
    pub fn read_as(path: &Path, detection: EncodingDetection) -> Result<Self, TextFileError> {
        Self::read_marked(path, detection).map(|(file, _)| file)
    }

    /// Reads the file at `path` as [`Self::read_as`] does, but only a file, and only one that has at most `most_bytes`, however many it says it has.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::TooLarge`] when it has more, and what [`Self::read`] returns.
    pub fn read_limited(path: &Path, detection: EncodingDetection, most_bytes: u64) -> Result<Self, TextFileError> {
        let unreadable = |error: io::Error| TextFileError::Unreadable { path: path.to_path_buf(), reason: error.to_string() };
        // A pipe or a device could answer never or without an end.
        if !path.metadata().map_err(unreadable)?.is_file() {
            return Err(TextFileError::Unreadable { path: path.to_path_buf(), reason: "it is not a file".to_owned() });
        }
        let mut bytes = Vec::new();
        let limit = most_bytes.saturating_add(1);
        let count = File::open(path).and_then(|file| file.take(limit).read_to_end(&mut bytes)).map_err(unreadable)?;
        if u64::try_from(count).unwrap_or(u64::MAX) > most_bytes {
            return Err(TextFileError::TooLarge { path: path.to_path_buf(), most_bytes });
        }
        Self::decode(path, &bytes, detection)
    }

    /// Reads the file at `path` as [`Self::read_as`] does, and returns the fingerprint of what it holds too, by which [`SolutionSaves::save`] knows later
    /// whether another program has changed the file.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::read`] returns.
    pub fn read_marked(path: &Path, detection: EncodingDetection) -> Result<(Self, FileFingerprint), TextFileError> {
        let bytes = bytes_of(path)?;
        Ok((Self::decode(path, &bytes, detection)?, FileFingerprint::of(&bytes)))
    }

    /// Reads the file at `path`, which holds `expected`, as [`Self::read_as`] does, and returns its bytes too. When it holds another text, it is read with the
    /// other choice about detecting UTF-8 as well, since the user may have changed that after the text was found (ENCODING-022).
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Changed`] when it holds another text either way, and what [`Self::read`] returns.
    pub(crate) fn read_expected(path: &Path, detection: EncodingDetection, expected: &KnownText) -> Result<(Self, Vec<u8>), TextFileError> {
        let bytes = bytes_of(path)?;
        let read = |way: EncodingDetection| Self::decode(path, &bytes, way);
        let found = [detection, detection.switched()].into_iter().filter_map(|way| read(way).ok()).find(|file| expected.is(&file.text));
        if let Some(file) = found {
            return Ok((file, bytes));
        }
        read(detection)?;
        Err(TextFileError::Changed { path: path.to_path_buf() })
    }

    /// Reads `bytes`, which are those of the file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::NotText`] when they are not text.
    pub(crate) fn decode(path: &Path, bytes: &[u8], detection: EncodingDetection) -> Result<Self, TextFileError> {
        let decoded = detection.decode_file(path, bytes).map_err(|source| TextFileError::NotText { path: path.to_path_buf(), source })?;
        let line_ending = LineEnding::detect(&decoded.text);
        Ok(Self { text: decoded.text, encoding: decoded.encoding, line_ending })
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

    /// Checks that the file at `path` holds the text `expected`, as [`SolutionSaves::check`] does it without a solution.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Changed`] when it holds another one, and what [`Self::read`] returns.
    pub fn check(path: &Path, expected: &KnownText) -> Result<(), TextFileError> {
        SolutionSaves::default().check(path, expected)
    }
}

/// Returns the bytes of the file at `path`.
///
/// # Errors
///
/// Returns [`TextFileError::Unreadable`] when it cannot be read.
fn bytes_of(path: &Path) -> Result<Vec<u8>, TextFileError> {
    fs::read(path).map_err(|error| TextFileError::Unreadable { path: path.to_path_buf(), reason: error.to_string() })
}

#[cfg(test)]
#[path = "../tests/unit/text_file.rs"]
mod tests;
