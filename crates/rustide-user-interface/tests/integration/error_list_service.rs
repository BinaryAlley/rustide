//! Integration tests for [`ErrorListService`] with the shell's commands and states (specs/build/error-list.md, the parts that need no window).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::Duration,
};

use rustide_commands::CommandOutcome;
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{ErrorListService, ErrorListSource, StatePart, StateRegistry};
use rustide_workspace::{EarlierEntries, EntryPlace, EntryProject, ErrorListEntry, Severity, SourcePosition, fixtures::SampleSolutionFolder};
use serde_json::{Value, json};

use crate::file_command_shell::{FileCommandShell, UNTOUCHED};

/// Longer than the entries found while typing need to be shown.
const MOMENT: Duration = Duration::from_secs(1);

/// Returns the entry `description` of `severity` at line `line` of the file at `path`, in the project `Shop.Core`.
fn entry(severity: Severity, description: &str, path: &Path, line: u32) -> ErrorListEntry {
    ErrorListEntry {
        severity,
        code: Some("CS0103".to_owned()),
        description: description.to_owned(),
        project: Some(EntryProject { path: PathBuf::from("/shop/Shop.Core.csproj"), name: "Shop.Core".to_owned() }),
        place: Some(EntryPlace { path: path.to_path_buf(), start: Some(SourcePosition { line, column: Some(1) }), end: None }),
        tool: None,
        help_address: None,
        explanation: None,
    }
}

/// Returns the entry `description` of `severity` that belongs to no file and no project.
fn homeless(severity: Severity, description: &str) -> ErrorListEntry {
    ErrorListEntry { code: None, project: None, place: None, ..entry(severity, description, Path::new(""), 1) }
}

/// Returns the shell and the source "Build" of its Error List, with `added` in the list.
fn shell_with(added: Vec<ErrorListEntry>) -> Result<(FileCommandShell, ErrorListSource), String> {
    let shell = FileCommandShell::new()?;
    let source = shell.context.update(|app| ErrorListService::source(app, "Build")).map_err(str::to_owned)?;
    for new_entry in added {
        source.add(new_entry);
    }
    source.publish();
    shell.settle();
    Ok((shell, source))
}

/// Returns the first entries shown, as the state lists them.
fn entries(shell: &FileCommandShell) -> Vec<Value> {
    shell.state("error-list.entries").get("entries").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the description of `shown`, an entry as the state lists it.
fn description(shown: &Value) -> Option<&str> {
    shown.get("description")?.as_str()
}

/// Returns the descriptions of the entries shown, in their order.
fn descriptions(shell: &FileCommandShell) -> Vec<String> {
    entries(shell).iter().filter_map(description).map(str::to_owned).collect()
}

/// Returns the id of the entry that says `text`, as a command takes it.
fn id_of(shell: &FileCommandShell, text: &str) -> String {
    entries(shell).iter().find(|shown| description(shown) == Some(text)).and_then(|shown| shown.get("id")).map_or_else(String::new, Value::to_string)
}

/// Returns the descriptions of the selected entries.
fn selected(shell: &FileCommandShell) -> Vec<String> {
    entries(shell).iter().filter(|shown| shown.get("isSelected") == Some(&json!(true))).filter_map(description).map(str::to_owned).collect()
}

/// Covers ERRORLIST-060: every field of an entry, and null for what is not known.
#[test]
fn entries_when_read_should_hold_all_that_is_known_of_each() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let full = ErrorListEntry {
        place: Some(EntryPlace {
            path: path.to_path_buf(),
            start: Some(SourcePosition { line: 3, column: Some(23) }),
            end: Some(SourcePosition { line: 4, column: Some(2) }),
        }),
        tool: Some("Csc".to_owned()),
        help_address: Some("https://example.com/CS0103".to_owned()),
        ..entry(Severity::Error, "first line\nsecond line", path, 3)
    };

    // Act
    let (shell, _source) = shell_with(vec![full, homeless(Severity::Message, "a hint")]).expect("the shell can be set up");

    // Assert
    let mut state = shell.state("error-list.entries");
    for index in 0..2 {
        assert!(state["entries"][index]["id"].is_u64(), "an entry without an id: {state}");
        state["entries"][index]["id"] = Value::Null;
    }
    let expected = json!({
        "entries": [
            {
                "id": null, "severity": "error", "code": "CS0103", "description": "first line\nsecond line", "project": "Shop.Core",
                "file": path.display().to_string(), "line": 3, "column": 23, "endLine": 4, "endColumn": 2, "tool": "Csc", "source": "Build",
                "helpAddress": "https://example.com/CS0103", "isSelected": false, "isShowingDetails": false,
            },
            {
                "id": null, "severity": "message", "code": null, "description": "a hint", "project": null, "file": null, "line": null, "column": null,
                "endLine": null, "endColumn": null, "tool": null, "source": "Build", "helpAddress": null, "isSelected": false,
            },
        ],
        "entryCount": 2,
        "firstEntry": 0,
        "counts": { "errors": { "shown": 1, "total": 1 }, "warnings": { "shown": 0, "total": 0 }, "messages": { "shown": 1, "total": 1 } },
        "showsErrors": true,
        "showsWarnings": true,
        "showsMessages": true,
        "shownSources": "Build + Live Analysis", "scope": "entire-solution", "search": "", "filters": [],
            "sorting": [],
            "grouping": null, "isArranging": false,
        "buildNumber": null,
        "hasLeftOutEntries": false,
    });
    assert_eq!(state, expected);
}

