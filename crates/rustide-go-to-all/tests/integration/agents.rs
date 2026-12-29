//! Integration tests for agents that use the box beside a person (GOTOALL-020, GOTOALL-021). What they read is tested through MCP.

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::go_shell::{GO_TO_ALL, GO_TO_TEXT, GoShell, shop};

/// Covers GOTOALL-020: while a person has the box open, an agent changes nothing in it.
#[test]
fn run_when_a_person_has_the_box_open_should_refuse_every_change_of_an_agent() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_TEXT, &[("text", "cart")]);
    let before = shell.go_to_all();

    for (command, arguments) in [
        (GO_TO_ALL, &[("text", "price")][..]),
        ("go-to-all.set-text", &[("text", "price")]),
        ("go-to-all.set-filter", &[("filter", "none")]),
        ("go-to-all.set-scope", &[("scope", "current-project")]),
        ("go-to-all.toggle-option", &[("option", "matchCase")]),
        ("go-to-all.toggle-preview", &[]),
        ("go-to-all.select-row", &[("row", "1")]),
        ("go-to-all.select-next", &[]),
        ("go-to-all.go", &[]),
        ("go-to-all.close", &[]),
    ] {
        // Act
        let outcome = shell.run_as_agent(command, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert_eq!(shell.go_to_all(), before, "{command}");
    }
    assert_eq!(before["isOpenByPerson"], true);
}

/// Covers GOTOALL-020: what an agent left is replaced when a person opens the box, and its choices are not the person's.
#[test]
fn run_when_an_agent_used_the_box_should_open_a_new_one_for_a_person() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    let opened = shell.run_as_agent(GO_TO_TEXT, &[("text", "cart")]);
    let is_a_persons = shell.go_to_all()["isOpenByPerson"].clone();
    shell.run_as_agent("go-to-all.toggle-option", &[("option", "matchCase")]);
    shell.run_as_agent("go-to-all.toggle-preview", &[]);

    // Act
    shell.run(GO_TO_TEXT, &[("text", "price")]);

    // Assert
    let state = shell.go_to_all();
    assert_eq!((opened, is_a_persons), (CommandOutcome::Completed, json!(false)));
    assert_eq!((&state["isOpenByPerson"], &state["options"]["matchCase"], &state["showsPreview"]), (&json!(true), &json!(false), &json!(true)));
    assert_eq!((shell.setting("go-to-all.match-case"), shell.setting("go-to-all.show-preview")), (Value::Null, Value::Null));
}

/// Covers GOTOALL-021: an agent's own search looks only in the files that are open to it.
#[test]
fn run_when_an_agent_searches_should_leave_out_files_outside_its_folders() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    let mut names = Vec::new();

    // Act
    for text in ["shared", "x:shared"] {
        shell.run_as_agent(GO_TO_ALL, &[("text", text)]);
        names.push(shell.rows());
        shell.run_as_agent("go-to-all.close", &[]);
    }

    // Assert
    assert!(names.iter().all(Vec::is_empty), "{names:?}");
    shell.run(GO_TO_ALL, &[("text", "shared")]);
    assert_eq!(shell.rows().len(), 2, "a person finds the file and its line");
}

/// Covers GOTOALL-004 and GOTOALL-021: an agent is not given the word at a person's caret.
#[test]
fn run_when_an_agent_names_no_text_should_not_take_the_word_at_the_caret() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    let cart = files.path("Shop/App/Cart.cs");
    shell.open(&cart);
    shell.select(&cart, 7, 7);

    // Act
    shell.run_as_agent(GO_TO_ALL, &[]);

    // Assert
    assert_eq!(shell.go_to_all()["text"], "");
}
