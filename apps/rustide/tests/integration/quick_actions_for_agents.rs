//! Hostile-input tests for the quick actions of AI agents, whose answers name files that the agent may not use or which are asked for wrongly
//! (specs/editor/quick-actions.md: QUICKACT-012, QUICKACT-018, QUICKACT-028 and QUICKACT-030; AGENTS.md rule 63). The agent is attached to the desktop app and
//! may use the solution's folder only. The language service is played by the test.

use std::{fs, io, path::PathBuf};

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use rustide_commands::CommandOutcome;
use rustide_language::{ChangedFile, ChangedText};
use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    quick_action_shell::{
        ADDED, APPLY, ActionShell, CART, OPERATIONS, SHELF, VAULT, WAYS, Way, change_at_start, document_in, has_failed_with_a_reason, leaks_in, vault_change,
    },
};

/// The name of the files that no agent may use.
const VAULT_NAME: &str = "Vault7391.cs";

/// Covers QUICKACT-018: the command is listed for agents as implemented and as needing no permission, with the document, the list and the action.
#[test]
fn ask_when_an_agent_lists_the_commands_should_describe_the_one_that_applies_an_action() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");

    // Act
    let listed = shell.shell.ask(&shell.agent, AutomationRequest::ListCommands).expect("the agent is answered");

    // Assert
    let AutomationResponse::Commands { commands } = listed else { panic!("the commands are listed: {listed:?}") };
    let command = commands.iter().find(|command| command.id == APPLY).expect("the command is registered");
    let names: Vec<&str> = command.parameters.iter().map(|parameter| parameter.name.as_str()).collect();
    assert!(command.is_implemented, "{command:?}");
    assert!(["path", "list", "action"].iter().all(|name| names.contains(name)), "{names:?}");
}

/// Covers QUICKACT-012, QUICKACT-018 and QUICKACT-028: what an agent applies in the files that it may use is changed at once in all of them, unsaved, and one
/// Undo of several files takes it back, whoever runs it.
#[test]
fn apply_when_an_agent_may_use_every_file_should_change_them_unsaved_in_one_step() {
    for is_undone_by_the_agent in [true, false] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let before = shell.standing().expect("the files can be read");
        let outcome = shell.apply_first();

        // Act
        shell.answer(0, vec![shell.cart_change(0), shell.shelf_change()]);
        let (ending, after) = (shell.ending(outcome.as_ref()), shell.standing().expect("the files can be read"));
        if is_undone_by_the_agent {
            shell.shell.run_as(&shell.agent, "edit.undo-last-global-action", &[]);
        } else {
            shell.shell.run("edit.undo-last-global-action", &[]);
        }
        shell.shell.settle();

        // Assert
        let case = if is_undone_by_the_agent { "the agent undoes it" } else { "a person undoes it" };
        let undone = shell.standing().expect("the files can be read");
        assert_eq!(text(&ending, "status"), "finished", "{case}: {ending}");
        assert_eq!(after.document("Cart.cs"), Some((format!("{ADDED}{CART}").as_str(), true)), "{case}");
        assert_eq!(after.document("Shelf5524.cs"), Some((format!("{ADDED}{SHELF}").as_str(), true)), "{case}");
        assert_eq!(after.on_disk, before.on_disk, "{case}: nothing is saved");
        assert_eq!((undone.document("Cart.cs"), undone.document("Shelf5524.cs")), (Some((CART, false)), Some((SHELF, false))), "{case}");
    }
}

/// Covers QUICKACT-012 and QUICKACT-018: what an agent applied in the document alone is one step of that document, which Undo takes back.
#[test]
fn apply_when_an_agent_changes_the_document_alone_should_be_undone_by_one_undo() {
    for is_undone_by_the_agent in [true, false] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        shell.apply_first();

        // Act
        shell.answer(0, vec![shell.cart_change(0)]);
        let after = shell.standing().expect("the files can be read");
        if is_undone_by_the_agent {
            shell.shell.run_as(&shell.agent, "edit.undo", &[]);
        } else {
            shell.shell.run("edit.undo", &[]);
        }
        shell.shell.settle();

        // Assert
        let undone = shell.standing().expect("the files can be read");
        assert_eq!(after.document("Cart.cs"), Some((format!("{ADDED}{CART}").as_str(), true)), "by the agent: {is_undone_by_the_agent}");
        assert_eq!(undone.document("Cart.cs"), Some((CART, false)), "by the agent: {is_undone_by_the_agent}");
    }
}