/// Covers ERRORLIST-060 and LONGSTATE-020.
#[test]
fn entries_when_read_in_parts_should_return_those_asked_for() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let (shell, _source) =
        shell_with((1..=3_000).map(|line| entry(Severity::Error, &format!("error {line}"), path, line)).collect()).expect("the shell can be set up");

    // Act
    let part = shell.context.read(|app| StateRegistry::read_part(app, "error-list.entries", StatePart::new(Some(1_500), Some(2)))).unwrap_or_default();

    // Assert
    assert_eq!((&part["firstEntry"], &part["entryCount"]), (&json!(1_500), &json!(3_000)));
    let lines: Vec<_> = part["entries"].as_array().into_iter().flatten().map(|shown| shown["line"].clone()).collect();
    assert_eq!(lines, [json!(1_501), json!(1_502)]);
}

/// Covers ERRORLIST-060 and LONGSTATE-012: an entry whose description is too long for an answer is given alone, cut off, and says so.
#[test]
fn entries_when_a_description_is_too_long_for_an_answer_should_return_it_cut_off() {
    // Arrange
    let long = "a".repeat(5 * 1024 * 1024);
    let added = [long.as_str(), "short"].map(|text| homeless(Severity::Error, text)).to_vec();

    // Act
    let (shell, _source) = shell_with(added).expect("the shell can be set up");

    // Assert
    let state = shell.state("error-list.entries");
    let shown = entries(&shell);
    let [cut] = shown.as_slice() else { panic!("{} entries", shown.len()) };
    assert_eq!((&cut["isCutOff"], &cut["severity"], &state["entryCount"]), (&json!(true), &json!("error"), &json!(2)));
    assert!(description(cut).is_some_and(|text| !text.is_empty() && text.len() < long.len() && long.starts_with(text)));
}

/// Covers ERRORLIST-010 and ERRORLIST-011: the buttons hide entries. Being off counts as a filter: none of the severity is shown, and the total stays.
#[test]
fn toggle_when_a_severity_is_switched_off_should_hide_its_entries_only() {
    // Arrange
    let cases = [
        ("error-list.toggle-errors", "showsErrors", "errors", ["warning", "message"]),
        ("error-list.toggle-warnings", "showsWarnings", "warnings", ["error", "message"]),
        ("error-list.toggle-messages", "showsMessages", "messages", ["error", "warning"]),
    ];
    let all = ["error", "warning", "message"];
    let (shell, _source) = shell_with(vec![homeless(Severity::Error, "error"), homeless(Severity::Warning, "warning"), homeless(Severity::Message, "message")])
        .expect("the shell can be set up");
    let counts = shell.state("error-list.entries")["counts"].clone();

    for (command, field, severity, left) in cases {
        let mut counts_while_hidden = counts.clone();
        counts_while_hidden[severity] = json!({ "shown": 0, "total": 1 });

        // Act
        let outcome = shell.run(command, &[]);
        shell.settle();
        let hidden = (descriptions(&shell), shell.state("error-list.entries"));
        shell.run(command, &[]);
        shell.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "command: {command}");
        assert_eq!(hidden.0, left, "command: {command}");
        assert_eq!((&hidden.1[field], &hidden.1["counts"], &hidden.1["entryCount"]), (&json!(false), &counts_while_hidden, &json!(2)), "command: {command}");
        assert_eq!((descriptions(&shell), &shell.state("error-list.entries")["counts"]), (all.map(str::to_owned).to_vec(), &counts), "command: {command}");
    }
}

