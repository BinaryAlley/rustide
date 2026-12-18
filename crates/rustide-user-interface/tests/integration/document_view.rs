//! Integration tests for what a [`DocumentView`] does that keeps the contract's defaults.

use std::path::Path;

use gpui::{AppContext as _, TestAppContext};
use rustide_user_interface::{DocumentEntry, UndoDirection};

use crate::fake_document_view::FakeDocumentView;

/// Covers UNDOREDO-010: a document without a history has nothing to undo, and says so when it is asked to.
#[test]
fn take_steps_when_the_document_has_no_history_should_refuse_them() {
    for (direction, expected) in [(UndoDirection::Undo, "This document has nothing to undo."), (UndoDirection::Redo, "This document has nothing to redo.")] {
        // Arrange
        let context = TestAppContext::single();
        let entry = context.update(|app| {
            let view = app.new(|view_context| FakeDocumentView::new(Path::new("/work/image.png"), view_context));
            DocumentEntry::new(&view, app)
        });

        // Act
        let steps = context.read(|app| (entry.step_count(direction, app), entry.step_names(direction, 0..10, app), entry.step_version(app)));
        let outcome = context.update(|app| entry.take_steps(direction, 1, app));

        // Assert
        assert_eq!(steps, (0, Vec::new(), 0), "case: {direction:?}");
        assert_eq!(outcome, Err(expected.to_owned()), "case: {direction:?}");
    }
}
