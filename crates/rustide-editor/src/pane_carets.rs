//! The [`PaneCarets`] type.

use rustide_text::{Bias, ByteOffset, TextBuffer, TextVersion};

use crate::{Selection, Selections, bracket_pair::InsertedPair, editor_model::ColumnSelection};

/// The carets and selections of the pane of a split editor that is not edited right now (SPLIT-012). An [`crate::EditorModel`] holds those of one pane, the
/// one with the focus, and [`crate::EditorModel::exchange_carets`] swaps the two.
///
/// They belong to the text at one version. When the text has changed since, they are moved along before they are used (AGENTS.md rule 25): a caret where text
/// was inserted stays before that text, and one inside text that was replaced moves to where the replaced text began.
#[derive(Debug, Clone)]
pub struct PaneCarets {
    /// The carets and their selections.
    pub(crate) selections: Selections,
    /// The rectangle that the column caret commands extend, while they run one after another.
    pub(crate) column_selection: Option<ColumnSelection>,
    /// Whether the carets are those of a rectangle (EDITOR-144).
    pub(crate) has_rectangle: bool,
    /// The selections that Expand Selection grew from, most recent last.
    pub(crate) expansions: Vec<Selections>,
    /// The pairs that typing inserted and a caret is still between.
    pub(crate) inserted_pairs: Vec<InsertedPair>,
    /// The version of the text that all of this belongs to.
    pub(crate) version: TextVersion,
}

impl PaneCarets {
    /// Returns what a new pane has: one caret at the beginning of the text, which is at `version`.
    pub fn at_start(version: TextVersion) -> Self {
        Self::new(Selections::default(), version)
    }

    /// Returns the carets and their selections, as they were in the text at [`Self::version`].
    pub const fn selections(&self) -> &Selections {
        &self.selections
    }

    /// Returns the version of the text that the carets belong to.
    pub const fn version(&self) -> TextVersion {
        self.version
    }

    /// Returns the carets for another model that holds the same text, where that text is at `version`.
    #[must_use]
    pub fn for_same_text(self, version: TextVersion) -> Self {
        Self { version, ..self }
    }

    /// Returns `selections` of the text at `version`, with nothing under way.
    pub(crate) const fn new(selections: Selections, version: TextVersion) -> Self {
        Self { selections, column_selection: None, has_rectangle: false, expansions: Vec::new(), inserted_pairs: Vec::new(), version }
    }

    /// Returns the carets and their selections where they are in the text of `buffer` as it is now. Carets that came to touch are one.
    pub(crate) fn selections_in(&self, buffer: &TextBuffer) -> Selections {
        if self.version == buffer.version() {
            return self.selections.clone();
        }
        let snapshot = buffer.snapshot();
        // A version that the buffer does not know is none that carets were kept for, so they are only kept inside the text then.
        let moved = |offset: ByteOffset| snapshot.floor_to_character(buffer.map_offset(offset, self.version, Bias::Left).unwrap_or(offset));
        let selections = self.selections.all().map(|selection| Selection::new(moved(selection.anchor), moved(selection.head)));
        Selections::from_selections(selections, self.selections.primary_index())
    }
}

#[cfg(test)]
#[path = "../tests/unit/pane_carets.rs"]
mod tests;