/// Covers ERRORLIST-026 and ERRORLIST-033: the file is opened where the code is now.
#[test]
fn open_entry_when_the_file_exists_should_open_it_at_the_place() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Customer.txt");
    fs::write(&path, "one\ntwo\nthree\n").expect("the file can be written");
    let (shell, _source) = shell_with(vec![entry(Severity::Error, "broken", &path, 2)]).expect("the shell can be set up");
    let id = id_of(&shell, "broken");

    // Act
    let outcome = shell.run("error-list.open-entry", &[("entry", &id)]);
    let caret = shell.caret(&path);
    shell.insert_lines(&path, 0, 3);
    let moved_line = shell.state("error-list.entries")["entries"][0]["line"].clone();
    shell.run("error-list.open-entry", &[("entry", &id)]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(caret, Some((1, 0)));
    assert_eq!(moved_line, json!(5));
    assert_eq!(shell.caret(&path), Some((4, 0)));
    assert_eq!(selected(&shell), ["broken"]);
}

/// Covers ERRORLIST-026: an entry without a file is selected and nothing more.
#[test]
fn open_entry_when_there_is_no_file_to_open_should_open_nothing() {
    // Arrange
    let (shell, _source) = shell_with(vec![homeless(Severity::Error, "homeless")]).expect("the shell can be set up");
    shell.set_status(UNTOUCHED);

    // Act
    let without_file = shell.run("error-list.open-entry", &[("entry", &id_of(&shell, "homeless"))]);
    let status_without_file = shell.status();
    let selected_without_file = selected(&shell);

    // Assert
    assert_eq!(without_file, CommandOutcome::Completed);
    assert_eq!((status_without_file.as_str(), selected_without_file), (UNTOUCHED, vec!["homeless".to_owned()]));
    assert!(shell.tabs().0.is_empty(), "a document was opened");
}

/// Covers ERRORLIST-026 and OUTPUT-052: a file that is gone is opened as any other, since nothing asks the disk on the way.
#[test]
fn open_entry_when_the_file_is_gone_should_open_its_document() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Gone.txt");
    let (shell, _source) = shell_with(vec![entry(Severity::Error, "gone", &path, 1)]).expect("the shell can be set up");

    // Act
    let outcome = shell.run("error-list.open-entry", &[("entry", &id_of(&shell, "gone"))]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.tabs(), (vec![path.clone()], Some(path)));
    assert_eq!(selected(&shell), ["gone"]);
}

/// Covers ERRORLIST-061: an id that names no entry is refused, also one whose entry was replaced.
#[test]
fn select_entry_when_the_id_is_unknown_should_fail_and_keep_the_selection() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let (shell, source) = shell_with(vec![homeless(Severity::Error, "replaced"), entry(Severity::Error, "stays", path, 2)]).expect("the shell can be set up");
    let replaced = id_of(&shell, "replaced");
    let outcome = shell.run("error-list.select-entry", &[("entry", &id_of(&shell, "stays"))]);
    source.begin_run(2);
    source.add(entry(Severity::Error, "before it", path, 1));
    source.publish();
    shell.settle();

    for id in [replaced.as_str(), "", "-1", "first", "99999999999999999999999"] {
        for command in ["error-list.select-entry", "error-list.open-entry"] {
            // Act
            let refused = shell.run(command, &[("entry", id)]);

            // Assert
            assert!(matches!(refused, CommandOutcome::Failed { .. }), "command: {command}, id: {id:?}, unexpected outcome: {refused:?}");
        }
    }
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(selected(&shell), ["stays"], "the selected entry stays selected while others come and go");
    assert_eq!(shell.state("error-list.entries")["buildNumber"], json!(2));
}

