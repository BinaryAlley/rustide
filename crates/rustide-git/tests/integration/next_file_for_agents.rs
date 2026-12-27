//! Behavior tests for going on to the next file of two compared commits on behalf of an agent (COMPARE-041, COMPARE-104, COMPARE-105).

use rustide_commands::{AgentConnectionId, CommandOutcome};
use rustide_user_interface::{AgentConnections, StatusMessage, active_document};
use serde_json::{Value, json};

use crate::{
    agent_folders::{how_it_ended, run_as_agent},
    compared_commits_tab::{compare_four_files, compare_with_a_lane, finished_comparison, lead_outside, state},
    git_shell::GitShell,
};

/// Goes to the next difference.
const NEXT: &str = "comparison.next-difference";

/// Goes to the previous difference.
const PREVIOUS: &str = "comparison.previous-difference";

/// Closes the active tab of `shell`.
fn close_active(shell: &GitShell) {
    let path = shell.context.read(|app| active_document(app).map(|entry| entry.path().to_path_buf())).unwrap_or_default();
    let closed = shell.context.update(|app| shell.documents.update(app, |well, context| well.close(&path, context)));
    shell.context.run_until_parked();
    assert!(closed.is_ok(), "{closed:?}");
}

/// Covers COMPARE-041 and COMPARE-104: an agent goes on in what another agent has opened. Where the files lead was looked up for that one only, so for this one
/// all files count as closed: after a text it is told that there are no more differences, and after a picture that the command is disabled.
#[test]
fn next_difference_when_another_agent_has_opened_the_tab_should_go_on_to_the_next_file() {
    let mut reached = Vec::new();
    for file in ["folder/b.png", "c.txt"] {
        // Arrange
        let (repository, shell) = compare_four_files();
        close_active(&shell);
        let connections = [1, 2].map(AgentConnectionId::new);
        shell.context.update(|app| connections.into_iter().for_each(|connection| AgentConnections::connect(app, connection)));
        let [before, after] = ["HEAD~1", "HEAD"].map(|name| repository.git(["rev-parse", name]).expect("the commit is there"));
        let [first, second] = connections.map(Some);
        run_as_agent(&shell, first, &[], "git.compare-commits", &[("commit", &before), ("other-commit", &after)]);
        finished_comparison(&shell);
        run_as_agent(&shell, first, &[], "git.choose-compared-file", &[("path", file)]);
        finished_comparison(&shell);

        // Act
        let outcomes = [(); 2].map(|()| run_as_agent(&shell, second, &[], NEXT, &[]));

        finished_comparison(&shell);
        let is_refused = outcomes.iter().any(|outcome| matches!(outcome, CommandOutcome::Failed { .. }));
        let said = shell.context.read(StatusMessage::text).to_string();
        reached.push((state(&shell, "comparison.files")["chosenFile"]["path"].clone(), is_refused, said));
    }

    // Assert
    let files: Vec<&Value> = reached.iter().map(|(path, _, _)| path).collect();
    assert_eq!(files, ["c.txt", "d.txt"], "{reached:?}");
}
/// Covers COMPARE-041 and COMPARE-104: an agent goes on from a file without a text as a person does, who has opened the comparison.
#[test]
fn next_difference_when_a_picture_is_chosen_should_run_for_an_agent() {
    // Arrange
    let (_repository, mut shell) = compare_four_files();
    shell.run("git.choose-compared-file", &[("path", "folder/b.png")]);
    finished_comparison(&shell);
    let is_enabled = shell.is_enabled(NEXT);

    // Act
    let outcomes = [(); 2].map(|()| run_as_agent(&shell, None, &[], NEXT, &[]));

    // Assert
    finished_comparison(&shell);
    assert!(is_enabled, "a person can go on");
    assert_eq!(
        outcomes.each_ref().map(|outcome| how_it_ended(&shell, outcome)),
        [[json!("finished"), Value::Null], [json!("finished"), Value::Null]],
        "{outcomes:?}"
    );
    assert_eq!(state(&shell, "comparison.files")["chosenFile"]["path"], "c.txt");
}

/// Covers COMPARE-041: a person goes on to the file above after an agent could not, because that file is behind a link that leads outside its folders. The
/// comparison keeps the note that the next file is being read, although none is, and refuses the person from then on.
#[test]
fn previous_difference_when_an_agent_found_no_other_file_should_still_go_on_for_a_person() {
    // Arrange
    let (repository, mut shell) = compare_with_a_lane();
    shell.run("git.choose-compared-file", &[("path", "folder/a.txt")]);
    finished_comparison(&shell);
    lead_outside(&repository, "folder/lane");
    for _ in 0..2 {
        run_as_agent(&shell, None, &[], PREVIOUS, &[]);
    }
    finished_comparison(&shell);
    let before = state(&shell, "comparison.files");

    // Act
    let outcomes = [(); 2].map(|()| shell.run(PREVIOUS, &[]));

    // Assert
    finished_comparison(&shell);
    assert_eq!(before["chosenFile"]["path"], "folder/a.txt", "the agent stays: {before}");
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(state(&shell, "comparison.files")["chosenFile"]["path"], "folder/lane/b.txt");
}
