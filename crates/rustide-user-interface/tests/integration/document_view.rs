//! Integration tests for what a [`DocumentView`] does that keeps the contract's defaults.

use std::{env, path::Path};

use futures_channel::oneshot;
use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_user_interface::{AgentFolders, ClosedFolder, ClosedFolders, CommandDispatcher, DocumentEntry, FolderPlace, UndoDirection};
use serde_json::json;

use crate::fake_document_view::FakeDocumentView;

/// Covers CONVENTION-044: a document that has something to do before it is saved is saved after that, on behalf of whoever wanted it, and not when that fails.
#[test]
fn save_when_the_document_prepares_itself_should_save_after_that_for_the_same_one() {
    const REFUSAL: &str = "The folder is closed.";
    let connection = AgentConnectionId::new(4);
    let agent = CommandOrigin::Agent(Some(connection));
    let cases = [
        ("a person", CommandOrigin::User, Ok(()), Ok(()), 1),
        ("a failure", CommandOrigin::User, Err("It is too large.".to_owned()), Err("It is too large.".to_owned()), 0),
        ("an agent whose folder is closed meanwhile", agent, Ok(()), Err(REFUSAL.to_owned()), 0),
    ];
    for (case, origin, prepared, expected, save_count) in cases {
        // Arrange
        let folder = env::temp_dir().join("work");
        let context = TestAppContext::single();
        let (gate, opened) = oneshot::channel();
        let entry = context.update(|app| {
            AgentFolders::give(app, connection, vec![FolderPlace::new(folder.clone())]);
            let view = app.new(|view_context| {
                let mut fake = FakeDocumentView::new(&folder.join("notes.txt"), view_context);
                fake.preparation = Some((opened, prepared));
                fake
            });
            DocumentEntry::new(&view, app)
        });

        // Act
        let saving = context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| entry.save(origin_app)));
        context.run_until_parked();
        let (before, is_under_way) = context.update(|app| (entry.state(app), DocumentEntry::saves(app).is_under_way()));
        context.update(|app| ClosedFolders::close(app, ClosedFolder::new(folder, REFUSAL)));
        drop(gate);
        let outcome = context.foreground_executor().block_test(saving);

        // Assert
        assert_eq!((before, is_under_way), (json!({ "saves": 0 }), true), "{case}");
        assert_eq!(outcome, expected, "{case}");
        let (after, is_still_under_way) = context.update(|app| (entry.state(app), DocumentEntry::saves(app).is_under_way()));
        assert_eq!((after, is_still_under_way), (json!({ "saves": save_count }), false), "{case}");
    }
}

/// Covers CONVENTION-044 and MCPOPTIONS-043: an agent whose save has waited is refused when MCP is off by then.
#[test]
fn save_when_mcp_is_off_once_the_document_is_ready_should_refuse_an_agent() {
    // Arrange
    let context = TestAppContext::single();
    let connection = AgentConnectionId::new(4);
    let folder = env::temp_dir().join("work");
    let (gate, opened) = oneshot::channel();
    let entry = context.update(|app| {
        AgentFolders::give(app, connection, vec![FolderPlace::new(folder.clone())]);
        let view = app.new(|view_context| {
            let mut fake = FakeDocumentView::new(&folder.join("notes.txt"), view_context);
            fake.preparation = Some((opened, Ok(())));
            fake
        });
        DocumentEntry::new(&view, app)
    });
    let agent = CommandOrigin::Agent(Some(connection));
    let saving = context.update(|app| CommandDispatcher::run_for(app, agent, |origin_app| entry.save(origin_app)));
    drop(gate);

    // Act
    let outcome = context.foreground_executor().block_test(saving);

    // Assert
    let refusal = outcome.expect_err("nothing is saved for an agent while MCP is off");
    assert!(refusal.contains("MCP"), "{refusal}");
    assert_eq!(context.update(|app| entry.state(app)), json!({ "saves": 0 }));
}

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
