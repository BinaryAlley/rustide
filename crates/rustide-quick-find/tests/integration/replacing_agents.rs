//! Integration tests for agents that replace in an open document (QUICKFIND-025, QUICKFIND-041, QUICKFIND-044; AGENTS.md rules 30 and 61 to 63).

use rustide_commands::{AgentAccess, CommandId, CommandOutcome};
use rustide_user_interface::{ClosedFolder, ClosedFolders, CommandDispatcher};
use serde_json::{Value, json};

use crate::{
    quick_find_shell::QuickFindShell,
    replace_shell::{QUICK_REPLACE, REPLACE_ALL, REPLACE_NEXT, UNDO, is_unsaved, ready_to_replace, undo_steps},
};

/// What an agent gives, the text afterwards, and how many matches were replaced.
type AgentReplacement = (&'static [(&'static str, &'static str)], &'static str, u64);

/// The text of the document.
const SHOP: &str = "cart Total\ncart total\n";

/// Covers QUICKFIND-025: the agent's own texts and options replace, the user's box and the earlier texts stay, and the state says how many it were.
#[test]
fn replace_all_when_an_agent_runs_it_should_replace_and_leave_the_box_of_the_user_alone() {
    let cases: [AgentReplacement; 4] = [
        (&[("text", "total"), ("newText", "sum")], "cart sum\ncart sum\n", 2),
        (&[("text", "total"), ("newText", "sum"), ("preserveCase", "true")], "cart Sum\ncart sum\n", 2),
        (&[("text", "(t)otal"), ("newText", "$1"), ("useRegularExpressions", "true"), ("matchCase", "true")], "cart Total\ncart t\n", 1),
        (&[("text", "cart "), ("newText", "")], "Total\ntotal\n", 2),
    ];
    for (arguments, expected, count) in cases {
        // Arrange
        let shell = ready_to_replace(SHOP, ("nowhere", "bag")).expect("the box opens");
        let (before, earlier_texts) = (shell.box_of_the_user(), shell.earlier_texts());

        // Act
        let outcome = shell.run_as_an_agent(REPLACE_ALL, arguments);

        // Assert
        let CommandOutcome::Started { operation } = outcome else { panic!("{arguments:?}: {outcome:?}") };
        assert_eq!((shell.text().as_str(), is_unsaved(&shell)), (expected, true), "{arguments:?}");
        let step = shell.active_box()["lastStep"].clone();
        assert_eq!((&step["operation"], &step["status"], &step["replacements"]), (&json!(operation), &json!("found"), &json!(count)), "{arguments:?}: {step}");
        assert_eq!((shell.box_of_the_user(), shell.earlier_texts()), (before, earlier_texts), "{arguments:?}");
        assert_eq!(undo_steps(&shell), ["Replace All"], "{arguments:?}");
    }
}

/// Covers QUICKFIND-024 and QUICKFIND-025: Replace Next of an agent selects first and then replaces, and each step says what it did. No box is needed.
#[test]
fn replace_next_when_an_agent_repeats_it_should_say_what_each_step_did() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "one cart\n").expect("the file opens");
    let arguments = [("text", "cart"), ("newText", "bag")];

    // Act
    let steps = [0, 1, 2].map(|_| {
        shell.run_as_an_agent(REPLACE_NEXT, &arguments);
        let step = shell.active_box()["lastStep"].clone();
        (shell.text(), step["status"].clone(), step["replacements"].clone())
    });

    // Assert
    let expected = [("one cart\n", "found", 0), ("one bag\n", "found", 1), ("one bag\n", "not-found", 0)];
    assert_eq!(steps, expected.map(|(text, status, count)| (text.to_owned(), json!(status), json!(count))));
    assert_eq!(shell.active_box()["isOpen"], false);
    assert_eq!(shell.run_as_an_agent(UNDO, &[]), CommandOutcome::Completed);
    assert_eq!(shell.text(), "one cart\n", "an agent takes it back like a person");
}

