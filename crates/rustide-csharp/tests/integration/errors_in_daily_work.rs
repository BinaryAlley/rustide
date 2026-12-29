//! Behavior tests for errors, warnings and messages in what happens in a day of work (DIAG-010 to DIAG-056 in specs/editor/diagnostics.md): tabs that nobody
//! looks at, a solution that is opened beside documents, a definition that is peeked at and then opened, and edits between two answers, with a language host
//! that the test plays.

use std::{ops::Range, path::Path};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, ErrorListService, StateRegistry};
use rustide_workspace::{EntryPlace, ErrorListEntry, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::{
    colors_after_loading::{CSharpShell, no_host},
    diagnostics_shell::{Diagnostic, DiagnosticsShell, OTHER, outcome_of, place_of},
    scripted_host::ScriptedHost,
};

/// A file that uses the type of the other one, and in which `Missing` is wrong.
const USE: &str = "class Use { Other other; Missing gone; }\n";

/// An entry of the Error List that was found while typing: the name of its file, its code, and the lines and columns, counted from 1, where it begins and ends.
type LiveEntry = (String, String, [u64; 4]);

/// Returns what is wrong in [`USE`].
fn missing() -> Diagnostic {
    Diagnostic::new("error", place_of(USE, "Missing"))
}

/// Returns what is wrong in [`OTHER`], as the tests say.
fn wrong_other() -> Diagnostic {
    Diagnostic::new("error", place_of(OTHER, "Other"))
}

/// Returns the entries of the Error List that `source` has.
fn entries_of(shell: &DiagnosticsShell, source: &str) -> Vec<LiveEntry> {
    let state = shell.shell.context.read(|app| StateRegistry::read(app, "error-list.entries")).unwrap_or_default();
    let entries = state.get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    let words = |entry: &Value, name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let file = |entry: &Value| Path::new(&words(entry, "file")).file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let place = |entry: &Value| ["line", "column", "endLine", "endColumn"].map(|name| entry.get(name).and_then(Value::as_u64).unwrap_or_default());
    entries.iter().filter(|entry| words(entry, "source") == source).map(|entry| (file(entry), words(entry, "code"), place(entry))).collect()
}

/// Returns the names of the files that have entries found while typing.
fn listed_files(shell: &DiagnosticsShell) -> Vec<String> {
    entries_of(shell, "Live Analysis").into_iter().map(|(file, ..)| file).collect()
}

/// Returns the line and the column of the byte `offset` of `text`, counted from 1, in UTF-16 code units.
fn position_of(text: &str, offset: u64) -> [u64; 2] {
    let before = usize::try_from(offset).ok().and_then(|end| text.get(..end)).unwrap_or_default();
    let column = before.rsplit('\n').next().unwrap_or_default().encode_utf16().count() + 1;
    [before.matches('\n').count() + 1, column].map(|number| u64::try_from(number).unwrap_or_default())
}

/// Returns the entries that the Error List should have for `Use.cs`: what the state of the document says.
fn expected_entries(shell: &DiagnosticsShell) -> Vec<LiveEntry> {
    let text = shell.shell.active_state("text").as_str().unwrap_or_default().to_owned();
    let items = shell.state().get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let place = |item: &Value, name: &str| position_of(&text, item.get(name).and_then(Value::as_u64).unwrap_or_default());
    let entry = |item: &Value| {
        let ([line, column], [end_line, end_column]) = (place(item, "start"), place(item, "end"));
        ("Use.cs".to_owned(), item.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(), [line, column, end_line, end_column])
    };
    let mut expected: Vec<LiveEntry> = items.iter().map(entry).collect();
    expected.sort();
    expected
}

/// Opens `Use.cs` and then `Other.cs`, each of which has an error, so that no tab shows `Use.cs`.
///
/// # Errors
///
/// Returns why that did not work.
fn shell_with_a_hidden_document() -> Result<DiagnosticsShell, String> {
    let shell = DiagnosticsShell::open_with(USE, &[missing()])?;
    shell.show("Other.cs")?;
    let request = shell.request_about("Other.cs", 1)?;
    shell.answer(&request, &outcome_of(OTHER, &[wrong_other()]))?;
    if shell.shell.wait_until(|_| listed_files(&shell).len() == 2) { Ok(shell) } else { Err("the errors of both files are not listed".to_owned()) }
}

/// Covers DIAG-010, DIAG-011 and DIAG-050: when the language services know something else, such as after a switch of the branch, the entries of an open
/// document that no tab shows are out of date. Once such a document was asked about again only after an edit or when it was shown.
#[test]
fn knowledge_changed_when_no_tab_shows_a_document_should_ask_for_it_too() {
    // Arrange
    let shell = shell_with_a_hidden_document().expect("both files are open");

    // Act
    shell.host.send(&json!({ "type": "languageKnowledgeChangedNotification", "body": {} })).expect("the application reads");

    // Assert
    let shown = shell.request_about("Other.cs", 2).expect("the document on screen is asked about again");
    shell.answer(&shown, &outcome_of(OTHER, &[])).expect("the application reads");
    shell.shell.settle();
    assert_eq!(shell.requests().len(), 2, "the hidden document was not asked about again, and the list still has {:?}", listed_files(&shell));
}

/// Covers DIAG-050 and DIAG-051: documents that stay open while a solution is opened beside them, as after recovering unsaved work, keep their entries or get
/// them again. Once the list was emptied, and a document that no tab shows was not asked about.
#[test]
fn open_solution_when_documents_stay_open_should_list_the_errors_of_all_of_them() {
    // Arrange
    let host = ScriptedHost::default();
    let files = [("Use.cs", USE), ("Other.cs", OTHER), ("Shop.slnx", "<Solution />")];
    let shell = DiagnosticsShell { shell: CSharpShell::new(host.connector(), no_host(), &files).expect("the shell can be set up"), host };
    let errors = [("Use.cs", outcome_of(USE, &[missing()])), ("Other.cs", outcome_of(OTHER, &[wrong_other()]))];
    for (name, outcome) in &errors {
        shell.show(name).expect("the file opens");
        shell.answer(&shell.request_about(name, 1).expect("it is asked about"), outcome).expect("the application reads");
    }
    assert!(shell.shell.wait_until(|_| listed_files(&shell).len() == 2), "the errors of both files are not listed");

    // Act
    let is_open = shell.shell.open_solution();

    // Assert
    assert!(is_open, "the solution did not open");
    if let Some(request) = shell.host.received("openWorkspaceRequest").last() {
        let completion = json!({ "requestId": request.get("requestId"), "completion": { "kind": "completed" } });
        shell.host.send(&json!({ "type": "languageKnowledgeChangedNotification", "body": {} })).expect("the application reads");
        shell.host.send(&json!({ "type": "openWorkspaceResponse", "body": completion })).expect("the application reads");
    }
    for _ in 0..3 {
        shell.shell.settle();
        for (name, outcome) in &errors {
            shell.answer(shell.requests_about(name).last().expect("it was asked about"), outcome).expect("the application reads");
        }
    }
    shell.shell.settle();
    let mut listed = listed_files(&shell);
    listed.sort();
    assert_eq!(listed, ["Other.cs", "Use.cs"]);
}

/// Covers DIAG-013: a request for a document that no tab shows is repeated after the language host has ended, so that its entries come all the same.
#[test]
fn stop_when_a_hidden_document_was_asked_for_should_ask_again() {
    // Arrange
    let shell = shell_with_a_hidden_document().expect("both files are open");
    shell.replace(&(0..0), " ");
    let shown = shell.request_about("Other.cs", 2).expect("the edited document is asked about again");
    shell.answer(&shown, &outcome_of("", &[])).expect("the application reads");
    shell.request(2).expect("the hidden document is asked about");

    // Act
    shell.host.stop();

    // Assert
    let again = shell.request(3).expect("the hidden document is asked about again");
    shell.answer(&again, &outcome_of(USE, &[])).expect("the application reads");
    assert!(shell.shell.wait_until(|_| listed_files(&shell).is_empty()), "the answer did not come into the list: {:?}", listed_files(&shell));
}

/// Covers DIAG-012, DIAG-050 and DIAG-051: a file that a peek view shows is opened in a tab of its own. Its errors stay listed, once, when the peek view is
/// looked at again and when it is closed.
#[test]
fn open_file_when_a_peek_view_shows_it_should_keep_its_errors_listed() {
    // Arrange
    let shell = DiagnosticsShell::open_with(USE, &[]).expect("the file opens");
    shell.peek_at(place_of(USE, "Other").start, "Other.cs", 7..12).expect("the definition can be peeked at");
    let peeked = shell.request_about("Other.cs", 1).expect("the view asks about its file");
    shell.answer(&peeked, &outcome_of(OTHER, &[wrong_other()])).expect("the application reads");
    shell.shell.settle();

    // Act
    shell.show("Other.cs").expect("the file opens");

    // Assert
    let opened = shell.request_about("Other.cs", 2).expect("the document is asked about");
    shell.answer(&opened, &outcome_of(OTHER, &[wrong_other()])).expect("the application reads");
    let is_listed = || shell.shell.wait_until(|_| listed_files(&shell) == ["Other.cs"]);
    assert!(is_listed(), "the document has no entry: {:?}", listed_files(&shell));
    shell.show("Use.cs").expect("the file is shown");
    shell.shell.settle();
    assert_eq!(listed_files(&shell), ["Other.cs"], "the peek view has taken the entry of the document");
    assert_eq!(shell.run_with("editor.peek-close", &[]), CommandOutcome::Completed);
    shell.shell.settle();
    assert_eq!(listed_files(&shell), ["Other.cs"], "closing the peek view has taken the entry of the document");
}

/// Covers DIAG-020 and DIAG-051: between two answers the entries are where the lines are, whatever is typed, deleted, undone and done again, with characters of
/// several bytes, tabs and both kinds of line breaks before them.
#[test]
fn insert_text_when_errors_are_listed_should_keep_the_entries_where_the_lines_are() {
    for line_break in ["\n", "\r\n"] {
        // Arrange
        let text = ["class Use", "{", "\tstring é = \"𝄞\"; Missing gone;", "\tint late = 1", "}", ""].join(line_break);
        let name = place_of(&text, "Missing");
        let end = place_of(&text, "= 1").end;
        let semicolon = Diagnostic { id: "CS1002", ..Diagnostic::new("error", end..end) };
        let across = Diagnostic::new("warning", place_of(&text, "gone").start..place_of(&text, "late").end);
        let shell = DiagnosticsShell::open_with(&text, &[Diagnostic::new("error", name.clone()), across, semicolon]).expect("the file opens");
        shell.shell.settle();
        let edits: [(&str, Range<usize>, &str); 8] = [
            ("a line above", 0..0, "// é𝄞\n"),
            ("directly before a name", name.start..name.start, "x"),
            ("inside a name", name.start + 3..name.start + 3, "𝄞"),
            ("over the beginning of a name", name.start - 1..name.start + 2, "y"),
            ("over a name", name.clone(), "z"),
            ("a line break inside a name", name.start + 3..name.start + 3, "\n"),
            ("at the missing semicolon", end..end, "2"),
            ("over both sides of the missing semicolon", end - 1..end + line_break.len(), "3"),
        ];

        for (case, place, typed) in edits {
            // Act
            shell.replace(&place, typed);

            // Assert
            for step in ["edit.undo", "edit.redo", "edit.undo"] {
                shell.shell.settle();
                let mut listed = entries_of(&shell, "Live Analysis");
                listed.sort();
                assert_eq!(listed, expected_entries(&shell), "case: {case}, before {step}, {line_break:?}");
                assert_eq!(shell.shell.run(step), CommandOutcome::Completed, "case: {case}");
            }
            // What was deleted has come back without its diagnostic, so the host finds it again.
            shell.host.send(&json!({ "type": "languageKnowledgeChangedNotification", "body": {} })).expect("the application reads");
            shell.shell.settle();
            let request = shell.requests().pop().expect("the document is asked about again");
            let gone = Diagnostic::new("warning", place_of(&text, "gone").start..place_of(&text, "late").end);
            let missing_semicolon = Diagnostic { id: "CS1002", ..Diagnostic::new("error", end..end) };
            shell.answer(&request, &outcome_of(&text, &[Diagnostic::new("error", name.clone()), gone, missing_semicolon])).expect("the application reads");
            shell.shell.settle();
        }
    }
}

/// Covers DIAG-052 and DIAG-053: a document that was opened by another spelling of its path, as any program can hand one over where capitals do not count, has
/// each error once. Compared letter by letter, the paths would leave the entry of the build beside the one found while typing.
#[cfg(windows)]
#[test]
fn open_file_when_the_path_is_spelled_with_other_capitals_should_list_an_error_of_the_build_once() {
    // Arrange
    let shell = DiagnosticsShell::new(USE).expect("the shell can be set up");
    let source = shell.shell.context.update(|app| ErrorListService::source(app, "Build")).expect("no feature has that name yet");
    let start = SourcePosition { line: 1, column: Some(26) };
    source.add(ErrorListEntry {
        severity: Severity::Error,
        code: Some("CS0103".to_owned()),
        description: "built".to_owned(),
        project: None,
        place: Some(EntryPlace { path: shell.shell.path_of("Use.cs"), start: Some(start), end: None }),
        tool: None,
        help_address: None,
        explanation: None,
    });
    source.publish();
    let spelled = shell.shell.path_of("Use.cs").to_string_lossy().to_uppercase();

    // Act
    let arguments = CommandArguments::default().with("path", spelled);
    let outcome = shell.shell.context.update(|app| CommandDispatcher::run(CommandId::new("file.open-file"), &arguments, app));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let asked = || shell.host.received("diagnosticsRequest").pop();
    assert!(shell.shell.wait_until(|_| asked().is_some()), "the document is not asked about");
    shell.answer(&asked().unwrap_or_default(), &outcome_of(USE, &[missing()])).expect("the application reads");
    assert!(shell.shell.wait_until(|_| entries_of(&shell, "Live Analysis").len() == 1), "the error is not listed");
    shell.shell.settle();
    assert_eq!(entries_of(&shell, "Build"), [], "the same error is there twice");
}
