//! Behavior tests for an agent's Git operation that waits, behind another operation or until it is known where its paths lead, and is checked again when its
//! turn comes (specs/git/shared-behavior.md, GITBASE-102; specs/options/mcp-page.md, MCPOPTIONS-041).

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{ChangeKind, ChangeSection, ChangedFile, OperationOutcome, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, fixtures::switch_mcp};
use serde_json::{Value, json};

use crate::{
    agent_folders::{described, path_in_repository, run_as_agent, window_above_the_solution},
    agent_folders_links::is_asking,
    changes_window::{ChangesWindow, modified, snapshot_of},
    git_shell::{GitShell, changed, work_path},
};

/// Returns the changed files of these tests, all in the solution's folder.
fn changed_files() -> Vec<ChangedFile> {
    vec![modified("Shop/first.txt"), changed("Shop/new.txt", ChangeSection::Changes, ChangeKind::Added), modified("Shop/second.txt")]
}

/// Returns the number of the operation that the command which answered `outcome` started.
const fn number_of(outcome: &CommandOutcome) -> Option<u64> {
    if let CommandOutcome::Started { operation } = outcome { Some(*operation) } else { None }
}

/// Returns `name`, a word or a text, of the operation that the command which answered `outcome` started, or an empty text.
fn field_of(shell: &GitShell, outcome: &CommandOutcome, name: &str) -> String {
    let operation = number_of(outcome).and_then(|number| shell.operation(number)).unwrap_or_default();
    operation.get(name).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Ends the operation that runs, answers the reads that follow, and returns what the next one that starts does.
///
/// # Errors
///
/// Returns why none could be ended.
fn end_and_take_next(shell: &GitShell) -> Result<Option<String>, String> {
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_path("..")),
        files: Override::Fixed(changed_files()),
        ..RepositorySnapshotOverrides::default()
    });
    let running = shell.next_operation().ok_or("no operation was started")?;
    if !running.end(OperationOutcome::Succeeded { commit: None }) {
        return Err("nobody wants the outcome".to_owned());
    }
    shell.answer_reads(&snapshot);
    Ok(shell.next_operation().map(|started| described(started.operation())))
}

/// Has a person stage the first file, then an agent the second and then a person all files, and returns the window and what the agent's command answered. The
/// first of the three runs, and the others wait behind it.
fn window_with_a_waiting_stage() -> (ChangesWindow, CommandOutcome) {
    let mut changes = window_above_the_solution(changed_files());
    changes.run("git.stage", &[("path", &path_in_repository("Shop/first.txt"))]);
    let outcome = run_as_agent(&changes.git.shell, None, &[], "git.stage", &[("path", &path_in_repository("Shop/second.txt"))]);
    changes.run("git.stage-all", &[]);
    (changes, outcome)
}

/// Runs the command `id` on the file `name` as an agent for whom `permission` is on in the moment of the command only, as when the user switches it off right
/// afterwards, and lets what it started go on.
fn run_with_permission_for_the_moment(shell: &GitShell, permission: &'static str, id: &'static str, name: &str) -> CommandOutcome {
    let arguments = CommandArguments::default().with("path", path_in_repository(name));
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    let outcome = shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [permission].into(), run));
    shell.context.run_until_parked();
    outcome
}

/// Covers GITBASE-102: an agent's Stage that waits behind a person's does not start when the user has switched MCP off meanwhile. It ends as failed, and the
/// person's Stage All behind it goes on.
#[test]
fn stage_when_mcp_is_switched_off_while_it_waits_should_fail_and_let_the_next_go_on() {
    // Arrange
    let (changes, outcome) = window_with_a_waiting_stage();
    let shell = &changes.git.shell;
    shell.context.update(|app| switch_mcp(app, false));

    // Act
    let next = end_and_take_next(shell);

    // Assert
    assert_eq!(next, Ok(Some("stage Shop/first.txt, Shop/new.txt, Shop/second.txt".to_owned())), "the agent's Stage is not the next");
    assert_eq!(field_of(shell, &outcome, "result"), "failed", "{outcome:?}");
    assert!(!field_of(shell, &outcome, "problem").is_empty(), "it says why it did not run");
}

/// Covers GITBASE-102 from its other side: an agent's Stage that waits behind a person's starts in its turn while MCP is on.
#[test]
fn stage_when_nothing_was_switched_off_while_it_waits_should_start_in_its_turn() {
    // Arrange
    let (changes, outcome) = window_with_a_waiting_stage();

    // Act
    let next = end_and_take_next(&changes.git.shell);

    // Assert
    assert_eq!(next, Ok(Some("stage Shop/second.txt".to_owned())), "{outcome:?}");
}

/// Covers GITBASE-102: a command that waits until it is known where its path leads needs its permission still when that is known. Without it nothing starts and
/// no question opens, and the operation ends as failed with the name of the permission.
#[test]
fn commands_when_their_permission_is_switched_off_during_the_look_up_should_fail_and_name_it() {
    let cases = [("git.delete-changed-file", DELETE_FILES.name, "Shop/new.txt"), ("git.undo-changes", DISCARD_UNSAVED_WORK.name, "Shop/first.txt")];
    for (command, permission, name) in cases {
        // Arrange
        let changes = window_above_the_solution(changed_files());
        let shell = &changes.git.shell;

        // Act
        let outcome = run_with_permission_for_the_moment(shell, permission, command, name);

        // Assert
        assert!(number_of(&outcome).is_some(), "case: {command}: it began to look: {outcome:?}");
        assert!(!is_asking(shell), "case: {command}: a question opened");
        assert_eq!(shell.next_operation().map(|started| described(started.operation())), None, "case: {command}");
        assert_eq!(field_of(shell, &outcome, "result"), json!("failed"), "case: {command}");
        let problem = field_of(shell, &outcome, "problem");
        assert!(problem.contains(&format!("needs the permission {permission}, which is off for AI agents")), "case: {command}: {problem}");
    }
}

/// Covers GITBASE-102: an agent's Stage does not start when MCP is off by the time it is known where its path leads.
#[test]
fn stage_when_mcp_is_off_once_its_path_is_looked_up_should_start_nothing() {
    // Arrange
    let changes = window_above_the_solution(changed_files());
    let shell = &changes.git.shell;
    shell.context.update(|app| switch_mcp(app, false));

    // Act
    let outcome = run_as_agent(shell, None, &[], "git.stage", &[("path", &path_in_repository("Shop/first.txt"))]);

    // Assert
    assert_eq!(shell.next_operation().map(|started| described(started.operation())), None, "{outcome:?}");
}
