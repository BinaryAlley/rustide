//! Integration tests for agents that search in an open document (QUICKFIND-041, QUICKFIND-042; AGENTS.md rules 61 to 63): they can do it, and what the user
//! has in the box stays the user's.

use std::fs;

use rustide_commands::{AgentAccess, CommandId, CommandOutcome};
use rustide_user_interface::{ClosedFolder, ClosedFolders, CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::quick_find_shell::{
    BOXES, FIND_ALL, FIND_NEXT, FIND_NEXT_SELECTED, FIND_PREVIOUS, FIND_PREVIOUS_SELECTED, QUICK_FIND, QuickFindShell, SET_CHOICE, places_of,
};

/// A text with a word that the user looks for and another one.
const SHOP: &str = "cart total\ncart Total\ncart total\n";

/// Returns the box of the user without the places that it offers, because Selection is one of them as soon as a step has selected something (QUICKFIND-030).
fn choices_of_the_user(shell: &QuickFindShell) -> Value {
    let mut shown = shell.box_of_the_user();
    if let Some(fields) = shown.as_object_mut() {
        fields.remove("places");
    }
    shown
}

/// Covers QUICKFIND-041 and QUICKFIND-042: the agent's own text and options move the selection and nothing of the user's.
#[test]
fn find_next_when_an_agent_gives_a_text_should_select_it_and_leave_the_box_of_the_user_alone() {
    for command in [FIND_NEXT, FIND_PREVIOUS] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.find("cart");
        let (before, earlier_texts) = (choices_of_the_user(&shell), shell.earlier_texts());

        // Act
        let outcome = shell.run_as_an_agent(command, &[("text", "T.tal"), ("matchCase", "true"), ("useRegularExpressions", "true")]);

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Failed { .. } | CommandOutcome::Unknown), "{command}: {outcome:?}");
        assert_eq!(shell.selection(), places_of("Total", SHOP)[0], "{command}");
        assert_eq!((choices_of_the_user(&shell), shell.earlier_texts()), (before, earlier_texts), "{command}");
    }
}

/// Covers QUICKFIND-042: an agent needs no box of the user, and opens none.
#[test]
fn find_next_when_an_agent_runs_it_without_a_box_should_open_none() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    let before = shell.box_of_the_user();

    // Act
    shell.run_as_an_agent(FIND_NEXT, &[("text", "total"), ("matchCase", "false")]);

    // Assert
    assert_eq!(shell.selection(), places_of("total", SHOP)[0]);
    assert_eq!((&before["isOpen"], shell.box_of_the_user(), shell.earlier_texts()), (&json!(false), before.clone(), Vec::new()));
}

/// Covers QUICKFIND-042: the text in the box and its options are for the user only, and the state shows them to the agent.
#[test]
fn set_choice_when_an_agent_runs_it_should_refuse_and_change_nothing() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("cart");
    let before = shell.active_box();
    let registered = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(SET_CHOICE)));

    for (choice, value) in [("text", "total"), ("matchCase", "true")] {
        // Act
        let outcome = shell.run_as_an_agent(SET_CHOICE, &[("choice", choice), ("value", value)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{choice}: {outcome:?}");
        assert_eq!(shell.active_box(), before, "{choice}");
    }
    assert!(registered.is_some_and(|command| matches!(command.agent_access, AgentAccess::UserOnly { .. })), "it is not for the user only");
}

/// Covers AGENTS.md rule 62: an agent is told what it can give the commands that search.
#[test]
fn commands_when_listed_should_name_the_text_and_the_options_of_a_search() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");

    for id in [FIND_NEXT, FIND_PREVIOUS] {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        let names: Vec<&str> = command.map_or_else(Vec::new, |command| command.parameters.iter().map(|parameter| parameter.name).collect());
        for name in ["text", "matchCase", "matchWholeWord", "useRegularExpressions"] {
            assert!(names.contains(&name), "{id} takes {names:?}");
        }
    }
}

