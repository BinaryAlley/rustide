//! Hostile-input tests for the files that an agent's Git operation has changed before the session in which a solution is opened (specs/options/mcp-page.md,
//! MCPOPTIONS-061 and MCPOPTIONS-067): nobody knows beforehand which files a checkout changes, so it counts as if all of them were written.

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_commands::CommandOutcome;
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{SolutionState, StatusMessage};
use serde_json::{Value, json};

use crate::{
    agent_folders::run_as_agent,
    branches_support::{finish_all, load_branches, repository_with_two_branches},
    git_shell::GitShell,
};

/// How the status bar begins while Rustide waits for a person (MCPOPTIONS-065).
const WAITING: &str = "Rustide has not read the projects again, because an AI agent changed files that they are built from.";

/// What an agent is told when its operation cannot be noted.
const NOT_NOTED: &str = "Rustide could not note that an AI agent changes files that the projects are built from.";

/// The command that changes files of the work tree.
const CHECKOUT: (&str, &[(&str, &str)]) = ("git.checkout-branch", &[("branch", "feature")]);

/// A command that changes none.
const STAGE_ALL: (&str, &[(&str, &str)]) = ("git.stage-all", &[]);

/// Returns a repository as [`repository_with_two_branches`] does, with a solution file that Git ignores, so that it is there on both branches, and with a new
/// file to stage unless `command` is [`CHECKOUT`], for which nothing may be in the way.
#[expect(clippy::expect_used, reason = "a repository that cannot be set up must fail the test that needs it")]
fn repository_with_solution(command: (&str, &[(&str, &str)])) -> TestRepository {
    let repository = repository_with_two_branches();
    fs::write(repository.path(".git/info/exclude"), "Shop.slnx\n").expect("the folder is writable");
    repository.write("Shop.slnx", "<Solution />").expect("the folder is writable");
    if command != CHECKOUT {
        repository.write("new.txt", "new\n").expect("the folder is writable");
    }
    repository
}

/// Returns the private folder of the Rustides that work with `repository`.
fn private_folder(repository: &TestRepository) -> PathBuf {
    repository.root().join("Computer").join("Rustide")
}

/// Opens the solution of `repository` in a Rustide of its own, runs `command` there as an agent without permissions, or as a person when `is_agent` says no,
/// and returns the result of the operation and its problem.
#[expect(clippy::expect_used, reason = "the shell with the installed Git must be possible to create, or the test that asks for it fails")]
fn run_in_a_session(repository: &TestRepository, is_agent: bool, (command, arguments): (&'static str, &[(&str, &str)])) -> (Value, String) {
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.context.update(|app| SolutionState::start(app, Some(private_folder(repository))));
    shell.open_solution(&repository.folder());
    shell.finish_reading();
    load_branches(&mut shell);
    let outcome = if is_agent { run_as_agent(&shell, None, &[], command, arguments) } else { shell.run(command, arguments) };
    let reason = if let CommandOutcome::Failed { message } = &outcome { message.clone() } else { format!("{outcome:?}") };
    let CommandOutcome::Started { operation } = outcome else { return (json!("not started"), reason) };
    let ended = |waiting: &GitShell| waiting.operation(operation).filter(|state| state.get("result") != Some(&json!("running")));
    shell.wait_until("the operation has ended", |waiting| {
        ended(waiting).is_some_and(|state| [json!("succeeded"), json!("failed")].iter().any(|result| state.get("result") == Some(result)))
    });
    finish_all(&mut shell);
    let state = ended(&shell).unwrap_or_default();
    (state.get("result").cloned().unwrap_or_default(), state.get("problem").map_or_default(Value::to_string))
}

/// Has Rustide itself open the solution at `path` in a session of its own, and returns whether it waits for a person instead.
#[expect(clippy::expect_used, reason = "a shell that cannot be created must fail the test that asks for it")]
fn waits_later(repository: &TestRepository, path: &Path) -> bool {
    let mut shell = GitShell::new().expect("the service can be created");
    shell.context.update(|app| SolutionState::start(app, Some(private_folder(repository))));
    shell.solution.update(&mut shell.context, |service, context| service.open(path.to_path_buf(), context));
    let is_loaded = |waiting: &GitShell| waiting.context.read(|app| waiting.solution.read(app).session().is_some());
    let is_waiting = |waiting: &GitShell| waiting.context.read(|app| StatusMessage::text(app).starts_with(WAITING));
    shell.wait_until("the solution is open or Rustide waits", |waiting| is_loaded(waiting) || is_waiting(waiting));
    !is_loaded(&shell)
}

/// Covers MCPOPTIONS-067 for "something that changes files nobody knows beforehand": after an agent's checkout the solution waits for a person in the next
/// session too, and not after one of a person or after an operation that changes no file.
#[test]
fn open_when_an_agent_checked_out_a_branch_in_an_earlier_session_should_wait_for_a_person() {
    for (is_agent, command, expected) in [(false, CHECKOUT, false), (true, STAGE_ALL, false), (true, CHECKOUT, true)] {
        // Arrange
        let repository = repository_with_solution(command);
        let (result, problem) = run_in_a_session(&repository, is_agent, command);

        // Act
        let is_waiting = waits_later(&repository, &repository.path("Shop.slnx"));

        // Assert
        assert_eq!(result, json!("succeeded"), "case: {}, an agent: {is_agent}: {problem}", command.0);
        assert_eq!(is_waiting, expected, "case: {}, an agent: {is_agent}", command.0);
    }
}

/// Covers MCPOPTIONS-067, "Notes that cannot be written": an agent's checkout fails before Git begins and says why. A person's checkout works, and so does an
/// agent's operation that changes no file.
#[test]
fn checkout_branch_when_it_cannot_be_noted_should_fail_only_for_an_agent() {
    for (is_agent, command, is_refused) in [(false, CHECKOUT, false), (true, STAGE_ALL, false), (true, CHECKOUT, true)] {
        // Arrange
        let repository = repository_with_solution(command);
        fs::write(repository.root().join("Computer"), "a file where the folder should be").expect("the file can be written");

        // Act
        let (result, problem) = run_in_a_session(&repository, is_agent, command);

        // Assert
        let case = format!("case: {}, an agent: {is_agent}: {problem}", command.0);
        let branch = repository.git(["rev-parse", "--abbrev-ref", "HEAD"]).expect("git works");
        assert_eq!(result == json!("succeeded"), !is_refused, "{case}");
        assert_eq!(problem.contains(NOT_NOTED), is_refused, "{case}");
        assert_eq!(branch, if command == CHECKOUT && !is_refused { "feature" } else { "main" }, "{case}");
    }
}