/// Covers QUICKACT-030: a change of a file that the agent may not use, however the file is named and wherever it stands among the files, is refused as a whole.
/// No document is changed or opened, nothing is written, and nothing that the agent reads names the file or shows its text.
#[test]
fn apply_when_an_answer_names_a_file_closed_to_the_agent_should_change_nothing_and_not_name_it() {
    for way in WAYS {
        for is_alone in [false, true] {
            // Arrange
            let shell = ActionShell::new().expect("the app starts");
            let closed = vault_change(shell.vault(way).expect("the file can be named"));
            let before = shell.standing().expect("the files can be read");
            let outcome = shell.apply_first();

            // Act
            shell.answer(0, if is_alone { vec![closed] } else { vec![shell.cart_change(0), shell.shelf_change(), closed] });

            // Assert
            let (ending, told) = (shell.ending(outcome.as_ref()), shell.everything_read());
            assert_eq!(shell.calls(), 1, "{way:?}, alone: {is_alone}: the change was asked for");
            assert!(has_failed_with_a_reason(&ending), "{way:?}, alone: {is_alone}: {ending}");
            assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}, alone: {is_alone}");
            assert!(told.iter().any(|(_, value)| value.contains("class Cart { }")), "{way:?}: the agent reads the states");
            assert_eq!(leaks_in(&told), Vec::<(&str, &str)>::new(), "{way:?}, alone: {is_alone}: {ending}");
            assert_eq!(leaks_in(&[("answer".to_owned(), format!("{outcome:?}"))]), Vec::<(&str, &str)>::new(), "{way:?}, alone: {is_alone}");
        }
    }
}

/// Covers QUICKACT-030 and MCPOPTIONS-054: the folder of Rustide's settings stays closed also to an agent that was given the folder it lies in.
#[test]
fn apply_when_the_agent_was_given_the_settings_folder_should_still_not_change_it() {
    for way in [Way::InTheSettingsFolder, Way::InTheSettingsFolderThroughALink] {
        // Arrange
        let mut shell = ActionShell::new().expect("the app starts");
        let settings = shell.shell.home.settings_file().with_file_name("");
        shell.agent = shell.shell.attach_with(vec![settings]).expect("the agent is attached with the folder");
        let closed = vault_change(shell.vault(way).expect("the file can be named"));
        let before = shell.standing().expect("the files can be read");
        let outcome = shell.apply_first();

        // Act
        shell.answer(0, vec![shell.cart_change(0), closed]);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert!(text(&ending, "message").contains("settings"), "{way:?}: refused as closed, not as outside: {ending}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
        assert_eq!(leaks_in(&shell.everything_read()), Vec::<(&str, &str)>::new(), "{way:?}");
    }
}
/// Covers QUICKACT-030: the refusal is the same whether the file has the text that the answer is for, has another one or is not there, so that an agent learns
/// nothing about it: the place is checked before the file is looked at.
#[test]
fn apply_when_an_answer_names_a_file_closed_to_the_agent_should_not_tell_whether_it_is_there() {
    for way in [Way::Outside, Way::ThroughALink, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let refusal_of = |prepare: &dyn Fn(PathBuf) -> io::Result<ChangedFile>| {
            let shell = ActionShell::new().expect("the app starts");
            let change = prepare(shell.vault(way).expect("the file can be named")).expect("the file can be prepared");
            let outcome = shell.apply_first();
            shell.answer(0, vec![shell.cart_change(0), change]);
            shell.ending(outcome.as_ref())
        };

        // Act
        let fitting = refusal_of(&|path| Ok(vault_change(path)));
        let changed = refusal_of(&|path| fs::write(&path, "class Other { }\n").map(|()| vault_change(path)));
        let missing = refusal_of(&|path| fs::remove_file(&path).map(|()| vault_change(path)));

        // Assert
        let told = [&fitting, &changed, &missing].map(|ending| [text(ending, "status"), text(ending, "message")]);
        assert!(has_failed_with_a_reason(&fitting), "{way:?}: {fitting}");
        assert_eq!([told[1], told[2]], [told[0], told[0]], "{way:?}");
    }
}

/// Covers QUICKACT-030 and MCPOPTIONS-059: a file that the agent may not use stays as it is also while a person has it open, where the answer means the open
/// document.
#[test]
fn apply_when_a_person_has_the_closed_file_open_should_change_nothing() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        shell.open_as_a_person(&path).expect("a person opens the file");
        shell.open_as_a_person(&shell.cart()).expect("a person goes back to the first file");
        let version = shell.service.opened_documents().into_iter().find(|(opened, _)| *opened == path).map(|(_, snapshot)| snapshot.version());
        let before = shell.standing().expect("the files can be read");
        let outcome = shell.apply_first();

        // Act
        shell.answer(0, vec![shell.cart_change(0), change_at_start(path, ChangedText::Open(version.expect("the language service has the document")))]);

        // Assert
        let ending = shell.ending(outcome.as_ref());
        assert!(before.document(VAULT_NAME).is_some(), "{way:?}: the file is open");
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(leaks_in(&[("ending".to_owned(), ending.to_string())]), Vec::<(&str, &str)>::new(), "{way:?}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
    }
}

