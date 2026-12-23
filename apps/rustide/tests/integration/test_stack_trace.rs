//! Integration tests for the stack trace of a failed test in the desktop app (TESTEXP-052): its lines in files of the solution are links that open the file
//! at the line, for a person anywhere and for an agent only within its folders (TESTEXP-115), against a real workbench whose hosts a program plays.
//!
//! These are the implementer's checks that the command follows Go To Test. The tests of what keeps an agent within its limits come from a test author
//! (AGENTS.md rule 48), as those in `tests_and_agents.rs` do.

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::test_explorer_shell::{FAILURE, REMOVES, RUN, ShopFiles, TestsShell, WINDOW, results_line, run_response_line, run_started_line};

/// Opens the file of a line of the stack trace of the selected test.
const GO_TO_STACK_ENTRY: &str = "test.go-to-stack-entry";

/// The line of the file of `CartTests` that the stack trace names, counted from 1.
const LINE_INSIDE: u32 = 21;

/// The line of the file of `LinkedTests` that the stack trace names, counted from 1.
const LINE_OUTSIDE: u32 = 6;

/// Returns the lines of a run in which `REMOVES` fails with a stack trace of three entries: one inside a test framework, one in the file of `CartTests`,
/// which is in the solution's folder, and one in the file of `LinkedTests`, which is outside of it.
fn run_with_stack_trace(files: &ShopFiles) -> Vec<String> {
    let trace = format!(
        "   at Xunit.Assert.Equal[T](T expected, T actual)\n   at Shop.Tests.CartTests.Removes_an_item() in {}:line {LINE_INSIDE}\n   at Shop.Tests.LinkedTests.Reads_a_shared_file() in {}:line {LINE_OUTSIDE}",
        files.cart_tests().display(),
        files.linked_tests().display()
    );
    let failed = json!({
        "testIdentifier": REMOVES.identifier,
        "outcome": "failed",
        "durationMicroseconds": 1_500,
        "message": FAILURE,
        "stackTrace": trace,
        "standardOutput": null,
        "isTextCut": false,
    });
    vec![run_started_line(1), results_line(&[REMOVES.identifier], &[failed]), run_response_line("completed")]
}

/// Opens the solution, whose project holds the file of `LinkedTests` when `holds_linked_file` says so, runs `REMOVES`, which fails with the stack trace of
/// [`run_with_stack_trace`], and selects it.
///
/// # Panics
///
/// Panics when the solution does not open or the run does not end, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
fn shell_with_failed_test(holds_linked_file: bool) -> TestsShell {
    let shell = TestsShell::open_running(run_with_stack_trace, holds_linked_file).expect("the solution opens and its tests are found");
    let started = shell.run("test.run", &[("fullNames", REMOVES.full_name)]);
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    assert!(shell.wait_for_the_end_of_the_run(), "the run did not end: {} with the hosts {:?}", shell.state(RUN), shell.started_hosts());
    assert_eq!(shell.run("test.select", &[("fullNames", REMOVES.full_name)]), CommandOutcome::Completed);
    shell
}

/// Returns the lines of the stack trace that the details of the window show: of each its file, its line and whether it is a link.
fn stack_lines(shell: &TestsShell) -> Vec<(Option<PathBuf>, Option<u64>, Option<bool>)> {
    let window = shell.state(WINDOW);
    let lines = window.pointer("/details/stackTraceLines").and_then(Value::as_array).cloned().unwrap_or_default();
    let file_of = |line: &Value| line.get("file").and_then(Value::as_str).map(PathBuf::from);
    lines.iter().map(|line| (file_of(line), line.get("line").and_then(Value::as_u64), line.get("isLink").and_then(Value::as_bool))).collect()
}

/// Returns where the caret is in the open document of the file at `path`, as an offset into its text, or `None` when the file is not open.
fn caret_in(shell: &TestsShell, path: &Path) -> Option<u64> {
    let documents = shell.state("shell.documents");
    let is_at_path = |document: &&Value| document.get("path").and_then(Value::as_str).is_some_and(|text| Path::new(text) == path);
    documents.get("documents")?.as_array()?.iter().find(is_at_path)?.pointer("/state/selection/head")?.as_u64()
}

