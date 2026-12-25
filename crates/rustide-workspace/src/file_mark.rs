//! The [`FileMark`] type.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};

/// What is kept of the whole content of a file, byte for byte, to tell later whether the file still holds it (OUTSIDE-040). It takes the same room for every
/// file. Other line breaks, another signature at the start or another encoding make another mark, although the text reads the same; that is the difference to
/// [`KnownText`](crate::KnownText).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileMark {
    /// The length of the content in bytes.
    length: usize,
    /// The hash of the content, which is the same for as long as this process runs.
    hash: u64,
}

impl FileMark {
    /// Returns the mark of a file that holds `content`. It reads all of it, so it belongs on a background thread.
    pub fn of(content: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        content.hash(&mut hasher);
        Self { length: content.len(), hash: hasher.finish() }
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_mark.rs"]
mod tests;