/// Covers AGENTS.md rule 63 and MCPOPTIONS-054: an agent neither reads anything about a document that is closed to it nor searches in it. The user's box over
/// it goes on working.
#[test]
fn find_next_when_the_document_is_closed_to_agents_should_refuse_an_agent_only() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let path = shell.open("Secret.txt", SHOP).expect("the file opens");
    shell.find("cart");
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(shell.folder().to_path_buf(), "This did not run. The folder is closed.")));
    let commands: [(&str, &[(&str, &str)]); 5] =
        [(FIND_NEXT, &[("text", "total")]), (FIND_PREVIOUS, &[("text", "total")]), (FIND_NEXT_SELECTED, &[]), (FIND_PREVIOUS_SELECTED, &[]), (FIND_ALL, &[])];

    for (command, arguments) in commands {
        // Act
        let outcome = shell.run_as_an_agent(command, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert_eq!(shell.selection(), 0..0, "{command}");
    }
    let for_an_agent = shell.as_an_agent(|agent_app| StateRegistry::read(agent_app, BOXES)).unwrap_or_default();
    assert!(for_an_agent.is_array(), "{for_an_agent}");
    for secret in ["Secret", "cart", "3"] {
        assert!(!for_an_agent.to_string().contains(secret), "{secret} is in {for_an_agent}");
    }
    assert_eq!(shell.box_of(&path)["matchCount"], json!(3), "the user sees the box");
    shell.run(FIND_NEXT, &[]);
    assert_eq!(shell.selection(), places_of("cart", SHOP)[0]);
}

/// Returns the names of the states in which an agent reads `word`.
fn states_with(shell: &QuickFindShell, word: &str) -> Vec<&'static str> {
    let names: Vec<&'static str> = shell.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
    let told = |name: &str| shell.as_an_agent(|agent_app| StateRegistry::read(agent_app, name)).unwrap_or_default().to_string();
    names.into_iter().filter(|name| told(name).contains(word)).collect()
}

/// Covers QUICKFIND-044 with MCPOPTIONS-054: what a person looks for because it was selected, or the word at the caret, in a closed document is kept from
/// agents in every state, also over the next document, where the box begins with it. Taken from an ordinary document it is told.
#[test]
fn quick_find_when_the_text_is_from_a_closed_document_should_keep_it_from_agents_everywhere() {
    for (command, is_closed) in [(QUICK_FIND, true), (FIND_NEXT_SELECTED, true), (QUICK_FIND, false), (FIND_NEXT_SELECTED, false)] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        fs::create_dir_all(shell.folder().join("closed")).expect("the folder can be made");
        shell.open("Shop.txt", "cart total\n").expect("the file opens");
        shell.open("closed/Secret.txt", "garden4417 and garden4417\n").expect("the file opens");
        if is_closed {
            let folder = ClosedFolder::new(shell.folder().join("closed"), "This did not run. The folder is closed.");
            shell.context.update(|app| ClosedFolders::close(app, folder));
        }
        shell.select(0..10);

        // Act
        shell.run(command, &[]);
        let over_its_document = states_with(&shell, "garden4417");
        shell.run("window.next-document", &[]);
        shell.run(QUICK_FIND, &[]);
        shell.run(FIND_NEXT, &[]);

        // Assert
        assert_eq!(over_its_document.is_empty(), is_closed, "{command}: {over_its_document:?}");
        assert!(shell.active_box()["text"].is_string(), "{command}: {}", shell.active_box());
        let over_the_other = states_with(&shell, "garden4417");
        assert!(!is_closed || over_the_other.is_empty(), "{command}: {over_the_other:?}");
    }
}

/// Covers AGENTS.md rule 63: while an agent works in another document, the box of the user over a closed one still follows its text.
#[test]
fn box_when_an_agent_works_elsewhere_should_go_on_for_the_user() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let closed = shell.open("Secret.txt", SHOP).expect("the file opens");
    shell.find("cart");
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(shell.folder().to_path_buf(), "This did not run. The folder is closed.")));

    // Act
    shell.start("editor.insert-text", &[("path", &closed), ("text", "cart ")]);
    shell.run_as_an_agent("window.next-document", &[]);

    // Assert
    assert_eq!(shell.box_of(&closed)["matchCount"], json!(4));
}

/// Covers QUICKFIND-052 and QUICKFIND-057: the button in the box and its tooltip follow the user's Find Previous, and not that of an agent.
#[test]
fn find_previous_when_an_agent_uses_it_should_leave_the_button_of_the_user() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart one\ncart two\n").expect("the file opens");
    shell.find("cart");
    let tooltip = || shell.active_box()["tooltips"]["findNext"].clone();

    // Act
    shell.run_as_an_agent(FIND_PREVIOUS, &[]);
    let after_the_agent = tooltip();
    shell.run(FIND_PREVIOUS, &[]);

    // Assert
    assert_eq!((after_the_agent, tooltip()), (json!("Find Next (F3)"), json!("Find Previous (Shift+F3)")));
    shell.run(FIND_NEXT, &[]);
    assert_eq!(tooltip(), json!("Find Next (F3)"));
}
