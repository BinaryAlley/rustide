//! Behavior tests for closing the main window during a debugging session (specs/debugger/running-and-stepping.md, DEBUGRUN-028): the window stays, and
//! Rustide asks as File > Exit does.

use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_debug_adapter::AdapterRequest;
use rustide_user_interface::{ExitProgress, exit_progress};
use serde_json::{Value, json};

use crate::debugging_shell::{DebuggingShell, asked_of_debugger};

/// The command that answers the open question (QUESTION-061).
const ANSWER_QUESTION: &str = "window.answer-question";

/// The kind of the question before Rustide exits during a session (DEBUGRUN-028).
const STOP_BEFORE_EXIT: &str = "debug.stop-before-exit";

/// Returns the state `shell.question`.
fn question(debugging: &DebuggingShell) -> Value {
    debugging.shell.state("shell.question")
}

/// Returns the number of the open question; `None` when none is open.
fn question_number(debugging: &DebuggingShell) -> Option<u64> {
    question(debugging).get("id").and_then(Value::as_u64)
}

/// Covers DEBUGRUN-028 and QUESTION-064: closing the main window during a session does not close it. Rustide asks whether to stop debugging, with the
/// question that comes before an exit, and has done nothing yet: the session goes on, the debugger was asked nothing, and Rustide is not exiting.
#[test]
fn simulate_close_when_there_is_a_session_should_keep_the_main_window_and_ask_whether_to_stop_debugging() {
    for state in ["starting", "running", "paused"] {
        // Arrange
        let (mut debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let mut window = debugging.shell.open_window();
        let before = (debugging.session(), asked_of_debugger(program.as_ref()));

        // Act
        let is_closed = window.simulate_close();
        debugging.shell.settle();

        // Assert
        let asked = question(&debugging);
        assert!(!is_closed, "{state}: the question decides whether the main window closes");
        let told = (asked.get("kind"), asked.get("title"), asked.get("causedBy"));
        assert_eq!(told, (Some(&json!(STOP_BEFORE_EXIT)), Some(&json!("Rustide")), Some(&json!("user"))), "{state}: {asked}");
        assert_eq!((debugging.session(), asked_of_debugger(program.as_ref())), before, "{state}: nothing has been done yet");
        assert_eq!(debugging.shell.context.read(exit_progress), ExitProgress::Running, "{state}");
    }
}

/// Covers DEBUGRUN-028 and DEBUGRUN-022: Stop Debugging, answered to the question that closing the main window opened, ends the session with its
/// debugger and then exits Rustide.
#[test]
fn answer_question_when_stop_debugging_is_answered_after_the_main_window_was_closed_should_end_the_session_and_exit() {
    // Arrange
    let (mut debugging, program) = DebuggingShell::in_state("running").expect("the program runs");
    let mut window = debugging.shell.open_window();
    let is_closed = window.simulate_close();
    let number = question_number(&debugging).map_or_else(String::new, |number| number.to_string());
    let stop = CommandArguments::default().with("question", number).with("answer", "stop");

    // Act
    let outcome = debugging.shell.run_with(ANSWER_QUESTION, &stop);
    let has_ended = debugging.wait_for_session("stopped");
    let has_exited = debugging.shell.wait_until_shown(|shell| shell.context.read(exit_progress) == ExitProgress::Ended);

    // Assert
    assert!(!is_closed, "the question decides whether the main window closes");
    assert!(!matches!(outcome, CommandOutcome::Failed { .. } | CommandOutcome::Asked { .. }), "{outcome:?}");
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert_eq!(debugging.session(), json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "stopped" } }));
    assert!(!asked_of_debugger(program.as_ref()).contains(&AdapterRequest::Disconnect { should_end_program: false }), "the program ends with the session");
    assert!(has_exited, "Rustide did not exit");
    assert_eq!(question_number(&debugging), None, "a question is open");
}
