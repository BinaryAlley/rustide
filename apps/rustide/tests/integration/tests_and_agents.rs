//! Integration tests for what keeps an agent within its limits where tests are found and run (TESTEXP-111, TESTEXP-114 and TESTEXP-115), against a real
//! workbench whose hosts a program plays.

use std::{fs, path::Path};

use rustide_commands::CommandOutcome;
use rustide_user_interface::RUN_PROGRAMS;
use serde_json::{Value, json};

use crate::test_explorer_shell::{
    ADDS, FAILURE, LINKED, REMOVES, RUN, SHOP_TESTS, TESTS, TestsShell, WINDOW, result_of, results_line, run_started_line, texts_in, usual_run,
};

/// A command with the arguments it is run with here.
type CommandCall = (&'static str, &'static [(&'static str, &'static str)]);

/// Every way to build or run tests that TESTEXP-113 lists, `test.run` both for the selected rows and for a name.
const RUN_COMMANDS: [CommandCall; 17] = [
    ("test.run-all", &[]),
    ("test.run-all-in-view", &[]),
    ("test.run", &[]),
    ("test.run", &[("fullNames", ADDS.full_name)]),
    ("test.run-failed", &[]),
    ("test.run-not-run", &[]),
    ("test.run-passed", &[]),
    ("test.repeat-last-run", &[]),
    ("test.run-until-failure", &[]),
    ("test.debug", &[]),
    ("test.debug-all", &[]),
    ("test.debug-all-in-view", &[]),
    ("test.debug-last-run", &[]),
    ("editor.run-tests", &[]),
    ("editor.debug-tests", &[]),
    ("solution-explorer.run-tests", &[]),
    ("solution-explorer.debug-tests", &[]),
];

/// Every command that TESTEXP-113 lists as harmless.
const HARMLESS_COMMANDS: [CommandCall; 27] = [
    ("view.test-explorer", &[]),
    ("test.select", &[("fullNames", ADDS.full_name)]),
    ("test.expand", &[]),
    ("test.collapse", &[]),
    ("test.expand-all", &[]),
    ("test.collapse-all", &[]),
    ("test.open-run-menu", &[]),
    ("test.open-options-menu", &[]),
    ("test.open-playlist-menu", &[]),
    ("test.open-context-menu", &[]),
    ("test.close-menu", &[]),
    ("test.go-to-test", &[]),
    ("test.go-to-stack-entry", &[("entry", "0")]),
    ("test.move-details-border", &[("share", "0.4")]),
    ("test.show-output", &[]),
    ("test.select-all-details", &[]),
    ("test.copy-details", &[]),
    ("test.clear-all-filters", &[]),
    ("test.filter-by-state", &[]),
    ("test.sort", &[]),
    ("test.group-by", &[]),
    ("test.search", &[]),
    ("test.toggle-wrap-text", &[]),
    ("test.cancel", &[]),
    ("test.clear-results", &[]),
    ("test.clear-all-results-in-view", &[]),
    ("test.clear-all-results", &[]),
];

/// The states that show what TESTEXP-111 says a refused command leaves alone: the results and the run, the windows and their menus, the outputs, the build and
/// its messages, the documents and an open question.
const STATES_LEFT_ALONE: [&str; 10] =
    [TESTS, RUN, WINDOW, "output.text", "build.status", "build.projects", "error-list.entries", "shell.docking", "shell.documents", "shell.question"];

/// Returns whether `outcome` says that the command did not run, that the permission Run Programs is missing and that only the user can turn it on.
fn is_refusal(outcome: &CommandOutcome) -> bool {
    let needed = ["did not run", RUN_PROGRAMS.name, "Only the user can turn"];
    matches!(outcome, CommandOutcome::Failed { message } if needed.iter().all(|part| message.contains(part)))
}

