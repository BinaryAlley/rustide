//! The [`TypedWord`] type.

use std::time::{Duration, Instant};

/// How long after a letter the next one begins a new word (SETREE-037).
const PAUSE: Duration = Duration::from_millis(600);

/// The word being typed in the tree to select a row that begins with it (SETREE-037).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypedWord {
    /// What was typed so far.
    text: String,
    /// When its last letter was typed.
    typed_at: Instant,
}

impl TypedWord {
    /// Returns the word after `letter` was typed at `now`: `earlier` with the letter added, or the letter alone when there is no earlier word or its last
    /// letter was typed too long ago.
    pub(crate) fn after(earlier: Option<&Self>, letter: &str, now: Instant) -> Self {
        let continued = earlier.filter(|word| now.saturating_duration_since(word.typed_at) < PAUSE);
        let text = continued.map_or_else(|| letter.to_owned(), |word| format!("{}{letter}", word.text));
        Self { text, typed_at: now }
    }

    /// Returns what was typed so far.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }
}

#[cfg(test)]
#[path = "../tests/unit/typed_word.rs"]
mod tests;
