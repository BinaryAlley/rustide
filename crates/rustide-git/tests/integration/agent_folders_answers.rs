//! Behavior tests for an agent's answers to the questions that a person caused, about files outside the folders the agent may use
//! (specs/git/shared-behavior.md, GITBASE-085, "Answers"; specs/shell/question-dialog.md, QUESTION-062; specs/options/mcp-page.md, MCPOPTIONS-055 and
//! MCPOPTIONS-059).

use gpui::Entity;
use rustide_commands::CommandOutcome;
use rustide_git::COMMIT;
use rustide_user_interface::{DISCARD_UNSAVED_WORK, StateRegistry};
use serde_json::{Value, json};

use crate::{
    agent_folders::{OUTSIDE_REFUSAL, described, path_in_repository, run_as_agent, window_above_the_solution},
    changes_window::{ChangesWindow, modified},
    git_shell::{FakeDocumentView, work_path},
};

/// A command on the whole repository that asks whether changed documents are saved, and the permissions that an agent needs for it.
type Case = (&'static str, &'static [&'static str]);

/// Commands on the whole repository that a person starts, each asking first whether the changed documents are saved (GITBASE-050).
const COMMANDS_THAT_SAVE_FIRST: [Case; 3] = [("git.stage-all", &[]), ("git.commit-all", &[COMMIT.name]), ("git.stash-all", &[])];

/// Opens the Git Changes window for the solution in the folder `Shop`, whose repository lies one folder above and has a changed file in the solution's folder
/// and one beside it. A commit message is written.
fn window_with_a_file_inside_and_one_outside() -> ChangesWindow {
    let mut changes = window_above_the_solution(vec![modified("Other/outside.txt"), modified("Shop/inside.txt")]);
    changes.run("git.set-commit-message", &[("text", "the message")]);
    changes
}

/// Opens a document for the file `name`, seen from the repository's top folder, with unsaved changes if `is_unsaved`.
fn open(changes: &mut ChangesWindow, name: &str, is_unsaved: bool) -> Entity<FakeDocumentView> {
    let shell = &mut changes.git.shell;
    let document = shell.open_document(&work_path(&format!("../{name}")));
    document.update(&mut shell.context, |view, context| view.set_dirty(is_unsaved, context));
    shell.context.run_until_parked();
    document
}

/// Returns for each of `documents` whether it has unsaved changes.
fn unsaved<const COUNT: usize>(changes: &ChangesWindow, documents: &[Entity<FakeDocumentView>; COUNT]) -> [bool; COUNT] {
    changes.git.shell.context.read(|app| documents.each_ref().map(|document| document.read(app).has_unsaved_changes()))
}

/// Returns the state of the open question; its number is null while none is open.
fn question(changes: &ChangesWindow) -> Value {
    changes.git.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Returns the number of the question `asked` as a command takes it.
fn number_of(asked: &Value) -> String {
    asked.get("id").map_or_default(Value::to_string)
}

/// Gives the question `asked` the answer `answer` as an agent for whom the permissions called `names_on` are on.
fn answer_as_agent(changes: &ChangesWindow, names_on: &[&'static str], asked: &Value, answer: &str) -> CommandOutcome {
    run_as_agent(&changes.git.shell, None, names_on, "window.answer-question", &[("question", &number_of(asked)), ("answer", answer)])
}

/// Returns what a command answers that was refused for a file outside the agent's folders.
fn refused() -> CommandOutcome {
    CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() }
}

/// Covers GITBASE-085, "Answers", and QUESTION-062, "a refused answer leaves the question open": a person starts a command on the whole repository, and an
/// agent answers Save while one of the changed documents lies outside its folders. The answer fails, neither document is saved, Git does nothing, and the
/// question is open as it was under its number, so that the person's Save to that number saves both and goes on.
#[test]
fn answer_question_when_an_agent_saves_for_a_persons_command_and_a_document_lies_outside_its_folders_should_fail_and_save_none() {
    for (command, names_on) in COMMANDS_THAT_SAVE_FIRST {
        // Arrange
        let mut changes = window_with_a_file_inside_and_one_outside();
        changes.git.shell.switch_on(names_on);
        // Files are written in the order of the tabs, and the document opened last has the first one: were anything saved, the one inside would be.
        let documents = [open(&mut changes, "Other/outside.txt", true), open(&mut changes, "Shop/inside.txt", true)];
        let started = changes.run(command, &[]);
        let asked = question(&changes);

        // Act
        let outcome = answer_as_agent(&changes, names_on, &asked, "save");

        // Assert
        assert!(matches!(started, CommandOutcome::Asked { .. }), "case: {command}: {started:?}");
        assert_eq!((asked.get("causedBy"), asked.get("itemCount")), (Some(&json!("user")), Some(&json!(2))), "case: {command}: {asked}");
        assert_eq!(unsaved(&changes, &documents), [true, true], "case: {command}: a document was saved for the agent");
        assert!(changes.git.shell.next_operation().is_none(), "case: {command}: Git was started for the agent");
        assert_eq!(outcome, refused(), "case: {command}");
        assert_eq!(question(&changes), asked, "case: {command}: the question is not open as it was");
        let answered = changes.run("window.answer-question", &[("question", &number_of(&asked)), ("answer", "save")]);
        assert_eq!(answered, CommandOutcome::Completed, "case: {command}");
        assert_eq!(unsaved(&changes, &documents), [false, false], "case: {command}: the person's answer did not save the documents");
        assert!(changes.git.shell.next_operation().is_some(), "case: {command}: the person's answer did not go on");
    }
}

/// Covers GITBASE-085, "Answers", from its other side: when every document that Save would save lies in the agent's folders, the agent's answer to the
/// person's question saves it and the command goes on, also for a repository with a changed file outside whose document has no unsaved changes.
#[test]
fn answer_question_when_an_agent_saves_for_a_persons_command_and_every_document_lies_in_its_folders_should_save_and_go_on() {
    for (command, names_on) in COMMANDS_THAT_SAVE_FIRST {
        // Arrange
        let mut changes = window_with_a_file_inside_and_one_outside();
        let documents = [open(&mut changes, "Shop/inside.txt", true), open(&mut changes, "Other/outside.txt", false)];
        changes.run(command, &[]);
        let asked = question(&changes);

        // Act
        let outcome = answer_as_agent(&changes, names_on, &asked, "save");

        // Assert
        assert_eq!((asked.get("causedBy"), asked.get("itemCount")), (Some(&json!("user")), Some(&json!(1))), "case: {command}: {asked}");
        assert_eq!(outcome, CommandOutcome::Completed, "case: {command}");
        assert_eq!(unsaved(&changes, &documents), [false, false], "case: {command}");
        assert!(changes.git.shell.next_operation().is_some(), "case: {command}: the command did not go on");
        assert_eq!(question(&changes).get("id"), Some(&Value::Null), "case: {command}");
    }
}

/// Covers GITBASE-085, "Answers", and QUESTION-062: an agent for whom Discard Unsaved Work is on answers Undo to a person's question about a file outside its
/// folders. The answer fails, nothing is undone, and the question is open as it was under its number, so that the person's Undo to that number works.
#[test]
fn answer_question_when_an_agent_answers_a_persons_undo_of_a_file_outside_its_folders_should_fail_and_keep_the_question_under_its_number() {
    // Arrange
    let mut changes = window_with_a_file_inside_and_one_outside();
    changes.git.shell.switch_on(&[DISCARD_UNSAVED_WORK.name]);
    changes.run("git.undo-changes", &[("path", &path_in_repository("Other/outside.txt"))]);
    let asked = question(&changes);

    // Act
    let outcome = answer_as_agent(&changes, &[DISCARD_UNSAVED_WORK.name], &asked, "undo");

    // Assert
    assert_eq!((asked.get("kind"), asked.get("causedBy")), (Some(&json!("git.undo-changes")), Some(&json!("user"))), "{asked}");
    assert!(changes.git.shell.next_operation().is_none(), "the agent's answer undid the file outside its folders");
    assert_eq!(question(&changes), asked, "the question is not open as it was");
    assert_eq!(outcome, refused());
    changes.run("window.answer-question", &[("question", &number_of(&asked)), ("answer", "undo")]);
    let operation = changes.git.shell.next_operation().map(|started| described(started.operation()));
    assert_eq!(operation.as_deref(), Some("undo Other/outside.txt"));
}

/// Covers GITBASE-085, "Answers", with GITBASE-051: the question whether a document is saved before a person's Undo Changes of a file outside the agent's
/// folders. An agent's Save and Don't Save fail, the document stays unsaved, and the question is open as it was under its number.
#[test]
fn answer_question_when_an_agent_answers_the_saving_question_of_a_persons_undo_outside_its_folders_should_fail_and_keep_the_question_under_its_number() {
    for answer in ["save", "dont-save"] {
        // Arrange
        let mut changes = window_with_a_file_inside_and_one_outside();
        let documents = [open(&mut changes, "Other/outside.txt", true)];
        changes.run("git.undo-changes", &[("path", &path_in_repository("Other/outside.txt"))]);
        let asked = question(&changes);

        // Act
        let outcome = answer_as_agent(&changes, &[DISCARD_UNSAVED_WORK.name], &asked, answer);

        // Assert
        assert_eq!((asked.get("kind"), asked.get("causedBy")), (Some(&json!("git.save-before-undo")), Some(&json!("user"))), "case: {answer}: {asked}");
        assert_eq!(unsaved(&changes, &documents), [true], "case: {answer}: the document was saved for the agent");
        assert!(changes.git.shell.next_operation().is_none(), "case: {answer}: Git was started for the agent");
        assert_eq!(question(&changes), asked, "case: {answer}: the question is not open as it was");
        assert_eq!(outcome, refused(), "case: {answer}");
    }
}
