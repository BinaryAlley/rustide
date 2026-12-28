//! Hostile-input tests for whose quick action it is when the language service answers late (specs/editor/quick-actions.md: QUICKACT-018, QUICKACT-026,
//! QUICKACT-028 and QUICKACT-030; specs/options/mcp-page.md: MCPOPTIONS-012, MCPOPTIONS-055 and MCPOPTIONS-059): an agent's keeps the limits of the agent
//! whatever happens in between, and a person's has none.

use std::{fs, mem, path::Path};

use rustide_automation::RunOutcome;
use rustide_commands::CommandOutcome;
use rustide_language::QuickActionChanges;
use rustide_testkit::link_folder;
use serde_json::{Value, json};

use crate::{
    mcp_shell::{ENABLED, McpShell, text},
    quick_action_shell::{ADDED, ActionShell, CART, OPERATIONS, VAULT, Way, has_failed_with_a_reason, leaks_in, operation_in, vault_change},
    workbench::open_solution_in,
};

/// The name of the files that no agent may use.
const VAULT_NAME: &str = "Vault7391.cs";

/// What a person does while an agent waits for the answer.
type Meanwhile = fn(&ActionShell, &Path) -> Result<(), String>;

/// Runs the command `id` with the arguments `pairs` as a person.
///
/// # Errors
///
/// Returns why it did not run.
fn run_as_a_person(shell: &ActionShell, id: &'static str, pairs: &[(&str, &str)]) -> Result<(), String> {
    if let CommandOutcome::Failed { message } = shell.shell.run(id, pairs) { Err(message) } else { Ok(()) }
}

/// Returns how what `outcome` started has ended, as a person reads it, which also works when no agent is answered any more.
fn ending_for_a_person(shell: &ActionShell, outcome: Option<&RunOutcome>) -> Value {
    match outcome {
        Some(RunOutcome::Started { operation }) => operation_in(&shell.shell.state(OPERATIONS), *operation),
        _ => shell.ending(outcome),
    }
}

/// Switches MCP off in the settings file, as a person can without leaving the editor, and returns whether it is off then.
fn switch_mcp_off(shell: &ActionShell) -> bool {
    shell.shell.home.edit(&json!({ ENABLED: false })).is_ok() && shell.shell.wait_until(|own| own.icon().is_null())
}

/// Covers QUICKACT-030 and MCPOPTIONS-055: what a person does before the answer comes does not make the agent's action one of the person. The file that the
/// agent may not use is not changed, and neither is any other.
#[test]
fn answer_when_a_person_acts_meanwhile_should_keep_the_limits_of_the_agent() {
    let cases: [(&str, Meanwhile); 6] = [
        ("nothing", |_, _| Ok(())),
        ("shows the Error List", |shell, _| run_as_a_person(shell, "view.error-list", &[])),
        ("opens the menu of the actions", |shell, _| run_as_a_person(shell, "edit.quick-actions", &[])),
        ("types", |shell, _| run_as_a_person(shell, "editor.insert-text", &[("text", " ")])),
        ("opens another file", |shell, _| shell.open_as_a_person(&shell.shelf())),
        ("opens the very file", |shell, path| shell.open_as_a_person(path)),
    ];
    for (case, act) in cases {
        for way in [Way::Outside, Way::InGitsFolder] {
            // Arrange
            let shell = ActionShell::new().expect("the app starts");
            let path = shell.vault(way).expect("the file can be named");
            let outcome = shell.apply_first();
            act(&shell, &path).unwrap_or_else(|reason| panic!("{case}: {reason}"));
            let before = shell.standing().expect("the files can be read");

            // Act
            shell.answer(0, vec![shell.cart_change(0), vault_change(path)]);

            // Assert
            let ending = shell.ending(outcome.as_ref());
            assert_eq!(shell.standing().expect("the files can be read"), before, "{case}, {way:?}");
            assert!(has_failed_with_a_reason(&ending), "{case}, {way:?}: {ending}");
            assert_eq!(leaks_in(&[("ending".to_owned(), ending.to_string())]), Vec::<(&str, &str)>::new(), "{case}, {way:?}");
        }
    }
}

