//! Behavior tests for the entries of the Error List beside edits of several places at once, files that change on the disk, other names of a file and files of
//! several projects (specs/editor/diagnostics.md, DIAG-011, DIAG-020, DIAG-050 to DIAG-055; specs/build/error-list.md, ERRORLIST-019, ERRORLIST-033,
//! ERRORLIST-060), with a language host that the test plays.

use std::{fs, path::Path, sync::Arc};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_language::{Diagnostic as FoundDiagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{CommandDispatcher, ErrorListService, ErrorListSource, ProjectUsedLast, StateRegistry, follow_changed_files};
use rustide_workspace::{EntryPlace, EntryProject, ErrorListEntry, Severity, SourcePosition, fixtures::SampleSolutionLoad};
use serde_json::{Value, json};

use crate::diagnostics_shell::{Diagnostic, DiagnosticsShell, OTHER, outcome_of, place_of};

/// A file with an error in its middle and a comment at both ends.
const FRAMED: &str = "// first\nclass Use\n{\n    Missing gone;\n}\n// last\n";

/// An entry of the Error List: its source, and the lines and columns, counted from 1, where it begins and ends.
type Entry = (String, [Option<u64>; 4]);

/// Returns the state of the Error List.
fn list_state(shell: &DiagnosticsShell) -> Value {
    shell.shell.context.read(|app| StateRegistry::read(app, "error-list.entries")).unwrap_or_default()
}

/// Returns the entries of the Error List about the file `name`.
fn entries_about(shell: &DiagnosticsShell, name: &str) -> Vec<Entry> {
    let entries = list_state(shell).get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    let is_about = |entry: &&Value| entry.get("file").and_then(Value::as_str).is_some_and(|file| Path::new(file).ends_with(name));
    let place = |entry: &Value| ["line", "column", "endLine", "endColumn"].map(|field| entry.get(field).and_then(Value::as_u64));
    let source = |entry: &Value| entry.get("source").and_then(Value::as_str).unwrap_or_default().to_owned();
    entries.iter().filter(is_about).map(|entry| (source(entry), place(entry))).collect()
}

/// Returns the lines on which the entries about `Use.cs` begin, each with the source of the entry.
fn lines_of_use(shell: &DiagnosticsShell) -> Vec<(String, Option<u64>)> {
    entries_about(shell, "Use.cs").into_iter().map(|(source, [line, ..])| (source, line)).collect()
}

/// Returns an entry of a build about the file at `path`, on the 1-based `line`, with a code that no compiler has.
fn built(path: &Path, line: u32) -> ErrorListEntry {
    ErrorListEntry {
        severity: Severity::Error,
        code: Some("XA0001".to_owned()),
        description: "built".to_owned(),
        project: None,
        place: Some(EntryPlace { path: path.to_path_buf(), start: Some(SourcePosition { line, column: Some(5) }), end: None }),
        tool: None,
        help_address: None,
    }
}

/// Opens [`FRAMED`] with an error found while typing and one of a build, both on the line of `Missing`.
///
/// # Errors
///
/// Returns why that did not work.
fn framed_shell() -> Result<(DiagnosticsShell, ErrorListSource), String> {
    let shell = DiagnosticsShell::open_with(FRAMED, &[Diagnostic::new("error", place_of(FRAMED, "Missing"))])?;
    let source = shell.shell.context.update(|app| ErrorListService::source(app, "Build")).map_err(str::to_owned)?;
    source.begin_run(1);
    source.add(built(&shell.shell.path_of("Use.cs"), 4));
    source.finish_run();
    source.publish();
    shell.shell.settle();
    if lines_of_use(&shell).len() == 2 { Ok((shell, source)) } else { Err(format!("the entries are {:?}", lines_of_use(&shell))) }
}

/// Covers DIAG-020, DIAG-051 and ERRORLIST-033: typing with a caret above and one below an error leaves the entries at their code. It fails: the list is told
/// of one edit that replaces everything between the carets, so both entries jump to the first caret, and that of a build stays there until the next build.
#[test]
fn insert_text_when_carets_are_above_and_below_an_error_should_leave_the_entries_at_their_code() {
    // Arrange
    let (shell, _source) = framed_shell().expect("both entries are listed");
    let last = place_of(FRAMED, "// last").start;
    shell.select(&(0..0));
    shell.run_with("edit.insert-caret", &[("anchor", &last.to_string())]);

    // Act
    shell.run_with("editor.insert-text", &[("text", "/")]);

    // Assert
    shell.shell.settle();
    let text = shell.shell.active_state("text");
    assert_eq!(text, json!(FRAMED.replace("// ", "/// ")), "both carets type");
    let on_its_line = |(_, line): &(String, Option<u64>)| *line == Some(4);
    assert!(lines_of_use(&shell).iter().all(on_its_line), "the entries left line 4: {:?}", lines_of_use(&shell));
}

/// Covers ERRORLIST-033 with OUTSIDE-011: a file that changed on the disk above and below an error, as a switch of the branch changes it, leaves the entry of
/// a build at its code. It fails for the same reason as typing with two carets.
#[test]
fn follow_changed_files_when_lines_above_and_below_an_error_changed_should_leave_the_entry_at_its_code() {
    // Arrange
    let (shell, _source) = framed_shell().expect("both entries are listed");
    let path = shell.shell.path_of("Use.cs");
    let changed = FRAMED.replace("first", "First").replace("last", "Last");
    fs::write(&path, &changed).expect("the file can be written");

    // Act
    shell.shell.context.update(|app| follow_changed_files(&shell.shell.documents, &[path], app));

    // Assert
    let is_loaded = shell.shell.wait_until(|_| shell.shell.active_state("text") == json!(changed));
    shell.shell.settle();
    assert!(is_loaded, "the text of the disk is not shown");
    let of_build: Vec<_> = lines_of_use(&shell).into_iter().filter(|(source, _)| source == "Build").collect();
    assert_eq!(of_build, [("Build".to_owned(), Some(4))]);
}

/// Covers DIAG-020 and DIAG-051: the entries begin and end where the lines do after each edit, also when no diagnostic of the document is an empty place.
/// It fails: an entry grows with text typed directly behind its piece, and begins before text that replaced the beginning of the piece.
#[test]
fn insert_text_when_no_diagnostic_is_empty_should_keep_the_entries_where_the_lines_are() {
    let name = place_of(FRAMED, "Missing");
    let cases = [
        ("directly before the name", name.start..name.start, "x"),
        ("directly behind the name", name.end..name.end, "x"),
        ("inside the name", name.start + 3..name.start + 3, "\n"),
        ("over the beginning of the name", name.start - 1..name.start + 2, "yy"),
        ("over the end of the name", name.end - 2..name.end + 1, "zzzz"),
    ];
    let mut elsewhere = Vec::new();
    for (case, place, typed) in cases {
        // Arrange
        let shell = DiagnosticsShell::open_with(FRAMED, &[Diagnostic::new("error", name.clone())]).expect("the file opens");
        shell.shell.settle();

        // Act
        shell.replace(&place, typed);

        // Assert
        shell.shell.settle();
        let text = shell.shell.active_state("text").as_str().unwrap_or_default().to_owned();
        let item = shell.state().pointer("/items/0").cloned().unwrap_or_default();
        let snapshot = TextSnapshot::new(&text, TextVersion::default());
        let position = |field: &str| {
            let offset = item.get(field).and_then(Value::as_u64).and_then(|offset| usize::try_from(offset).ok()).unwrap_or_default();
            let found = SourcePosition::of(ByteOffset::new(offset), &snapshot);
            [Some(u64::from(found.line)), found.column.map(u64::from)]
        };
        let ([line, column], [end_line, end_column]) = (position("start"), position("end"));
        let expected = vec![("Live Analysis".to_owned(), [line, column, end_line, end_column])];
        let listed = entries_about(&shell, "Use.cs");
        if listed != expected {
            elsewhere.push(format!("{case}: listed {listed:?}, the line is {expected:?}"));
        }
    }
    assert!(elsewhere.is_empty(), "{elsewhere:#?}");
}

/// Covers DIAG-010 and DIAG-011: a document that no tab shows is asked about again when its file changed on the disk and was loaded.
#[test]
fn follow_changed_files_when_no_tab_shows_the_document_should_ask_for_it_again() {
    // Arrange
    let shell = DiagnosticsShell::open_with(FRAMED, &[Diagnostic::new("error", place_of(FRAMED, "Missing"))]).expect("the file opens");
    shell.show("Other.cs").expect("the file opens");
    let shown = shell.request_about("Other.cs", 1).expect("the shown document is asked about");
    shell.answer(&shown, &outcome_of(OTHER, &[])).expect("the application reads");
    shell.shell.settle();
    let path = shell.shell.path_of("Use.cs");
    fs::write(&path, "class Use;\n").expect("the file can be written");

    // Act
    shell.shell.context.update(|app| follow_changed_files(&shell.shell.documents, &[path], app));

    // Assert
    let again = shell.request_about("Other.cs", 2).expect("the shown document is asked about again");
    shell.answer(&again, &outcome_of(OTHER, &[])).expect("the application reads");
    let request = shell.request(2).expect("the hidden document is asked about again");
    shell.answer(&request, &outcome_of("class Use;\n", &[])).expect("the application reads");
    assert!(shell.shell.wait_until(|_| lines_of_use(&shell).is_empty()), "the old error is still listed: {:?}", lines_of_use(&shell));
}

/// Covers DIAG-051 with FILECMD-041: a document that was saved under another name has its errors under that name only.
#[test]
fn save_as_when_an_error_is_listed_should_list_it_under_the_new_name_only() {
    // Arrange
    let shell = DiagnosticsShell::open_with(FRAMED, &[Diagnostic::new("error", place_of(FRAMED, "Missing"))]).expect("the file opens");
    shell.shell.settle();
    let target = shell.shell.path_of("Renamed.cs");

    // Act
    let outcome = shell.shell.run("file.save-as");
    shell.shell.context.simulate_new_path_selection(|_| Some(target.clone()));

    // Assert
    let request = shell.request_about("Renamed.cs", 1).unwrap_or_else(|error| panic!("{error}, the command said {outcome:?}"));
    shell.answer(&request, &outcome_of(FRAMED, &[Diagnostic::new("error", place_of(FRAMED, "Missing"))])).expect("the application reads");
    assert!(shell.shell.wait_until(|_| entries_about(&shell, "Renamed.cs").len() == 1), "the error is not listed under the new name");
    shell.shell.settle();
    assert_eq!(lines_of_use(&shell), [], "the error is still listed under the old name");
}

/// Covers DIAG-052 and ERRORLIST-019: an error in a file of two projects is in the list when the scope is one of these projects. It fails: the entry found
/// while typing names no project, so the scope leaves it out, and the build's entry, which names one, is hidden behind it: the error is in no row at all.
#[test]
fn set_scope_when_a_file_is_in_two_projects_should_show_its_error_in_the_current_project() {
    // Arrange
    let shell = DiagnosticsShell::new(FRAMED).expect("the shell can be set up");
    let load = SampleSolutionLoad::new();
    let events = load.load();
    shell.shell.context.update(|app| shell.shell.solution.update(app, |service, context| service.open_load(events, context)));
    load.read_solution();
    load.evaluate_project("Sample.App");
    load.evaluate_project_with("Sample.Library", &["../Sample.App/Program.cs"]);
    load.evaluate_project("Sample.Library.Tests");
    load.finish();
    shell.shell.settle();
    let (project, file) = (load.project_path("Sample.App"), load.project_file("Sample.App", "Program.cs"));
    let source = shell.shell.context.update(|app| ErrorListService::source(app, "Build")).expect("no feature has that name yet");
    source.add(ErrorListEntry {
        code: Some("CS0103".to_owned()),
        project: Some(EntryProject { path: project.clone(), name: "Sample.App".to_owned() }),
        ..built(&file, 4)
    });
    source.publish();
    shell.shell.context.update(|app| ProjectUsedLast::select(app, Some(project)));
    assert_eq!(shell.run_with("error-list.set-scope", &[("scope", "current-project")]), CommandOutcome::Completed);
    shell.shell.settle();
    let before = entries_about(&shell, "Program.cs").len();
    let place = place_of(FRAMED, "Missing");
    let wrong = FoundDiagnostic {
        range: ByteOffset::new(place.start)..ByteOffset::new(place.end),
        severity: DiagnosticSeverity::Error,
        id: "CS0103".into(),
        message: "live".into(),
        help_address: None,
    };
    let found = Arc::new(DocumentDiagnostics { diagnostics: vec![wrong], omitted_count: 0, is_syntax_only: false });

    // Act
    let snapshot = TextSnapshot::new(FRAMED, TextVersion::default());
    shell.shell.context.update(|app| ErrorListService::report_document(app, &file, snapshot, found));

    // Assert
    shell.shell.settle();
    assert_eq!(before, 1, "the scope shows the entry of the build");
    assert_eq!(entries_about(&shell, "Program.cs").len(), 1, "the error is in no row, of {:?}", list_state(&shell).get("counts"));
}

/// Covers ERRORLIST-040 and ERRORLIST-060 with DIAG-051: when the solution is closed while a search hides an entry of an open document, the entry stays hidden,
/// or the state says that the list is still being worked out. It fails: the application crashes, since the Error List reads the solution while that is being
/// closed.
#[test]
fn close_solution_when_a_search_hides_a_live_entry_should_not_show_it() {
    // Arrange
    let shell = DiagnosticsShell::open_with(FRAMED, &[Diagnostic::new("error", place_of(FRAMED, "Missing"))]).expect("the file opens");
    let load = SampleSolutionLoad::new();
    let events = load.load();
    shell.shell.context.update(|app| shell.shell.solution.update(app, |service, context| service.open_load(events, context)));
    load.finish_everything();
    shell.shell.settle();
    let listed = lines_of_use(&shell).len();
    shell.run_with("error-list.search", &[("text", "found nowhere")]);
    shell.shell.settle();
    let searched = lines_of_use(&shell).len();

    // Act
    let close = CommandId::new("file.close-solution");
    let outcome = shell.shell.context.update(|app| CommandDispatcher::run(close, &CommandArguments::default(), app));

    // Assert
    let state = list_state(&shell);
    assert_eq!((listed, searched, outcome), (1, 0, CommandOutcome::Completed));
    let is_hidden = lines_of_use(&shell).is_empty();
    assert!(is_hidden || state.get("isArranging") == Some(&json!(true)), "the entry is listed beside the search {:?}", state.get("search"));
}

/// Covers DIAG-055 and ERRORLIST-060: right after the source was chosen, the state has the entries of that source or says that they are still being worked out.
/// It fails: it names the new source beside the entries of the old one and says that nothing is being worked out.
#[test]
fn select_source_when_the_state_is_read_at_once_should_say_that_the_entries_are_still_worked_out() {
    // Arrange
    let (shell, _source) = framed_shell().expect("both entries are listed");
    let arguments = CommandArguments::default().with("name", "Live Analysis Only");

    // Act
    let outcome = shell.shell.context.update(|app| CommandDispatcher::run(CommandId::new("error-list.select-source"), &arguments, app));

    // Assert
    let state = list_state(&shell);
    let is_current = lines_of_use(&shell) == [("Live Analysis".to_owned(), Some(4))];
    assert_eq!((outcome, state.get("shownSources")), (CommandOutcome::Completed, Some(&json!("Live Analysis Only"))));
    assert!(is_current || state.get("isArranging") == Some(&json!(true)), "{:?} are listed", lines_of_use(&shell));
}