/// Returns what a refused command must leave as it is: each of [`STATES_LEFT_ALONE`], and the hosts that were started.
fn left_alone(shell: &TestsShell) -> (Vec<(&'static str, Value)>, Vec<String>) {
    (STATES_LEFT_ALONE.iter().map(|&state| (state, shell.state(state))).collect(), shell.started_hosts())
}

/// Returns whether the document of the file at `path` is open, and whether it has unsaved changes.
pub(crate) fn document_at(shell: &TestsShell, path: &Path) -> Option<bool> {
    let documents = shell.state("shell.documents");
    let is_at_path = |document: &&Value| document.get("path").and_then(Value::as_str).is_some_and(|text| Path::new(text) == path);
    documents.get("documents")?.as_array()?.iter().find(is_at_path)?.get("isDirty")?.as_bool()
}

/// Covers TESTEXP-111: the permission is looked at before anything else, so an agent learns that it is missing even when no solution is open, and nothing
/// is started.
#[test]
fn run_when_no_solution_is_open_should_refuse_an_agent_without_run_programs_before_anything_else() {
    // Arrange
    let shell = TestsShell::without_solution(&usual_run()).expect("the workbench can be made");

    // Act
    let outcomes = RUN_COMMANDS.map(|(id, pairs)| (id, shell.run_as_agent(&[], id, pairs)));
    shell.settle();

    // Assert
    for (id, outcome) in &outcomes {
        assert!(is_refusal(outcome), "{id}: {outcome:?}");
    }
    assert_eq!(shell.started_hosts(), Vec::<String>::new());
}

/// Covers TESTEXP-111: without Run Programs a command that builds or runs tests does nothing at all. No document is saved, no build and no test process
/// starts, no result changes, no window is shown and no output is emptied, and the result says which permission is missing.
#[test]
fn run_when_an_agent_may_not_run_programs_should_leave_everything_as_it_was() {
    // Arrange
    let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
    let started = shell.run("test.run-all", &[]);
    let has_ended = shell.wait_for_the_end_of_the_run();
    shell.run("output.select-source", &[("name", "Tests")]);
    let file = shell.files.cart_tests();
    shell.run("file.open-file", &[("path", &file.to_string_lossy())]);
    shell.run("editor.insert-text", &[("text", "changed ")]);
    shell.settle();
    let on_disk_before = fs::read_to_string(&file).expect("the file can be read");
    let before = left_alone(&shell);

    // Act
    let outcomes = RUN_COMMANDS.map(|(id, pairs)| (id, shell.run_as_agent(&[], id, pairs)));
    shell.settle();

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }) && has_ended, "the run of the person: {started:?}, {}", shell.state(RUN));
    assert!(shell.state(TESTS).to_string().contains(FAILURE), "the run of the person left no result: {}", shell.state(TESTS));
    assert_eq!(document_at(&shell, &file), Some(true), "the document has no unsaved change to save");
    for (id, outcome) in &outcomes {
        assert!(is_refusal(outcome), "{id}: {outcome:?}");
    }
    assert_eq!(left_alone(&shell), before);
    assert_eq!(fs::read_to_string(&file).expect("the file can be read"), on_disk_before);
}

/// Covers TESTEXP-111 and TESTEXP-113: while a run is going on an agent is still told that the permission is missing, not that tests are running, and the
/// run goes on untouched. Cancelling needs no permission.
#[test]
fn run_when_a_run_is_going_on_should_refuse_an_agent_for_its_permission_and_leave_the_run_alone() {
    // Arrange
    let lines = [run_started_line(4), results_line(&[ADDS.identifier, REMOVES.identifier], &[result_of(REMOVES.identifier, "failed", Some(FAILURE))])];
    let shell = TestsShell::open(&lines).expect("the solution opens and its tests are found");
    shell.host.read_on().expect("this can be noted");
    let started = shell.run("test.run-all", &[]);
    let is_going_on = shell.wait_until(|waiting| waiting.state(TESTS).to_string().contains(FAILURE));
    let before = (shell.state(RUN), shell.state(TESTS), shell.started_hosts());

    // Act
    let refused = shell.run_as_agent(&[], "test.run-all", &[]);
    let after = (shell.state(RUN), shell.state(TESTS), shell.started_hosts());
    let cancelled = shell.run_as_agent(&[], "test.cancel", &[]);

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }) && is_going_on, "the run of the person: {started:?}, {}", shell.state(RUN));
    assert_eq!(before.0.get("isRunning"), Some(&json!(true)), "the state does not say that a run is going on");
    assert!(is_refusal(&refused), "{refused:?}");
    assert_eq!(after, before);
    assert_eq!(cancelled, CommandOutcome::Completed);
}

