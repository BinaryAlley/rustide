//! Hostile-input tests for the end of an agent's connection while the changes of its quick action are being made ready, after the language service has answered
//! (specs/editor/quick-actions.md: QUICKACT-030; specs/options/mcp-page.md: MCPOPTIONS-012).

use rustide_automation::RunOutcome;
use rustide_language::QuickActionChanges;
use rustide_user_interface::AgentConnections;
use serde_json::Value;

use crate::{
    mcp_shell::text,
    quick_action_shell::{ActionShell, OPERATIONS, operation_in},
};

/// More steps than any change needs until its files are open.
const MANY_STEPS: usize = 100_000;

/// Returns whether the file beside the active one has been opened for the change, and has not been changed yet.
fn is_shelf_open_and_unchanged(shell: &ActionShell) -> bool {
    let documents = shell.shell.state("shell.documents");
    let all = documents.get("documents").and_then(Value::as_array).into_iter().flatten();
    all.into_iter().any(|document| text(document, "path").ends_with("Shelf5524.cs") && document.get("isDirty") != Some(&Value::Bool(true)))
}

/// Covers QUICKACT-030: an action that has changed nothing yet is given up when the connection of its agent ends, also when the answer is already there and the
/// files are being opened for the change. Nothing is changed for an agent that is gone. Fails on purpose until it is repaired: only the moment
/// of the answer is looked at, and the change is made.
#[test]
fn answer_when_the_connection_ends_while_the_files_are_opened_should_give_the_action_up() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let before = shell.standing().expect("the files can be read");
    let outcome = shell.apply_first();
    shell.service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![shell.cart_change(0), shell.shelf_change()])));
    let executor = shell.shell.context.executor();
    let is_being_made_ready = (0..MANY_STEPS).any(|_| is_shelf_open_and_unchanged(&shell) || !executor.tick()) && is_shelf_open_and_unchanged(&shell);

    // Act
    shell.shell.context.update(AgentConnections::end_all);
    shell.shell.settle();

    // Assert
    let Some(RunOutcome::Started { operation }) = outcome else { panic!("the action has not started: {outcome:?}") };
    let ending = operation_in(&shell.shell.state(OPERATIONS), operation);
    let after = shell.standing().expect("the files can be read");
    assert!(is_being_made_ready, "the connection ends while the files are open and unchanged");
    assert_eq!(after, before, "the change was made after the agent had gone: {ending}");
    assert_ne!(text(&ending, "status"), "finished", "{ending}");
}