/// Covers QUICKACT-030, MCPOPTIONS-054 and MCPOPTIONS-059: actions of a document that the agent may not change are not applied, whoever opened it, and of one
/// in a closed folder the agent does not read the actions either.
#[test]
fn apply_when_the_document_itself_is_closed_to_the_agent_should_change_nothing() {
    for way in [Way::Outside, Way::InGitsFolder, Way::InRustidesFolder, Way::InTheSettingsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        shell.open_as_a_person(&path).expect("a person opens the file");
        let list = shell.list_of(&path);
        let before = shell.standing().expect("the files can be read");

        // Act
        let outcome = shell.apply(&path, &list, "1");
        let version = shell.service.quick_action_changes_calls().first().map(|(snapshot, ..)| snapshot.version());
        if let Some(asked) = version {
            shell.answer(0, vec![change_at_start(path.clone(), ChangedText::Open(asked))]);
        }

        // Assert
        let ending = shell.ending(outcome.as_ref());
        let read = document_in(&shell.read("shell.documents"), &path);
        assert!(!list.is_empty(), "{way:?}: a person has actions there");
        assert!(has_failed_with_a_reason(&ending), "{way:?}: {ending}");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{way:?}");
        assert_eq!(read.pointer("/state/quickActions").is_none(), way != Way::Outside, "{way:?}: {read}");
    }
}

/// Covers QUICKACT-018: a list from before, one of another document, a number that no action has, a row that only opens a submenu, what is no number and a file
/// that is not open are refused with a reason. The language service is not asked, no document is opened, and nothing is changed.
#[test]
fn apply_when_an_agent_names_what_is_not_offered_should_refuse_and_ask_nothing() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let old_list = shell.list_of(&shell.cart());
    shell.open_as_a_person(&shell.shelf()).expect("a person opens the other file");
    let list_of_shelf = shell.list_of(&shell.shelf());
    shell.open_as_a_person(&shell.cart()).expect("a person goes back to the first file");
    shell.shell.run("editor.insert-text", &[("text", " ")]);
    shell.wait_for_actions(&shell.cart()).expect("the actions of the new text are known");
    let (cart, list) = (shell.cart(), shell.list_of(&shell.cart()));
    let closed = |way: Way| shell.vault(way).expect("the file can be named");
    let before = shell.standing().expect("the files can be read");
    let cases = [
        ("a list from before the text changed", cart.clone(), old_list.as_str(), "1"),
        ("the list of another document", cart.clone(), &list_of_shelf, "1"),
        ("another document with this list", shell.shelf(), &list, "1"),
        ("a list that never was", cart.clone(), "7391", "1"),
        ("no list", cart.clone(), "", "1"),
        ("a list that is a word", cart.clone(), "first", "1"),
        ("a number that no action has", cart.clone(), &list, "9"),
        ("a number beyond 32 bits", cart.clone(), &list, "4294967297"),
        ("a negative number", cart.clone(), &list, "-1"),
        ("a row that opens a submenu", cart, &list, "2"),
        ("a file that is not there", shell.solution_folder().join("Nothing.cs"), &list, "1"),
        ("a file outside", closed(Way::Outside), &list, "1"),
        ("a file in Git's folder", closed(Way::InGitsFolder), &list, "1"),
        ("a file in the folder of the settings", closed(Way::InTheSettingsFolder), &list, "1"),
    ];
    for (case, path, asked_list, action) in cases {
        // Act
        let outcome = shell.apply(&path, asked_list, action);

        // Assert
        let is_refused = matches!(&outcome, Some(RunOutcome::Failed { message }) if !message.is_empty());
        assert!(is_refused, "{case}: {outcome:?}");
        assert_eq!(shell.calls(), 0, "{case}: the language service is not asked");
        assert_eq!(shell.standing().expect("the files can be read"), before, "{case}");
        assert!(!format!("{outcome:?}").contains("cellar7391"), "{case}: {outcome:?}");
    }
    assert!(![&old_list, &list_of_shelf].contains(&&list), "the three lists differ");
}

