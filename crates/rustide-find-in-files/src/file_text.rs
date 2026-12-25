//! The [`FileText`] type.

use std::{
    fs::{self, File},
    io::{self, Read as _},
    path::Path,
    str,
};

use rustide_text::EncodingDetection;

/// How much of a file is read first, to tell from it whether the rest is worth reading: 8 KiB.
const FIRST_PART_LENGTH: u64 = 8 * 1024;

/// The most memory that is set aside for a file before it is read: 64 MiB. For a larger one it grows while it is read.
const MAXIMUM_PREPARED_LENGTH: usize = 64 * 1024 * 1024;

/// What reading a file for a search gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileText {
    /// Its text.
    Text(String),
    /// Nothing, because the file holds no text. It is left out without a word (FINDFILES-012).
    Binary,
    /// Nothing, for this reason (FINDFILES-018).
    Unread(String),
}

impl FileText {
    /// Reads the file at `path`, of any size, in the encoding that `detection` finds. It blocks, so it runs off the user interface thread.
    pub(crate) fn read(path: &Path, detection: EncodingDetection) -> Self {
        match read_bytes(path) {
            Ok(Some(bytes)) => Self::decode(path, &bytes, detection),
            Ok(None) => Self::Binary,
            Err(error) => Self::Unread(format!("It cannot be read: {error}.")),
        }
    }

    /// Returns the text of `bytes`, all that the file at `path` holds.
    fn decode(path: &Path, bytes: &[u8], detection: EncodingDetection) -> Self {
        match detection.decode_file(path, bytes) {
            Ok(decoded) => Self::Text(decoded.text),
            Err(_) if is_without_text(bytes) => Self::Binary,
            Err(error) => Self::Unread(format!("Its text does not fit its encoding: {error}.")),
        }
    }
}

/// Returns what the file at `path` holds, or `None` when its first part shows that it is binary.
fn read_bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        // Reading a pipe or a device could wait forever.
        return Err(io::Error::other("it is a folder or a device"));
    }
    let mut file = File::open(path)?;
    let mut bytes = Vec::with_capacity(usize::try_from(metadata.len().saturating_add(1)).unwrap_or_default().min(MAXIMUM_PREPARED_LENGTH));
    file.by_ref().take(FIRST_PART_LENGTH).read_to_end(&mut bytes)?;
    // A character that only begins in this part is none that is wrong.
    let is_wrong = str::from_utf8(&bytes).is_err_and(|error| error.error_len().is_some());
    if is_wrong && is_without_text(&bytes) {
        return Ok(None);
    }
    io::copy(&mut file, &mut bytes)?;
    Ok(Some(bytes))
}

/// Returns whether `bytes`, which are no text in their encoding, look as if they were never meant to be: they hold a zero, and no mark says that they are text.
fn is_without_text(bytes: &[u8]) -> bool {
    let has_mark = [&[0xEF, 0xBB, 0xBF][..], &[0xFF, 0xFE], &[0xFE, 0xFF]].iter().any(|mark| bytes.starts_with(mark));
    !has_mark && bytes.contains(&0)
}

#[cfg(test)]
#[path = "../tests/unit/file_text.rs"]
mod tests;
