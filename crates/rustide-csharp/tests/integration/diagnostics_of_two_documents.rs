//! Behavior tests for the diagnostics of two documents that are on screen at once (DIAG-011 in specs/editor/diagnostics.md): one in the document well and one
//! in a peek view between its lines.

use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::diagnostics_shell::{DiagnosticsShell, OTHER, outcome_of};

/// A file that uses the type of the other one.
const USE: &str = "class Use { Other other; }\n";

/// Opens [`USE`] with a peek view that shows the other file. Both were asked about once and nothing is wrong in them.
///
/// # Errors
///
/// Returns why that did not work.
fn shell_with_two_documents() -> Result<DiagnosticsShell, String> {
    let shell = DiagnosticsShell::open_with(USE, &[])?;
    shell.select(&(13..13));
    if shell.shell.run("edit.peek-definition") != CommandOutcome::Completed {
        return Err("the definition cannot be peeked at".to_owned());
    }
    shell.shell.wait_until(|_| !shell.host.received("symbolLocationRequest").is_empty());
    let request = shell.host.received("symbolLocationRequest").pop().ok_or("the definition was not asked for")?;
    let location = json!({ "path": shell.shell.path_of("Other.cs"), "startLine": 1, "startColumn": 7, "endLine": 1, "endColumn": 12, "code": [] });
    let outcome = json!({ "kind": "completed", "symbol": "Other", "locations": [location] });
    shell.host.respond("symbolLocationResponse", &request, &outcome).map_err(|error| error.to_string())?;
    let about_the_view = shell.request_about("Other.cs", 1)?;
    shell.answer(&about_the_view, &outcome_of(OTHER, &[]))?;
    shell.shell.settle();
    Ok(shell)
}

/// Covers DIAG-011: an edit in one document is a reason to ask about another one that is on screen too, once and in the version that it has.
#[test]
fn insert_text_when_another_document_is_on_screen_should_ask_for_both() {
    // Arrange
    let shell = shell_with_two_documents().expect("two documents are on screen");
    assert_eq!((shell.requests().len(), shell.requests_about("Other.cs").len()), (1, 1));

    // Act
    // The peek view has the keyboard, so the document is named.
    let path = shell.shell.path_of("Use.cs").to_string_lossy().into_owned();
    for _ in 0..2 {
        assert_eq!(shell.run_with("editor.insert-text", &[("path", &path), ("text", " ")]), CommandOutcome::Completed);
    }

    // Assert
    let first = shell.request_about("Other.cs", 1).expect("the other document was asked about");
    let second = shell.request_about("Other.cs", 2).expect("the other document is asked about again");
    assert_eq!(second.get("version"), first.get("version"));
    shell.request(2).expect("the edited document is asked about again");
    shell.shell.settle();
    assert_eq!((shell.requests().len(), shell.requests_about("Other.cs").len()), (2, 2), "one pause is a reason for one request");
}
