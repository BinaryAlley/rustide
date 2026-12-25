//! The [`NameFilter`] type.

use std::{ops::Range, sync::Arc};

use rustide_editor::matched_parts;

/// What the box above a table holds (MEMPROF-062): parts of a name, the capitals of its words, or pieces with `*` for any text between them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NameFilter {
    /// The text as it was typed.
    text: Arc<str>,
}

impl NameFilter {
    /// Creates the filter with `text`, whose spaces at the ends count for nothing.
    pub(crate) fn new(text: &str) -> Self {
        Self { text: text.into() }
    }

    /// Returns the text as it was typed.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns whether it lets everything through.
    pub(crate) fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// Returns the parts of `name` that it finds, in bytes and in their order, or `None` when `name` does not match. An empty filter finds nothing in every
    /// name.
    pub(crate) fn find(&self, name: &str) -> Option<Vec<Range<usize>>> {
        let wanted = self.text.trim();
        if wanted.contains('*') {
            let mut end = 0;
            let pieces = wanted.split('*').filter(|piece| !piece.is_empty());
            return pieces
                .map(|piece| {
                    let found = find_text(piece, name, end)?;
                    end = found.end;
                    Some(found)
                })
                .collect();
        }
        if wanted.is_empty() {
            return Some(Vec::new());
        }
        matched_parts(wanted, name).or_else(|| find_text(wanted, name, 0).map(|found| vec![found]))
    }
}

/// Returns where `piece` stands in `name` first from the byte `start` on, whatever the capitals.
fn find_text(piece: &str, name: &str, start: usize) -> Option<Range<usize>> {
    let rest = name.get(start..)?;
    rest.char_indices().find_map(|(offset, _)| {
        let mut letters = rest.get(offset..)?.char_indices();
        let mut end = 0;
        for wanted in piece.chars() {
            let (place, letter) = letters.next()?;
            if letter != wanted && !letter.to_lowercase().eq(wanted.to_lowercase()) {
                return None;
            }
            end = place.saturating_add(letter.len_utf8());
        }
        let first = start.saturating_add(offset);
        Some(first..first.saturating_add(end))
    })
}

#[cfg(test)]
#[path = "../tests/unit/name_filter.rs"]
mod tests;
