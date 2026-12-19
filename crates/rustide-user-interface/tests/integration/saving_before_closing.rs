//! Integration tests for what the save prompt does when documents are saved or changed while it is open or while its files are written (QUESTION-022 and
//! QUESTION-023).

use std::path::PathBuf;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, EXIT_RUSTIDE};
use serde_json::Value;

use crate::file_command_shell::FileCommandShell;

/// The command that closes a document.
const CLOSE: &str = "window.close-document";

/// File > Exit.
const EXIT: &str = "file.exit";

/// The state that shows the open question.
const QUESTION: &str = "shell.question";

/// Returns the shell with the documents `names`, the first of them active.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with(names: [&str; 2]) -> Result<(FileCommandShell, [PathBuf; 2]), String> {
    let shell = FileCommandShell::new()?;
    let paths = names.map(|name| shell.open(name));
    shell.open(names[0]);
    Ok((shell, paths))
}

/// Gives `answer` to the open question.
fn answer_with(shell: &FileCommandShell, answer: &str) -> CommandOutcome {
    let number = shell.state(QUESTION).get("id").map_or_default(Value::to_string);
    shell.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns the number of the open question, or `None` when none is open.
fn question_number(shell: &FileCommandShell) -> Option<u64> {
    shell.state(QUESTION).get("id")?.as_u64()
}

/// Returns the texts of the items of the open question.
fn items(shell: &FileCommandShell) -> Vec<String> {
    let state = shell.state(QUESTION);
    state.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(|item| Some(item.get("text")?.as_str()?.to_owned())).collect()
}

/// Covers QUESTION-022: when the documents were saved while the question was open, every answer but the way out goes on without another question.
#[test]
fn answer_question_when_the_documents_were_saved_meanwhile_should_go_on_without_a_question() {
    for (command, answer) in [(CLOSE, "save"), (CLOSE, "dont-save"), (CLOSE, "cancel"), (EXIT, "save"), (EXIT, "dont-save"), (EXIT, "cancel")] {
        // Arrange
        let (shell, [first, second]) = shell_with(["a.txt", "b.txt"]).expect("the shell can be set up");
        shell.change(&first);
        shell.run(command, &[]);
        let was_asked = question_number(&shell).is_some();
        shell.run("file.save", &[]);
        let saved = shell.changes_and_saves(&first);

        // Act
        let outcome = answer_with(&shell, answer);

        // Assert
        assert!(was_asked, "{command}, {answer}");
        assert_eq!(saved, Some((false, 1)), "{command}, {answer}: it was saved while the question was open");
        assert_eq!(outcome, CommandOutcome::Completed, "{command}, {answer}");
        assert_eq!(question_number(&shell), None, "{command}, {answer}: nothing is left to ask");
        if command == CLOSE {
            let expected = if answer == "cancel" { vec![first, second] } else { vec![second] };
            assert_eq!(shell.tabs().0, expected, "{answer}");
        }
    }
}

/// Covers QUESTION-023: nothing is closed and Rustide does not exit while something is unsaved, and the question comes again with what is unsaved now.
#[test]
fn answer_question_when_a_document_is_changed_while_files_are_written_should_ask_again() {
    // Arrange
    let cases = [
        ("the document that is closed", CLOSE, &["a.txt"][..], "a.txt"),
        ("the document that was saved before exiting", EXIT, &["a.txt"], "a.txt"),
        ("another document before exiting", EXIT, &["a.txt"], "b.txt"),
        ("one that was saved before another one was written", EXIT, &["a.txt", "b.txt"], "a.txt"),
    ];

    for (case, command, changed_before, changed_while_saving) in cases {
        let (shell, [first, second]) = shell_with(["a.txt", "b.txt"]).expect("the shell can be set up");
        let path_of = |name: &str| if name == "a.txt" { first.clone() } else { second.clone() };
        for name in changed_before {
            shell.change(&path_of(name));
        }
        shell.run(command, &[]);
        let (number, kind) = (question_number(&shell), shell.state(QUESTION)["kind"].clone());
        let gates: Vec<_> = changed_before.iter().map(|name| shell.hold_saving(&path_of(name))).collect();
        answer_with(&shell, "save");
        let open_while_saving = shell.tabs().0;
        let mut gates = gates.into_iter();
        let last = gates.next_back();
        drop(gates);
        shell.context.run_until_parked();

        // Act
        shell.change(&path_of(changed_while_saving));
        drop(last);
        shell.context.run_until_parked();

        // Assert
        assert_eq!(open_while_saving, [first.clone(), second.clone()], "case: {case}");
        assert_eq!(shell.tabs().0, [first.clone(), second.clone()], "case: {case}: nothing is closed");
        assert_eq!(items(&shell), [format!("{changed_while_saving}*")], "case: {case}: what is unsaved now");
        assert!(question_number(&shell) > number && number.is_some(), "case: {case}: it is a new question");
        assert_eq!(shell.state(QUESTION)["kind"], kind, "case: {case}");
        assert_eq!(shell.changes_and_saves(&path_of(changed_while_saving)).map(|(is_changed, _)| is_changed), Some(true), "case: {case}");

        answer_with(&shell, "save");
        assert_eq!(question_number(&shell), None, "case: {case}: once everything is saved, it goes on");
        if command == CLOSE {
            assert_eq!(shell.tabs().0, [second], "case: {case}");
        }
    }
}

/// Covers QUESTION-023: only the document that is closed counts. Another one with changes stays open and asks nothing, whenever it was changed.
#[test]
fn close_document_when_another_document_has_unsaved_changes_should_close_only_the_saved_one_and_ask_nothing() {
    for is_changed_while_saving in [false, true] {
        // Arrange
        let (shell, [first, second]) = shell_with(["a.txt", "b.txt"]).expect("the shell can be set up");
        shell.change(&first);
        if !is_changed_while_saving {
            shell.change(&second);
        }
        shell.run(CLOSE, &[]);
        let gate = shell.hold_saving(&first);

        // Act
        answer_with(&shell, "save");
        if is_changed_while_saving {
            shell.change(&second);
        }
        drop(gate);
        shell.context.run_until_parked();

        // Assert
        assert_eq!(shell.changes_and_saves(&first), Some((false, 1)), "changed while saving: {is_changed_while_saving}");
        assert_eq!(shell.changes_and_saves(&second), Some((true, 0)), "changed while saving: {is_changed_while_saving}");
        assert_eq!(shell.tabs().0, [second], "changed while saving: {is_changed_while_saving}");
        assert_eq!(question_number(&shell), None, "changed while saving: {is_changed_while_saving}");
    }
}

/// Covers QUESTION-023: after a save that failed Rustide does not exit, and the question does not come back by itself.
#[test]
fn answer_question_when_a_save_before_exiting_fails_should_keep_the_documents_and_say_why() {
    // Arrange
    let (shell, [first, second]) = shell_with(["a.txt", "b.txt"]).expect("the shell can be set up");
    shell.change(&first);
    shell.fail_saving(&first, "the disk is full");
    shell.run(EXIT, &[]);
    let was_asked = question_number(&shell).is_some();

    // Act
    answer_with(&shell, "save");

    // Assert
    assert!(was_asked);
    assert_eq!(question_number(&shell), None, "the question does not come back by itself");
    assert_eq!(shell.changes_and_saves(&first), Some((true, 1)), "the save was tried, and the changes are still there");
    assert_eq!(shell.tabs().0, [first, second], "nothing is closed");
    assert!(shell.status().contains("the disk is full"), "the status bar says why: {}", shell.status());
}

/// Covers QUESTION-022, QUESTION-023 and QUESTION-065: a question that is shown again still says that an agent started it, whoever answered the first.
#[test]
fn answer_question_when_the_question_of_an_agent_is_shown_again_should_still_name_the_agent() {
    for is_changed_while_saving in [false, true] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        shell.open_solution_in(folder.path()).expect("the solution can be written");
        let [first, second] = ["a.txt", "b.txt"].map(|name| shell.open(&folder.path().join(name).to_string_lossy()));
        shell.change(&first);
        let exit = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(EXIT), &CommandArguments::default(), app);
        shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [EXIT_RUSTIDE.name].into(), exit));
        let number = question_number(&shell);
        let gate = shell.hold_saving(&first);

        // Act
        if !is_changed_while_saving {
            shell.change(&second);
        }
        answer_with(&shell, "save");
        if is_changed_while_saving {
            shell.change(&second);
        }
        drop(gate);
        shell.context.run_until_parked();

        // Assert
        assert!(question_number(&shell) > number && number.is_some(), "changed while saving: {is_changed_while_saving}");
        assert_eq!(shell.state(QUESTION)["causedBy"], "agent", "changed while saving: {is_changed_while_saving}");
    }
}
