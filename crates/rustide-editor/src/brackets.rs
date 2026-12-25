//! The [`Brackets`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{
    BracketLevel, ClassificationMap,
    block_brackets::{BlockBrackets, KeptPart},
    bracket_block::{Balances, Bracket, BracketKind},
};

/// The brackets of a document's text and which of them belong together (specs/editor/brackets.md), as the coloring by syntax has them. A document without it
/// has none.
///
/// They are kept with the blocks of lines of the classifications, so after an edit only the blocks of the edited lines are looked at again, and a search for a
/// partner looks at few brackets of the blocks at its ends only. Those of very long lines are only looked for in the background. Until that is done they are
/// the ones that were known before, moved along with the edits since (BRACKET-031).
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
        let block = self.block(index)?;
        let line_in_block = line.get().checked_sub(block.first_line)?;
        let bracket_at = |place: usize, is_opening: bool| block.bracket_at(line_in_block, place).filter(|(_, bracket)| bracket.is_opening == is_opening);
        let closing = offset.checked_sub(1).and_then(|before| bracket_at(before, false));
        let behind = closing.and_then(|(found, close)| Some([self.opening_before(index, found, close)?, self.range_of(&block, close)?]));
        behind.or_else(|| {
            let (found, open) = bracket_at(offset, true)?;
            Some([self.range_of(&block, open)?, self.closing_after(index, found, open)?])
        })
    }

    /// Returns the brackets `()`, `[]` and `{}` in `parts` that have a partner, in the order of the text, each with its level (BRACKET-020 to BRACKET-022). A
    /// part is a line and the bytes in it that are asked about; the lines are in order. The time this takes grows with the brackets in the parts and with the
    /// number of blocks of the text, not with its length or that of the lines (BRACKET-031).
    pub fn levels_on(&self, parts: &[(LineIndex, Range<usize>)]) -> Vec<BracketLevel> {
        let indexes: Vec<usize> = parts.iter().map(|(line, _)| self.classifications.block_of_line(line.get())).collect();
        let mut levels = Vec::new();
        for (((line, offsets), index), around) in parts.iter().zip(&indexes).zip(self.balances_around(&indexes)) {
            let Some((block, line_in_block)) = self.block(*index).and_then(|block| Some((block, line.get().checked_sub(block.first_line)?))) else { continue };
            for part in block.kept_parts(line_in_block, offsets.clone()) {
                let of_part = levels_in(&block, line_in_block, &part, around);
                levels.extend(of_part.into_iter().map(|(offset, level)| BracketLevel { line: *line, offset, level }));
            }
        }
        levels
    }

    /// Returns how the text before and behind each of the blocks with the indexes `indexes` balances, which are in order.
    fn balances_around(&self, indexes: &[usize]) -> Vec<(Balances, Balances)> {
        let balances_of = |index: usize| self.block(index).map_or_else(Balances::default, |block| block.found.balances);
        let (mut so_far, mut position) = (Balances::default(), 0_usize);
        let mut before = Vec::with_capacity(indexes.len());
        for index in indexes {
            so_far = (position..*index).map(balances_of).fold(so_far, Balances::then);
            before.push(so_far);
            position = *index;
        }
        let (mut rest, mut end) = (Balances::default(), self.classifications.block_count());
        let mut behind = Vec::with_capacity(indexes.len());
        for index in indexes.iter().rev() {
            let next = index.saturating_add(1);
            rest = (next..end).rev().map(balances_of).fold(rest, |so_far_behind, balances| balances.then(so_far_behind));
            behind.push(rest);
            end = next;
        }
        before.into_iter().zip(behind.into_iter().rev()).collect()
    }

    /// Returns the bracket that closes `open`, which has the index `found` in the block with the index `index`.
    fn closing_after(&self, index: usize, found: usize, open: Bracket) -> Option<Range<ByteOffset>> {
        let mut open_count = 0_usize;
        let block = self.block(index)?;
        if let Some(close) = block.found.closing_from(found.saturating_add(1), open.kind, &mut open_count) {
            return self.range_of(&block, close);
        }
        for later in index.saturating_add(1)..self.classifications.block_count() {
            let later_block = self.block(later)?;
            match later_block.found.balances.of(open.kind).open_behind(open_count) {
                Some(behind) => open_count = behind,
                None => return self.range_of(&later_block, later_block.found.closing_from(0, open.kind, &mut open_count)?),
            }
        }
        None
    }

    /// Returns the bracket that `close` closes, which has the index `found` in the block with the index `index`.
    fn opening_before(&self, index: usize, found: usize, close: Bracket) -> Option<Range<ByteOffset>> {
        let mut closed_count = 0_usize;
        let block = self.block(index)?;
        if let Some(open) = block.found.opening_before(found, close.kind, &mut closed_count) {
            return self.range_of(&block, open);
        }
        for earlier in (0..index).rev() {
            let earlier_block = self.block(earlier)?;
            match earlier_block.found.balances.of(close.kind).open_before(closed_count) {
                Some(before) => closed_count = before,
                None => return self.range_of(&earlier_block, earlier_block.found.opening_before(usize::MAX, close.kind, &mut closed_count)?),
            }
        }
        None
    }

    /// Returns the brackets of the block with the index `index`, or `None` while they are not known.
    fn block(&self, index: usize) -> Option<BlockBrackets<'model>> {
        self.classifications.brackets_of_block(index, &self.snapshot)
    }

    /// Returns where `bracket` of `block` is in the text, or `None` when it was deleted. Every bracket is one byte long.
    fn range_of(&self, block: &BlockBrackets<'_>, bracket: Bracket) -> Option<Range<ByteOffset>> {
        let line_start = self.snapshot.line_start(LineIndex::new(block.first_line.saturating_add(bracket.line)))?;
        let start = line_start.get().saturating_add(block.place_of(bracket)?);
        Some(ByteOffset::new(start)..ByteOffset::new(start.saturating_add(1)))
    }
}

