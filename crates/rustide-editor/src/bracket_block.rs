//! The [`BracketBlock`] type, with what a [`Bracket`] is and how the brackets of a part of the text balance.

use std::ops::Range;

use rustide_syntax::Classification;
use rustide_text::{LineIndex, TextSnapshot};

use crate::classification_map::SpansOfLine;

/// How many brackets a [`Stretch`] has, the last one perhaps fewer.
const STRETCH_LENGTH: usize = 64;

/// The kinds of brackets (BRACKET-001). Each is paired by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BracketKind {
    /// `(` and `)`.
    Round,
    /// `[` and `]`.
    Square,
    /// `{` and `}`.
    Curly,
    /// `<` and `>` around type parameters and type arguments.
    Angle,
}

/// A bracket of a block of lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bracket {
    /// Its line, counted from the first one of the block.
    pub(crate) line: usize,
    /// Where it is in its line, in bytes.
    pub(crate) offset: usize,
    /// Its kind.
    pub(crate) kind: BracketKind,
    /// Whether it is the opening one of a pair.
    pub(crate) is_opening: bool,
}

impl Bracket {
    /// Returns what `character` at `offset` of the line `line` is, or `None` when it is no bracket.
    const fn of(character: char, line: usize, offset: usize) -> Option<Self> {
        let (kind, is_opening) = match character {
            '(' => (BracketKind::Round, true),
            ')' => (BracketKind::Round, false),
            '[' => (BracketKind::Square, true),
            ']' => (BracketKind::Square, false),
            '{' => (BracketKind::Curly, true),
            '}' => (BracketKind::Curly, false),
            '<' => (BracketKind::Angle, true),
            '>' => (BracketKind::Angle, false),
            _ => return None,
        };
        Some(Self { line, offset, kind, is_opening })
    }

    /// Returns the balance of this bracket alone.
    const fn balance(self) -> Balance {
        if self.is_opening { Balance { closing: 0, opening: 1 } } else { Balance { closing: 1, opening: 0 } }
    }
}

/// How many brackets of one kind have no partner within a part of the text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Balance {
    /// The closing ones, which all come before the opening ones.
    pub(crate) closing: usize,
    /// The opening ones.
    pub(crate) opening: usize,
}

impl Balance {
    /// Returns the balance of this part and `next`, the one that follows it.
    #[must_use]
    pub(crate) const fn then(self, next: Self) -> Self {
        Self {
            closing: self.closing.saturating_add(next.closing.saturating_sub(self.opening)),
            opening: next.opening.saturating_add(self.opening.saturating_sub(next.closing)),
        }
    }

    /// Returns how many pairs are open behind this part when `open_count` are before it, or `None` when it closes one more than these.
    pub(crate) const fn open_behind(self, open_count: usize) -> Option<usize> {
        match open_count.checked_sub(self.closing) {
            Some(left) => Some(left.saturating_add(self.opening)),
            None => None,
        }
    }

    /// Does what [`Balance::open_behind`] does looking back, where a closing bracket begins a pair: `open_count` pairs are open behind this part.
    pub(crate) const fn open_before(self, open_count: usize) -> Option<usize> {
        match open_count.checked_sub(self.opening) {
            Some(left) => Some(left.saturating_add(self.closing)),
            None => None,
        }
    }
}

/// How the brackets of each kind balance in a part of the text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Balances {
    /// Those of [`BracketKind::Round`].
    round: Balance,
    /// Those of [`BracketKind::Square`].
    square: Balance,
    /// Those of [`BracketKind::Curly`].
    curly: Balance,
    /// Those of [`BracketKind::Angle`].
    angle: Balance,
}

impl Balances {
    /// Returns how `brackets` balance.
    fn of_all(brackets: &[Bracket]) -> Self {
        let mut balances = Self::default();
        for bracket in brackets {
            balances.push(*bracket);
        }
        balances
    }

    /// Returns the balance of the brackets of `kind`.
    pub(crate) const fn of(&self, kind: BracketKind) -> Balance {
        match kind {
            BracketKind::Round => self.round,
            BracketKind::Square => self.square,
            BracketKind::Curly => self.curly,
            BracketKind::Angle => self.angle,
        }
    }

