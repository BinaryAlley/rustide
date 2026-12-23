//! Behavior tests for the requirements in specs/debugger/running-and-stepping.md about closing during a debugging session where more than one thing
//! happens at once (DEBUGRUN-028, with EDITOR-121 and QUESTION-064 of specs/shell/question-dialog.md): closing again while the question is open, a program
//! that ends by itself before the answer comes, and unsaved changes that wait behind the question.

use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::{ExitProgress, exit_progress};
use serde_json::{Value, json};

use crate::debugging_shell::{DebuggingShell, asked_of_debugger};

/// The command that closes the solution.
const CLOSE_SOLUTION: &str = "file.close-solution";

/// The command that exits Rustide.
const EXIT: &str = "file.exit";

/// The command that answers the open question (QUESTION-061).
const ANSWER_QUESTION: &str = "window.answer-question";

/// The kind of the question before Rustide exits during a session (DEBUGRUN-028).
const STOP_BEFORE_EXIT: &str = "debug.stop-before-exit";

/// The kind of the question about unsaved changes before Rustide exits (EDITOR-121, QUESTION-062).
const SAVE_BEFORE_EXIT: &str = "documents.save-changes-before-exit";

/// Returns the state `shell.question`.
fn question(debugging: &DebuggingShell) -> Value {
    debugging.shell.state("shell.question")
}

/// Returns the number of the open question; `None` when none is open.
fn question_number(debugging: &DebuggingShell) -> Option<u64> {
    question(debugging).get("id").and_then(Value::as_u64)
}

/// Gives the open question the answer `answer` as a person does who clicks its button.
fn answer_as_person(debugging: &DebuggingShell, answer: &str) -> CommandOutcome {
    let number = question_number(debugging).map_or_else(String::new, |number| number.to_string());
    debugging.shell.run_with(ANSWER_QUESTION, &CommandArguments::default().with("question", number).with("answer", answer))
}

/// Returns whether a solution is open.
fn is_solution_open(debugging: &DebuggingShell) -> bool {
    !debugging.shell.state("workspace.solution").is_null()
}

/// Returns how far Rustide is on its way out.
fn progress(debugging: &DebuggingShell) -> ExitProgress {
    debugging.shell.context.read(exit_progress)
}

/// Returns whether the debugger of `program` is gone: it ended when it was asked to, or the connection to it was closed.
fn is_debugger_gone(program: Option<&FakeDebuggedProgram>) -> bool {
    program.is_some_and(|debugged| debugged.take_over().is_none_or(|mut process| process.wait_until_closed()))
}

/// Covers DEBUGRUN-028 with QUESTION-064: while the question whether to stop debugging is open, closing again, the solution or Rustide, opens no second
/// question and does nothing. The command fails, the one question stays as it is, the session goes on, and nothing closes.
#[test]
fn closing_commands_when_the_question_is_open_already_should_fail_and_leave_the_one_question() {
    for first in [CLOSE_SOLUTION, EXIT] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state("running").expect("the program runs");
        let asking = debugging.shell.run(first);
        let asked = question(&debugging);
        let before = (debugging.session(), asked_of_debugger(program.as_ref()));

        for second in [CLOSE_SOLUTION, EXIT] {
            // Act
            let outcome = debugging.shell.run(second);
            debugging.shell.settle();

            // Assert
            let case = format!("{second} while the question of {first} is open");
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{case}: {outcome:?}");
            assert_eq!(question(&debugging), asked, "{case}: the question changed");
            assert_eq!((debugging.session(), asked_of_debugger(program.as_ref())), before, "{case}: the session goes on");
            assert_eq!((is_solution_open(&debugging), progress(&debugging)), (true, ExitProgress::Running), "{case}: nothing closes");
        }
        assert!(matches!(asking, CommandOutcome::Asked { .. }), "{first}: {asking:?}");
    }
}

/// Covers DEBUGRUN-028 with DEBUGRUN-023: the program can end by itself while the question is open. Stop Debugging, answered then, has no session to end
/// and goes on with what was asked for. The session tells how it really ended, with the exit code of the program, and not that it was stopped.
#[test]
fn answer_question_when_the_program_has_ended_by_itself_meanwhile_should_go_on_and_keep_how_the_session_ended() {
    for command in [CLOSE_SOLUTION, EXIT] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state("running").expect("the program runs");
        let asking = debugging.shell.run(command);
        program.as_ref().expect("the session has a program").exit(3);
        let has_ended = debugging.wait_for_session("stopped");
        let ended = debugging.session();

        // Act
        let outcome = answer_as_person(&debugging, "stop");
        let has_gone_on =
            debugging.shell.wait_until_shown(|_| if command == EXIT { progress(&debugging) == ExitProgress::Ended } else { !is_solution_open(&debugging) });

        // Assert
        assert!(matches!(asking, CommandOutcome::Asked { .. }), "{command}: {asking:?}");
        assert!(has_ended, "{command}: the session goes on: {ended}");
        assert_eq!(ended, json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "exited", "exitCode": 3 } }), "{command}");
        assert!(!matches!(outcome, CommandOutcome::Failed { .. } | CommandOutcome::Asked { .. }), "{command}: {outcome:?}");
        assert!(has_gone_on, "{command}: what was asked for did not go on");
        assert_eq!(debugging.session(), ended, "{command}: the answer changed how the session ended");
        assert_eq!(question_number(&debugging), None, "{command}: a question is open");
    }
}

/// Covers DEBUGRUN-028 with EDITOR-121 and QUESTION-064: with unsaved changes, exiting during a session asks about the session first. Stop Debugging ends
/// the session and goes on, which asks about the unsaved changes next, and giving the answer returns that this question is open. Cancel, answered to
/// the second question, leaves Rustide running with its solution; the session stays ended, and its debugger is gone.
#[test]
fn exit_when_there_is_a_session_and_an_unsaved_document_should_ask_about_the_session_first_and_about_the_document_next() {
    // Arrange
    let (debugging, program) = DebuggingShell::in_state("running").expect("the program runs");
    let (_path, _saving) = debugging.shell.open_changed_document("Notes.txt");

    // Act
    let exiting = debugging.shell.run(EXIT);
    let first = question(&debugging);
    let stopping = answer_as_person(&debugging, "stop");
    let has_ended = debugging.wait_for_session("stopped");
    let second = question(&debugging);
    let cancelling = answer_as_person(&debugging, "cancel");
    debugging.shell.settle();

    // Assert
    assert!(matches!(exiting, CommandOutcome::Asked { .. }), "{exiting:?}");
    assert_eq!(first.get("kind"), Some(&json!(STOP_BEFORE_EXIT)), "the first question: {first}");
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert!(matches!(stopping, CommandOutcome::Asked { .. }), "giving the answer does not tell of the next question: {stopping:?}");
    assert_eq!(second.get("kind"), Some(&json!(SAVE_BEFORE_EXIT)), "the second question: {second}");
    assert_ne!(second.get("id"), first.get("id"), "the second question has the number of the first: {second}");
    assert_eq!(cancelling, CommandOutcome::Completed);
    assert_eq!((question_number(&debugging), is_solution_open(&debugging), progress(&debugging)), (None, true, ExitProgress::Running));
    assert_eq!(debugging.session(), json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "stopped" } }));
    assert!(is_debugger_gone(program.as_ref()), "the debugger is still there");
}