/// Covers TESTEXP-110 and TESTEXP-111: a person is never asked for a permission, and an agent runs tests once the user has turned Run Programs on. The
/// result says that the run has started, and the results follow.
#[test]
fn run_when_a_person_or_an_agent_with_run_programs_runs_all_tests_should_start_the_run_and_ask_nothing() {
    // Arrange
    let run_programs: &[&'static str] = &[RUN_PROGRAMS.name];
    let cases = [("a person", None), ("an agent with Run Programs", Some(run_programs))];

    for (case, permissions) in cases {
        let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
        if let Some(names) = permissions {
            shell.switch_on(names);
        }
        let question_before = shell.state("shell.question");

        // Act
        let outcome = permissions.map_or_else(|| shell.run("test.run-all", &[]), |names| shell.run_as_agent(names, "test.run-all", &[]));
        let has_ended = shell.wait_for_the_end_of_the_run();

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {case}: {outcome:?}");
        assert!(has_ended, "case: {case}: {} with the hosts {:?}", shell.state(RUN), shell.started_hosts());
        assert!(shell.state(TESTS).to_string().contains(FAILURE), "case: {case}: the result of the test that failed is not shown: {}", shell.state(TESTS));
        assert_eq!(shell.state("shell.question"), question_before, "case: {case}: something was asked");
    }
}

/// Covers TESTEXP-114 and TESTEXP-010: opening a solution finds its tests, and Rustide never builds in order to find them, nor runs any.
#[test]
fn open_when_a_solution_has_a_test_project_should_find_its_tests_without_building() {
    // Act
    let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
    shell.settle();

    // Assert
    let hosts = shell.started_hosts();
    assert!(hosts.iter().any(|note| note == "test discover"), "no host was asked to find tests: {hosts:?}");
    assert!(!hosts.iter().any(|note| note == "build" || note == "test run"), "a host built or ran tests: {hosts:?}");
    for test in SHOP_TESTS {
        assert!(shell.row(test).is_some(), "{} is not in the list: {}", test.full_name, shell.state(TESTS));
    }
}

/// Covers TESTEXP-114 and TESTEXP-113: no command that is harmless for an agent starts finding tests, builds or runs anything.
#[test]
fn run_when_an_agent_runs_the_harmless_commands_should_start_no_host() {
    // Arrange
    let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
    shell.settle();
    let hosts_before = shell.started_hosts();

    // Act
    let outcomes = HARMLESS_COMMANDS.map(|(id, pairs)| (id, shell.run_as_agent(&[], id, pairs)));
    shell.settle();

    // Assert
    for (id, outcome) in &outcomes {
        assert_ne!(outcome, &CommandOutcome::Unknown, "{id} is not registered");
        assert!(!is_refusal(outcome), "{id} needs no permission: {outcome:?}");
    }
    assert_eq!(shell.started_hosts(), hosts_before);
}

/// Covers TESTEXP-115 and the last sentence of TESTEXP-112: going to a test whose file is outside the folders of an agent is refused whatever the agent
/// may do, and opens nothing. The path and the line can still be read in the state, and a person goes there as to any test.
#[test]
fn go_to_test_when_the_file_is_outside_the_folders_of_an_agent_should_refuse_whatever_the_agent_may_do() {
    // Arrange
    let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
    let every_permission = shell.every_permission();
    let outside = shell.files.linked_tests();
    let cases: [(&str, &[&'static str]); 2] = [("no permission", &[]), ("every permission", &every_permission)];

    for (case, permissions) in cases {
        let selected = shell.run_as_agent(permissions, "test.select", &[("fullNames", LINKED.full_name)]);
        let documents_before = shell.state("shell.documents");

        // Act
        let outcome = shell.run_as_agent(permissions, "test.go-to-test", &[]);

        // Assert
        assert_eq!(selected, CommandOutcome::Completed, "case: {case}");
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {outcome:?}");
        assert_eq!(shell.state("shell.documents"), documents_before, "case: {case}: the documents changed");
    }
    let row = shell.row(LINKED).expect("the test is in the list");
    assert!(texts_in(&row).iter().any(|text| Path::new(text) == outside), "the path of the file is not in the row: {row}");
    assert!(row.as_object().is_some_and(|fields| fields.values().any(|field| field.as_u64() == Some(u64::from(LINKED.line)))), "no line in the row: {row}");
    let for_a_person = shell.run("test.go-to-test", &[]);
    assert_eq!(for_a_person, CommandOutcome::Completed);
    assert!(document_at(&shell, &outside).is_some(), "the file did not open for a person: {}", shell.state("shell.documents"));
}

/// Covers TESTEXP-115 and TESTEXP-113: going to a test whose file is in the solution's folder needs no permission.
#[test]
fn go_to_test_when_the_file_is_in_the_solutions_folder_should_open_it_for_an_agent() {
    // Arrange
    let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
    let file = shell.files.cart_tests();
    let selected = shell.run_as_agent(&[], "test.select", &[("fullNames", ADDS.full_name)]);

    // Act
    let outcome = shell.run_as_agent(&[], "test.go-to-test", &[]);

    // Assert
    assert_eq!((selected, outcome), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(document_at(&shell, &file).is_some(), "the file did not open: {}", shell.state("shell.documents"));
}