    /// Adds `bracket`, which follows this part.
    pub(crate) const fn push(&mut self, bracket: Bracket) {
        let balance = self.of_mut(bracket.kind);
        *balance = balance.then(bracket.balance());
    }

    /// Adds `bracket`, which this part follows.
    pub(crate) const fn push_before(&mut self, bracket: Bracket) {
        let balance = self.of_mut(bracket.kind);
        *balance = bracket.balance().then(*balance);
    }

    /// Returns the balances of this part and `next`, the one that follows it.
    #[must_use]
    pub(crate) const fn then(self, next: Self) -> Self {
        Self {
            round: self.round.then(next.round),
            square: self.square.then(next.square),
            curly: self.curly.then(next.curly),
            angle: self.angle.then(next.angle),
        }
    }

    /// Returns the balance of the brackets of `kind`, to change it.
    const fn of_mut(&mut self, kind: BracketKind) -> &mut Balance {
        match kind {
            BracketKind::Round => &mut self.round,
            BracketKind::Square => &mut self.square,
            BracketKind::Curly => &mut self.curly,
            BracketKind::Angle => &mut self.angle,
        }
    }
}

/// How the brackets around and in some that follow each other balance, so that what is before or behind a place in a very long line is known without looking at
/// each bracket there (BRACKET-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stretch {
    /// Those of the block before it.
    before: Balances,
    /// Its own.
    own: Balances,
    /// Those of the block behind it.
    behind: Balances,
}

/// The brackets of some lines that follow each other, and how they balance, so that a search for a partner passes over the block without looking at each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BracketBlock {
    /// The brackets in the order of the text, those without a partner too.
    pub(crate) brackets: Vec<Bracket>,
    /// How they balance.
    pub(crate) balances: Balances,
    /// How they balance around every [`STRETCH_LENGTH`] of them.
    stretches: Vec<Stretch>,
}

impl BracketBlock {
    /// Finds the brackets of `lines`, which are those of `snapshot` from `first_line` on: the characters that are punctuation (BRACKET-002, BRACKET-004).
    pub(crate) fn new(lines: &[SpansOfLine], first_line: usize, snapshot: &TextSnapshot) -> Self {
        let mut brackets = Vec::new();
        for (line, line_spans) in lines.iter().enumerate() {
            let mut spans = line_spans.spans.iter().filter(|span| span.classification == Classification::PUNCTUATION).peekable();
            if spans.peek().is_none() {
                continue;
            }
            let text = snapshot.line_text(LineIndex::new(first_line.saturating_add(line))).unwrap_or_default();
            for span in spans {
                let (start, end) = (span.range.start.get(), span.range.end.get());
                let characters = text.get(start..end).unwrap_or_default().char_indices();
                brackets.extend(characters.filter_map(|(offset, character)| Bracket::of(character, line, start.saturating_add(offset))));
            }
        }
        Self::of(brackets)
    }

    /// Returns the block with `brackets`, which are in the order of the text.
    fn of(brackets: Vec<Bracket>) -> Self {
        let mut balances = Balances::default();
        let mut stretches = Vec::with_capacity(brackets.len().div_ceil(STRETCH_LENGTH));
        for stretch in brackets.chunks(STRETCH_LENGTH) {
            let own = Balances::of_all(stretch);
            stretches.push(Stretch { before: balances, own, behind: Balances::default() });
            balances = balances.then(own);
        }
        let mut behind = Balances::default();
        for stretch in stretches.iter_mut().rev() {
            stretch.behind = behind;
            behind = stretch.own.then(behind);
        }
        Self { brackets, balances, stretches }
    }

    /// Returns the indexes of the brackets at `offsets` of the line `line` of the block.
    pub(crate) fn indexes_in(&self, line: usize, offsets: &Range<usize>) -> Range<usize> {
        let index_of = |offset: usize| self.brackets.partition_point(|bracket| (bracket.line, bracket.offset) < (line, offset));
        index_of(offsets.start)..index_of(offsets.end)
    }

    /// Returns how the brackets of the block before the one with the index `index` balance.
    pub(crate) fn balances_before(&self, index: usize) -> Balances {
        let (mut balances, others) = self.rest_before(index);
        for bracket in others {
            balances.push(*bracket);
        }
        balances
    }

