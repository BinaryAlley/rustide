//! Integration tests for the groups that are folded again with a solution (specs/shell/solution-folder-state.md, SOLSTATE-043).

use std::path::Path;

use rustide_test_explorer::TestItem;
use rustide_user_interface::{RememberedWindows, SolutionState};
use rustide_workspace::fixtures::SampleSolutionLoad;
use tempfile::TempDir;

use crate::test_explorer_shell::{COLLAPSE, EXPAND_ALL, TestExplorerShell, sample_tests};

/// Starts a Rustide that remembers what its windows show with the key in `key`.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
fn remembering_shell(key: &TempDir) -> TestExplorerShell {
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    shell.context.update(|app| {
        SolutionState::start(app, Some(key.path().to_path_buf()));
        RememberedWindows::start(app);
    });
    shell
}

/// Opens the sample solution in `folder`, whose tests are not found yet.
fn open(shell: &mut TestExplorerShell, folder: &Path) {
    let load = SampleSolutionLoad::in_folder(folder);
    let events = load.load();
    shell.context.update(|app| shell.solution.update(app, |service, context| service.open_load(events, context)));
    load.finish_everything();
    shell.context.run_until_parked();
}

/// Returns the sample tests of a project in `folder`.
fn tests_in(folder: &Path) -> Vec<TestItem> {
    let project_path = folder.join("Shop.Tests").join("Shop.Tests.csproj");
    sample_tests().into_iter().map(|test| TestItem { project_path: project_path.clone(), ..test }).collect()
}

/// Covers SOLSTATE-043: a group that was folded is folded again once its tests are found, after the solution was closed and after a restart.
#[test]
fn find_when_a_group_was_folded_should_fold_it_again() {
    // Arrange
    let create = || tempfile::tempdir().expect("a temporary folder can be created");
    let (solution, key) = (create(), create());
    let mut shell = remembering_shell(&key);
    open(&mut shell, solution.path());
    shell.find(tests_in(solution.path()));
    let at_first = shell.names();
    shell.run_on(COLLAPSE, "ScoreTests (3)");
    let before = shell.names();
    shell.close_solution();
    let mut restarted = remembering_shell(&key);

    for (case, opened) in [("the same Rustide", &mut shell), ("another one", &mut restarted)] {
        // Act
        open(opened, solution.path());
        opened.find(tests_in(solution.path()));

        // Assert
        assert!(before.len() < at_first.len(), "a group was folded");
        assert_eq!(opened.names(), before, "case: {case}");
    }
}

/// Covers SOLSTATE-043: a solution that is closed before its tests were found keeps what is remembered, and unfolding everything is remembered too.
#[test]
fn close_when_the_tests_were_not_found_should_keep_what_is_remembered() {
    // Arrange
    let create = || tempfile::tempdir().expect("a temporary folder can be created");
    let (solution, key) = (create(), create());
    let mut shell = remembering_shell(&key);
    open(&mut shell, solution.path());
    shell.find(tests_in(solution.path()));
    let at_first = shell.names();
    shell.run_on(COLLAPSE, "ScoreTests (3)");
    let before = shell.names();
    shell.close_solution();

    // Act
    open(&mut shell, solution.path());
    shell.close_solution();
    open(&mut shell, solution.path());
    shell.find(tests_in(solution.path()));
    let folded = shell.names();
    shell.run(EXPAND_ALL, &[]);
    shell.close_solution();
    open(&mut shell, solution.path());
    shell.find(tests_in(solution.path()));

    // Assert
    assert_eq!(folded, before);
    assert_eq!(shell.names(), at_first);
}
