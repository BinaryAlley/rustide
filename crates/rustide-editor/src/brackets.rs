//! The [`Brackets`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{
    ClassificationMap,
    bracket_block::{Bracket, BracketBlock},
};

/// The brackets of a document's text and which of them belong together (specs/editor/brackets.md), as the coloring by syntax has them. A document without it
/// has none.
///
/// They are kept with the blocks of lines of the classifications, so after an edit only the blocks of the edited lines are looked at again, and a search for a
/// partner looks at the characters of the blocks at its ends only.
#[derive(Debug, Clone)]
pub struct Brackets<'model> {
    /// The classifications, which hold the brackets of each block.
    classifications: &'model ClassificationMap,
    /// The text that they describe.
    snapshot: TextSnapshot,
}

impl<'model> Brackets<'model> {
    /// Creates the brackets of `snapshot`, which `classifications` describe.
    pub(crate) const fn new(classifications: &'model ClassificationMap, snapshot: TextSnapshot) -> Self {
        Self { classifications, snapshot }
    }

    /// Returns where the brackets of the pair are that belongs to a caret at `caret`, in the order of the text: the one that closes directly before it, or else
    /// the one that opens directly after it (BRACKET-010, BRACKET-011). `None` when there is no bracket or it has no partner.
    pub fn pair_at(&self, caret: ByteOffset) -> Option<[Range<ByteOffset>; 2]> {
        let line = self.snapshot.line_of(caret);
        let offset = caret.min(self.snapshot.length()).get().checked_sub(self.snapshot.line_start(line)?.get())?;
        let index = self.classifications.block_of_line(line.get());
        let (first_line, block) = self.block(index)?;
        let line_in_block = line.get().checked_sub(first_line)?;
        let bracket_at = |place: usize, is_opening: bool| {
            let found = block.index_at(line_in_block, place)?;
            block.brackets.get(found).filter(|bracket| bracket.is_opening == is_opening).map(|bracket| (found, *bracket))
        };
        let closing = offset.checked_sub(1).and_then(|before| bracket_at(before, false));
        let behind = closing.and_then(|(found, close)| Some([self.opening_before(index, found, close)?, self.range_of(first_line, close)?]));
        behind.or_else(|| {
            let (found, open) = bracket_at(offset, true)?;
            Some([self.range_of(first_line, open)?, self.closing_after(index, found, open)?])
        })
    }

    /// Returns the bracket that closes `open`, which has the index `found` in the block with the index `index`.
    fn closing_after(&self, index: usize, found: usize, open: Bracket) -> Option<Range<ByteOffset>> {
        let mut open_count = 0_usize;
        let (first_line, block) = self.block(index)?;
        if let Some(close) = block.closing_from(found.saturating_add(1), open.kind, &mut open_count) {
            return self.range_of(first_line, close);
        }
        for later in index.saturating_add(1)..self.classifications.block_count() {
            let (later_line, later_block) = self.block(later)?;
            let balance = later_block.balances.of(open.kind);
            if balance.closing > open_count {
                return self.range_of(later_line, later_block.closing_from(0, open.kind, &mut open_count)?);
            }
            open_count = open_count.saturating_sub(balance.closing).saturating_add(balance.opening);
        }
        None
    }

    /// Returns the bracket that `close` closes, which has the index `found` in the block with the index `index`.
    fn opening_before(&self, index: usize, found: usize, close: Bracket) -> Option<Range<ByteOffset>> {
        let mut closed_count = 0_usize;
        let (first_line, block) = self.block(index)?;
        if let Some(open) = block.opening_before(found, close.kind, &mut closed_count) {
            return self.range_of(first_line, open);
        }
        for earlier in (0..index).rev() {
            let (earlier_line, earlier_block) = self.block(earlier)?;
            let balance = earlier_block.balances.of(close.kind);
            if balance.opening > closed_count {
                return self.range_of(earlier_line, earlier_block.opening_before(usize::MAX, close.kind, &mut closed_count)?);
            }
            closed_count = closed_count.saturating_sub(balance.opening).saturating_add(balance.closing);
        }
        None
    }

    /// Returns the first line and the brackets of the block with the index `index`.
    fn block(&self, index: usize) -> Option<(usize, &'model BracketBlock)> {
        self.classifications.brackets_of_block(index, &self.snapshot)
    }

    /// Returns where `bracket` of the block that begins with the line `first_line` is in the text. Every bracket is one byte long.
    fn range_of(&self, first_line: usize, bracket: Bracket) -> Option<Range<ByteOffset>> {
        let line_start = self.snapshot.line_start(LineIndex::new(first_line.saturating_add(bracket.line)))?;
        let start = line_start.get().saturating_add(bracket.offset);
        Some(ByteOffset::new(start)..ByteOffset::new(start.saturating_add(1)))
    }
}

#[cfg(test)]
#[path = "../tests/unit/brackets.rs"]
mod tests;
