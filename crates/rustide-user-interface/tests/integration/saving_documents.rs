//! Integration tests for [`save_documents`], through which every way of saving goes, for what a feature that saves first has to know: whether it may go on, for
//! whom, and why not (OUTSIDE-040, OUTSIDE-041, OUTSIDE-046 and OUTSIDE-102).

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, EXIT_RUSTIDE, SaveProblem, SavePurpose, SavedDocuments, StatusMessage, save_documents,
};
use serde_json::Value;

use crate::file_command_shell::{FileCommandShell, UNTOUCHED};

/// The state that shows the open question.
const QUESTION: &str = "shell.question";

/// An agent that answers questions of others.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));

/// How saving ended, once it has.
type Ended = Rc<RefCell<Option<Result<SavedDocuments, SaveProblem>>>>;

/// Returns the shell with the documents `a.txt` and `b.txt`, both changed. Another program has changed the file of the first.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_a_conflict() -> Result<(FileCommandShell, [PathBuf; 2]), String> {
    let shell = FileCommandShell::new()?;
    let paths = ["a.txt", "b.txt"].map(|name| shell.open(name));
    for path in &paths {
        shell.change(path);
    }
    shell.change_on_disk(&paths[0], "theirs");
    Ok((shell, paths))
}

/// Saves all documents for `purpose` as a person does, and returns where the end arrives.
fn save_all(shell: &FileCommandShell, purpose: SavePurpose) -> Ended {
    let ended = Ended::default();
    let result = Rc::clone(&ended);
    shell.context.update(|app| {
        let documents = shell.documents.read(app).documents().into_iter().cloned().collect();
        let saving = CommandDispatcher::run_for(app, CommandOrigin::User, |user_app| save_documents(documents, purpose, user_app));
        app.spawn(async move |_| *result.borrow_mut() = Some(saving.await)).detach();
    });
    shell.context.run_until_parked();
    ended
}

/// Gives `answer` to the open question on behalf of `origin`, for whom the permissions `permitted` are on if it is an agent.
fn answer_as(shell: &FileCommandShell, origin: CommandOrigin, permitted: &[&'static str], answer: &str) -> CommandOutcome {
    let number = shell.state(QUESTION).get("id").map_or_default(Value::to_string);
    let arguments = CommandArguments::default().with("question", &number).with("answer", answer);
    let permitted = permitted.iter().copied().collect();
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, origin, permitted, |origin_app| {
            CommandDispatcher::run(CommandId::new("window.answer-question"), &arguments, origin_app)
        })
    });
    shell.context.run_until_parked();
    outcome
}

/// Covers OUTSIDE-040 and OUTSIDE-041: the file without a conflict is saved first, and nothing goes on before the answer, which decides about the other one.
#[test]
fn save_documents_when_a_file_was_changed_should_end_as_the_answer_says() {
    for (answer, saves) in [("save-mine", 1), ("cancel", 0)] {
        // Arrange
        let (shell, [first, second]) = shell_with_a_conflict().expect("the shell can be set up");

        // Act
        let ended = save_all(&shell, SavePurpose::SAVING);
        let before = (ended.borrow().clone(), shell.changes_and_saves(&first), shell.changes_and_saves(&second));
        answer_as(&shell, CommandOrigin::User, &[], answer);

        // Assert
        assert_eq!(before, (None, Some((true, 0)), Some((false, 1))), "{answer}");
        assert_eq!(shell.changes_and_saves(&first), Some((saves == 0, saves)), "{answer}");
        let end = ended.borrow().clone();
        match end {
            Some(Ok(saved)) => assert_eq!((answer, saved), ("save-mine", SavedDocuments { origin: CommandOrigin::User, is_any_saved: true })),
            Some(Err(SaveProblem::Cancelled(message))) => {
                assert!(answer == "cancel" && message.contains("a.txt") && !message.contains("b.txt"), "{answer}: {message}");
            }
            other => panic!("{answer}: unexpected end: {other:?}"),
        }
    }
}

/// Covers OUTSIDE-046: the answer decides about the version that was asked about, so another one is asked about again.
#[test]
fn save_documents_when_the_file_changes_again_before_the_answer_should_ask_again() {
    // Arrange
    let (shell, [first, _]) = shell_with_a_conflict().expect("the shell can be set up");
    let ended = save_all(&shell, SavePurpose::SAVING);
    let number = shell.state(QUESTION)["id"].clone();
    shell.change_on_disk(&first, "theirs, once more");

    // Act
    answer_as(&shell, CommandOrigin::User, &[], "save-mine");
    let after_first = (ended.borrow().is_none(), shell.changes_and_saves(&first), shell.state(QUESTION)["id"] == number);
    answer_as(&shell, CommandOrigin::User, &[], "save-mine");

    // Assert
    assert_eq!(after_first, (true, Some((true, 0)), false), "nothing is written, and there is a new question");
    assert_eq!(shell.changes_and_saves(&first), Some((false, 1)));
    assert!(matches!(*ended.borrow(), Some(Ok(_))));
}

