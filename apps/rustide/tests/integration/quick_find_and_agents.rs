//! Integration tests for what an agent's command leaves for later in the box of Quick Find in the [`rustide::Workbench`] (MCPOPTIONS-055): the box answers
//! a change of its text with its command, which is for the user only (QUICKFIND-042).

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use rustide_automation::{AutomationRequest, answer_request};
use rustide_commands::CommandId;
use rustide_user_interface::CommandDispatcher;
use serde_json::Value;

use crate::edit_shell::EditShell;

/// The command behind the texts and the options of the box, which is for the user only (QUICKFIND-042).
const SET_CHOICE: CommandId = CommandId::new("quick-find.set-choice");

/// Returns the text in the box of the only open document, or null while it has none.
fn text_in_the_box(shell: &EditShell) -> Value {
    shell.state("quick-find.boxes").pointer("/0/text").cloned().unwrap_or_default()
}

/// Covers MCPOPTIONS-055 with QUICKFIND-042 and UNDOREDO-065: an agent's Undo may reach the text that the user typed into the search box, and the box
/// answers the change after the agent's command has ended. Its command is for the user only, so it must not run as the user's then.
#[test]
fn answer_request_when_an_agent_undoes_what_the_user_typed_into_the_search_box_should_not_run_the_command_of_the_box_as_the_user() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("Shop.txt", "cart one\nCart two\ncart three\n").expect("the file opens");
    let run_by_the_user: Rc<RefCell<Vec<CommandId>>> = Rc::default();
    let told = Rc::clone(&run_by_the_user);
    shell.context.update(|app| CommandDispatcher::listen_to_user_commands(app, Rc::new(move |id, _| told.borrow_mut().push(id))));
    shell.press("ctrl-f");
    shell.window.simulate_input("two");
    shell.settle();
    let run_while_typing = run_by_the_user.take();
    let text_before = text_in_the_box(&shell);
    let undo = AutomationRequest::RunCommand { command: "edit.undo".to_owned(), arguments: BTreeMap::new() };

    // Act
    let response = shell.context.update(|app| answer_request(undo, app));
    shell.settle();

    // Assert
    let text_after = text_in_the_box(&shell);
    assert!(run_while_typing.contains(&SET_CHOICE), "the box takes what the user types through its command: {run_while_typing:?}");
    assert!(
        !run_by_the_user.borrow().contains(&SET_CHOICE),
        "the command of the box ran as the user's behind an agent's Undo, which was answered with {response:?}; the box had {text_before} and has {text_after}"
    );
}