    /// Returns how the brackets of the block balance from the one with the index `index` on.
    pub(crate) fn balances_from(&self, index: usize) -> Balances {
        let (others, mut balances) = self.rest_from(index);
        others.iter().rev().for_each(|bracket| balances.push_before(*bracket));
        balances
    }

    /// Returns how the brackets before the stretch of the one with the index `index` balance, and those between them and it, which are fewer than
    /// [`STRETCH_LENGTH`].
    fn rest_before(&self, index: usize) -> (Balances, &[Bracket]) {
        let start = stretch_start(index);
        match self.stretches.get(stretch_of(index)) {
            Some(stretch) => (stretch.before, self.brackets.get(start..index).unwrap_or_default()),
            None => (self.balances, &[]),
        }
    }

    /// Returns the brackets from the one with the index `index` to the end of its stretch, at most [`STRETCH_LENGTH`], and how those behind them balance.
    fn rest_from(&self, index: usize) -> (&[Bracket], Balances) {
        let end = stretch_start(index).saturating_add(STRETCH_LENGTH).min(self.brackets.len());
        match self.stretches.get(stretch_of(index)) {
            Some(stretch) => (self.brackets.get(index..end).unwrap_or_default(), stretch.behind),
            None => (&[], Balances::default()),
        }
    }

    /// Returns the closing bracket of `kind` that closes the innermost of `open_count` pairs and one around them, looking from the bracket with the index
    /// `from` on. When it is not in this block, `open_count` is what is open at its end. It passes over stretches without looking at each bracket.
    pub(crate) fn closing_from(&self, from: usize, kind: BracketKind, open_count: &mut usize) -> Option<Bracket> {
        let begun = partner(self.rest_from(from).0.iter(), kind, true, open_count);
        if begun.is_some() {
            return begun;
        }
        for (number, stretch) in self.stretches.iter().enumerate().skip(stretch_of(from).saturating_add(1)) {
            match stretch.own.of(kind).open_behind(*open_count) {
                Some(behind) => *open_count = behind,
                None => return partner(self.rest_from(number.saturating_mul(STRETCH_LENGTH)).0.iter(), kind, true, open_count),
            }
        }
        None
    }

    /// Does what [`BracketBlock::closing_from`] does for the opening bracket, looking back from the one before the index `until`.
    pub(crate) fn opening_before(&self, until: usize, kind: BracketKind, open_count: &mut usize) -> Option<Bracket> {
        let until = until.min(self.brackets.len());
        let begun = partner(self.brackets.get(stretch_start(until)..until).unwrap_or_default().iter().rev(), kind, false, open_count);
        if begun.is_some() {
            return begun;
        }
        for (number, stretch) in self.stretches.iter().enumerate().take(stretch_of(until)).rev() {
            match stretch.own.of(kind).open_before(*open_count) {
                Some(before) => *open_count = before,
                None => return partner(self.rest_from(number.saturating_mul(STRETCH_LENGTH)).0.iter().rev(), kind, false, open_count),
            }
        }
        None
    }
}

/// Returns the number of the stretch that the bracket with the index `index` is in.
const fn stretch_of(index: usize) -> usize {
    index / STRETCH_LENGTH
}

/// Returns the index of the first bracket of the stretch that the bracket with the index `index` is in.
const fn stretch_start(index: usize) -> usize {
    stretch_of(index).saturating_mul(STRETCH_LENGTH)
}

/// Returns the first of `brackets`, in the order in which they are looked at, that ends the pair around `open_count` others of `kind`. `is_forward` says
/// whether they are looked at from the first to the last, where an opening bracket begins a pair and a closing one ends it.
fn partner<'block>(brackets: impl Iterator<Item = &'block Bracket>, kind: BracketKind, is_forward: bool, open_count: &mut usize) -> Option<Bracket> {
    for bracket in brackets.filter(|bracket| bracket.kind == kind) {
        if bracket.is_opening == is_forward {
            *open_count = open_count.saturating_add(1);
        } else if *open_count == 0 {
            return Some(*bracket);
        } else {
            *open_count = open_count.saturating_sub(1);
        }
    }
    None
}

#[cfg(test)]
#[path = "../tests/unit/bracket_block.rs"]
mod tests;