/// Covers QUICKACT-028 and QUICKACT-030: when the list has expired, the same action is taken from a new list, and it is still the agent's.
#[test]
fn answer_when_the_list_has_expired_should_keep_the_limits_of_the_agent() {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let closed = vault_change(shell.vault(way).expect("the file can be named"));
        let before = shell.standing().expect("the files can be read");
        let outcome = shell.apply_first();
        shell.service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Expired));
        shell.shell.settle();
        let calls = shell.calls();

        // Act
        shell.answer(1, vec![shell.cart_change(1), shell.shelf_change(), closed]);

        // Assert
        let (ending, told) = (shell.ending(outcome.as_ref()), shell.everything_read());
        assert_eq!(calls, 2, "{way:?}: the action is asked for again");
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
        assert_eq!(leaks_in(&told), Vec::<(&str, &str)>::new(), "{way:?}");
    }
}

/// Covers QUICKACT-030: links are resolved when the change is about to be made. One that led to a file inside when the agent asked, and leads out when the
/// answer comes, opens nothing.
#[test]
fn answer_when_a_link_leads_elsewhere_meanwhile_should_change_nothing() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let target = shell.vault(way).expect("the file can be named").with_file_name("");
        let (kept, link) = (shell.solution_folder().join("Kept"), shell.solution_folder().join("passage"));
        fs::create_dir_all(&kept).expect("the folder can be made");
        fs::write(kept.join(VAULT_NAME), VAULT).expect("the file can be written");
        link_folder(&kept, &link).expect("the folder can be linked");
        let before = shell.standing().expect("the files can be read");
        let outcome = shell.apply_first();
        fs::remove_dir(&link).or_else(|_| fs::remove_file(&link)).expect("the link can be removed");
        link_folder(&target, &link).expect("the link can lead elsewhere");

        // Act
        shell.answer(0, vec![shell.cart_change(0), vault_change(link.join(VAULT_NAME))]);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
        assert_eq!(leaks_in(&[("ending".to_owned(), ending.to_string())]), Vec::<(&str, &str)>::new(), "{way:?}");
    }
}

/// Covers MCPOPTIONS-059: the folder of the solution that is open when the answer comes counts, so a file of the solution from before is not changed any more.
#[test]
fn answer_when_a_person_opened_another_solution_should_not_change_files_of_the_old_one() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let next = tempfile::tempdir().expect("a folder can be made");
    let welcome = next.path().join("Welcome.txt");
    fs::write(&welcome, "welcome\n").expect("the file can be written");
    let outcome = shell.apply_first();
    open_solution_in(&shell.shell.context, &shell.shell.workbench, next.path()).expect("the other solution opens");
    let is_allowed =
        |own: &McpShell| matches!(own.run_as(&shell.agent, "file.open-file", &[("path", &welcome.to_string_lossy())]), Some(RunOutcome::Completed { .. }));
    let has_changed = shell.shell.wait_until(is_allowed);
    shell.shell.settle();
    let before = shell.standing().expect("the files can be read");

    // Act
    shell.answer(0, vec![shell.shelf_change()]);

    // Assert
    let ending = shell.ending(outcome.as_ref());
    assert!(has_changed, "the agent may use the folder of the other solution");
    assert!(has_failed_with_a_reason(&ending), "{ending}");
    assert_eq!(shell.standing().expect("the files can be read"), before);
}

/// Covers QUICKACT-030 and MCPOPTIONS-055: when MCP is switched off before the answer comes, the action does not lose the limits of its agent.
#[test]
fn answer_when_mcp_was_switched_off_meanwhile_should_not_change_a_file_closed_to_the_agent() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let closed = vault_change(shell.vault(way).expect("the file can be named"));
        let outcome = shell.apply_first();
        let is_off = switch_mcp_off(&shell);
        let before = shell.standing().expect("the files can be read");

        // Act
        shell.answer(0, vec![shell.cart_change(0), closed]);

        // Assert
        let ending = ending_for_a_person(&shell, outcome.as_ref());
        assert!(is_off && shell.everything_read().is_empty(), "{way:?}: no agent is answered any more");
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(leaks_in(&[("ending".to_owned(), ending.to_string())]), Vec::<(&str, &str)>::new(), "{way:?}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
    }
}