/// Covers QUESTION-037 and AGENTS.md rule 30: while another question is open nothing can be asked, so nothing is written over the other version either.
#[test]
fn save_documents_when_another_question_is_open_should_fail_and_name_the_file() {
    // Arrange
    let (shell, [first, _]) = shell_with_a_conflict().expect("the shell can be set up");
    let waiting = save_all(&shell, SavePurpose::SAVING);
    let number = shell.state(QUESTION)["id"].clone();

    // Act
    let ended = save_all(&shell, SavePurpose::SAVING);

    // Assert
    assert!(matches!(&*ended.borrow(), Some(Err(SaveProblem::Failed(message))) if message.contains("a.txt")), "{ended:?}");
    assert!(waiting.borrow().is_none());
    assert_eq!(shell.state(QUESTION)["id"], number, "the first question stays");
    assert_eq!(shell.changes_and_saves(&first), Some((true, 0)));
}

/// Covers OUTSIDE-102: what goes on after an answer is checked before the question closes, for the one for whom it would, and never for Cancel.
#[test]
fn save_documents_when_the_purpose_refuses_an_answer_should_keep_the_question_open() {
    // Arrange
    let (shell, [first, _]) = shell_with_a_conflict().expect("the shell can be set up");
    let purpose = SavePurpose::before(|app| match CommandDispatcher::origin(app) {
        CommandOrigin::Agent(_) => Err("Agents may not go on.".to_owned()),
        CommandOrigin::User | CommandOrigin::Rustide => Ok(()),
    });
    let ended = save_all(&shell, purpose);

    // Act
    let refused = answer_as(&shell, AGENT, &[DISCARD_UNSAVED_WORK.name], "load");
    let after_refusal = (ended.borrow().is_none(), shell.changes_and_saves(&first));
    let cancelled = answer_as(&shell, AGENT, &[], "cancel");

    // Assert
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains("Agents may not go on.")), "{refused:?}");
    assert_eq!(after_refusal, (true, Some((true, 0))));
    assert_eq!(cancelled, CommandOutcome::Completed);
    assert!(matches!(*ended.borrow(), Some(Err(SaveProblem::Cancelled(_)))));
}

/// Covers OUTSIDE-102 and QUESTION-062: after the answer Rustide exits, so an agent needs Exit Rustide for it too, and the question says so.
#[test]
fn exit_when_a_file_was_changed_should_ask_with_the_permission_to_exit() {
    // Arrange
    let (shell, [first, second]) = shell_with_a_conflict().expect("the shell can be set up");
    shell.run("file.exit", &[]);
    answer_as(&shell, CommandOrigin::User, &[], "save");
    let question = shell.state(QUESTION);

    // Act
    let refused = answer_as(&shell, AGENT, &[DELETE_FILES.name], "save-mine");

    // Assert
    assert_eq!(question["kind"], "documents.save-over-changes-before-exit");
    let answers = question["answers"].as_array().map(Vec::len);
    assert_eq!(answers, Some(3));
    assert!(!matches!(refused, CommandOutcome::Completed), "an agent let Rustide exit without {}: {refused:?}", EXIT_RUSTIDE.name);
    assert_eq!(shell.state(QUESTION)["id"], question["id"], "the question is still open");
    assert_eq!((shell.changes_and_saves(&first), shell.changes_and_saves(&second)), (Some((true, 0)), Some((false, 1))));
}

/// Covers OUTSIDE-041 and FILECMD-030: after Cancel nothing says that something was saved, as for Save All with one conflict only.
#[test]
fn save_when_the_answer_is_cancel_should_leave_the_status_bar_alone() {
    // Arrange
    let (shell, [first, _]) = shell_with_a_conflict().expect("the shell can be set up");
    shell.context.update(|app| StatusMessage::set(app, UNTOUCHED));
    shell.open("a.txt");
    shell.run("file.save", &[]);
    shell.set_status(UNTOUCHED);

    // Act
    answer_as(&shell, CommandOrigin::User, &[], "cancel");

    // Assert
    assert_eq!(shell.state(QUESTION)["id"], Value::Null);
    assert_eq!((shell.status().as_str(), shell.changes_and_saves(&first)), (UNTOUCHED, Some((true, 0))));
}
