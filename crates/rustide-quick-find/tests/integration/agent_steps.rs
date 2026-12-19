//! Integration tests for what Quick Find tells agents, and for an agent that opens the box (QUICKFIND-044; AGENTS.md rules 30 and 61 to 63).

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{ClosedFolder, ClosedFolders, CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::quick_find_shell::{BOXES, CLOSE, FIND_NEXT, FIND_PREVIOUS, QUICK_FIND, QuickFindShell};

/// The text of the document.
const SHOP: &str = "cart one\ncart two\n";

/// What is said when "bicycle" is nowhere.
const NOT_FOUND: &str = "\"bicycle\" was not found.";

/// Covers QUICKFIND-044: the box opens with the last text and not the word at the caret, and the keys of the user still go to the document.
#[test]
fn quick_find_when_an_agent_runs_it_should_open_the_box_without_filling_or_focus() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("two");
    shell.run(CLOSE, &[]);

    // Act
    let outcome = shell.run_as_an_agent(QUICK_FIND, &[]);

    // Assert
    let shown = shell.active_box();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((&shown["isOpen"], &shown["text"], &shown["matchCount"]), (&json!(true), &json!("two"), &json!(1)), "{shown}");
    shell.type_text("my ");
    assert_eq!((shell.active_box()["text"].clone(), shell.text()), (json!("two"), format!("my {SHOP}")));
}

/// Covers QUICKFIND-044: a box that the user has open stays as it is, with the focus where it was.
#[test]
fn quick_find_when_an_agent_runs_it_with_a_box_open_should_change_nothing() {
    for is_focus_in_the_box in [true, false] {
        // Arrange
        let mut shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.find("tw");
        if !is_focus_in_the_box {
            shell.focus_document();
        }
        let (before, selection) = (shell.active_box(), shell.selection());

        // Act
        shell.run_as_an_agent(QUICK_FIND, &[]);

        // Assert
        assert_eq!((shell.active_box(), shell.selection()), (before, selection), "{is_focus_in_the_box}");
        shell.type_text("x");
        assert_eq!(shell.text() == SHOP, is_focus_in_the_box, "the focus moved: {}", shell.text());
    }
}

/// Covers QUICKFIND-044 and AGENTS.md rule 63: over a document that is closed to agents, none of them opens a box.
#[test]
fn quick_find_when_the_document_is_closed_to_agents_should_refuse() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Secret.txt", SHOP).expect("the file opens");
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(shell.folder().to_path_buf(), "This did not run. The folder is closed.")));

    // Act
    let outcome = shell.run_as_an_agent(QUICK_FIND, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.active_box()["isOpen"], false);
}

/// Covers QUICKFIND-044: the agent gets a number, and the state says under that number that the match was found.
#[test]
fn find_next_when_an_agent_finds_a_match_should_say_so_in_the_last_step() {
    for command in [FIND_NEXT, FIND_PREVIOUS] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        let before = shell.active_box()["lastStep"].clone();

        // Act
        let outcomes = ["one", "two"].map(|text| {
            let outcome = shell.run_as_an_agent(command, &[("text", text)]);
            (outcome, shell.active_box()["lastStep"].clone())
        });

        // Assert
        assert_eq!(before, Value::Null, "{command}: there was no step yet");
        for (outcome, step) in &outcomes {
            let CommandOutcome::Started { operation } = outcome else { panic!("{command}: {outcome:?}") };
            assert_eq!(*step, json!({ "operation": operation, "status": "found", "message": null }), "{command}");
        }
        assert_ne!(outcomes[0].1["operation"], outcomes[1].1["operation"], "{command}: each step has a number of its own");
    }
}

/// Covers QUICKFIND-044 and AGENTS.md rule 30: an agent that finds nothing never reads that it worked. It may hear so at once, or from the state.
#[test]
fn find_next_when_an_agent_finds_nothing_should_say_so_and_never_complete() {
    for command in [FIND_NEXT, FIND_PREVIOUS] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.select(5..8);

        // Act
        let outcome = shell.run_as_an_agent(command, &[("text", "bicycle")]);

        // Assert
        if let CommandOutcome::Started { operation } = outcome {
            let expected = json!({ "operation": operation, "status": "not-found", "message": NOT_FOUND });
            assert_eq!(shell.active_box()["lastStep"], expected, "{command}");
        } else {
            assert_eq!(outcome, CommandOutcome::Failed { message: NOT_FOUND.to_owned() }, "{command}");
        }
        assert_eq!(shell.selection(), 5..8, "{command}");
    }
}

/// Covers QUICKFIND-044: whoever asks while the step still runs reads its number, and not how the step before it ended.
#[test]
fn find_next_when_the_step_of_an_agent_still_runs_should_not_show_the_end_of_the_step_before() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run_as_an_agent(FIND_NEXT, &[("text", "one")]);
    let arguments = CommandArguments::default().with("text", "two");

    // Act
    let (outcome, boxes) = shell.as_an_agent(|agent_app| {
        let outcome = CommandDispatcher::run(CommandId::new(FIND_NEXT), &arguments, agent_app);
        (outcome, StateRegistry::read(agent_app, BOXES).unwrap_or_default())
    });

    // Assert
    let CommandOutcome::Started { operation } = outcome else { panic!("{outcome:?}") };
    let step = &boxes[0]["lastStep"];
    assert_eq!((&step["operation"], &step["message"]), (&json!(operation), &Value::Null), "{boxes}");
    assert!(step["status"] == "running" || step["status"] == "found", "{boxes}");
    assert_eq!(shell.active_box()["lastStep"]["status"], "found", "in the end");
}

/// Covers QUICKFIND-013 and QUICKFIND-044: the status bar has the same sentence for the user.
#[test]
fn find_next_when_the_user_finds_nothing_should_have_the_sentence_in_the_status_bar() {
    for command in [FIND_NEXT, FIND_PREVIOUS] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.find("bicycle");
        shell.clear_status();

        // Act
        shell.run(command, &[]);

        // Assert
        assert_eq!(shell.status(), NOT_FOUND, "{command}");
    }
}