/// Returns where the line `line` of the file at `path`, counted from 1, begins: the offset into its text.
fn line_start(path: &Path, line: u32) -> Option<u64> {
    let text = fs::read_to_string(path).ok()?;
    let before: usize = text.split_inclusive('\n').take(usize::try_from(line.checked_sub(1)?).ok()?).map(str::len).sum();
    u64::try_from(before).ok()
}

/// Waits until the file at `path` is open with the caret at the start of its line `line`, counted from 1, and returns whether that happened in time.
fn is_open_at(shell: &TestsShell, path: &Path, line: u32) -> bool {
    let start = line_start(path, line);
    start.is_some() && shell.wait_until(|waiting| caret_in(waiting, path) == start)
}

/// Covers TESTEXP-052: the details list the lines of the stack trace without the one inside the test framework, and a line whose file a project of the
/// solution holds is a link, wherever the file lies. A person opens each at its line.
#[test]
fn go_to_stack_entry_when_a_person_runs_it_should_open_the_file_of_the_link_at_its_line() {
    // Arrange
    let shell = shell_with_failed_test(true);
    let (inside, outside) = (shell.files.cart_tests(), shell.files.linked_tests());
    let lines = stack_lines(&shell);

    // Act
    let first = shell.run(GO_TO_STACK_ENTRY, &[("entry", "0")]);
    let second = shell.run(GO_TO_STACK_ENTRY, &[("entry", "1")]);
    let beyond = shell.run(GO_TO_STACK_ENTRY, &[("entry", "2")]);

    // Assert
    let expected = vec![(Some(inside.clone()), Some(u64::from(LINE_INSIDE)), Some(true)), (Some(outside.clone()), Some(u64::from(LINE_OUTSIDE)), Some(true))];
    assert_eq!(lines, expected, "{}", shell.state(WINDOW));
    assert_eq!((first, second), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(matches!(beyond, CommandOutcome::Failed { .. }), "{beyond:?}");
    assert!(is_open_at(&shell, &inside, LINE_INSIDE), "{}", shell.state("shell.documents"));
    assert!(is_open_at(&shell, &outside, LINE_OUTSIDE), "{}", shell.state("shell.documents"));
}

/// Covers TESTEXP-052: a line whose file no project of the solution holds is no link, and the command opens it for nobody.
#[test]
fn go_to_stack_entry_when_no_project_holds_the_file_should_open_nothing() {
    // Arrange
    let shell = shell_with_failed_test(false);
    let documents_before = shell.state("shell.documents");

    // Act
    let outcome = shell.run(GO_TO_STACK_ENTRY, &[("entry", "1")]);

    // Assert
    assert_eq!(stack_lines(&shell).iter().map(|line| line.2).collect::<Vec<_>>(), [Some(true), Some(false)]);
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.state("shell.documents"), documents_before);
}

/// Covers TESTEXP-052 and TESTEXP-115: a link to a file outside the folders of an agent is refused to the agent whatever it may do, and opens nothing,
/// although the solution holds the file and a person can open it. A link to a file in the solution's folder needs no permission.
#[test]
fn go_to_stack_entry_when_the_file_is_outside_the_folders_of_an_agent_should_refuse_the_agent_whatever_it_may_do() {
    // Arrange
    let shell = shell_with_failed_test(true);
    let (inside, outside) = (shell.files.cart_tests(), shell.files.linked_tests());
    let every_permission = shell.every_permission();
    let cases: [(&str, &[&'static str]); 2] = [("no permission", &[]), ("every permission", &every_permission)];
    let documents_before = shell.state("shell.documents");

    for (case, permissions) in cases {
        // Act
        let outcome = shell.run_as_agent(permissions, GO_TO_STACK_ENTRY, &[("entry", "1")]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {outcome:?}");
        assert_eq!(shell.state("shell.documents"), documents_before, "case: {case}: the documents changed");
    }
    let within = shell.run_as_agent(&[], GO_TO_STACK_ENTRY, &[("entry", "0")]);
    assert_eq!(within, CommandOutcome::Completed);
    assert!(is_open_at(&shell, &inside, LINE_INSIDE), "{}", shell.state("shell.documents"));
    assert_eq!(caret_in(&shell, &outside), None, "the file outside the folders is open");
    assert_eq!(stack_lines(&shell).get(1), Some(&(Some(outside), Some(u64::from(LINE_OUTSIDE)), Some(true))), "the state still names the place");
}
