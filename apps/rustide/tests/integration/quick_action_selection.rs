//! Tests for selecting a row of the open menu of the quick actions as an agent (specs/editor/quick-actions.md: QUICKACT-018 and QUICKACT-030). The agent is
//! attached to the desktop app and may use the solution's folder only. The language service is played by the test.

use rustide_automation::RunOutcome;
use serde_json::{Value, json};

use crate::quick_action_shell::{ActionShell, Way, leaks_in, vault_change};

/// Selects the action `action` in the open menu of `Cart.cs` as the agent, which needs no permission, and lets its row rest.
fn select(shell: &ActionShell, action: &str) -> Option<RunOutcome> {
    let (path, list) = (shell.cart().to_string_lossy().into_owned(), shell.list_of(&shell.cart()));
    let arguments = [("path", path.as_str()), ("list", list.as_str()), ("action", action)];
    let outcome = shell.shell.run_as(&shell.agent, "edit.select-quick-action", &arguments);
    shell.shell.settle();
    outcome
}

/// Covers QUICKACT-018: an agent goes to a row of a submenu and reads its preview, whoever opened the menu.
#[test]
fn select_quick_action_when_an_agent_runs_it_should_show_it_the_preview_of_the_row() {
    for is_by_the_agent in [true, false] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.rest_on_the_first_row(is_by_the_agent).expect("the changes are asked for");

        // Act
        let outcome = select(&shell, "3");

        // Assert
        assert!(matches!(outcome, Some(RunOutcome::Completed { .. })) && shell.calls() == 2, "by the agent: {is_by_the_agent}: {outcome:?}");
        shell.answer(1, vec![shell.cart_change(1)]);
        let read = shell.preview_for(Some(&shell.agent));
        assert_eq!(read.get("action"), Some(&json!(3)), "by the agent: {is_by_the_agent}: {read}");
        assert_eq!(read.pointer("/files/0/lines/0/text"), Some(&json!("// New.")), "by the agent: {is_by_the_agent}: {read}");
    }
}

/// Covers QUICKACT-030: that the agent has selected the row itself does not let it read the preview of a file that is closed to it.
#[test]
fn select_quick_action_when_the_action_changes_a_closed_file_should_show_the_agent_no_preview() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.rest_on_the_first_row(false).expect("the changes are asked for");
        let change = vault_change(shell.vault(way).expect("the file can be named"));

        // Act
        let outcome = select(&shell, "3");

        // Assert
        assert!(matches!(outcome, Some(RunOutcome::Completed { .. })) && shell.calls() == 2, "{way:?}: {outcome:?}");
        shell.answer(1, vec![shell.cart_change(1), change]);
        assert!(!shell.preview_for(None).is_null(), "{way:?}: the person sees it");
        assert_eq!(shell.preview_for(Some(&shell.agent)), Value::Null, "{way:?}");
        assert_eq!(leaks_in(&shell.everything_read()), Vec::<(&str, &str)>::new(), "{way:?}");
    }
}

/// Covers QUICKACT-018: when no menu is open, the agent is told so.
#[test]
fn select_quick_action_when_no_menu_is_open_should_tell_the_agent_so() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");

    // Act
    let outcome = select(&shell, "1");

    // Assert
    assert!(matches!(&outcome, Some(RunOutcome::Failed { message }) if message.contains("not open")), "{outcome:?}");
    assert_eq!(shell.calls(), 0);
}
