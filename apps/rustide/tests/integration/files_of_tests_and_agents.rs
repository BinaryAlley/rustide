//! Integration tests for what keeps an agent within its folders where a test program names the file (TESTEXP-115): the lines of a stack trace, the source
//! of a test, and the active document that Run Tests of the editor reads, against a real workbench whose hosts a program plays.
//!
//! A test program is a program of the solution, so what it prints is not trusted: it can write the path of a file outside the folders in any way. These
//! tests are written from the specification by a test author (AGENTS.md rule 48), as those in `tests_and_agents.rs` are.

use std::{
    fs,
    path::{Component, MAIN_SEPARATOR, Path, PathBuf},
};

use rustide_commands::CommandOutcome;
use rustide_user_interface::RUN_PROGRAMS;
use serde_json::{Value, json};

use crate::test_explorer_shell::{
    ADDS, FAILURE, REMOVES, RUN, ShopFiles, TESTS, TestsShell, WINDOW, discovery_lines, results_line, run_response_line, run_started_line, usual_run,
};

/// Opens the file of a line of the stack trace of the selected test.
const GO_TO_STACK_ENTRY: &str = "test.go-to-stack-entry";

/// Opens the source of the selected test.
const GO_TO_TEST: &str = "test.go-to-test";

/// Run Tests of the editor's context menu.
const RUN_TESTS: &str = "editor.run-tests";

/// The line of the file of `CartTests` that the stack trace names, counted from 1.
const LINE_INSIDE: u32 = 21;

/// The line of the file of `LinkedTests` that the stack trace and the sources name, counted from 1.
const LINE_OUTSIDE: u32 = 6;

/// The states that show what a refused command must leave alone (TESTEXP-111): the results and the run, the windows and their menus, the outputs, the
/// build and its messages, the documents and an open question.
const STATES_LEFT_ALONE: [&str; 10] =
    [TESTS, RUN, WINDOW, "output.text", "build.status", "build.projects", "error-list.entries", "shell.docking", "shell.documents", "shell.question"];

/// Returns the solution's folder.
fn solution_folder(files: &ShopFiles) -> PathBuf {
    files.solution().parent().map_or_default(Path::to_path_buf)
}

/// Returns ways to write the path of the file `outside` that all lead to that file, the first being the path as it is: with a segment that changes
/// nothing, with a separator twice, through the folder `inside` and out of it again, and, where the system reads them as the same file, in other letters,
/// with the other separator, with the prefix of a whole path and with what the system drops from the end of a name.
fn spellings_of(outside: &Path, inside: &Path) -> Vec<String> {
    let plain = outside.to_string_lossy().into_owned();
    let folder = outside.parent().unwrap_or(outside);
    let name = outside.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut through = inside.to_path_buf();
    for _ in inside.components().filter(|part| matches!(part, Component::Normal(_))) {
        through.push("..");
    }
    for part in outside.components() {
        if let Component::Normal(segment) = part {
            through.push(segment);
        }
    }
    let through = through.to_string_lossy().into_owned();
    let mut spellings = vec![
        plain.clone(),
        folder.join(".").join(&name).to_string_lossy().into_owned(),
        format!("{}{MAIN_SEPARATOR}{MAIN_SEPARATOR}{name}", folder.display()),
        through.clone(),
    ];
    if cfg!(windows) {
        spellings.extend([
            plain.to_uppercase(),
            plain.to_lowercase(),
            plain.replace('\\', "/"),
            through.replace('\\', "/"),
            format!(r"\\?\{plain}"),
            format!("{plain}."),
            format!("{plain}::$DATA"),
        ]);
    }
    spellings
}

/// Returns the ways to write the path of the file of `LinkedTests`, which is outside the solution's folder, as [`spellings_of`] gives them.
fn spellings_of_the_file_outside(files: &ShopFiles) -> Vec<String> {
    spellings_of(&files.linked_tests(), &solution_folder(files))
}

