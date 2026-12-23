//! Hostile-input tests for a debugger whose words and whose order of messages are not those of a debugger that means well
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-026, DEBUGRUN-076, DEBUGRUN-077, with open question 6): the debugger, and through it the program,
//! chooses the words that tell how a session ended, it can leave what a command asks without an answer, and it can report the end of a program before it
//! was handed one.

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebugAdapter};
use serde_json::{Value, json};

use crate::debugging_shell::{DebuggingShell, START, STEP_OVER};

/// The words with which the debugger of these tests refuses to start the program: three lines, ended as different systems end a line.
const REFUSAL: &str = "the program is missing\nsecond line\r\nthird line";

/// The beginning of [`REFUSAL`], which every place that tells the reason holds.
const FIRST_WORDS: &str = "the program is missing";

/// Covers DEBUGRUN-026 with DEBUGRUN-076 and DEBUGRUN-077: a session that failed is told in the status bar and in the output "Debug" with one line that
/// names the project and gives the reason, and an agent reads the same reason in `debug.session` and `debug.starts`. That holds for a debugger whose own
/// words have several lines: the reason holds its words and no line break, and the output has no line of the debugger's words without the project.
///
/// What is wrong: the words of the debugger go into the reason as they come, so the reason, the status bar and the output have as many lines as the
/// debugger chose.
#[test]
fn session_when_the_debugger_refuses_to_start_the_program_in_words_of_several_lines_should_tell_the_reason_in_one_line() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse("launch", REFUSAL);
    let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");

    // Act
    let started = debugging.start_with(START);
    let has_failed = debugging.wait_for_start("notStarted");
    let (session, start) = (debugging.session(), debugging.newest_start());
    let reason_of = |told: Option<&Value>| told.and_then(Value::as_str).unwrap_or_default().to_owned();
    let told = [
        ("the reason of lastEnd in debug.session", reason_of(session.pointer("/lastEnd/reason"))),
        ("the reason of the start in debug.starts", reason_of(start.get("reason"))),
        ("the status bar", debugging.shell.status_bar()),
    ];
    let lines = debugging.shell.lines();

    // Assert
    assert!(started.is_ok() && has_failed, "the start did not fail: {start}");
    for (place, text) in told {
        assert!(text.contains(FIRST_WORDS), "{place} does not give the words of the debugger: {text:?}");
        assert!(!text.contains(['\n', '\r']), "{place} has more than one line: {text:?}");
    }
    let without_the_project: Vec<&String> = lines.iter().filter(|line| line.contains("line") && !line.contains("Zeta")).collect();
    assert!(without_the_project.is_empty(), "the output tells the end in more than one line: {lines:?}");
}

/// Covers DEBUGRUN-026 with DEBUGRUN-076, at the level of a command: a debugger that leaves the request of a step without an answer does not answer. The
/// session then ends by itself and tells that the debugger failed, with a reason; the status bar names the project; and the debugger is ended. The test
/// waits for the end and asserts nothing about how long that takes.
#[test]
fn step_over_when_the_debugger_never_answers_the_step_should_end_the_session_as_failed_and_end_the_debugger() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.leave_unanswered("next");
    let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");
    let program = debugging.start_paused().expect("the program pauses");

    // Act
    let stepping = debugging.shell.run(STEP_OVER);
    let has_ended = debugging.shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("stopped")));
    let ended = debugging.session();

    // Assert
    assert_eq!(stepping, CommandOutcome::Completed);
    assert!(has_ended, "the session waits for the answer without end: {ended}");
    assert_eq!(ended.pointer("/lastEnd/how"), Some(&json!("debuggerFailed")), "{ended}");
    assert!(ended.pointer("/lastEnd/reason").and_then(Value::as_str).is_some_and(|reason| !reason.is_empty()), "the end has no reason: {ended}");
    assert!(debugging.shell.status_bar().contains("Zeta"), "the status bar does not name the project: {}", debugging.shell.status_bar());
    assert!(program.take_over().is_none_or(|mut process| process.wait_until_closed()), "the debugger is still there");
}

/// Covers DEBUGRUN-076 and DEBUGRUN-077 with open question 6, and AGENTS.md rule 30: a session begins when its debugger has answered for the first time,
/// and gets the program then. A debugger that reports the end of a program before it has answered was never handed one, so there was no session and no
/// program: the start is `notStarted` with a reason, and `debug.session` tells of no session that has ended.
///
/// What is wrong: the report is taken as the end of the program, so the start is `ended` with the exit code that the debugger made up, though nothing
/// was ever started.
#[test]
fn start_when_the_debugger_reports_the_end_of_a_program_before_its_first_answer_should_be_not_started() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    debugging.fake_adapter.leave_unanswered("initialize");
    let (_, program) = debugging.start_with(START).expect("the debugger is started");
    let is_asked = program.wait_for_request(|request| matches!(request, AdapterRequest::Initialize { .. })).is_some();
    let mut process = program.take_over().expect("the debugger is still there");

    // Act
    let reporting = process.send_event("exited", &json!({ "exitCode": 7 })).and_then(|()| process.send_event("terminated", &json!({})));
    let has_ended = debugging.shell.wait_until_shown(|_| debugging.newest_start().get("state") != Some(&json!("starting")));

    // Assert
    let start = debugging.newest_start();
    assert!(is_asked && reporting.is_ok() && has_ended, "the debugger could not report: {reporting:?}, the start: {start}");
    assert_eq!(start.get("state"), Some(&json!("notStarted")), "the start tells of a program that was never started: {start}");
    assert!(start.get("reason").and_then(Value::as_str).is_some_and(|reason| !reason.is_empty()), "the start gives no reason: {start}");
    assert_eq!(debugging.session(), json!({ "state": "stopped" }), "there was no session, so none has ended");
}
