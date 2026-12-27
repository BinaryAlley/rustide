//! The [`FileToChange`] and [`ExpectedText`] types.

use std::path::{Path, PathBuf};

use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_platform::{PathMap, plain_path_on_disk};
use rustide_text::{ByteOffset, ReversibleEdits, TextEdit, TextSnapshot, TextVersion};
use sha2::{Digest as _, Sha256};

use crate::{FileEditsError, state_key::hexadecimal};

/// How many files one answer of the language host may change (RENAME-027).
const MAXIMUM_FILE_COUNT: usize = 10_000;

/// How many edits one answer of the language host may have in all its files (RENAME-027).
const MAXIMUM_EDIT_COUNT: usize = 100_000;

/// How many hexadecimal digits a SHA-256 has.
const HASH_LENGTH: usize = 64;

/// A file that an answer of the language host changes, once it is known that the answer can be used (RENAME-030, RENAME-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileToChange {
    /// Its path, written plainly.
    path: PathBuf,
    /// The text that the edits are for.
    expected: ExpectedText,
    /// The edits, whose places nobody has looked at yet.
    edits: Vec<DocumentChange>,
}

impl FileToChange {
    /// Checks everything in `files` that can be checked without their texts, and returns them in the same order. This can ask the disk how a path is written
    /// plainly, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the answer cannot be used as a whole: it is over a limit, a path is not absolute or comes twice in any spelling, or it does not say for
    /// which text the edits of a file are.
    pub fn check_all(files: Vec<FileEdits>) -> Result<Vec<Self>, FileEditsError> {
        if files.len() > MAXIMUM_FILE_COUNT {
            return Err(FileEditsError::TooManyFiles { count: files.len() });
        }
        let count = files.iter().fold(0_usize, |count, file| count.saturating_add(file.edits.len()));
        if count > MAXIMUM_EDIT_COUNT {
            return Err(FileEditsError::TooManyEdits { count });
        }
        let mut known = PathMap::default();
        files.into_iter().map(|file| Self::check(file, &mut known)).collect()
    }

    /// Returns the path of the file, written plainly.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns which text the edits are for.
    pub const fn expected(&self) -> &ExpectedText {
        &self.expected
    }

    /// Returns whether there is nothing to change.
    pub const fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    /// Returns whether `other` has the same edits, whichever file it is about.
    pub fn has_edits_of(&self, other: &Self) -> bool {
        self.edits == other.edits
    }

    /// Returns the edits in `text`, with those that take them back. It reads the whole text, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns [`FileEditsError::WrongPlace`] when a place is outside the text, inside a character, out of order or overlapping another.
    pub fn edits_in(&self, text: &TextSnapshot) -> Result<ReversibleEdits, FileEditsError> {
        let wrong = |reason: String| FileEditsError::WrongPlace { path: self.path.clone(), reason };
        let place = |offset: Utf16Offset| byte_offset(text, offset).ok_or_else(|| wrong(format!("no character starts at {offset}")));
        let edits = self.edits.iter().map(|edit| Ok(TextEdit::new(place(edit.start)?..place(edit.end)?, edit.text.as_str())));
        let edits = edits.collect::<Result<Vec<_>, FileEditsError>>()?;
        ReversibleEdits::new(&text.to_text(), edits).map_err(|error| wrong(error.to_string()))
    }

    /// Checks `file`, and adds its path to `known`, which has those before it.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be used.
    fn check(file: FileEdits, known: &mut PathMap<()>) -> Result<Self, FileEditsError> {
        let FileEdits { path: written, version, text_hash, edits } = file;
        let told = PathBuf::from(written);
        let plain = if told.is_absolute() { plain_path_on_disk(&told) } else { None };
        let path = plain.ok_or(FileEditsError::NotAbsolute { path: told })?;
        if known.insert(&path, ()).is_some() {
            return Err(FileEditsError::Twice { path });
        }
        match ExpectedText::new(version, text_hash) {
            Some(expected) => Ok(Self { path, expected, edits }),
            None => Err(FileEditsError::UnclearText { path }),
        }
    }
}

/// Which text of a file an answer is for (RENAME-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpectedText {
    /// This version of the open document.
    Version(TextVersion),
    /// The text with this SHA-256, in UTF-8 and with its line ends as they are, for a file that the language host knows from the disk.
    Hash(String),
}

impl ExpectedText {
    /// Returns the text that `version` or `hash` tells, or `None` when there are both or neither, or a hash of another form.
    fn new(version: Option<u64>, hash: Option<String>) -> Option<Self> {
        match (version, hash) {
            (Some(version), None) => Some(Self::Version(TextVersion::new(version))),
            (None, Some(hash)) => is_hash(&hash).then_some(Self::Hash(hash)),
            (Some(_), Some(_)) | (None, None) => None,
        }
    }

    /// Returns whether `text` is that text. For a hash this reads all of it, so it belongs on a background thread.
    pub fn is(&self, text: &TextSnapshot) -> bool {
        match self {
            Self::Version(version) => text.version() == *version,
            Self::Hash(hash) => hexadecimal(Sha256::digest(text.to_text())) == *hash,
        }
    }
}

/// Returns whether `text` has the form of a SHA-256 in lower-case hexadecimal.
fn is_hash(text: &str) -> bool {
    text.len() == HASH_LENGTH && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Returns where `offset` is in `text`, or `None` when it is outside or inside a character.
fn byte_offset(text: &TextSnapshot, offset: Utf16Offset) -> Option<ByteOffset> {
    let units = usize::try_from(offset.get()).ok()?;
    let place = text.offset_of_utf16(units);
    (text.utf16_of(place) == units).then_some(place)
}

#[cfg(test)]
#[path = "../tests/unit/file_to_change.rs"]
mod tests;
