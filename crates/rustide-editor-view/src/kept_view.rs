//! The [`KeptView`] type.

use std::mem;

use rustide_editor::{EditorModel, PaneCarets, ZoomLevel};
use rustide_text::TextVersion;

/// What a view of a text has of its own in the model of that text, kept for as long as the model is not the view's: for the pane of a split editor that
/// the editor's own fields are not about (SPLIT-022), and for an embedded editor whose text is put in place anew (PEEK-006).
pub(crate) struct KeptView {
    /// The carets and their selections.
    pub(crate) carets: PaneCarets,
    /// The zoom, which is the view's own.
    pub(crate) zoom: ZoomLevel,
}

impl KeptView {
    /// Returns what a new view of the text at `version` has: one caret at the beginning of the text, and `zoom`.
    pub(crate) fn at_start(version: TextVersion, zoom: ZoomLevel) -> Self {
        Self { carets: PaneCarets::at_start(version), zoom }
    }

    /// Swaps the carets and the zoom with those of `model`, so that the model is this view's and what it had before is kept here.
    pub(crate) fn exchange_with(&mut self, model: &mut EditorModel) {
        model.exchange_carets(&mut self.carets);
        let zoom = model.zoom();
        model.set_zoom(mem::replace(&mut self.zoom, zoom));
    }

    /// Puts the carets and the zoom into `model`, which holds another text than the one they were kept for: every caret and selection is at the same place
    /// of that text, as far as the text reaches.
    pub(crate) fn put_into(&self, model: &mut EditorModel) {
        model.set_selections(self.carets.selections());
        model.set_zoom(self.zoom);
    }
}

#[cfg(test)]
#[path = "../tests/unit/kept_view.rs"]
mod tests;
