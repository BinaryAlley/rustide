//! The [`CompletionHistory`] type.

use rustide_language::CompletionItem;

/// The items committed from completion lists, most recent last, which choose the selection among equally good matches
/// and when a list opens with no typed text (COMPLETION-010, COMPLETION-033, COMPLETION-034). It lasts as long as the
/// application runs.
#[derive(Debug, Clone, Default)]
pub struct CompletionHistory {
    /// The committed items' names, display suffixes and kinds, most recent last, each once.
    committed: Vec<String>,
}

impl CompletionHistory {
    /// Creates a history with no commits.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that `item` was committed, making it the most recent.
    pub fn record_commit(&mut self, item: &CompletionItem) {
        let key = key_of(item);
        self.committed.retain(|committed| *committed != key);
        self.committed.push(key);
    }

    /// Returns how recently `item`, or an item with the same name, display suffix and kind, was committed: larger is
    /// more recent; `None` when it never was.
    pub(crate) fn recency(&self, item: &CompletionItem) -> Option<usize> {
        let key = key_of(item);
        self.committed.iter().position(|committed| *committed == key)
    }
}

/// Returns what identifies `item` across lists: its name, display suffix and kind, as the items of a new list have new
/// identifiers.
fn key_of(item: &CompletionItem) -> String {
    format!("{:?}\u{1F}{}{}", item.kind, item.display_text, item.display_suffix)
}

#[cfg(test)]
#[path = "../tests/unit/completion_history.rs"]
mod tests;