/// Covers ERRORLIST-036.
#[test]
fn entries_when_the_solution_is_closed_should_be_empty() {
    // Arrange
    let (mut shell, source) = shell_with(Vec::new()).expect("the shell can be set up");
    shell.open_solution().expect("the solution can be written");
    source.begin_run(1);
    source.add(homeless(Severity::Error, "error"));
    source.publish();
    shell.settle();
    let before = descriptions(&shell);

    // Act
    shell.close_solution();
    shell.settle();

    // Assert
    let state = shell.state("error-list.entries");
    assert_eq!(before, ["error"]);
    assert_eq!((&state["entries"], &state["buildNumber"], &state["counts"]["errors"]["total"]), (&json!([]), &Value::Null, &json!(0)));
}

/// Covers ERRORLIST-050: each feature adds entries under its own name, which is given once.
#[test]
fn source_when_the_name_is_taken_should_refuse_it() {
    // Arrange
    let (shell, _source) = shell_with(vec![homeless(Severity::Error, "from the build")]).expect("the shell can be set up");

    // Act
    let taken = shell.context.update(|app| ErrorListService::source(app, "Build"));
    let other = shell.context.update(|app| ErrorListService::source(app, "Other")).expect("the name is new");

    // Assert
    assert_eq!(taken.map(|_| ()), Err("Build"));
    other.begin_run(1);
    other.add(homeless(Severity::Error, "from elsewhere"));
    other.publish();
    shell.settle();
    assert_eq!(descriptions(&shell).len(), 2);
}

/// Covers BUILDBASE-030 and BUILDBASE-052: entries are added and published away from the UI thread, and can be read as soon as that is done.
#[test]
fn publish_when_called_on_another_thread_should_make_the_entries_readable() {
    // Arrange
    let (shell, source) = shell_with(Vec::new()).expect("the shell can be set up");

    // Act
    let publishing = thread::spawn(move || {
        source.begin_run(7);
        source.add(homeless(Severity::Error, "early"));
        source.add(homeless(Severity::Error, "late"));
        source.finish_project(Path::new("/shop/Shop.Core.csproj"), EarlierEntries::Remove);
        source.publish();
    });
    publishing.join().expect("publishing does not panic");

    // Assert
    assert_eq!(descriptions(&shell).len(), 2, "the entries are not readable before the UI thread did anything");
    assert_eq!(shell.state("error-list.entries")["buildNumber"], json!(7));
}

/// Tells `shell` that the open document at `path` has the text `text`, whose last character is wrong.
fn report_document(shell: &FileCommandShell, path: &Path, text: &str) {
    let wrong = Diagnostic {
        range: ByteOffset::new(text.len() - 1)..ByteOffset::new(text.len()),
        severity: DiagnosticSeverity::Error,
        id: "CS1002".into(),
        message: "live".into(),
        help_address: None,
    };
    let found = Arc::new(DocumentDiagnostics { diagnostics: vec![wrong], omitted_count: 0, is_syntax_only: false });
    shell.context.update(|app| ErrorListService::report_document(app, path, TextSnapshot::new(text, TextVersion::default()), found));
    shell.context.executor().advance_clock(MOMENT);
    shell.settle();
}

/// Covers DIAG-050, DIAG-051, DIAG-054 and DIAG-056: what is wrong in an open document is listed a moment later, and gone once it is closed.
#[test]
fn report_document_when_a_document_has_an_error_should_list_it_until_the_document_is_closed() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let (shell, _source) = shell_with(vec![entry(Severity::Error, "built", path, 1)]).expect("the shell can be set up");

    // Act
    report_document(&shell, path, "one\ntwo");

    // Assert
    let listed = entries(&shell);
    assert_eq!(descriptions(&shell), ["live"], "it hides the entry of the build");
    let place = |name: &str| listed.first().and_then(|shown| shown.get(name)).cloned().unwrap_or_default();
    assert_eq!(["source", "code", "line", "column", "project"].map(place), [json!("Live Analysis"), json!("CS1002"), json!(2), json!(3), Value::Null]);
    shell.context.update(|app| ErrorListService::close_document(app, path));
    shell.context.executor().advance_clock(MOMENT);
    shell.settle();
    assert_eq!(descriptions(&shell), ["built"]);
}

