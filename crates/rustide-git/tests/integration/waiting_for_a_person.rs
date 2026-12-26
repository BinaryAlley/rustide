//! Integration tests for operations of Git while Rustide waits for a person before it reads the repository (specs/git/shared-behavior.md, GITBASE-103).

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_git::fixtures::TestRepository;
use rustide_text::TextEncoding;
use rustide_user_interface::{CommandDispatcher, OpenSolutionSaves, SolutionState};
use serde_json::json;

use crate::{
    agent_folders::run_as_agent,
    branches_support::{finish_all, message_text},
    git_shell::{GitShell, field},
};

/// Opens `repository`, with a private folder beside it, and lets everything end that this starts.
#[expect(clippy::expect_used, reason = "the shell with the installed Git must be possible to create, or the test that asks for it fails")]
fn open(repository: &TestRepository) -> GitShell {
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    shell.context.update(|app| SolutionState::start(app, Some(repository.root().join("Private"))));
    shell.open_solution(&repository.folder());
    finish_all(&mut shell);
    shell
}

/// Covers GITBASE-103, "When it ends": nothing is known yet in the later session, so an agent's operation is refused as before the first read. A person's reads
/// the repository first and says so, and then does its work.
#[test]
fn stage_all_when_nothing_was_read_yet_should_read_first_only_for_a_person() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "main\n").expect("git works");
    repository.git(["config", "filter.words.clean", "sh tools/program.sh"]).expect("git works");
    let first = open(&repository);
    let saves = first.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), OpenSolutionSaves::now));
    saves.write(&repository.path("b.txt"), "text\n", TextEncoding::Utf8).expect("the agent can write");
    drop((saves, first));
    let mut later = open(&repository);
    let status = |shell: &GitShell| (field(&shell.repository(), "/status"), field(&shell.repository(), "/waitsForPerson"));

    // Act
    let at_first = status(&later);
    let is_enabled = later.is_enabled("git.stage-all");
    let by_the_agent = run_as_agent(&later, None, &[], "git.stage-all", &[]);
    finish_all(&mut later);
    let after_the_agent = status(&later);
    let by_the_person = later.run("git.stage-all", &[]);
    finish_all(&mut later);
    let after_the_person = status(&later);
    let bar_text = message_text(&later);
    let again = later.run("git.stage-all", &[]);
    finish_all(&mut later);

    // Assert
    let waits = (Some(json!("not-read")), Some(json!(true)));
    assert_eq!((&at_first, &after_the_agent), (&waits, &waits));
    assert!(is_enabled, "what is not known keeps no person from it");
    assert!(!matches!(by_the_agent, CommandOutcome::Started { .. } | CommandOutcome::Completed), "{by_the_agent:?}");
    assert!(matches!(&by_the_person, CommandOutcome::Failed { message } if message.contains("again first")), "{by_the_person:?}");
    assert_eq!(after_the_person, (Some(json!("ready")), None), "the field is there only while Rustide waits");
    assert!(!bar_text.contains("Refresh to go on"), "{bar_text}");
    assert!(matches!(again, CommandOutcome::Started { .. }), "{again:?}");
    assert_eq!(repository.git(["diff", "--cached", "--name-only"]).expect("git works"), "b.txt");
}
