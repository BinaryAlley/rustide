//! Behavior tests for when the box that tells what is wrong goes (DIAG-032 in specs/editor/diagnostics.md): for the same reasons as the box of a symbol.

use std::slice;

use rustide_commands::CommandOutcome;
use serde_json::Value;

use crate::diagnostics_shell::{Diagnostic, DiagnosticsShell, place_of};

/// A file in which `Missing` is wrong.
const SAMPLE: &str = "class Use { Missing gone; }\nclass Shelf;\n";

/// What happens while the box is open.
type Event = fn(&DiagnosticsShell);

/// Returns the box, as agents read it.
fn box_of(shell: &DiagnosticsShell) -> Value {
    shell.shell.active_state("symbolInformation")
}

/// Runs the command `id` with `arguments`, which works.
fn run(shell: &DiagnosticsShell, id: &'static str, arguments: &[(&str, &str)]) {
    assert_eq!(shell.run_with(id, arguments), CommandOutcome::Completed, "{id}");
}

/// Covers DIAG-032 and SYMINFO-002: the box goes when the text, the caret, the view or the document is another one, when the command closes it, and it does not
/// come back by itself.
#[test]
fn quick_info_when_something_else_happens_should_close_the_box_of_a_diagnostic() {
    // Arrange
    let error = Diagnostic::new("error", place_of(SAMPLE, "Missing"));
    let cases: [(&str, Event); 7] = [
        ("text is typed at the caret", |shell| run(shell, "editor.insert-text", &[("text", "x")])),
        ("text is typed elsewhere", |shell| shell.replace(&(SAMPLE.len()..SAMPLE.len()), "x")),
        ("the caret leaves the name", |shell| shell.select(&(0..0))),
        ("the view scrolls", |shell| run(shell, "editor.scroll-line-down", &[])),
        ("the zoom changes", |shell| run(shell, "view.zoom-in", &[])),
        ("another document is shown", |shell| {
            shell.show("Other.cs").expect("the other file opens");
            shell.shell.settle();
            shell.show("Use.cs").expect("the file is shown");
        }),
        ("the command closes it", |shell| run(shell, "edit.close-quick-info", &[])),
    ];

    for (case, event) in cases {
        let shell = DiagnosticsShell::open_with(SAMPLE, slice::from_ref(&error)).unwrap_or_else(|reason| panic!("case: {case}: {reason}"));
        shell.select(&(error.place.start + 2..error.place.start + 2));
        assert_eq!(shell.shell.run("edit.quick-info"), CommandOutcome::Completed, "case: {case}");
        assert!(shell.shell.wait_until(|_| !box_of(&shell).is_null()), "case: {case}: the box did not open");

        // Act
        event(&shell);

        // Assert
        shell.shell.settle();
        assert_eq!(box_of(&shell), Value::Null, "case: {case}");
    }
}
