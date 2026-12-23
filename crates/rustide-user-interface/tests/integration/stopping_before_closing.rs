//! Integration tests for closing the solution and exiting during a debugging session (specs/debugger/running-and-stepping.md, DEBUGRUN-028): the question
//! whether to stop debugging, what follows its answers, and what ends the debugger when nothing is asked.

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_user_interface::{ExitProgress, exit_progress, exit_rustide};
use serde_json::{Value, json};

use crate::debug_service::DebuggedShell;

/// File > Close Solution.
const CLOSE_SOLUTION: &str = "file.close-solution";

/// File > Exit.
const EXIT: &str = "file.exit";

/// The state that shows the open question.
const QUESTION: &str = "shell.question";

/// The closing commands, each with the kind of the question that it asks during a session.
const CLOSING_COMMANDS: [(&str, &str); 2] = [(CLOSE_SOLUTION, "debug.stop-before-closing"), (EXIT, "debug.stop-before-exit")];

/// Returns the shell with an open solution and a session whose program runs.
///
/// # Errors
///
/// Returns what could not be set up.
fn shell_with_running_program() -> Result<DebuggedShell, String> {
    let mut debugged = DebuggedShell::new()?;
    debugged.shell.open_solution()?;
    debugged.begin_running(1).ok_or_else(|| format!("the program does not run: {}", debugged.session()))?;
    Ok(debugged)
}

/// Returns the shell with an open solution and a debugger that was started but has not answered yet, so that there is no session.
///
/// # Errors
///
/// Returns what could not be set up.
fn shell_with_debugger_being_started() -> Result<DebuggedShell, String> {
    let mut debugged = DebuggedShell::with_debugger(FakeDebugAdapter::default())?;
    debugged.shell.open_solution()?;
    debugged.begin(1, false).map_err(|error| error.to_string())?;
    Ok(debugged)
}

/// Gives `answer` to the open question.
fn answer_with(debugged: &DebuggedShell, answer: &str) -> CommandOutcome {
    let number = question_number(debugged).map_or_else(String::new, |number| number.to_string());
    debugged.shell.run("window.answer-question", &[("question", &number), ("answer", answer)])
}

/// Returns the number of the open question, or `None` when none is open.
fn question_number(debugged: &DebuggedShell) -> Option<u64> {
    debugged.shell.state(QUESTION).get("id")?.as_u64()
}

/// Returns the kind of the open question, or `None` when none is open.
fn question_kind(debugged: &DebuggedShell) -> Option<String> {
    Some(debugged.shell.state(QUESTION).get("kind")?.as_str()?.to_owned())
}

/// Returns whether a solution is open, and how far Rustide is with exiting.
fn what_is_open(debugged: &DebuggedShell) -> (bool, ExitProgress) {
    debugged.shell.context.read(|app| (debugged.shell.solution.read(app).session().is_some(), exit_progress(app)))
}

/// Returns what the state `debug.session` tells after a session that was stopped.
fn stopped_session() -> Value {
    json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "stopped" } })
}

/// Covers DEBUGRUN-028: during a session, File > Close Solution and File > Exit ask whether to stop debugging, each with its own kind of question that
/// names the program, and do nothing until it is answered.
#[test]
fn run_when_a_closing_command_runs_during_a_session_should_ask_whether_to_stop_debugging_and_do_nothing_yet() {
    for (command, kind) in CLOSING_COMMANDS {
        // Arrange
        let debugged = shell_with_running_program().expect("the shell can be set up");
        let before = debugged.session();

        // Act
        let outcome = debugged.shell.run(command, &[]);

        // Assert
        let asked = debugged.shell.state(QUESTION);
        assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{command}: {outcome:?}");
        assert_eq!((asked.get("kind"), asked.get("title")), (Some(&json!(kind)), Some(&json!("Rustide"))), "{command}: {asked}");
        let names_program = asked.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("Shop"));
        assert!(names_program, "{command}: the question names the program: {asked}");
        assert_eq!(debugged.session(), before, "{command}: the session goes on");
        assert_eq!(what_is_open(&debugged), (true, ExitProgress::Running), "{command}: nothing has closed");
    }
}

/// Covers DEBUGRUN-028 and DEBUGRUN-022: Stop Debugging ends the session as the command of that name does, and then what was asked for goes on: the
/// solution closes, or Rustide exits.
#[test]
fn answer_question_when_stop_debugging_is_answered_should_end_the_session_and_go_on() {
    for (command, _) in CLOSING_COMMANDS {
        // Arrange
        let debugged = shell_with_running_program().expect("the shell can be set up");
        debugged.shell.run(command, &[]);

        // Act
        let outcome = answer_with(&debugged, "stop");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert!(debugged.wait_for_state("stopped"), "{command}: the session goes on: {}", debugged.session());
        assert_eq!(debugged.session(), stopped_session(), "{command}");
        assert_eq!(question_number(&debugged), None, "{command}: a question is open");
        let expected = if command == EXIT { (true, ExitProgress::Ended) } else { (false, ExitProgress::Running) };
        assert_eq!(what_is_open(&debugged), expected, "{command}: what was asked for did not go on");
    }
}