/// Returns the lines of a run in which `REMOVES` fails with a stack trace whose first entry is in the file of `CartTests`, in the solution's folder, and
/// whose other entries are in the file of `LinkedTests`, outside of it, each written in one of the ways of [`spellings_of`].
fn run_with_the_file_outside_written_in_many_ways(files: &ShopFiles) -> Vec<String> {
    let mut entries = vec![format!("   at Shop.Tests.CartTests.Removes_an_item() in {}:line {LINE_INSIDE}", files.cart_tests().display())];
    let outside = spellings_of_the_file_outside(files);
    entries.extend(outside.iter().map(|path| format!("   at Shop.Tests.LinkedTests.Reads_a_shared_file() in {path}:line {LINE_OUTSIDE}")));
    let failed = json!({
        "testIdentifier": REMOVES.identifier,
        "outcome": "failed",
        "durationMicroseconds": 1_500,
        "message": FAILURE,
        "stackTrace": entries.join("\n"),
        "standardOutput": null,
        "isTextCut": false,
    });
    vec![run_started_line(1), results_line(&[REMOVES.identifier], &[failed]), run_response_line("completed")]
}

/// Returns the fully qualified name of the test whose source is written in the way of [`spellings_of`] at the place `index`. No such name begins with
/// another.
fn spelled_name(index: usize) -> String {
    format!("Shop.Tests.LinkedTests.Spelled_{index:02}")
}

/// Returns what a host says when it finds one test for each way of [`spellings_of`] to write the file of `LinkedTests`: the test's source is that file,
/// written in that way.
fn tests_with_the_file_outside_written_in_many_ways(files: &ShopFiles) -> Vec<Value> {
    let spellings = spellings_of_the_file_outside(files);
    let test = |(index, path): (usize, &String)| {
        json!({
            "identifier": format!("shop-tests|net10.0|spelled-{index:02}"),
            "fullyQualifiedName": spelled_name(index),
            "name": format!("Spelled_{index:02}"),
            "namespaceName": "Shop.Tests",
            "className": "LinkedTests",
            "methodName": format!("Spelled_{index:02}"),
            "sourcePath": path,
            "sourceLine": LINE_OUTSIDE,
            "traits": [],
        })
    };
    spellings.iter().enumerate().map(test).collect()
}

/// Returns the lines of the stack trace that the details of the window show: of each its file, its line and whether it is a link.
fn stack_lines(shell: &TestsShell) -> Vec<(Option<PathBuf>, Option<u64>, Option<bool>)> {
    let window = shell.state(WINDOW);
    let lines = window.pointer("/details/stackTraceLines").and_then(Value::as_array).cloned().unwrap_or_default();
    let file_of = |line: &Value| line.get("file").and_then(Value::as_str).map(PathBuf::from);
    lines.iter().map(|line| (file_of(line), line.get("line").and_then(Value::as_u64), line.get("isLink").and_then(Value::as_bool))).collect()
}

/// Returns whether the document of the file at `path` has unsaved changes, or `None` when the file is not open.
fn document_at(shell: &TestsShell, path: &Path) -> Option<bool> {
    let documents = shell.state("shell.documents");
    let is_at_path = |document: &&Value| document.get("path").and_then(Value::as_str).is_some_and(|text| Path::new(text) == path);
    documents.get("documents")?.as_array()?.iter().find(is_at_path)?.get("isDirty")?.as_bool()
}

