//! The [`Selections`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

use crate::Selection;

/// Every selection of a document, one per caret, in text order and never overlapping, and which of them is the
/// primary one: the caret the bottom bar's position shows and the one that stays when the others are removed
/// (EDITOR-096 to EDITOR-104).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Selections {
    /// The carets, in text order; never empty.
    carets: Vec<Caret>,
    /// The index of the primary caret in `carets`.
    primary: usize,
}

impl Selections {
    /// Creates the selections of a document with one caret, selecting `selection`.
    pub fn new(selection: Selection) -> Self {
        Self { carets: vec![Caret { selection, goal_column: None }], primary: 0 }
    }

    /// Creates the selections `selections`, with the one at `primary` as the primary one. Selections that touch or
    /// overlap merge into one; an empty list gives one caret at the start of the text.
    pub fn from_selections(selections: impl IntoIterator<Item = Selection>, primary: usize) -> Self {
        let carets: Vec<Caret> = selections.into_iter().map(|selection| Caret { selection, goal_column: None }).collect();
        Self::from_carets(carets, primary)
    }

    /// Returns the primary selection.
    pub fn primary(&self) -> Selection {
        self.carets.get(self.primary).map_or_else(Selection::default, |caret| caret.selection)
    }

    /// Returns the index of the primary selection in text order.
    pub const fn primary_index(&self) -> usize {
        self.primary
    }

    /// Returns every selection, in text order.
    pub fn all(&self) -> impl ExactSizeIterator<Item = Selection> + '_ {
        self.carets.iter().map(|caret| caret.selection)
    }

    /// Returns the selections that reach into `range`, ends included, in text order: those a row showing `range` draws.
    /// Finding the first takes a binary search, so drawing a row costs the same however many carets there are.
    pub fn overlapping(&self, range: Range<ByteOffset>) -> impl Iterator<Item = Selection> + '_ {
        let first = self.carets.partition_point(|caret| caret.selection.end() < range.start);
        self.carets.get(first..).unwrap_or_default().iter().map(|caret| caret.selection).take_while(move |selection| selection.start() <= range.end)
    }

    /// Returns the number of carets.
    pub fn count(&self) -> usize {
        self.carets.len()
    }

    /// Returns whether there is only one caret.
    pub fn is_single(&self) -> bool {
        self.carets.len() == 1
    }

    /// Returns the carets, with the goal columns vertical moves keep.
    pub(crate) fn carets(&self) -> &[Caret] {
        &self.carets
    }

    /// Creates selections from `carets`, with the one at `primary` as the primary one, merging those that touch or
    /// overlap.
    pub(crate) fn from_carets(carets: Vec<Caret>, primary: usize) -> Self {
        let mut tagged: Vec<(usize, Caret)> = carets.into_iter().enumerate().collect();
        if tagged.is_empty() {
            return Self::new(Selection::default());
        }
        tagged.sort_by_key(|(_, caret)| (caret.selection.start(), caret.selection.end()));
        let mut merged: Vec<(bool, Caret)> = Vec::with_capacity(tagged.len());
        for (index, caret) in tagged {
            let is_primary = index == primary;
            match merged.last_mut() {
                Some((was_primary, last)) if caret.selection.start() <= last.selection.end() => {
                    let keeps_direction = if is_primary { caret.selection } else { last.selection };
                    let (start, end) = (last.selection.start(), last.selection.end().max(caret.selection.end()));
                    last.selection = if keeps_direction.head < keeps_direction.anchor { Selection::new(end, start) } else { Selection::new(start, end) };
                    *was_primary = *was_primary || is_primary;
                }
                Some(_) | None => merged.push((is_primary, caret)),
            }
        }
        let primary_index = merged.iter().position(|(is_primary, _)| *is_primary).unwrap_or(0);
        Self { carets: merged.into_iter().map(|(_, caret)| caret).collect(), primary: primary_index }
    }

    /// Returns these selections with every caret's goal column cleared, as the undo history keeps them.
    pub(crate) fn without_goals(&self) -> Self {
        Self { carets: self.carets.iter().map(|caret| Caret { selection: caret.selection, goal_column: None }).collect(), primary: self.primary }
    }
}

impl Default for Selections {
    fn default() -> Self {
        Self::new(Selection::default())
    }
}

/// One caret and its selection, with the visual column vertical moves try to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Caret {
    /// The caret's selection; empty, it is just the caret.
    pub(crate) selection: Selection,
    /// The visual column up and down try to keep, set by the first of a run of vertical moves.
    pub(crate) goal_column: Option<usize>,
}

#[cfg(test)]
#[path = "../tests/unit/selections.rs"]
mod tests;
