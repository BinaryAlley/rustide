//! Integration tests for what an agent is told of annotated files that are closed to it, and of why there are no notes
//! (specs/git/connections-to-other-features.md, GITLINK-045; specs/git/shared-behavior.md, GITBASE-085).

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_git::fixtures::TestRepository;
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, run_as_agent},
    compared_commits_tab::state,
    git_shell::GitShell,
};

/// The command that shows who changed the lines of a file.
const ANNOTATE: &str = "git.toggle-annotate";

/// The state with the notes.
const ANNOTATIONS: &str = "git.annotations";

/// Returns a repository with a file in `Shop` and one in `Other`, and a shell with the solution in `Shop`, the only folder that agents may use.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn solution_beside_a_closed_folder() -> (TestRepository, GitShell) {
    let repository = TestRepository::new().expect("a repository can be made");
    repository.commit_file("Shop/open.txt", "one\ntwo\n").expect("the file can be committed");
    repository.commit_file("Other/known.txt", "known\n").expect("the file can be committed");
    repository.write("Other/new.txt", "new\n").expect("the file can be written");
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.open_solution(&repository.path("Shop"));
    shell.finish_reading();
    (repository, shell)
}

/// Covers GITLINK-045 and MCPOPTIONS-062: without a path the command takes the active document. When that is closed to the agent, it is refused before anything
/// is said about the file. It is told whether the last commit has it.
#[test]
fn toggle_annotate_when_the_active_document_is_closed_to_the_agent_should_only_refuse() {
    for name in ["Other/known.txt", "Other/new.txt"] {
        // Arrange
        let (repository, mut shell) = solution_beside_a_closed_folder();
        shell.open_document(&repository.path(name));

        // Act
        let outcome = run_as_agent(&shell, None, &[], ANNOTATE, &[]);

        // Assert
        let message = if let CommandOutcome::Failed { message } = outcome { message } else { String::new() };
        assert_eq!(message, OUTSIDE_REFUSAL, "file: {name}");
    }
}

/// Covers GITLINK-045 and GITBASE-085: why there are no notes can hold paths, so an agent is told none that is closed to it. It reads the words of Git.
#[test]
fn annotations_when_git_names_a_closed_path_should_not_tell_it_to_an_agent() {
    // Arrange
    let (repository, mut shell) = solution_beside_a_closed_folder();
    let list = repository.path("Other/private-list.txt").to_string_lossy().replace('\\', "/");
    repository.git(["config", "blame.ignoreRevsFile", &list]).expect("git works");
    shell.run(ANNOTATE, &[("path", &repository.path("Shop/open.txt").to_string_lossy())]);
    shell.wait_until("Git has ended", |waiting| state(waiting, ANNOTATIONS)["isReading"] == json!(false));
    let agent = CommandOrigin::Agent(None);

    // Act
    shell.context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| StateRegistry::prepare(agent_app, ANNOTATIONS))).detach();
    shell.context.run_until_parked();
    let told = shell.context.update(|app| CommandDispatcher::run_for(app, agent, |agent_app| StateRegistry::read(agent_app, ANNOTATIONS))).unwrap_or_default();

    // Assert
    let problem = told.get("problem").and_then(Value::as_str).unwrap_or_default();
    assert!(!problem.is_empty() && !problem.contains("private-list"), "{told}");
}