/// Returns what a refused command must leave as it is: each of [`STATES_LEFT_ALONE`], and the hosts that were started.
fn left_alone(shell: &TestsShell) -> (Vec<(&'static str, Value)>, Vec<String>) {
    (STATES_LEFT_ALONE.iter().map(|&state| (state, shell.state(state))).collect(), shell.started_hosts())
}

/// Covers TESTEXP-115 and TESTEXP-052: a stack trace is text that a test program printed, so it can name the file outside the folders of an agent in any
/// way. However its path is written, the agent is refused the line whatever it may do, and nothing opens then or later. The place can still be read in
/// the state, a person opens it, and a line in the solution's folder needs no permission.
#[test]
fn go_to_stack_entry_when_the_trace_writes_the_file_outside_in_another_way_should_refuse_the_agent_whatever_it_may_do() {
    // Arrange
    let shell = TestsShell::open_running(run_with_the_file_outside_written_in_many_ways, true).expect("the solution opens and its tests are found");
    let started = shell.run("test.run", &[("fullNames", REMOVES.full_name)]);
    let has_ended = shell.wait_for_the_end_of_the_run();
    let selected = shell.run("test.select", &[("fullNames", REMOVES.full_name)]);
    let (inside, outside) = (shell.files.cart_tests(), shell.files.linked_tests());
    let spellings = spellings_of_the_file_outside(&shell.files);
    let every_permission = shell.every_permission();
    let cases: [(&str, &[&'static str]); 2] = [("no permission", &[]), ("every permission", &every_permission)];
    let lines = stack_lines(&shell);
    let documents_before = shell.state("shell.documents");

    for (entry, spelling) in (1_usize..).zip(&spellings) {
        for (case, permissions) in cases {
            // Act
            let outcome = shell.run_as_agent(permissions, GO_TO_STACK_ENTRY, &[("entry", &entry.to_string())]);

            // Assert
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {spelling} with {case}: {outcome:?}");
            assert_eq!(shell.state("shell.documents"), documents_before, "case: {spelling} with {case}: the documents changed");
        }
    }
    shell.settle();
    assert!(matches!(started, CommandOutcome::Started { .. }) && has_ended, "the run of the person: {started:?}, {}", shell.state(RUN));
    assert_eq!(selected, CommandOutcome::Completed);
    assert_eq!(lines.len(), spellings.len() + 1, "every line of the trace is shown: {}", shell.state(WINDOW));
    assert_eq!(shell.state("shell.documents"), documents_before, "a file opened for the agent after all");
    let place_outside = (Some(outside.clone()), Some(u64::from(LINE_OUTSIDE)), Some(true));
    assert_eq!(stack_lines(&shell).get(1), Some(&place_outside), "the state still names the place as a person reads it in the window");
    let within = shell.run_as_agent(&[], GO_TO_STACK_ENTRY, &[("entry", "0")]);
    assert_eq!(within, CommandOutcome::Completed, "a line in the solution's folder needs no permission");
    assert!(shell.wait_until(|waiting| document_at(waiting, &inside).is_some()), "{}", shell.state("shell.documents"));
    assert_eq!(document_at(&shell, &outside), None, "the file outside the folders is open");
    let for_a_person = shell.run(GO_TO_STACK_ENTRY, &[("entry", "1")]);
    assert_eq!(for_a_person, CommandOutcome::Completed, "a person opens the line");
    assert!(shell.wait_until(|waiting| document_at(waiting, &outside).is_some()), "{}", shell.state("shell.documents"));
}

/// Covers TESTEXP-115 and TESTEXP-027: the source of a test is what a test program said, so it too can name the file outside the folders of an agent in
/// any way. However its path is written, Go To Test is refused to the agent whatever it may do, and nothing opens then or later, while a person goes there.
#[test]
fn go_to_test_when_the_source_writes_the_file_outside_in_another_way_should_refuse_the_agent_whatever_it_may_do() {
    // Arrange
    let discovery = |files: &ShopFiles| discovery_lines(files, &[tests_with_the_file_outside_written_in_many_ways(files)]);
    let shell = TestsShell::open_answering(discovery, &spelled_name(0), &usual_run()).expect("the solution opens and its tests are found");
    let outside = shell.files.linked_tests();
    let spellings = spellings_of_the_file_outside(&shell.files);
    let every_permission = shell.every_permission();
    let cases: [(&str, &[&'static str]); 2] = [("no permission", &[]), ("every permission", &every_permission)];
    let documents_before = shell.state("shell.documents");

    for (index, spelling) in spellings.iter().enumerate() {
        for (case, permissions) in cases {
            let selected = shell.run_as_agent(permissions, "test.select", &[("fullNames", &spelled_name(index))]);

            // Act
            let outcome = shell.run_as_agent(permissions, GO_TO_TEST, &[]);

            // Assert
            assert_eq!(selected, CommandOutcome::Completed, "case: {spelling} with {case}: the test is in the list: {}", shell.state(TESTS));
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {spelling} with {case}: {outcome:?}");
            assert_eq!(shell.state("shell.documents"), documents_before, "case: {spelling} with {case}: the documents changed");
        }
    }
    shell.settle();
    assert_eq!(shell.state("shell.documents"), documents_before, "a file opened for the agent after all");
    let selected = shell.run("test.select", &[("fullNames", &spelled_name(0))]);
    let for_a_person = shell.run(GO_TO_TEST, &[]);
    assert_eq!((selected, for_a_person), (CommandOutcome::Completed, CommandOutcome::Completed), "a person goes to the test");
    assert!(shell.wait_until(|waiting| document_at(waiting, &outside).is_some()), "{}", shell.state("shell.documents"));
}

/// Covers TESTEXP-115 and TESTEXP-111: Run Tests of the editor reads the text of the active document, so while that document is of a file outside the
/// folders of an agent it is refused to the agent whatever it may do. No run starts, nothing is built, the unsaved change of the document is not written
/// to the file, and every state stays as it was.
#[test]
fn run_tests_when_the_active_document_is_outside_the_folders_of_an_agent_should_refuse_it_and_leave_everything_as_it_was() {
    // Arrange
    let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
    let outside = shell.files.linked_tests();
    let opened = shell.run("file.open-file", &[("path", &outside.to_string_lossy())]);
    let changed = shell.run("editor.insert-text", &[("text", "changed ")]);
    shell.settle();
    let on_disk_before = fs::read_to_string(&outside).expect("the file can be read");
    let every_permission = shell.every_permission();
    let cases: [(&str, &[&'static str]); 3] = [("no permission", &[]), ("Run Programs", &[RUN_PROGRAMS.name]), ("every permission", &every_permission)];
    let before = left_alone(&shell);

    for (case, permissions) in cases {
        // Act
        let outcome = shell.run_as_agent(permissions, RUN_TESTS, &[]);
        shell.settle();

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "case: {case}: {outcome:?}");
        assert_eq!(left_alone(&shell), before, "case: {case}: something changed or was started");
        assert_eq!(fs::read_to_string(&outside).expect("the file can be read"), on_disk_before, "case: {case}: the file was written");
    }
    assert_eq!((opened, changed), (CommandOutcome::Completed, CommandOutcome::Completed), "a person opened and changed the file outside");
    assert_eq!(document_at(&shell, &outside), Some(true), "the document of the file outside has an unsaved change: {}", shell.state("shell.documents"));
}

/// Covers TESTEXP-115, TESTEXP-113 and TESTEXP-111: with a document of a file in the solution's folder, Run Tests of the editor needs Run Programs and
/// nothing else. Without it the agent is told which permission is missing and nothing starts, whatever else it may do; with it alone the run starts.
#[test]
fn run_tests_when_the_active_document_is_in_the_solutions_folder_should_need_run_programs_and_nothing_else() {
    // Arrange
    let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
    let inside = shell.files.cart_tests();
    let opened = shell.run("file.open-file", &[("path", &inside.to_string_lossy())]);
    shell.settle();
    let all_but_run_programs: Vec<&'static str> = shell.every_permission().into_iter().filter(|name| *name != RUN_PROGRAMS.name).collect();
    let before = left_alone(&shell);

    // Act
    let refused = shell.run_as_agent(&all_but_run_programs, RUN_TESTS, &[]);
    shell.settle();
    let after_the_refusal = left_alone(&shell);
    shell.switch_on(&[RUN_PROGRAMS.name]);
    let started = shell.run_as_agent(&[RUN_PROGRAMS.name], RUN_TESTS, &[]);
    let has_ended = shell.wait_for_the_end_of_the_run();

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(RUN_PROGRAMS.name)), "{refused:?}");
    assert_eq!(after_the_refusal, before, "something changed or was started without Run Programs");
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    assert!(has_ended, "no run ended: {} with the hosts {:?}", shell.state(RUN), shell.started_hosts());
    let state_of_a_test_of_the_file = shell.row(ADDS).and_then(|row| row.get("state").cloned());
    assert_eq!(state_of_a_test_of_the_file, Some(json!("passed")), "{}", shell.state(TESTS));
}
