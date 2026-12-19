//! The editor's part in the navigation history (specs/shell/navigation-history.md): telling it about caret movements
//! and edits, and going back to a place.

use gpui::Context;
use rustide_editor::{EditorModel, Selection};
use rustide_text::{ByteOffset, TextPosition};
use rustide_user_interface::NavigationService;

use crate::EditorView;

impl EditorView {
    /// Tells the navigation history what changed since it last heard from this editor: an edit, with the range it
    /// replaced and where the main caret stands after it (NAVHIST-020, NAVHIST-023), or, when
    /// `should_report_caret_movement` holds, the main caret's single movement (NAVHIST-020). Anything else, such as a
    /// caret moved by outlining or by going to a place, is only remembered.
    pub(crate) fn follow_navigation(&mut self, should_report_caret_movement: bool, context: &mut Context<'_, Self>) {
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let caret = snapshot.position_of(model.selection().head);
        let change = self
            .navigation_point
            .as_ref()
            .filter(|(previous, _)| previous.version() != snapshot.version())
            .and_then(|(previous, _)| model.changed_since(previous.version()).ok().flatten().map(|change| (previous, change)))
            .map(|(previous, change)| (previous.position_of(change.start)..previous.position_of(change.old_end), snapshot.position_of(change.new_end)));
        let previous_caret = self.navigation_point.as_ref().filter(|(previous, _)| previous.version() == snapshot.version()).map(|(_, previous)| *previous);
        self.navigation_point = Some((snapshot, caret));
        match (change, previous_caret) {
            (Some((replaced, new_end)), _) => NavigationService::report_edit(context, self.file_path(), replaced, new_end, caret),
            (None, Some(from)) if should_report_caret_movement && from != caret => {
                NavigationService::report_caret_movement(context, self.file_path(), from, caret);
            }
            (None, Some(_) | None) => {}
        }
    }

    /// Puts a single caret at `position` with no selection, expanding the collapsed regions that hide it, and scrolls
    /// only as far as needed to show it (NAVHIST-030). Nothing is edited or reported (NAVHIST-022, NAVHIST-032).
    pub(crate) fn go_to_navigation_place(&mut self, position: TextPosition, context: &mut Context<'_, Self>) {
        let Ok(model) = self.model_mut() else {
            tracing::debug!(path = %self.file_path().display(), "a place in a document that is not open yet was not reached");
            return;
        };
        let offset = model.snapshot().offset_of(position);
        expand_regions_hiding(model, offset);
        model.set_selection(Selection::caret(offset));
        self.reveal_place();
        self.follow_navigation(false, context);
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
