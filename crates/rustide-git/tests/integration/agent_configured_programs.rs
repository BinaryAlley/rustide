//! Hostile-input tests for the file monitor that a repository's configuration has Git start for an agent's operation (specs/git/shared-behavior.md,
//! GITBASE-101; ADR 0006). The configuration is closed to agents, but the program that it names lies in the work tree here, where an agent may change it. The
//! program only writes a file into the temporary folder around the repository.

use rustide_commands::CommandOutcome;
use rustide_git::fixtures::TestRepository;
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
    branches_support::{finish_all, load_branches, shell_with_repository},
    git_shell::GitShell,
    untrusted_repository::{make_executable, marker_path, was_started},
};

/// The program in the work tree, as the configuration names it.
const PROGRAM: &str = "sh tools/program.sh";

/// Returns a repository with the branches `main`, which is checked out, and `feature`, whose configuration names
/// [`PROGRAM`] as the file monitor, and in which `a.txt` is changed when `has_change` says so. The program has not run.
#[expect(clippy::expect_used, reason = "the test repository must be possible to create with the installed Git, or the test that asks for it fails")]
fn repository_with_program(has_change: bool) -> TestRepository {
    let repository = TestRepository::new().expect("git works");
    let script = format!("#!/bin/sh\ntouch '{}'\n", marker_path(&repository));
    repository.write("tools/program.sh", &script).expect("the folder is writable");
    make_executable(&repository.path("tools/program.sh"));
    repository.write("a.txt", "a\n").expect("the folder is writable");
    repository.git(["add", "--all"]).expect("git works");
    repository.git(["commit", "--quiet", "--message", "first"]).expect("git works");
    repository.git(["checkout", "--quiet", "-b", "feature"]).expect("git works");
    repository.commit_file("b.txt", "b\n").expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    if has_change {
        repository.write("a.txt", "changed\n").expect("the folder is writable");
    }
    repository.git(["config", "core.fsmonitor", PROGRAM]).expect("git works");
    let _was_started_by_the_setup = was_started(&repository);
    repository
}

/// Returns whether the operation that the command which answered `outcome` started has ended, or none was started.
fn has_ended(shell: &GitShell, outcome: &CommandOutcome) -> bool {
    let CommandOutcome::Started { operation } = outcome else { return true };
    let result = shell.operation(*operation).and_then(|state| state.get("result").cloned()).unwrap_or(Value::Null);
    result == json!("succeeded") || result == json!("failed")
}

/// Runs `command` with `arguments` as an agent without permissions in a new repository, and returns whether the program had run by the end of the
/// operation.
fn starts_program(command: &'static str, arguments: &[(&str, &str)]) -> bool {
    let repository = repository_with_program(command == "git.stage-all");
    let mut shell = shell_with_repository(&repository);
    load_branches(&mut shell);
    finish_all(&mut shell);
    let _was_started_by_reading = was_started(&repository);
    let outcome = run_as_agent(&shell, None, &[], command, arguments);
    shell.wait_until("the operation has ended", |waiting| has_ended(waiting, &outcome));
    was_started(&repository)
}

/// Covers GITBASE-101 for the hook that `core.fsmonitor` names, which lies in no folder for hooks: an agent's operation does not run it without Run Programs,
/// because the agent could have written what it does.
#[test]
fn commands_when_the_configuration_names_a_file_monitor_in_the_work_tree_should_not_run_it_for_an_agent() {
    // Arrange
    let cases: [(&str, &[(&str, &str)]); 2] = [("git.stage-all", &[]), ("git.checkout-branch", &[("branch", "feature")])];

    // Act
    let running: Vec<&str> = cases.into_iter().filter(|(command, arguments)| starts_program(command, arguments)).map(|(command, _)| command).collect();

    // Assert
    assert!(running.is_empty(), "the program of the work tree ran without Run Programs for {running:?}");
}
