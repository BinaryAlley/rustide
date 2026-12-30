//! Where the user is in a document, for documents that come back with their solution (SOLSTATE-021).

use gpui::Context;
use rustide_editor::{EditorModel, Selection, Selections};
use rustide_text::LineIndex;
use rustide_workspace::{DocumentPlace, PlacedSelection};

use crate::{
    EditorView,
    editor_geometry::{to_count, to_float},
    editor_navigation::expand_regions_hiding,
};

/// What is still to happen in an editor because its document came back with its solution.
#[derive(Debug, Default)]
pub(crate) struct ComingBack {
    /// Where the document is to be once its text is there (SOLSTATE-021).
    pub(crate) place: Option<DocumentPlace>,
    /// Whether the document was opened together with others and was not shown since, so that nothing is asked for it yet (SOLSTATE-034).
    pub(crate) waits_to_be_shown: bool,
}

impl EditorView {
    /// Returns where the user is in the document, of a split editor in the pane with the focus. Until the text is there, that is where the document is to be.
    pub(crate) fn current_place(&self) -> Option<DocumentPlace> {
        let Some(model) = self.model() else { return self.coming_back.place.clone() };
        let snapshot = model.snapshot();
        let placed = |selection: Selection| PlacedSelection { anchor: snapshot.position_of(selection.anchor), head: snapshot.position_of(selection.head) };
        Some(DocumentPlace {
            selections: model.selections().all().map(placed).collect(),
            main: model.selections().primary_index(),
            first_line: model.outlining().display_map().line_of_row(self.row_at_top()),
            first_column: to_count(self.scroll_left.floor()),
        })
    }

    /// Puts the document at `place`, at once or as soon as its text is there.
    pub(crate) fn return_to(&mut self, place: DocumentPlace, context: &mut Context<'_, Self>) {
        if let Ok(model) = self.model_mut() {
            put_selections(model, &place);
        }
        self.coming_back.place = Some(place);
        self.scroll_to_returning_place();
        context.notify();
    }

    /// Scrolls to where the document is to be, if it came back and its text is there. In a text whose lines are still being measured, how far right that can be
    /// turns out later ([`Self::end_returning`]).
    pub(crate) fn scroll_to_returning_place(&mut self) {
        let Some(model) = self.model() else { return };
        let (is_measured, last_line) = (model.line_measuring().is_none(), model.snapshot().last_line());
        let Some((first_line, first_column)) = self.coming_back.place.as_ref().map(|place| (place.first_line, place.first_column)) else { return };
        self.keep_line_at(LineIndex::new(first_line.get().min(last_line.get())), 0.0);
        self.scroll_left = to_float(first_column);
        if is_measured {
            self.end_returning();
        }
    }

    /// Keeps a document that came back at its text, however far right it was before, now that the lengths of its lines are known.
    pub(crate) fn end_returning(&mut self) {
        if self.coming_back.place.take().is_some() {
            let widest = self.model().map_or(0, EditorModel::widest_columns);
            self.scroll_left = self.scroll_left.min(to_float(widest));
        }
    }
}

/// Puts the carets and selections of `place` into `model`, each end as near as the text allows, and expands the collapsed regions that hide them.
pub(crate) fn put_selections(model: &mut EditorModel, place: &DocumentPlace) {
    let snapshot = model.snapshot();
    // Nobody lands inside of a collapsed region (EDITOR-153).
    for placed in &place.selections {
        for end in [placed.anchor, placed.head] {
            expand_regions_hiding(model, snapshot.offset_of(end));
        }
    }
    let selections = place.selections.iter().map(|placed| Selection::new(snapshot.offset_of(placed.anchor), snapshot.offset_of(placed.head)));
    model.set_selections(&Selections::from_selections(selections, place.main));
}
