//! Behavior tests for the dialog Preview Changes of the quick actions through the MCP server, and for its limits (specs/editor/quick-actions.md).

use rustide_automation::RunOutcome;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    previewed_changes_shell::REFUSAL,
    quick_action_shell::{ADDED, ActionShell, CART, SHELF, WAYS, Way, has_failed_with_a_reason, leaks_in, vault_change},
};

/// The command that opens the dialog.
const PREVIEW: &str = "edit.preview-quick-action-changes";

/// The state with the content of the dialog.
const STATE: &str = "editor.previewed-changes";

/// Runs the command `id` as the agent, and lets everything happen that comes of it.
fn run(shell: &ActionShell, id: &str, arguments: &[(&str, &str)]) -> Option<RunOutcome> {
    let outcome = shell.shell.run_as(&shell.agent, id, arguments);
    shell.shell.settle();
    outcome
}

/// Asks for the dialog for the first action of `Cart.cs` as the agent.
fn preview(shell: &ActionShell) -> Option<RunOutcome> {
    run(shell, PREVIEW, &[("path", &shell.cart().to_string_lossy()), ("list", &shell.list_of(&shell.cart())), ("action", "1")])
}

/// Covers QUICKACT-011 and QUICKACT-018: an agent opens the dialog, reads it, selects a place and applies the changes, in several files at once.
#[test]
fn preview_when_an_agent_works_with_the_dialog_should_do_what_a_person_can() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");

    // Act
    let started = preview(&shell);
    shell.answer(0, vec![shell.cart_change(0), shell.shelf_change()]);
    let shown = shell.read(STATE);
    let selected = run(&shell, "edit.select-previewed-change", &[("row", "4")]);
    let code = shell.read(STATE).pointer("/code/text").cloned();
    let applied = run(&shell, "edit.apply-previewed-changes", &[]);

    // Assert
    assert_eq!(shell.ending(started.as_ref()).get("status"), Some(&json!("finished")), "{started:?}");
    assert_eq!((shown.get("heading"), shown.get("rowCount")), (Some(&json!("Tidy up")), Some(&json!(5))), "{shown}");
    assert!(matches!(selected, Some(RunOutcome::Completed { .. })), "{selected:?}");
    assert_eq!(code, Some(json!(format!("{ADDED}{SHELF}"))));
    let standing = shell.standing().expect("the files can be read");
    let texts = ["Cart.cs", "Shelf5524.cs"].map(|name| standing.document(name).map(|(text, _)| text.to_owned()));
    assert_eq!(texts, [Some(format!("{ADDED}{CART}")), Some(format!("{ADDED}{SHELF}"))], "{applied:?}");
    assert_eq!(shell.read(STATE), Value::Null);
}

/// Covers QUICKACT-011, "An agent and a closed file", and QUICKACT-030: when a file of the change is closed to the agent that asked, however the file is named,
/// no dialog opens for anybody, nothing that the agent can read tells of the file, and there is nothing that it could apply or cancel.
/// It fails on purpose until an agent is refused the dialog as the decision of 2026-12-28 has it.
#[test]
fn preview_when_an_agent_asks_and_a_file_is_closed_to_it_should_open_no_dialog() {
    for way in WAYS {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let vault = shell.vault(way).expect("the file can be reached");
        let before = shell.standing().expect("the files can be read");

        // Act
        let started = preview(&shell);
        shell.answer(0, vec![shell.cart_change(0), vault_change(vault)]);
        let (of_a_person, read) = (shell.shell.state(STATE), shell.read(STATE));
        let applied = shell.ending(run(&shell, "edit.apply-previewed-changes", &[]).as_ref());

        // Assert
        let ending = shell.ending(started.as_ref());
        assert_eq!((of_a_person, read), (Value::Null, Value::Null), "{way:?}: {ending}");
        assert_eq!((ending.get("status"), ending.get("message")), (Some(&json!("failed")), Some(&json!(REFUSAL))), "{way:?}");
        assert!(has_failed_with_a_reason(&applied), "{way:?}: {applied}");
        let mut told = shell.everything_read();
        told.extend([("the ending".to_owned(), ending.to_string()), ("applying".to_owned(), applied.to_string())]);
        assert_eq!(leaks_in(&told), [], "{way:?}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
        assert!(matches!(run(&shell, "edit.cancel-previewed-changes", &[]), Some(RunOutcome::Failed { .. })), "{way:?}");
    }
}

/// Covers QUICKACT-011 and QUICKACT-030: in the dialog of a person with a file that is closed to an agent, the agent reads and changes nothing, also while
/// the code has the keyboard and commands go there.
#[test]
fn dialog_when_a_person_previews_a_closed_file_should_tell_an_agent_nothing() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let vault = shell.vault(way).expect("the file can be reached");
        let arguments = [("list", shell.list_of(&shell.cart())), ("action", "1".to_owned())];
        let arguments = arguments.each_ref().map(|(name, value)| (*name, value.as_str()));
        let opened = shell.shell.run(PREVIEW, &arguments);
        shell.answer(0, vec![shell.cart_change(0), vault_change(vault)]);
        shell.shell.run("edit.select-previewed-change", &[("row", "4")]);
        shell.press("tab");
        let of_person = shell.shell.state(STATE);

        // Act
        let commands: [(&str, &[(&str, &str)]); 6] = [
            ("edit.select-previewed-change", &[("row", "1")]),
            ("edit.toggle-previewed-change", &[("row", "1")]),
            ("edit.apply-previewed-changes", &[]),
            ("edit.copy", &[]),
            ("edit.select-all", &[]),
            ("editor.set-selection", &[("anchor", "0"), ("head", "3")]),
        ];
        let outcomes = commands.map(|(id, given)| (id.to_owned(), format!("{:?}", run(&shell, id, given))));

        // Assert
        assert_eq!(opened, CommandOutcome::Completed, "{way:?}");
        assert!(of_person.to_string().contains("Vault7391"), "{way:?}: the person sees it: {of_person}");
        assert_eq!(shell.read(STATE), json!({ "title": "Preview Changes", "isClosedToYou": true }), "{way:?}");
        assert_eq!(shell.shell.state(STATE), of_person, "{way:?}: nothing has changed: {outcomes:?}");
        let mut told = shell.everything_read();
        told.extend(outcomes);
        assert_eq!(leaks_in(&told), [], "{way:?}");
    }
}
