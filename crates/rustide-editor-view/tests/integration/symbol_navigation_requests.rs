//! Integration tests for the requests of Go To Definition, Go To Base, Go To Implementation and Peek Definition and what follows from their answers
//! (specs/editor/go-to-definition.md: GODEF-001, GODEF-004, GODEF-005 and GODEF-014; specs/editor/peek-definition.md: PEEK-003; AGENTS.md rule 26): a
//! change of the text while Peek Definition waits, a change in a document that is not shown, a request in another document, and a place of the results
//! as a jump in the navigation history.

use std::{path::Path, sync::Arc};

use rustide_commands::CommandOutcome;
use rustide_language::{SymbolLocation, SymbolLocations, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::{StateRegistry, StatusMessage};
use serde_json::Value;

use crate::editor_fixture::EditorFixture;

/// The text of the document that the commands run in: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of the file that the places are in: a name is declared on line 1.
const TARGET: &str = "class Target;\n";

/// Returns the place of the name that line 1 of the file `path` declares.
fn location(path: &Path) -> SymbolLocation {
    SymbolLocation { path: path.to_path_buf(), start_line: 1, start_column: 7, end_line: 1, end_column: 13, code: Vec::new() }
}

/// Returns a shell with its language service, in which `Use.cs` is open with the caret in the name `Target`, and the paths of `Use.cs` and of
/// `Target.cs`, which the language service names as the place of every definition, base and implementation once it answers, twice so that implementations are
/// listed (GODEF-004). Its answers are held.
///
/// # Errors
///
/// Returns why the shell could not be set up or a file could not be written or opened.
fn shell_that_waits() -> Result<(EditorFixture, Arc<FakeLanguageService>, String, String), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", TARGET)?;
    let source = fixture.open("Use.cs", USE)?;
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    for relation in [SymbolRelation::Definition, SymbolRelation::Base, SymbolRelation::Implementation] {
        service.set_symbol_locations(relation, vec![location(&target), location(&target)]);
    }
    service.hold_symbol_locations();
    Ok((fixture, service, source.to_string_lossy().into_owned(), target.to_string_lossy().into_owned()))
}

/// Returns the text of the status bar.
fn status_text(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
}

/// Returns whether the Find Symbol Results window is shown, as its state says.
fn are_results_shown(fixture: &EditorFixture) -> bool {
    let state = fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null);
    state.get("isShown") == Some(&Value::Bool(true))
}

