//! Behavior tests for the places of a running search for references beside an edit of several places at once (FINDREF-029 in
//! specs/editor/find-all-references.md), with a language host that the test plays.

use serde_json::json;

use crate::find_references_shell::{ReferencesShell, USE, batch, completed, definition, name_before, shown_at};

/// Covers FINDREF-029: typing with a caret above and one below the names changes none of them, so the search still lists both. The search is told of one edit
/// that replaced everything between the carets, so that it leaves out every name there.
#[test]
fn references_found_when_carets_typed_above_and_below_should_map_the_places() {
    // Arrange
    let (shell, request) = ReferencesShell::open_and_search().expect("the search starts");
    let text = format!("/{USE}/");
    shell.opened.select(&(0..0));
    shell.opened.run_with("edit.insert-caret", &[("anchor", &USE.len().to_string())]);

    // Act
    shell.opened.run_with("editor.insert-text", &[("text", "/")]);
    assert_eq!(shell.opened.shell.active_state("text"), json!(text), "both carets type");
    shell.send(&batch(&request, &[definition(0, "Shelf")], &[shell.place_before("first"), shell.place_before("third")])).expect("the application reads");
    shell.answer(&request, &completed("Shelf")).expect("the application reads");

    // Assert
    let expected = ["first", "third"].map(|variable| shown_at("Use.cs", &text, &name_before(&text, variable)));
    assert_eq!(shell.wait_for(&expected), Ok(()));
}
