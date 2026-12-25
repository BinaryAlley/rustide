//! The [`BlockBrackets`] type: the brackets of a block of lines as they were found, and where the edits since then have moved them.

use std::{iter, ops::Range, sync::Arc};

use crate::bracket_block::{Bracket, BracketBlock};

/// An edit inside a line of a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineEdit {
    /// The line, counted from the first one of the block.
    pub(crate) line: usize,
    /// The bytes of the line that went.
    pub(crate) range: Range<usize>,
    /// How many bytes came in their place.
    pub(crate) inserted: usize,
}

/// The brackets that a block with much text had before its last edits. They stand in for the present ones until these were looked for in the background
/// (BRACKET-031).
#[derive(Debug, Clone)]
pub(crate) struct EarlierBrackets {
    /// The brackets as they were found.
    found: Arc<BracketBlock>,
    /// The edits since, each in the text after the ones before it.
    edits: Vec<LineEdit>,
}

impl EarlierBrackets {
    /// Takes `found`, the brackets of a block that was not edited since.
    pub(crate) const fn new(found: Arc<BracketBlock>) -> Self {
        Self { found, edits: Vec::new() }
    }

    /// Moves the brackets along with `edit`.
    pub(crate) fn follow(&mut self, edit: LineEdit) {
        self.edits.push(edit);
    }

    /// Returns the brackets for the block that begins with the line `first_line`.
    pub(crate) fn brackets_from(&self, first_line: usize) -> BlockBrackets<'_> {
        BlockBrackets { first_line, found: &self.found, edits: &self.edits }
    }
}

/// The brackets of a block of lines.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BlockBrackets<'model> {
    /// The first line of the block.
    pub(crate) first_line: usize,
    /// The brackets, where they were when they were found.
    pub(crate) found: &'model BracketBlock,
    /// The edits since, each in the text after the ones before it.
    pub(crate) edits: &'model [LineEdit],
}

impl BlockBrackets<'_> {
    /// Returns the parts of the line `line` of the block that are now at `offsets` and were there when the brackets were found, in order.
    pub(crate) fn kept_parts(&self, line: usize, offsets: Range<usize>) -> Vec<KeptPart> {
        let now = offsets.start;
        let mut parts = vec![KeptPart { found: offsets, now }];
        for edit in self.edits.iter().rev().filter(|edit| edit.line == line) {
            parts = parts.iter().flat_map(|part| part.before(edit)).collect();
        }
        parts
    }

    /// Returns the bracket that is now at `offset` of the line `line` of the block, with its index, if there is one.
    pub(crate) fn bracket_at(&self, line: usize, offset: usize) -> Option<(usize, Bracket)> {
        let part = self.kept_parts(line, offset..offset.saturating_add(1)).into_iter().next()?;
        let index = self.found.indexes_in(line, &part.found).next()?;
        Some((index, *self.found.brackets.get(index)?))
    }

    /// Returns where `bracket` is in its line now, or `None` when it was deleted.
    pub(crate) fn place_of(&self, bracket: Bracket) -> Option<usize> {
        self.edits.iter().filter(|edit| edit.line == bracket.line).try_fold(bracket.offset, |offset, edit| {
            if offset < edit.range.start {
                Some(offset)
            } else {
                offset.checked_sub(edit.range.end).map(|behind| edit.range.start.saturating_add(edit.inserted).saturating_add(behind))
            }
        })
    }
}

/// A part of a line that was there already when the brackets were found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeptPart {
    /// The bytes of the line at which it was then.
    pub(crate) found: Range<usize>,
    /// The byte of the line at which it begins now.
    now: usize,
}

impl KeptPart {
    /// Returns where the byte is now that was at `offset`, which is in this part.
    pub(crate) const fn place_of(&self, offset: usize) -> usize {
        self.now.saturating_add(offset.saturating_sub(self.found.start))
    }

    /// Returns what there was of this part before `edit`, where it was then.
    fn before(&self, edit: &LineEdit) -> impl Iterator<Item = Self> + use<> {
        let inserted_end = edit.range.start.saturating_add(edit.inserted);
        let left = Self { found: self.found.start..self.found.end.min(edit.range.start), now: self.now };
        let start = self.found.start.max(inserted_end);
        let was_at = |offset: usize| offset.saturating_sub(inserted_end).saturating_add(edit.range.end);
        let right = Self { found: was_at(start)..was_at(self.found.end.max(start)), now: self.place_of(start) };
        iter::once(left).chain([right]).filter(|part| !part.found.is_empty())
    }
}

#[cfg(test)]
#[path = "../tests/unit/block_brackets.rs"]
mod tests;
