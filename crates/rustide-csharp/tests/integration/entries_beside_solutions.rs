//! Behavior tests for the entries of the Error List while solutions are closed and opened, with each way to choose what is shown (specs/build/error-list.md,
//! ERRORLIST-036, ERRORLIST-040 and ERRORLIST-060; specs/editor/diagnostics.md, DIAG-051), with a language host that the test plays.

use rustide_user_interface::{ErrorListService, StateRegistry};
use rustide_workspace::{EntryPlace, EntryProject, ErrorListEntry, Severity, SourcePosition, fixtures::SampleSolutionLoad};
use serde_json::Value;

use crate::diagnostics_shell::{Diagnostic, DiagnosticsShell, place_of};

/// A file with an error.
const WRONG: &str = "class Use\n{\n    Missing gone;\n}\n";

/// What the builds say.
const BUILT: &str = "built";

/// A choice of what is shown: its description, the command that makes it with its arguments, and how many entries of builds and how many found while typing
/// are shown then.
type ChoiceCase<'case> = (&'case str, &'static str, &'case [(&'case str, &'case str)], [usize; 2]);

/// Returns the state of the Error List.
fn list_state(shell: &DiagnosticsShell) -> Value {
    shell.shell.context.read(|app| StateRegistry::read(app, "error-list.entries")).unwrap_or_default()
}

/// Returns whether the state says that the list is still being worked out.
fn is_arranging(shell: &DiagnosticsShell) -> Option<bool> {
    list_state(shell).get("isArranging").and_then(Value::as_bool)
}

/// Returns how many entries of builds and how many found while typing the list shows.
fn shown_counts(shell: &DiagnosticsShell) -> [usize; 2] {
    let entries = list_state(shell).get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    ["Build", "Live Analysis"].map(|source| entries.iter().filter(|entry| entry.get("source").and_then(Value::as_str) == Some(source)).count())
}

/// Opens the sample solution, in place of the one that is open.
fn open_solution(shell: &DiagnosticsShell) -> SampleSolutionLoad {
    let load = SampleSolutionLoad::new();
    let events = load.load();
    shell.shell.context.update(|app| shell.shell.solution.update(app, |service, context| service.open_load(events, context)));
    load.finish_everything();
    shell.shell.settle();
    load
}

/// Returns an error of a build in the application of the solution that `load` opened.
fn built(load: &SampleSolutionLoad) -> ErrorListEntry {
    let path = load.project_file("Sample.App", "Program.cs");
    ErrorListEntry {
        severity: Severity::Error,
        code: Some("XA0001".to_owned()),
        description: BUILT.to_owned(),
        project: Some(EntryProject { path: load.project_path("Sample.App"), name: "Sample.App".to_owned() }),
        place: Some(EntryPlace { path, start: Some(SourcePosition { line: 1, column: Some(1) }), end: None }),
        tool: None,
        help_address: None,
        explanation: None,
    }
}

/// Covers ERRORLIST-036, ERRORLIST-040, ERRORLIST-060 and DIAG-051: whatever decides what is shown, opening a solution in place of another
/// takes the entries of the build away and leaves those of the document that stays open, closing it with its documents (SOLSTATE-029) empties the list, and the
/// list comes to an end with working that out.
#[test]
fn open_and_close_solution_when_something_is_chosen_should_leave_no_entry_of_the_old_one() {
    let cases: [ChoiceCase<'_>; 10] = [
        ("everything", "error-list.clear-all-filters", &[], [1, 1]),
        ("groups", "error-list.group-by", &[("column", "file")], [1, 1]),
        ("an order", "error-list.sort", &[("column", "line"), ("direction", "up")], [1, 1]),
        ("a search", "error-list.search", &[("text", BUILT)], [1, 0]),
        ("a column filter", "error-list.set-column-filter", &[("column", "code"), ("value", "XA0001"), ("isShown", "false")], [0, 1]),
        ("the open documents", "error-list.set-scope", &[("scope", "open-documents")], [0, 1]),
        ("the current document", "error-list.set-scope", &[("scope", "current-document")], [0, 1]),
        ("the current project", "error-list.set-scope", &[("scope", "current-project")], [0, 0]),
        ("the builds", "error-list.select-source", &[("name", "Build Only")], [1, 0]),
        ("what is found while typing", "error-list.select-source", &[("name", "Live Analysis Only")], [0, 1]),
    ];

    for (case, command, arguments, expected) in cases {
        // Arrange
        let shell = DiagnosticsShell::open_with(WRONG, &[Diagnostic::new("error", place_of(WRONG, "Missing"))]).expect("the file opens");
        let load = open_solution(&shell);
        let source = shell.shell.context.update(|app| ErrorListService::source(app, "Build")).expect("no feature has that name yet");
        source.add(built(&load));
        source.publish();
        shell.shell.settle();
        shell.run_with(command, arguments);
        shell.shell.settle();
        let before = shown_counts(&shell);

        // Act
        let second = open_solution(&shell);
        let opened = (shown_counts(&shell), is_arranging(&shell));
        source.add(built(&second));
        source.publish();
        shell.shell.settle();
        shell.run_with("file.close-solution", &[]);
        shell.shell.settle();

        // Assert
        assert_eq!(before, expected, "case: {case}: what is shown at first");
        assert_eq!(opened, ([0, expected[1]], Some(false)), "case: {case}: after opening another");
        assert_eq!((shown_counts(&shell), is_arranging(&shell)), ([0, 0], Some(false)), "case: {case}: after closing it");
    }
}