/// Covers QUICKFIND-025 and FINDFILES-059: an agent that forgets the new text is refused, since it most likely did not mean to delete anything.
#[test]
fn replace_when_an_agent_gives_no_new_text_should_refuse_and_change_nothing() {
    let long = "x".repeat(10_001);
    let cases: [&[(&str, &str)]; 5] = [
        &[("text", "total")],
        &[("text", ""), ("newText", "sum")],
        &[("text", "(total"), ("newText", "sum"), ("useRegularExpressions", "true")],
        &[("text", "total"), ("newText", "sum"), ("preserveCase", "perhaps")],
        &[("text", "total"), ("newText", &long)],
    ];
    for command in [REPLACE_NEXT, REPLACE_ALL] {
        for (number, arguments) in cases.iter().enumerate() {
            // Arrange
            let shell = QuickFindShell::new().expect("the shell can be set up");
            shell.open("Shop.txt", SHOP).expect("the file opens");
            shell.select(5..10);

            // Act
            let outcome = shell.run_as_an_agent(command, arguments);

            // Assert
            let refusal = if let CommandOutcome::Failed { message } = &outcome { message.as_str() } else { "" };
            assert!(!refusal.is_empty(), "{command}, case {number}: {outcome:?}");
            assert_eq!((shell.text().as_str(), shell.active_box()["lastStep"].clone()), (SHOP, Value::Null), "{command}, case {number}");
        }
    }
}

/// Covers AGENTS.md rule 63 and MCPOPTIONS-054: nothing is replaced in a document that is closed to agents, and the user still replaces there.
#[test]
fn replace_when_the_document_is_closed_to_agents_should_refuse_an_agent_only() {
    // Arrange
    let shell = ready_to_replace(SHOP, ("total", "sum")).expect("the box opens");
    shell.context.update(|app| ClosedFolders::close(app, ClosedFolder::new(shell.folder().to_path_buf(), "This did not run. The folder is closed.")));
    shell.select(5..10);

    for command in [REPLACE_NEXT, REPLACE_ALL, QUICK_REPLACE] {
        // Act
        let arguments: &[(&str, &str)] = if command == QUICK_REPLACE { &[] } else { &[("text", "total"), ("newText", "sum")] };
        let outcome = shell.run_as_an_agent(command, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert_eq!(shell.text(), SHOP, "{command}");
    }
    shell.run(REPLACE_ALL, &[]);
    assert_eq!(shell.text(), "cart sum\ncart sum\n");
}

/// Covers QUICKFIND-044 and QUICKFIND-025: the box opens with the row for the new text and the last texts, and without the focus. An open one stays as it is.
#[test]
fn quick_replace_when_an_agent_runs_it_should_open_the_box_without_the_focus() {
    for is_open in [false, true] {
        // Arrange
        let mut shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        if is_open {
            shell.find("cart");
            shell.focus_document();
        }
        let before = shell.active_box();

        // Act
        shell.run_as_an_agent(QUICK_REPLACE, &[]);

        // Assert
        let shown = shell.active_box();
        assert_eq!((&shown["isOpen"], &shown["isReplaceShown"]), (&json!(true), &json!(!is_open)), "{shown}");
        assert!(!is_open || shown == before, "{before}, {shown}");
        shell.type_text("my ");
        assert_eq!(shell.text(), format!("my {SHOP}"), "the focus stays in the document");
    }
}

/// Covers QUICKFIND-041 and FINDFILES-063: replacing in an open document is harmless, since Undo takes it back. An agent is told what it can give.
#[test]
fn commands_when_listed_should_let_agents_replace_and_name_what_they_take() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");

    for id in [REPLACE_NEXT, REPLACE_ALL] {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).expect("the command is registered");

        // Assert
        let names: Vec<&str> = command.parameters.iter().map(|parameter| parameter.name).collect();
        for name in ["text", "newText", "matchCase", "matchWholeWord", "useRegularExpressions", "preserveCase"] {
            assert!(names.contains(&name), "{id} takes {names:?}");
        }
        assert_eq!(command.agent_access, AgentAccess::Harmless, "{id}");
    }
}
