//! The [`Selections`] type.

use std::{cmp::Ordering, ops::Range, sync::Arc};

use rustide_text::ByteOffset;

use crate::Selection;

/// Every selection of a document, one per caret, in text order and never overlapping, and which of them is the
/// primary one: the caret the bottom bar's position shows and the one that stays when the others are removed
/// (EDITOR-096 to EDITOR-104).
///
/// Clones share the carets, so cloning them, and comparing them with a clone, costs the same however many there are.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Selections {
    /// The carets, in text order; never empty.
    carets: Arc<[Caret]>,
    /// The index of the primary caret in `carets`.
    primary: usize,
}

impl Selections {
    /// Creates the selections of a document with one caret, selecting `selection`.
    pub fn new(selection: Selection) -> Self {
        let caret = Caret { selection, goal_column: None, virtual_space: VirtualSpace::default(), padding: Padding::Spaces };
        Self { carets: Arc::from([caret]), primary: 0 }
    }

    /// Creates the selections `selections`, with the one at `primary` as the primary one. Selections that touch or
    /// overlap merge into one; an empty list gives one caret at the start of the text.
    pub fn from_selections(selections: impl IntoIterator<Item = Selection>, primary: usize) -> Self {
        let carets: Vec<Caret> = selections
            .into_iter()
            .map(|selection| Caret { selection, goal_column: None, virtual_space: VirtualSpace::default(), padding: Padding::Spaces })
            .collect();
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

    /// Returns the selections that reach into `range`, ends included, in text order, each with how far its ends stand
    /// past their line's end: those a row showing `range` draws. Finding the first takes a binary search, so drawing a
    /// row costs the same however many carets there are.
    pub fn overlapping(&self, range: Range<ByteOffset>) -> impl Iterator<Item = (Selection, VirtualSpace)> + '_ {
        let first = self.carets.partition_point(|caret| caret.selection.end() < range.start);
        self.carets
            .get(first..)
            .unwrap_or_default()
            .iter()
            .map(|caret| (caret.selection, caret.virtual_space))
            .take_while(move |(selection, _)| selection.start() <= range.end)
    }

    /// Returns how far each selection's ends stand past their line's end, in the order of [`Self::all`].
    pub fn virtual_spaces(&self) -> impl ExactSizeIterator<Item = VirtualSpace> + '_ {
        self.carets.iter().map(|caret| caret.virtual_space)
    }

    /// Returns how far the primary selection's ends stand past their line's end.
    pub fn primary_virtual_space(&self) -> VirtualSpace {
        self.carets.get(self.primary).map_or_else(VirtualSpace::default, |caret| caret.virtual_space)
    }

    /// Returns these selections with every caret back at the text, none past its line's end.
    #[must_use]
    pub fn without_virtual_space(&self) -> Self {
        let carets = self.carets.iter().map(|caret| Caret { virtual_space: VirtualSpace::default(), padding: Padding::Spaces, ..*caret }).collect();
        Self { carets, primary: self.primary }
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
        Self { carets: self.carets.iter().map(|caret| Caret { goal_column: None, ..*caret }).collect(), primary: self.primary }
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
    /// How far the selection's ends stand past their line's end.
    pub(crate) virtual_space: VirtualSpace,
    /// What typing at the caret fills the space past its line's end with.
    pub(crate) padding: Padding,
}

impl Caret {
    /// Returns how far the selection's start stands past its line's end: the columns typing there pads with spaces.
    pub(crate) fn start_virtual_columns(&self) -> usize {
        let (selection, space) = (self.selection, self.virtual_space);
        match selection.anchor.cmp(&selection.head) {
            Ordering::Less => space.anchor,
            Ordering::Greater => space.head,
            Ordering::Equal => space.anchor.min(space.head),
        }
    }

    /// Returns whether the selection lies wholly past its line's end: it selects no text, but its ends stand at
    /// different columns.
    pub(crate) fn is_virtual_only(&self) -> bool {
        self.selection.is_empty() && self.virtual_space.anchor != self.virtual_space.head
    }
}

/// What typing at a caret standing past its line's end fills the line with, up to the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Padding {
    /// Spaces from the line's end, as for column carets (EDITOR-116).
    Spaces,
    /// The line's whole indentation, in the file's kind, replacing the white space the line holds: the caret stands at
    /// the indentation of an empty line (EDITOR-130, EDITOR-131).
    Indentation,
}

/// How many columns past the end of its line each end of a selection stands. Column carets stand there (EDITOR-116): a
/// column of carets keeps its column on lines shorter than it, and typing on such a line first pads it with spaces up
/// to the caret. So does a single caret at the indentation of an empty line (EDITOR-130), where typing first fills the
/// line with its indentation (EDITOR-131).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct VirtualSpace {
    /// The columns past the line's end of the selection's anchor.
    pub anchor: usize,
    /// The columns past the line's end of the caret.
    pub head: usize,
}

#[cfg(test)]
#[path = "../tests/unit/selections.rs"]
mod tests;