/// Covers PEEK-003, GODEF-005 and AGENTS.md rule 26: a change of the text cancels the request of Peek Definition that is under way, so that the language
/// service stops searching, and neither a view nor a message comes of it.
#[test]
fn insert_text_when_a_request_of_peek_definition_is_under_way_should_cancel_it_and_open_no_view() {
    // Arrange
    let (fixture, service, _, _) = shell_that_waits().expect("the shell can be set up");
    let asked = fixture.run("edit.peek-definition", &[]);
    let was_cancelled_before = service.is_symbol_locations_cancelled(0);

    // Act
    let typed = fixture.run("editor.insert-text", &[("text", "x")]);
    let is_cancelled = service.is_symbol_locations_cancelled(0);
    service.answer_symbol_locations(0);
    fixture.settle();

    // Assert
    assert_eq!((asked, typed), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(!was_cancelled_before, "the request is under way until the text changes");
    assert!(is_cancelled, "the change of the text cancels the request");
    assert_eq!(fixture.state().get("peekDefinition").cloned().unwrap_or(Value::Null), Value::Null, "no view opens");
    assert!(!status_text(&fixture).contains("efinition"), "nothing is reported: {}", status_text(&fixture));
}

/// Covers GODEF-001 and GODEF-005: a request that was made in a document named by its path is cancelled when the text of that document changes, also
/// while another document is the one on the screen.
#[test]
fn insert_text_when_it_changes_a_document_that_is_not_shown_should_cancel_the_request_of_that_document() {
    for command in ["edit.go-to-definition", "edit.go-to-base", "edit.go-to-implementation"] {
        // Arrange
        let (fixture, service, source, _) = shell_that_waits().expect("the shell can be set up");
        let other = fixture.open("Other.cs", "class Other;\n").expect("the file opens");
        let asked = fixture.run(command, &[("path", &source)]);
        let was_cancelled_before = service.is_symbol_locations_cancelled(0);

        // Act
        let typed = fixture.run("editor.insert-text", &[("path", &source), ("text", "x")]);
        let is_cancelled = service.is_symbol_locations_cancelled(0);
        service.answer_symbol_locations(0);
        fixture.settle();

        // Assert
        assert_eq!((asked, typed), (CommandOutcome::Completed, CommandOutcome::Completed), "{command}");
        assert!(!was_cancelled_before, "{command}: the request is under way until the text changes");
        assert!(is_cancelled, "{command}: the change of the text cancels the request");
        assert_eq!(fixture.active_path(), Some(other.to_string_lossy().into_owned()), "{command}: nothing moves");
    }
}

/// Covers GODEF-005: one request is under way at a time, so a request that starts in another document cancels the one under way; today each document
/// keeps a request of its own, both are answered, and the answer to the older one takes the caret away from where the newer one led.
#[test]
fn go_to_definition_when_another_document_has_a_request_under_way_should_cancel_that_request() {
    // Arrange
    let (fixture, service, source, target) = shell_that_waits().expect("the shell can be set up");
    let other = fixture.open("Other.cs", "class Other;\n").expect("the file opens");
    let first = fixture.run("edit.go-to-definition", &[("path", &source)]);

    // Act
    let second = fixture.run("edit.go-to-definition", &[]);
    let is_first_cancelled = service.is_symbol_locations_cancelled(0);
    service.answer_symbol_locations_with(1, Ok(SymbolLocations { symbol: "Other".to_owned(), locations: vec![location(&other)] }));
    fixture.settle();
    let after_the_newer_answer = fixture.active_path();
    service.answer_symbol_locations(0);
    fixture.settle();

    // Assert
    assert_eq!((first, second), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_the_newer_answer, Some(other.to_string_lossy().into_owned()), "the newer request leads to its place");
    assert!(is_first_cancelled, "the request in the other document is cancelled when a new one starts");
    assert_ne!(fixture.active_path(), Some(target), "the answer to the older request moves nothing");
}

/// Covers GODEF-004 and GODEF-014: opening a place of the results is a jump in the navigation history, so Navigate Backward returns to where the caret
/// was.
#[test]
fn navigate_backward_when_a_place_of_the_results_was_opened_should_return_to_where_the_caret_was() {
    // Arrange
    let (fixture, service, source, target) = shell_that_waits().expect("the shell can be set up");
    fixture.run("edit.go-to-implementation", &[]);
    service.answer_symbol_locations(0);
    fixture.settle();
    let opened = fixture.run("symbol-results.open", &[("row", "0")]);
    fixture.settle();
    let after_opening = fixture.active_path();

    // Act
    let outcome = fixture.run("view.navigate-backward", &[]);
    fixture.settle();

    // Assert
    assert_eq!((opened, outcome), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_opening, Some(target), "the place was opened");
    assert_eq!((fixture.active_path(), fixture.selection()), (Some(source), (12, 12)));
}

/// Covers GODEF-005: the whole window has one request of the three commands at a time, whichever command asks: one that starts in another document
/// cancels the one under way, and the answer that still comes to that one opens no document and shows no results.
#[test]
fn symbol_navigation_when_another_document_has_a_request_under_way_should_cancel_it_and_move_nothing_by_its_late_answer() {
    for command in ["edit.go-to-definition", "edit.go-to-base", "edit.go-to-implementation"] {
        // Arrange
        let (fixture, service, source, _) = shell_that_waits().expect("the shell can be set up");
        let other = fixture.open("Other.cs", "class Other;\n").expect("the file opens");
        let first = fixture.run(command, &[("path", &source)]);
        let was_cancelled_before = service.is_symbol_locations_cancelled(0);

        // Act
        let second = fixture.run(command, &[]);
        let is_first_cancelled = service.is_symbol_locations_cancelled(0);
        service.answer_symbol_locations(0);
        fixture.settle();

        // Assert
        assert_eq!((first, second), (CommandOutcome::Completed, CommandOutcome::Completed), "{command}");
        assert!(!was_cancelled_before, "{command}: the request is under way until another one starts");
        assert!(is_first_cancelled, "{command}: the request in the other document is cancelled when a new one starts");
        assert!(!service.is_symbol_locations_cancelled(1), "{command}: the request that started last stays under way");
        assert_eq!(fixture.active_path(), Some(other.to_string_lossy().into_owned()), "{command}: the answer to the older request opens nothing");
        assert!(!are_results_shown(&fixture), "{command}: the answer to the older request shows no results");
    }
}

/// Covers GODEF-005: a command that cannot start its request, because no language service serves its document, leaves the request that another document
/// has under way as it is.
#[test]
fn symbol_navigation_when_the_request_cannot_start_should_leave_the_request_of_another_document_under_way() {
    for command in ["edit.go-to-definition", "edit.go-to-base", "edit.go-to-implementation"] {
        // Arrange
        let (fixture, service, source, target) = shell_that_waits().expect("the shell can be set up");
        fixture.open("Notes.txt", "Target\n").expect("the file opens");
        let first = fixture.run(command, &[("path", &source)]);

        // Act
        let second = fixture.run(command, &[]);
        let is_first_cancelled = service.is_symbol_locations_cancelled(0);
        service.answer_symbol_locations(0);
        fixture.settle();

        // Assert
        assert_eq!(first, CommandOutcome::Completed, "{command}");
        assert!(matches!(second, CommandOutcome::Failed { .. }), "{command}: no language service serves the text file: {second:?}");
        assert!(!is_first_cancelled, "{command}: nothing took the place of the request under way");
        let has_arrived = if command == "edit.go-to-implementation" { are_results_shown(&fixture) } else { fixture.active_path() == Some(target) };
        assert!(has_arrived, "{command}: the answer to the request under way is followed");
    }
}

/// Covers GODEF-005: the document whose request was the one of the window can be closed, which cancels the request; the next request, in another
/// document, starts and is answered as any other.
#[test]
fn symbol_navigation_when_the_document_with_the_request_under_way_was_closed_should_start_the_next_request() {
    for command in ["edit.go-to-definition", "edit.go-to-base", "edit.go-to-implementation"] {
        // Arrange
        let (fixture, service, source, target) = shell_that_waits().expect("the shell can be set up");
        fixture.open("Other.cs", "class Other;\n").expect("the file opens");
        fixture.run(command, &[("path", &source)]);
        let closed = fixture.run("window.close-document", &[("path", &source)]);
        let is_first_cancelled = service.is_symbol_locations_cancelled(0);

        // Act
        let second = fixture.run(command, &[]);
        service.answer_symbol_locations(1);
        fixture.settle();

        // Assert
        assert_eq!((closed, second), (CommandOutcome::Completed, CommandOutcome::Completed), "{command}");
        assert!(is_first_cancelled, "{command}: closing the document cancels its request");
        let has_arrived = if command == "edit.go-to-implementation" { are_results_shown(&fixture) } else { fixture.active_path() == Some(target) };
        assert!(has_arrived, "{command}: the answer to the next request is followed");
    }
}

/// Covers PEEK-003 and GODEF-005: in the editor that asked, Go To Definition, Go To Base or Go To Implementation cancels the request of Peek Definition
/// that is under way, and no view comes of the answer that still arrives.
#[test]
fn symbol_navigation_when_a_request_of_peek_definition_is_under_way_in_the_same_document_should_cancel_it() {
    for command in ["edit.go-to-definition", "edit.go-to-base", "edit.go-to-implementation"] {
        // Arrange
        let (fixture, service, _, _) = shell_that_waits().expect("the shell can be set up");
        let peeked = fixture.run("edit.peek-definition", &[]);

        // Act
        let asked = fixture.run(command, &[]);
        let is_peek_cancelled = service.is_symbol_locations_cancelled(0);
        service.answer_symbol_locations(0);
        fixture.settle();

        // Assert
        assert_eq!((peeked, asked), (CommandOutcome::Completed, CommandOutcome::Completed), "{command}");
        assert!(is_peek_cancelled, "{command}: the request of Peek Definition is cancelled when the command starts its own");
        assert!(!service.is_symbol_locations_cancelled(1), "{command}: the request of the command stays under way");
        assert_eq!(fixture.state().get("peekDefinition").cloned().unwrap_or(Value::Null), Value::Null, "{command}: no view opens");
    }
}

/// Covers GODEF-005: in the editor that asked, Peek Definition cancels the request of Go To Definition, Go To Base or Go To Implementation that is
/// under way, and the answer that still arrives moves nothing and shows no results.
#[test]
fn peek_definition_when_a_request_for_places_is_under_way_in_the_same_document_should_cancel_it() {
    for command in ["edit.go-to-definition", "edit.go-to-base", "edit.go-to-implementation"] {
        // Arrange
        let (fixture, service, source, _) = shell_that_waits().expect("the shell can be set up");
        let asked = fixture.run(command, &[]);

        // Act
        let peeked = fixture.run("edit.peek-definition", &[]);
        let is_cancelled = service.is_symbol_locations_cancelled(0);
        service.answer_symbol_locations(0);
        fixture.settle();

        // Assert
        assert_eq!((asked, peeked), (CommandOutcome::Completed, CommandOutcome::Completed), "{command}");
        assert!(is_cancelled, "{command}: the request of the command is cancelled when Peek Definition starts its own");
        assert!(!service.is_symbol_locations_cancelled(1), "{command}: the request of Peek Definition stays under way");
        assert_eq!(fixture.active_path(), Some(source), "{command}: the answer to the cancelled request opens nothing");
        assert!(!are_results_shown(&fixture), "{command}: the answer to the cancelled request shows no results");
    }
}
