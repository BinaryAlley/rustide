//! The [`Brackets`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{
    BracketLevel, ClassificationMap,
    bracket_block::{Balances, Bracket, BracketBlock, BracketKind},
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

    /// Returns the brackets `()`, `[]` and `{}` on `lines` that have a partner, in the order of the text, each with its level (BRACKET-020 to BRACKET-022).
    /// `lines` are in order and each is there once. The time this takes grows with their brackets and with the number of blocks of the text, not with its
    /// length.
    pub fn levels_on(&self, lines: &[LineIndex]) -> Vec<BracketLevel> {
        let mut levels = Vec::new();
        for (line, (mut before, mut after)) in lines.iter().zip(self.balances_around(lines)) {
            let of_line = self.brackets_on(*line);
            let after_each: Vec<Balances> = of_line
                .iter()
                .rev()
                .map(|bracket| {
                    let behind = after;
                    after.push_before(*bracket);
                    behind
                })
                .collect();
            for (bracket, behind) in of_line.iter().zip(after_each.into_iter().rev()) {
                levels.extend(level_of(*bracket, &before, &behind).map(|level| BracketLevel { line: *line, offset: bracket.offset, level }));
                before.push(*bracket);
            }
        }
        levels
    }

    /// Returns how the text before and behind each of `lines` balances.
    fn balances_around(&self, lines: &[LineIndex]) -> Vec<(Balances, Balances)> {
        let (mut so_far, mut position) = (Balances::default(), 0_usize);
        let mut before = Vec::with_capacity(lines.len());
        for line in lines.iter().map(|line| line.get()) {
            so_far = so_far.then(self.balances_of(position..line));
            before.push(so_far);
            position = line.saturating_add(1);
            so_far = so_far.then(self.balances_of(line..position));
        }
        let (mut rest, mut end) = (Balances::default(), self.snapshot.line_count());
        let mut behind = Vec::with_capacity(lines.len());
        for line in lines.iter().rev().map(|line| line.get()) {
            rest = self.balances_of(line.saturating_add(1)..end).then(rest);
            behind.push(rest);
            rest = self.balances_of(line..line.saturating_add(1)).then(rest);
            end = line;
        }
        before.into_iter().zip(behind.into_iter().rev()).collect()
    }

    /// Returns how the brackets on `lines` balance, by the blocks that are in these lines as a whole and the brackets of the others.
    fn balances_of(&self, lines: Range<usize>) -> Balances {
        let mut balances = Balances::default();
        if lines.is_empty() {
            return balances;
        }
        for index in self.classifications.block_of_line(lines.start)..self.classifications.block_count() {
            let Some((first_line, block)) = self.block(index).filter(|(first_line, _)| *first_line < lines.end) else { break };
            let end_line = first_line.saturating_add(self.classifications.line_count_of_block(index));
            if lines.start <= first_line && end_line <= lines.end {
                balances = balances.then(block.balances);
            } else {
                let in_block = lines.start.saturating_sub(first_line)..lines.end.saturating_sub(first_line);
                block.brackets_on(in_block).iter().for_each(|bracket| balances.push(*bracket));
            }
        }
        balances
    }

    /// Returns the brackets on `line`.
    fn brackets_on(&self, line: LineIndex) -> &'model [Bracket] {
        let Some((first_line, block)) = self.block(self.classifications.block_of_line(line.get())) else { return &[] };
        let in_block = line.get().saturating_sub(first_line);
        block.brackets_on(in_block..in_block.saturating_add(1))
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
