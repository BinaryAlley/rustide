//! The [`TextFile`] type.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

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

    /// Writes `text` to `path` in `encoding`. The bytes go to a new file next to it first, which then replaces the
    /// file, so a failed save never leaves a half-written file behind. The new file is on the disk before it takes the
    /// old one's place, so neither does a power failure right after the save.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unwritable`] when the file cannot be written.
    pub fn write(path: &Path, text: &str, encoding: TextEncoding) -> Result<(), TextFileError> {
        let unwritable = |error: io::Error| TextFileError::Unwritable { path: path.to_path_buf(), reason: error.to_string() };
        let temporary = temporary_path(path);
        File::create(&temporary)
            .and_then(|mut file| {
                file.write_all(&encoding.encode(text))?;
                file.sync_all()
            })
            .map_err(unwritable)?;
        fs::rename(&temporary, path).map_err(|error| {
            if let Err(cleanup) = fs::remove_file(&temporary) {
                tracing::warn!(%cleanup, ?temporary, "a temporary save file could not be removed");
            }
            unwritable(error)
        })
    }
}

/// Returns the path of the temporary file a save of `path` writes first.
fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map_or_else(Default::default, ToOwned::to_owned);
    name.push(".rustide-save");
    path.with_file_name(name)
}

#[cfg(test)]
#[path = "../tests/unit/text_file.rs"]
mod tests;