/// Returns where the brackets with a level are in the line `line` of `block`, as far as `part` has them, and these levels. The text before and behind the block
/// balances as `around` says.
fn levels_in(block: &BlockBrackets<'_>, line: usize, part: &KeptPart, around: (Balances, Balances)) -> Vec<(usize, usize)> {
    let indexes = block.found.indexes_in(line, &part.found);
    let mut before = around.0.then(block.found.balances_before(indexes.start));
    let mut behind = block.found.balances_from(indexes.end).then(around.1);
    let brackets = block.found.brackets.get(indexes).unwrap_or_default();
    let mut behind_each = Vec::with_capacity(brackets.len());
    for bracket in brackets.iter().rev() {
        behind_each.push(behind);
        behind.push_before(*bracket);
    }
    let mut levels = Vec::with_capacity(brackets.len());
    for (bracket, behind_it) in brackets.iter().zip(behind_each.into_iter().rev()) {
        levels.extend(level_of(*bracket, &before, &behind_it).map(|level| (part.place_of(bracket.offset), level)));
        before.push(*bracket);
    }
    levels
}

/// Returns how many pairs are around `bracket`, when `before` and `behind` are the balances of the text before and behind it; `None` for one without a partner
/// and for an angle bracket. As many pairs of a kind are around a place as there are opening ones left before it and closing ones behind it.
fn level_of(bracket: Bracket, before: &Balances, behind: &Balances) -> Option<usize> {
    if bracket.kind == BracketKind::Angle {
        return None;
    }
    let mut level = 0_usize;
    for kind in [BracketKind::Round, BracketKind::Square, BracketKind::Curly] {
        let (mut open_count, mut closing_count) = (before.of(kind).opening, behind.of(kind).closing);
        if kind == bracket.kind {
            // One of these is its partner, which is not around it.
            let partners = if bracket.is_opening { &mut closing_count } else { &mut open_count };
            *partners = partners.checked_sub(1)?;
        }
        level = level.saturating_add(open_count.min(closing_count));
    }
    Some(level)
}

#[cfg(test)]
#[path = "../tests/unit/brackets.rs"]
mod tests;