/// Covers DEBUGRUN-028: Cancel leaves the session, the solution and Rustide as they are.
#[test]
fn answer_question_when_cancel_is_answered_should_leave_the_session_and_close_nothing() {
    for (command, _) in CLOSING_COMMANDS {
        // Arrange
        let debugged = shell_with_running_program().expect("the shell can be set up");
        let before = debugged.session();
        debugged.shell.run(command, &[]);

        // Act
        let outcome = answer_with(&debugged, "cancel");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!((debugged.session(), question_number(&debugged)), (before, None), "{command}: the session goes on and nothing is asked");
        assert_eq!(what_is_open(&debugged), (true, ExitProgress::Running), "{command}: nothing has closed");
    }
}

/// Covers DEBUGRUN-028 with EDITOR-121: after Stop Debugging, what was asked for goes on as it does without a session, so unsaved changes are asked about
/// next, and Rustide has not exited yet.
#[test]
fn answer_question_when_stop_debugging_is_answered_and_a_document_has_unsaved_changes_should_ask_about_them_next() {
    // Arrange
    let debugged = shell_with_running_program().expect("the shell can be set up");
    let changed = debugged.shell.open("a.txt");
    debugged.shell.change(&changed);
    debugged.shell.run(EXIT, &[]);
    let first = (question_number(&debugged), question_kind(&debugged));

    // Act
    let outcome = answer_with(&debugged, "stop");

    // Assert
    let second = (question_number(&debugged), question_kind(&debugged));
    assert_eq!(first.1.as_deref(), Some("debug.stop-before-exit"));
    assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert!(debugged.wait_for_state("stopped"), "the session goes on: {}", debugged.session());
    assert!(second.0.is_some() && second != first, "the unsaved changes are not asked about: {second:?}");
    assert_eq!(second.1.as_deref(), Some("documents.save-changes-before-exit"));
    assert_eq!(what_is_open(&debugged), (true, ExitProgress::Running), "Rustide does not exit before the second answer");
}

/// Covers DEBUGRUN-028 with QUESTION-050: while one question is open, a closing command during a session fails, says why, and asks nothing more.
#[test]
fn run_when_a_question_is_open_during_a_session_should_fail_and_leave_the_open_question() {
    for (first, second) in [(CLOSE_SOLUTION, EXIT), (EXIT, CLOSE_SOLUTION)] {
        // Arrange
        let debugged = shell_with_running_program().expect("the shell can be set up");
        debugged.shell.run(first, &[]);
        let asked = debugged.shell.state(QUESTION);

        // Act
        let outcome = debugged.shell.run(second, &[]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{second} after {first}: {outcome:?}");
        assert_eq!(debugged.shell.state(QUESTION), asked, "{second} after {first}: the open question stays as it was");
        assert_eq!(debugged.session().get("state"), Some(&json!("running")), "{second} after {first}");
    }
}

/// Covers DEBUGRUN-028 with DEBUGRUN-076 and open question 6: a debugger that is still being started is no session, so the closing commands ask
/// nothing, go on, and end that debugger.
#[test]
fn run_when_a_debugger_is_still_being_started_should_ask_nothing_and_end_the_debugger() {
    for (command, _) in CLOSING_COMMANDS {
        // Arrange
        let debugged = shell_with_debugger_being_started().expect("the shell can be set up");
        let mut process = debugged.fake_adapter.next_start().expect("the debugger was started");

        // Act
        let outcome = debugged.shell.run(command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(question_number(&debugged), None, "{command}: a question is open");
        assert!(process.wait_until_closed(), "{command}: the debugger runs on");
        assert_eq!(debugged.session(), json!({ "state": "stopped" }), "{command}: there was no session, so none has ended");
        let expected = if command == EXIT { (true, ExitProgress::Ended) } else { (false, ExitProgress::Running) };
        assert_eq!(what_is_open(&debugged), expected, "{command}: what was asked for did not go on");
    }
}

/// Covers DEBUGRUN-028: a solution that closes in another way than by its command asks nothing, and its session ends as by Stop Debugging.
#[test]
fn close_when_a_program_of_the_solution_is_debugged_should_end_the_session_as_stopped() {
    // Arrange
    let debugged = shell_with_running_program().expect("the shell can be set up");

    // Act
    debugged.shell.close_solution();

    // Assert
    assert!(debugged.wait_for_state("stopped"), "the session goes on: {}", debugged.session());
    assert_eq!((debugged.session(), question_number(&debugged)), (stopped_session(), None));
    assert_eq!(what_is_open(&debugged), (false, ExitProgress::Running));
}

/// Covers DEBUGRUN-028 with EXITING-014: when Rustide exits without a question, the session ends before Rustide has ended, not only when the application
/// goes.
#[test]
fn exit_rustide_when_a_program_is_debugged_should_end_the_session_before_rustide_has_ended() {
    // Arrange
    let debugged = shell_with_running_program().expect("the shell can be set up");

    // Act
    debugged.shell.context.update(exit_rustide);
    debugged.shell.context.run_until_parked();

    // Assert
    assert!(debugged.wait_for_state("stopped"), "the session goes on: {}", debugged.session());
    assert_eq!((debugged.session(), question_number(&debugged)), (stopped_session(), None));
    assert!(debugged.wait_until(|waiting| what_is_open(waiting).1 == ExitProgress::Ended), "Rustide has not ended");
}