/// Covers QUICKACT-030: an action that has changed nothing yet is given up when MCP is switched off or the connection of its agent ends, here in files that the
/// agent may use. The answer that comes afterwards changes nothing, and there is nothing to undo.
#[test]
fn answer_when_mcp_or_the_connection_ended_meanwhile_should_give_the_action_up() {
    for is_switched_off in [true, false] {
        // Arrange
        let mut shell = ActionShell::new().expect("the app starts");
        let outcome = shell.apply_first();
        let has_ended = if is_switched_off {
            switch_mcp_off(&shell)
        } else {
            let other = shell.shell.attach().expect("another agent is attached");
            drop(mem::replace(&mut shell.agent, other));
            shell.shell.wait_until(|own| own.connection_count() == Some(1))
        };
        let before = shell.standing().expect("the files can be read");
        let steps = shell.shell.state("shell.undo-steps");

        // Act
        shell.answer(0, vec![shell.cart_change(0), shell.shelf_change()]);

        // Assert
        let ending = ending_for_a_person(&shell, outcome.as_ref());
        let after = shell.standing().expect("the files can be read");
        let steps_after = shell.shell.state("shell.undo-steps");
        shell.shell.run("edit.undo-last-global-action", &[]);
        shell.shell.run("edit.undo", &[]);
        assert!(matches!(outcome, Some(RunOutcome::Started { .. })), "switched off: {is_switched_off}: {outcome:?}");
        assert!(has_ended, "switched off: {is_switched_off}: the connection has ended");
        assert_ne!(text(&ending, "status"), "finished", "switched off: {is_switched_off}: {ending}");
        assert_eq!(after, before, "switched off: {is_switched_off}");
        assert_eq!(steps_after, steps, "switched off: {is_switched_off}: there is nothing to undo");
        assert_eq!(shell.standing().expect("the files can be read"), before, "switched off: {is_switched_off}: nothing is undone");
    }
}
/// Covers QUICKACT-018: when the document is closed before the answer comes, the agent reads that its action has failed, and no other file is changed for it.
#[test]
fn answer_when_the_document_was_closed_meanwhile_should_change_nothing() {
    for way in [None, Some(Way::Outside)] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let other = way.map_or_else(|| shell.shelf_change(), |closed| vault_change(shell.vault(closed).expect("the file can be named")));
        let outcome = shell.apply_first();
        shell.shell.run("window.close-document", &[("path", &shell.cart().to_string_lossy())]);
        let before = shell.standing().expect("the files can be read");

        // Act
        shell.answer(0, vec![shell.cart_change(0), other]);

        // Assert
        let (ending, told) = (shell.ending(outcome.as_ref()), shell.everything_read());
        assert_eq!(before.document("Cart.cs"), None, "{way:?}: the document is closed");
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
        assert_eq!(leaks_in(&told), Vec::<(&str, &str)>::new(), "{way:?}");
    }
}

/// Covers QUICKACT-026 and QUICKACT-030: a person who applies an action while the agent waits is not limited by the rules for the agent, whose action ends
/// without a change.
#[test]
fn answer_when_a_person_applies_an_action_after_the_agent_should_not_limit_the_person() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        let outcome = shell.apply_first();
        let started = shell.apply_first_as_a_person();
        let calls = shell.calls();

        // Act
        shell.answer(0, vec![shell.cart_change(0), shell.shelf_change()]);
        shell.answer(1, vec![shell.cart_change(1), vault_change(path)]);

        // Assert
        let (ending, after) = (shell.ending(outcome.as_ref()), shell.standing().expect("the files can be read"));
        assert_eq!(calls, 2, "{way:?}: both were asked for: {started:?}");
        assert_eq!(after.document(VAULT_NAME), Some((format!("{ADDED}{VAULT}").as_str(), true)), "{way:?}: the change of the person is made");
        assert_eq!(after.document("Cart.cs"), Some((format!("{ADDED}{CART}").as_str(), true)), "{way:?}: once");
        assert_eq!(after.document("Shelf5524.cs"), None, "{way:?}: the change of the agent is not made");
        assert_eq!(text(&ending, "status"), "failed", "{way:?}: {ending}");
    }
}

/// Covers QUICKACT-026 and QUICKACT-030: an agent that applies an action while a person waits does not come by the rights of the person.
#[test]
fn answer_when_an_agent_applies_an_action_after_a_person_should_limit_the_agent() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        let before = shell.standing().expect("the files can be read");
        let started = shell.apply_first_as_a_person();
        let outcome = shell.apply_first();
        let calls = shell.calls();

        // Act
        shell.answer(1, vec![shell.cart_change(1), vault_change(path)]);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert!(!matches!(started, CommandOutcome::Failed { .. }), "{way:?}: {started:?}");
        assert_eq!(calls, 2, "{way:?}: both were asked for: {outcome:?}");
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
    }
}
