//! Integration tests for what a [`DocumentView`] does that keeps the contract's defaults.

use std::path::Path;

use gpui::{AppContext as _, TestAppContext};
use rustide_text::{ByteOffset, LineIndex, TextPosition};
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

/// Covers FINDFILES-011 and FINDFILES-034: a document whose editor shows no text has none to search, and is still gone to.
#[test]
fn select_range_when_the_editor_selects_nothing_should_put_the_caret_at_the_start() {
    // Arrange
    let context = TestAppContext::single();
    let entry = context.update(|app| {
        let view = app.new(|view_context| FakeDocumentView::new(Path::new("/work/image.png"), view_context));
        DocumentEntry::new(&view, app)
    });
    let at = |line, column| TextPosition::new(LineIndex::new(line), ByteOffset::new(column));

    // Act
    context.update(|app| entry.select_range(at(2, 3)..at(2, 8), app));

    // Assert
    context.read(|app| {
        assert_eq!(entry.selected_range(app), Some(at(2, 3)..at(2, 3)));
        assert!(entry.text_snapshot(app).is_none());
    });
}

/// Covers GODEF-002 and GODEF-019: a document whose editor has no view to put a line in the middle of is still gone to when the name of a symbol in it is.
#[test]
fn go_to_position_in_middle_when_the_editor_only_goes_to_positions_should_put_the_caret_there() {
    // Arrange
    let context = TestAppContext::single();
    let entry = context.update(|app| {
        let view = app.new(|view_context| FakeDocumentView::new(Path::new("/work/image.png"), view_context));
        DocumentEntry::new(&view, app)
    });
    let at = |line, column| TextPosition::new(LineIndex::new(line), ByteOffset::new(column));

    // Act
    context.update(|app| entry.go_to_position_in_middle(at(2, 3), app));

    // Assert
    context.read(|app| assert_eq!((entry.selected_range(app), entry.caret_position(app)), (Some(at(2, 3)..at(2, 3)), Some(at(2, 3)))));
}