/// Covers DIAG-052: the project is that of the solution as it is now, also when the file comes into a project, or into a second one, while its document is
/// open.
#[test]
fn report_document_when_the_file_comes_into_projects_should_list_it_with_the_project_of_now() {
    // Arrange
    let (shell, _source) = shell_with(Vec::new()).expect("the shell can be set up");
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let path = files.path("Sample.Library/Models/Customer.cs");
    let load = files.load();
    shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(load, context)));
    files.read_solution();
    let steps: [(&str, &dyn Fn(), Value); 3] = [
        ("in no project", &|| {}, Value::Null),
        ("in one", &|| files.evaluate_project("Sample.Library"), json!("Sample.Library")),
        ("in two", &|| files.report("Sample.Standard", files.evaluation("Sample.Library")), Value::Null),
    ];

    for (case, change, expected) in steps {
        change();
        shell.settle();

        // Act
        report_document(&shell, &path, "one\ntwo");

        // Assert
        let listed: Vec<_> = entries(&shell).iter().map(|shown| (shown["description"].clone(), shown["project"].clone())).collect();
        assert_eq!(listed, [(json!("live"), expected)], "case: {case}");
    }
}

/// The command that goes to the next entry.
const NEXT: &str = "error-list.next-entry";

/// The command that goes to the previous entry.
const PREVIOUS: &str = "error-list.previous-entry";

/// Tells `shell` that the open document of [`EDITED`] has the errors `messages`, each on a line of its own that its first character names, from `a` on.
fn report_errors(shell: &FileCommandShell, messages: &[&str]) {
    let text = "a\nb\nc\nd\n";
    let error = |message: &&str| {
        let start = message.chars().next().and_then(|first| text.find(first)).unwrap_or_default();
        Diagnostic {
            range: ByteOffset::new(start)..ByteOffset::new(start + 1),
            severity: DiagnosticSeverity::Error,
            id: "CS1002".into(),
            message: (*message).into(),
            help_address: None,
        }
    };
    let found = Arc::new(DocumentDiagnostics { diagnostics: messages.iter().map(error).collect(), omitted_count: 0, is_syntax_only: false });
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    shell.context.update(|app| ErrorListService::report_document(app, Path::new(EDITED), snapshot, found));
    shell.context.executor().advance_clock(MOMENT);
    shell.settle();
}

/// The file of the document with these errors.
const EDITED: &str = "/shop/Edited.cs";

/// Runs `command` in `shell` and returns what is selected then. Whether the file can be opened does not matter here.
fn selected_after(shell: &FileCommandShell, command: &'static str) -> String {
    shell.run(command, &[]);
    shell.settle();
    selected(shell).concat()
}

/// The name of a case, how often the next entry is gone to, which entries are left, which one is in the place then, a command, and what it selects at first and
/// then.
type GoneCase = (&'static str, usize, &'static [&'static str], &'static str, &'static str, [&'static str; 2]);

/// Covers ERRORLIST-027: when the selected entry is mended, the one that takes its place is selected at once, or the last one when there is none below. The
/// next key goes to that one, which was not shown yet, and then on; the key for the other direction goes to the one before it. It is the same in a list that is
/// sorted, and when other errors have come in the place of the one.
#[test]
fn next_entry_when_the_selected_entry_has_gone_should_go_to_the_one_in_its_place() {
    let all = ["a1", "b1", "c1", "d1"];
    let cases: [GoneCase; 5] = [
        ("mended", 2, &["a1", "c1", "d1"], "c1", NEXT, ["c1", "d1"]),
        ("mended, then back", 2, &["a1", "c1", "d1"], "c1", PREVIOUS, ["a1", "a1"]),
        ("the last one", 4, &["a1", "b1", "c1"], "c1", NEXT, ["c1", "c1"]),
        ("two in its place", 2, &["a1", "b2", "b3", "c1", "d1"], "b2", NEXT, ["b2", "b3"]),
        ("another one mended", 2, &["a1", "b1", "d1"], "b1", NEXT, ["d1", "d1"]),
    ];
    for (name, steps, left, in_its_place, command, expected) in cases {
        for is_sorted in [false, true] {
            // Arrange
            let (shell, _source) = shell_with(Vec::new()).expect("the shell can be set up");
            if is_sorted {
                shell.run("error-list.sort", &[("column", "line"), ("direction", "up")]);
            }
            report_errors(&shell, &all);
            for _ in 0..steps {
                selected_after(&shell, NEXT);
            }

            // Act
            report_errors(&shell, left);
            let moved_to = selected(&shell).concat();
            let gone_to = [selected_after(&shell, command), selected_after(&shell, command)];

            // Assert
            assert_eq!((moved_to.as_str(), gone_to.each_ref().map(String::as_str)), (in_its_place, expected), "case: {name}, sorted: {is_sorted}");
        }
    }
}

