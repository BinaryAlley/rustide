//! The [`BracketBlock`] type, with what a [`Bracket`] is and how the brackets of a part of the text balance.

use std::ops::Range;

use rustide_syntax::Classification;
use rustide_text::{LineIndex, TextSnapshot};

use crate::classification_map::SpansOfLine;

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

/// The brackets of some lines that follow each other, and how they balance, so that a search for a partner passes over the block without looking at each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BracketBlock {
    /// The brackets in the order of the text, those without a partner too.
    pub(crate) brackets: Vec<Bracket>,
    /// How they balance.
    pub(crate) balances: Balances,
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
        let mut balances = Balances::default();
        for bracket in &brackets {
            balances.push(*bracket);
        }
        Self { brackets, balances }
    }

    /// Returns the brackets on `lines`, counted from the first line of the block.
    pub(crate) fn brackets_on(&self, lines: Range<usize>) -> &[Bracket] {
        let index_of = |line: usize| self.brackets.partition_point(|bracket| bracket.line < line);
        self.brackets.get(index_of(lines.start)..index_of(lines.end)).unwrap_or_default()
    }

    /// Returns the index of the bracket at `offset` of the line `line` of the block, if there is one.
    pub(crate) fn index_at(&self, line: usize, offset: usize) -> Option<usize> {
        self.brackets.binary_search_by_key(&(line, offset), |bracket| (bracket.line, bracket.offset)).ok()
    }

    /// Returns the closing bracket of `kind` that closes the innermost of `open_count` pairs and one around them, looking from the bracket with the index
    /// `from` on. When it is not in this block, `open_count` is what is open at its end.
    pub(crate) fn closing_from(&self, from: usize, kind: BracketKind, open_count: &mut usize) -> Option<Bracket> {
        partner(self.brackets.iter().skip(from), kind, true, open_count)
    }

    /// Does what [`BracketBlock::closing_from`] does for the opening bracket, looking back from the one before the index `until`.
    pub(crate) fn opening_before(&self, until: usize, kind: BracketKind, open_count: &mut usize) -> Option<Bracket> {
        partner(self.brackets.iter().take(until).rev(), kind, false, open_count)
    }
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