/// Covers QUICKACT-030 and MCPOPTIONS-054: a person's own action changes files that the agent may not use. The agent reads no text of one in a closed folder,
/// and cannot take the action back, because that would change the file.
#[test]
fn undo_when_a_person_changed_a_file_closed_to_the_agent_should_be_refused_to_the_agent() {
    for way in [Way::Outside, Way::InGitsFolder] {
        // Arrange
        let shell = ActionShell::new().expect("the app starts");
        let path = shell.vault(way).expect("the file can be named");
        let started = shell.apply_first_as_a_person();
        shell.answer(0, vec![shell.cart_change(0), vault_change(path)]);
        let applied = shell.standing().expect("the files can be read");

        // Act
        let outcome = shell.shell.run_as(&shell.agent, "edit.undo-last-global-action", &[]);
        shell.shell.settle();

        // Assert
        let told = shell.everything_read();
        let shows_the_text = told.iter().any(|(_, value)| value.contains("cellar7391"));
        assert!(!matches!(started, CommandOutcome::Failed { .. }), "{way:?}: {started:?}");
        assert_eq!(applied.document(VAULT_NAME), Some((format!("{ADDED}{VAULT}").as_str(), true)), "{way:?}: a person is not limited");
        assert!(matches!(&outcome, Some(RunOutcome::Failed { message }) if !message.is_empty()), "{way:?}: {outcome:?}");
        assert_eq!(shell.standing().expect("the files can be read"), applied, "{way:?}");
        assert_eq!(shows_the_text, way == Way::Outside, "{way:?}: only a document outside the closed folders can be read");
    }
}

/// Covers QUICKACT-018: another agent reads nothing of the operation, and the state of the document has the actions with their numbers for the one that
/// applies.
#[test]
fn read_when_an_agent_was_refused_should_tell_only_this_agent() {
    // Arrange
    let shell = ActionShell::new().expect("the app starts");
    let other = shell.shell.attach().expect("another agent is attached");
    let closed = vault_change(shell.vault(Way::Outside).expect("the file can be named"));
    let outcome = shell.apply_first();
    shell.answer(0, vec![shell.cart_change(0), closed]);

    // Act
    let answer = shell.shell.ask(&other, AutomationRequest::ReadState { state: OPERATIONS.to_owned(), start: None, count: None });

    // Assert
    let Ok(AutomationResponse::State { value, .. }) = answer else { panic!("the other agent is answered: {answer:?}") };
    let first = document_in(&shell.read("shell.documents"), &shell.cart()).pointer("/state/quickActions/actions/0/action").cloned();
    assert!(has_failed_with_a_reason(&shell.ending(outcome.as_ref())), "the agent itself reads why");
    assert_eq!(value.get("operations"), Some(&Value::Array(Vec::new())), "{value}");
    assert_eq!(first, Some(json!(1)));
}