/// Covers ERRORLIST-027: an entry that the user selects by hand is one that they have seen, also when it had taken the place of another one before.
#[test]
fn next_entry_when_the_user_has_selected_the_entry_should_go_on_from_it() {
    // Arrange
    let (shell, _source) = shell_with(Vec::new()).expect("the shell can be set up");
    report_errors(&shell, &["a1", "b1", "c1"]);
    selected_after(&shell, NEXT);
    report_errors(&shell, &["b1", "c1"]);
    let moved_to = selected(&shell).concat();

    // Act
    shell.run("error-list.select-entry", &[("entry", &id_of(&shell, "b1"))]);
    let gone_to = selected_after(&shell, NEXT);

    // Assert
    assert_eq!((moved_to.as_str(), gone_to.as_str()), ("b1", "c1"));
}

/// Covers ERRORLIST-027 and ERRORLIST-031: nothing is selected in the place of an entry while others are still selected, when a filter hides it, or when a
/// build has replaced it.
#[test]
fn selection_when_nothing_should_take_the_place_of_the_entry_should_not_move() {
    // Arrange
    let project = Path::new("/shop/Shop.Core.csproj");
    let (shell, source) = shell_with(vec![entry(Severity::Warning, "built", Path::new("/shop/Other.cs"), 1)]).expect("the shell can be set up");
    report_errors(&shell, &["a1", "b1", "c1"]);
    let select = |text: &str, selection: &str| shell.run("error-list.select-entry", &[("entry", &id_of(&shell, text)), ("selection", selection)]);

    // Act
    select("a1", "only");
    select("b1", "toggle");
    report_errors(&shell, &["a1", "c1"]);
    let beside_others = selected(&shell);
    select("c1", "only");
    shell.run("error-list.toggle-errors", &[]);
    shell.settle();
    let while_hidden = selected(&shell);
    shell.run("error-list.toggle-errors", &[]);
    shell.settle();
    let shown_again = selected(&shell);
    select("built", "only");
    source.begin_run(2);
    source.finish_project(project, EarlierEntries::Remove);
    source.publish();
    shell.settle();

    // Assert
    assert_eq!((beside_others, while_hidden, shown_again), (vec!["a1".to_owned()], Vec::new(), vec!["c1".to_owned()]));
    assert_eq!((descriptions(&shell), selected(&shell)), (vec!["a1".to_owned(), "c1".to_owned()], Vec::new()));
}

/// Covers DIAG-055 and ERRORLIST-060: the command chooses the sources at once, the state names them, and a name that is none is refused.
#[test]
fn select_source_when_run_should_show_the_entries_of_the_sources_with_that_name() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let (shell, _source) = shell_with(vec![entry(Severity::Error, "built", path, 1)]).expect("the shell can be set up");
    report_document(&shell, path, "one\ntwo");

    for (name, is_known, expected) in [("Build Only", true, "built"), ("build only", false, "built"), ("Live Analysis Only", true, "live")] {
        // Act
        let outcome = shell.run("error-list.select-source", &[("name", name)]);
        shell.settle();

        // Assert
        assert_eq!(outcome == CommandOutcome::Completed, is_known, "name: {name}, outcome: {outcome:?}");
        assert_eq!(descriptions(&shell), [expected], "name: {name}");
        assert_eq!(shell.state("error-list.entries").get("shownSources") == Some(&json!(name)), is_known, "name: {name}");
    }
}
