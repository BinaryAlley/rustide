//! The [`UnnecessaryCodeMap`] type.

use std::{cmp::Reverse, sync::Arc};

use rustide_language::UnnecessaryCode;
use rustide_text::{TextBuffer, TextEdit, TextVersion};

use crate::classification_map::{growth_of, shifted};

/// The pieces of a document's text that do nothing, which the editor fades (SYNTAX-085).
///
/// They follow edits with the other classifications of the text ([`crate::text_followers::TextFollowers`]), but one that an edit touches is gone as a whole
/// (SYNTAX-088), and one may lie inside another. An edit costs one short step for each piece. Copies share the pieces.
#[derive(Debug, Clone, Default)]
pub(crate) struct UnnecessaryCodeMap {
    /// The pieces, in the order of the text; of two that begin at the same place the longer one is first. None is empty.
    pieces: Arc<[UnnecessaryCode]>,
    /// The version of the text that they were found in.
    answered: TextVersion,
}

impl UnnecessaryCodeMap {
    /// Returns the pieces, in the order of the text; of two that begin at the same place the longer one is first.
    pub(crate) fn pieces(&self) -> &[UnnecessaryCode] {
        &self.pieces
    }

    /// Puts `pieces`, found in the text of `buffer` at `version`, in the place of all others. When the text has changed since, they are moved to the current
    /// one as [`Self::apply_edits`] moves them. Pieces that are older than those that are there change nothing (AGENTS.md rule 25).
    pub(crate) fn replace(&mut self, mut pieces: Vec<UnnecessaryCode>, version: TextVersion, buffer: &TextBuffer) {
        if version < self.answered {
            return;
        }
        let Ok(edits) = buffer.edits_since(version) else { return };
        pieces.retain(|piece| !piece.range.is_empty());
        pieces.sort_by_key(|piece| (piece.range.start, Reverse(piece.range.end)));
        pieces.dedup();
        *self = Self { pieces: pieces.into(), answered: version };
        self.apply_edits(&edits);
        let length = buffer.snapshot().length();
        if self.pieces.iter().any(|piece| piece.range.end > length) {
            self.pieces = self.pieces.iter().filter(|piece| piece.range.end <= length).cloned().collect();
        }
    }

    /// Moves the pieces along with `edits`, whose ranges refer to the text before them, in order. A piece is gone when an edit changes something inside it or
    /// directly at one of its ends.
    pub(crate) fn apply_edits(&mut self, edits: &[TextEdit]) {
        if self.pieces.is_empty() || edits.is_empty() {
            return;
        }
        let mut remaining = edits;
        let mut growth = 0_isize;
        let moved = self.pieces.iter().filter_map(|piece| {
            while let Some((edit, rest)) = remaining.split_first().filter(|(edit, _)| edit.range.end < piece.range.start) {
                growth = growth.saturating_add(growth_of(edit));
                remaining = rest;
            }
            if remaining.first().is_some_and(|edit| edit.range.start <= piece.range.end) {
                return None;
            }
            Some(UnnecessaryCode { range: shifted(piece.range.start, growth)..shifted(piece.range.end, growth), kind: piece.kind })
        });
        self.pieces = moved.collect();
    }
}

#[cfg(test)]
#[path = "../tests/unit/unnecessary_code_map.rs"]
mod tests;
