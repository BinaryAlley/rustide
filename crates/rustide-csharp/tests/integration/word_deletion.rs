//! Behavior tests for deleting by word in C# code (EDITOR-065 in specs/editor/text-editor.md): the coloring of C# decides what is a sign of the language. None
//! needs the language host.

use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::CommandDispatcher;
use serde_json::Value;

use crate::{brackets::open, colors_after_loading::CSharpShell};

/// What stands before the text of a case, so that the file has a keyword and the case is in the body of a method.
const BEFORE: &str = "class Use\n{\n    void Do()\n    {\n        ";

/// What stands behind it.
const AFTER: &str = "\n    }\n}\n";

/// Opens a C# file with `marked` in a method, and puts the caret where the `|` in it is.
///
/// # Errors
///
/// Returns why that did not work.
fn open_at_caret(marked: &str) -> Result<CSharpShell, String> {
    let caret = marked.find('|').ok_or("the caret is not given")?.saturating_add(BEFORE.len()).to_string();
    let shell = open(&format!("{BEFORE}{}{AFTER}", marked.replacen('|', "", 1)))?;
    let arguments = CommandArguments::default().with("anchor", caret.as_str()).with("head", caret.as_str());
    shell.context.update(|app| CommandDispatcher::run(CommandId::new("editor.set-selection"), &arguments, app));
    shell.context.run_until_parked();
    Ok(shell)
}

/// Returns what is left of the text of the case.
fn text_left(shell: &CSharpShell) -> String {
    let text = shell.active_state("text");
    let text = text.as_str().unwrap_or_default();
    text.strip_prefix(BEFORE).and_then(|rest| rest.strip_suffix(AFTER)).unwrap_or(text).to_owned()
}

/// Covers EDITOR-065: the cases that were observed (question 40), each with what is left after the key was pressed once and twice. `|` is where the caret
/// stands.
#[test]
fn delete_word_backward_when_signs_of_csharp_are_side_by_side_should_delete_one_at_a_time() {
    // Arrange
    let cases = [
        ("Run()|", "Run(", "Run"),
        ("list[0]|", "list[0", "list["),
        ("{}|", "{", ""),
        ("Run();|", "Run()", "Run("),
        ("a += ++b|", "a += ++", "a += "),
        ("// Run();|", "// Run", "// "),
        ("// {}|", "// ", ""),
    ];

    for (marked, once, twice) in cases {
        let shell = open_at_caret(marked).unwrap_or_else(|error| panic!("case: {marked}: {error}"));

        // Act
        shell.run("editor.delete-word-backward");
        let after_one = text_left(&shell);
        shell.run("editor.delete-word-backward");

        // Assert
        assert_eq!([after_one, text_left(&shell)], [once, twice], "case: {marked}");
    }
}

/// Covers EDITOR-065: Ctrl+Delete before the same signs, in code and in a comment (question 40).
#[test]
fn delete_word_forward_when_signs_of_csharp_are_side_by_side_should_delete_one_at_a_time() {
    // Arrange
    let cases = [("Run|()", "Run)"), ("Run|();", "Run);"), ("a |+= b;", "a b;"), ("// Run|()", "// Run"), ("// Run|();", "// Run")];

    for (marked, expected) in cases {
        let shell = open_at_caret(marked).unwrap_or_else(|error| panic!("case: {marked}: {error}"));

        // Act
        shell.run("editor.delete-word-forward");

        // Assert
        assert_eq!(text_left(&shell), expected, "case: {marked}");
        assert_ne!(shell.active_state("text"), Value::Null, "case: {marked}");
    }
}
