//! The [`KnownText`] type.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use rustide_text::TextSnapshot;

/// A text that a file held, kept to tell later whether the file still holds it.
#[derive(Debug, Clone)]
pub enum KnownText {
    /// Its length in bytes and its hash, which take the same room for every text.
    Mark(usize, u64),
    /// The text of a document, which shares its memory with the document.
    Document(TextSnapshot),
}

impl KnownText {
    /// Returns what is kept of `text`.
    pub fn of(text: &str) -> Self {
        Self::Mark(text.len(), hash_of(text))
    }

    /// Returns whether `text` is that text. It reads all of it, so it belongs on a background thread.
    pub fn is(&self, text: &str) -> bool {
        match self {
            Self::Mark(length, hash) => text.len() == *length && hash_of(text) == *hash,
            Self::Document(snapshot) => snapshot.has_text(text),
        }
    }
}

/// Returns the hash of `text`, which is the same for as long as this process runs.
fn hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
#[path = "../tests/unit/known_text.rs"]
mod tests;
