//! The files in an answer of the language host, checked (QUICKACT-025, QUICKACT-028, RENAME-030, RENAME-033): what a quick action changes, and what a rename
//! does.

use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_language::{ChangedFile, ChangedPlace, ChangedText, Utf16Place};
use rustide_text::{TextSnapshot, TextVersion};

use crate::csharp_language_service::exact_range;

/// How many files an answer has at most (QUICKACT-025, RENAME-027).
const MAX_FILES: usize = 10_000;

/// How many edits or places an answer has at most, in all files together (QUICKACT-025, RENAME-027).
const MAX_PLACES: usize = 100_000;

/// How many characters a SHA-256 has in hexadecimal.
const HASH_LENGTH: usize = 64;

/// Returns `files` as changes, or why they are refused. The edits of the document at `path` are for `snapshot`.
pub(crate) fn accepted_files(path: &Path, snapshot: &TextSnapshot, files: Vec<FileEdits>) -> Result<Vec<ChangedFile>, String> {
    check_count(files.len(), files.iter().map(|file| file.edits.len()))?;
    let mut entries = FileEntries::new(path, snapshot);
    files
        .into_iter()
        .map(|FileEdits { path: named, version, text_hash, edits }| {
            let entry = entries.accept(named, version, text_hash)?;
            Ok(ChangedFile { edits: accepted_edits(entry.known_text, edits)?, path: entry.path, text: entry.text })
        })
        .collect()
}

/// Checks that there are not more than the limits allow: `file_count` files with the numbers of places `place_counts`.
///
/// # Errors
///
/// Returns that there are.
pub(crate) fn check_count(file_count: usize, place_counts: impl Iterator<Item = usize>) -> Result<(), String> {
    if file_count > MAX_FILES {
        return Err(format!("more than {MAX_FILES} files would change"));
    }
    if place_counts.fold(0_usize, usize::saturating_add) > MAX_PLACES {
        return Err(format!("there are more than {MAX_PLACES} edits"));
    }
    Ok(())
}

/// Checks the names of the files in an answer and which of their texts is meant.
#[derive(Debug)]
pub(crate) struct FileEntries<'document> {
    /// The path of the document that was asked about.
    path: &'document Path,
    /// Its text.
    snapshot: &'document TextSnapshot,
    /// The paths so far.
    known: HashSet<PathBuf>,
}

/// A file in an answer whose name and text are right.
#[derive(Debug)]
pub(crate) struct FileEntry<'document> {
    /// The path of the file.
    pub(crate) path: PathBuf,
    /// Which of its texts is meant.
    pub(crate) text: ChangedText,
    /// That text, for the document that was asked about.
    pub(crate) known_text: Option<&'document TextSnapshot>,
}

impl<'document> FileEntries<'document> {
    /// Begins with an answer for the document at `path`, whose text is `snapshot`.
    pub(crate) fn new(path: &'document Path, snapshot: &'document TextSnapshot) -> Self {
        Self { path, snapshot, known: HashSet::new() }
    }

    /// Returns the next file, which is called `named` and has a `version` or a `text_hash`.
    ///
    /// # Errors
    ///
    /// Returns why it is refused: its path is not absolute or came before, it does not say which text is meant, or that is another one of the document.
    pub(crate) fn accept(&mut self, named: String, version: Option<u64>, text_hash: Option<String>) -> Result<FileEntry<'document>, String> {
        let path = absolute_path(named)?;
        if !self.known.insert(path.clone()) {
            return Err("a file comes twice".to_owned());
        }
        let text = match (version, text_hash) {
            (Some(version), None) => ChangedText::Open(TextVersion::new(version)),
            (None, Some(hash)) if is_hash(&hash) => ChangedText::Closed(hash),
            (None, Some(_)) => return Err("a hash has another form than a SHA-256 in lower-case hexadecimal".to_owned()),
            (Some(_), Some(_)) | (None, None) => return Err("a file has not one of a version and a hash".to_owned()),
        };
        let known_text = (path == self.path).then_some(self.snapshot);
        if known_text.is_some() && text != ChangedText::Open(self.snapshot.version()) {
            return Err("the edits of the document are for another text".to_owned());
        }
        Ok(FileEntry { path, text, known_text })
    }
}

/// Returns `named` as a path, or that it is refused because it is not absolute.
pub(crate) fn absolute_path(named: String) -> Result<PathBuf, String> {
    let path = PathBuf::from(named);
    if path.is_absolute() { Ok(path) } else { Err("a path is not absolute".to_owned()) }
}

/// Checks that places come in order, do not overlap, and fit the text they are in, when that is known.
#[derive(Debug)]
pub(crate) struct PlacesInOrder<'text> {
    /// The text.
    snapshot: Option<&'text TextSnapshot>,
    /// Where the last place ends.
    behind: u32,
}

impl<'text> PlacesInOrder<'text> {
    /// Begins at the start of `snapshot`, or of a text that is not known.
    pub(crate) const fn new(snapshot: Option<&'text TextSnapshot>) -> Self {
        Self { snapshot, behind: 0 }
    }

    /// Returns the next place, from `start` to `end`.
    ///
    /// # Errors
    ///
    /// Returns why it is refused.
    pub(crate) fn accept(&mut self, start: Utf16Offset, end: Utf16Offset) -> Result<Range<Utf16Place>, String> {
        if start > end || start.get() < self.behind {
            return Err(format!("the edit of {start}..{end} is out of order"));
        }
        if self.snapshot.is_some_and(|known| exact_range(known, start, end).is_none()) {
            return Err(format!("the edit of {start}..{end} does not fit the text"));
        }
        self.behind = end.get();
        Ok(Utf16Place::new(start.get())..Utf16Place::new(end.get()))
    }
}

/// Returns `edits`, which are for `snapshot` when that text is known, or why they are refused.
fn accepted_edits(snapshot: Option<&TextSnapshot>, edits: Vec<DocumentChange>) -> Result<Vec<ChangedPlace>, String> {
    let mut places = PlacesInOrder::new(snapshot);
    edits.into_iter().map(|DocumentChange { start, end, text }| Ok(ChangedPlace { range: places.accept(start, end)?, text })).collect()
}

/// Returns whether `hash` has the form of a SHA-256 in lower-case hexadecimal.
fn is_hash(hash: &str) -> bool {
    hash.len() == HASH_LENGTH && hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}
