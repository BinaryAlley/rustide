//! Behavior test for a comparison that was opened between the lines of a document and got a tab of its own (COMPARE-016, COMPARE-087).

use rustide_user_interface::active_document;
use rustide_workspace::TabWords;
use serde_json::{Value, json};

use crate::peek_difference::editing;

/// Covers COMPARE-016 and COMPARE-087: "Promote to Document" makes the view a tab with the comparison of the file with the last commit, which comes back with
/// its solution as every such tab does. The tab has no words by which it could, so it is gone after a restart.
#[test]
fn words_when_the_view_between_the_lines_was_promoted_should_be_those_of_the_same_comparison() {
    // Arrange
    let mut window = editing("one\ntwo\n").expect("the file opens");
    let is_ready = |state: &Value| state["differences"].is_array() && state["isComputing"] == json!(false);
    window.run("git.peek-difference", &[("line", "1")]);
    window.wait_state("comparison.active", is_ready);

    // Act
    window.run("editor.peek-promote", &[]);

    // Assert
    window.wait_state("comparison.active", is_ready);
    let words = window.git.shell.context.read(|app| active_document(app).and_then(|entry| entry.words(app)));
    let promoted = words.map(|kept| kept.at_place(None));
    let expected = TabWords::new("git.compared-file")
        .with_path("repository", window.repo.folder())
        .with_path("file", window.repo.path("Cart.cs"))
        .with_name("versions", "lastCommit");
    assert_eq!(promoted, Some(expected));
}
