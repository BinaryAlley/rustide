//! The editor's part in the navigation history (specs/shell/navigation-history.md): telling it about caret movements
//! and edits, and going back to a place.

use std::ops::Range;

use gpui::Context;
use rustide_editor::{EditorModel, Selection};
use rustide_text::{ByteOffset, TextPosition};
use rustide_user_interface::NavigationService;

use crate::{EditorView, editor_view::PlaceToShow};

/// What the navigation history may record of an action in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavigationReport {
    /// Where the caret moved to, and edits.
    MovementsAndEdits,
    /// Edits only.
    Edits,
    /// Nothing, because a feature changed the text without the user going anywhere (QUICKFIND-024). Places still follow the change.
    Nothing,
}

impl EditorView {
    /// Tells the navigation history what changed since it last heard from this editor: an edit, with the range it
    /// replaced and where the main caret stands after it (NAVHIST-020, NAVHIST-023), or, when
    /// `report` has movements in it, the main caret's single movement (NAVHIST-020). Anything else, such as a
    /// caret moved by outlining or by going to a place, is only remembered.
    pub(crate) fn follow_navigation(&mut self, report: NavigationReport, context: &mut Context<'_, Self>) {
        // The caret of an embedded editor is in no document that Navigate Backward could go back to.
        if self.embedding.is_inside() {
            return;
        }
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let caret = snapshot.position_of(model.selection().head);
        let change = self
            .navigation_point
            .as_ref()
            .filter(|(previous, _)| previous.version() != snapshot.version())
            .and_then(|(previous, _)| model.changed_since(previous.version()).ok().flatten().map(|change| (previous.clone(), change)));
        let previous_caret = self.navigation_point.as_ref().filter(|(previous, _)| previous.version() == snapshot.version()).map(|(_, previous)| *previous);
        self.navigation_point = Some((snapshot.clone(), caret));
        match (change, previous_caret) {
            (Some((before, change)), _) if report == NavigationReport::Nothing => {
                NavigationService::report_change(context, self.file_path(), &before, &snapshot, change);
            }
            (Some((before, change)), _) => NavigationService::report_edit(context, self.file_path(), &before, &snapshot, change, caret),
            (None, Some(from)) if report == NavigationReport::MovementsAndEdits && from != caret => {
                NavigationService::report_caret_movement(context, self.file_path(), from, caret);
            }
            (None, Some(_) | None) => {}
        }
    }

    /// Makes `range` the only selection, with the caret at its end, expanding the collapsed regions that hide its ends, and scrolls only as far as needed to
    /// show the caret (NAVHIST-030, FINDFILES-023). An empty range is a caret without a selection. Nothing is edited or reported (NAVHIST-022, NAVHIST-032).
    pub(crate) fn go_to_navigation_place(&mut self, range: Range<TextPosition>, context: &mut Context<'_, Self>) {
        self.go_to_place(range, PlaceToShow::Caret, NavigationReport::Edits, context);
    }

    /// Makes `range` the only selection as [`EditorView::go_to_navigation_place`] does, but from its end to its start, so that the caret is at its start:
    /// where going to a symbol leaves the caret in the name that it selects (GODEF-002).
    pub(crate) fn go_to_navigation_name(&mut self, range: Range<TextPosition>, context: &mut Context<'_, Self>) {
        self.select_place(range.end, range.start, PlaceToShow::Caret, NavigationReport::Edits, context);
    }

    /// Makes `range` the only selection as [`EditorView::go_to_navigation_place`] does, scrolls to `place` and reports `report` to the navigation history.
    pub(crate) fn go_to_place(&mut self, range: Range<TextPosition>, place: PlaceToShow, report: NavigationReport, context: &mut Context<'_, Self>) {
        self.select_place(range.start, range.end, place, report, context);
    }

    /// Makes the text between `from` and `to` the only selection, with the caret at `to`, which may stand before `from`. It expands the collapsed regions that
    /// hide the two, scrolls to `place` and reports `report` to the navigation history.
    fn select_place(&mut self, from: TextPosition, to: TextPosition, place: PlaceToShow, report: NavigationReport, context: &mut Context<'_, Self>) {
        let Ok(model) = self.model_mut() else {
            tracing::debug!(path = %self.file_path().display(), "a place in a document that is not open yet was not reached");
            return;
        };
        let snapshot = model.snapshot();
        let (anchor, head) = (snapshot.offset_of(from), snapshot.offset_of(to));
        for end in [anchor, head] {
            expand_regions_hiding(model, end);
        }
        model.set_selection(Selection::new(anchor, head));
        self.show_place(place);
        self.follow_highlights(context);
        self.follow_navigation(report, context);
        self.restart_caret_blink(context);
        context.notify();
    }
}

/// Expands the collapsed regions of `model` that hide `offset`.
pub(crate) fn expand_regions_hiding(model: &mut EditorModel, offset: ByteOffset) {
    let snapshot = model.snapshot();
    for _ in 0..=model.outlining().regions().len() {
        let Some(hidden) = model.outlining().collapsed_range_containing(offset, &snapshot) else { break };
        if !model.toggle_outlining_at_line(snapshot.line_of(hidden.start)) {
            break;
        }
    }
}
