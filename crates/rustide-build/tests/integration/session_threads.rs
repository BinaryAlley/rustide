//! Behavior tests for the threads of the paused program in the box Thread, and for the buttons beside it (specs/debugger/running-and-stepping.md,
//! DEBUGRUN-168), driven as automation does it.

use std::{collections::BTreeSet, slice};

use gpui::{App, Modifiers};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_debug_adapter::{AdapterRequest, DebuggedThreadId, fixtures::FakeDebuggedProgram};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, StateRegistry};
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    debugging_shell::{CONTINUE, STEP_OVER},
    launch_profiles::{failure, run},
    next_statement::{EIGHTH, SEVENTH, StatementShell, frame_at},
};

/// Opens and closes the list of the box.
const THREAD_LIST: &str = "debug.thread-list";

/// Makes a thread the current one.
const CHOOSE_THREAD: &str = "debug.choose-thread";

/// The second row of the toolbar.
const SECOND_ROW: &str = "shell.second-toolbar";

/// The number of the thread that the program names.
const LEFT_WING: i64 = 90_944;

/// Returns what the state tells of the box or the button of `command` on the second row.
fn control(shell: &BuildShell, command: &str) -> Value {
    let row = shell.state(SECOND_ROW);
    row.as_array().into_iter().flatten().find(|item| item["command"] == command).cloned().unwrap_or_default()
}

/// Returns the text of the box Thread.
fn thread_text(shell: &BuildShell) -> Value {
    control(shell, THREAD_LIST)["text"].clone()
}

/// Returns a call without a source.
fn external_call() -> Value {
    json!({"id": 30, "name": "Runtime.Sleep()", "line": 0, "column": 0})
}

/// Sets up a program with three threads that is paused in the eighth line of `Cart.cs` in its main thread, once the threads are listed. The second one stands
/// in a call without a source, which the seventh line has called; the third one has no name.
fn paused_with_threads() -> Result<(StatementShell, FakeDebuggedProgram), String> {
    let statements = StatementShell::new()?;
    let adapter = &statements.debugging.fake_adapter;
    adapter.set_threads(vec![json!({"id": 1, "name": "Main Thread"}), json!({"id": LEFT_WING, "name": "Left Wing"}), json!({"id": 3, "name": ""})]);
    statements.set_place(EIGHTH);
    adapter.set_frames_of_thread(LEFT_WING, vec![external_call(), frame_at(Some(&statements.cart), SEVENTH)]);
    let program = statements.debugging.start_paused()?;
    let is_listed = statements.debugging.shell.wait_until_shown(|waiting| thread_text(waiting) == "[1] Main Thread");
    if is_listed { Ok((statements, program)) } else { Err(format!("the threads are not listed: {}", statements.debugging.shell.state(SECOND_ROW))) }
}

/// Waits until the caret is in the line `line` of the document in front, counted from zero.
fn wait_for_line(statements: &StatementShell, line: usize) -> bool {
    statements.debugging.shell.wait_until_shown(|_| statements.caret().is_some_and(|(_, caret, _)| caret == line))
}

/// Covers DEBUGRUN-168: the box has the number and the name of the thread that paused, the state lists the threads in the debugger's order, and both are empty
/// once the program runs on.
#[test]
fn thread_box_when_the_program_pauses_should_name_the_current_thread_until_it_runs_on() {
    // Arrange
    let (statements, _program) = paused_with_threads().expect("the program is paused");
    let shell = &statements.debugging.shell;

    // Act
    let (listed, is_enabled) = (shell.state("debug.threads"), control(shell, THREAD_LIST)["isEnabled"].clone());
    shell.run(CONTINUE);
    let runs_on = statements.debugging.wait_for_session("running");
    let refused = failure(&run(shell, CHOOSE_THREAD, &[("thread", "3")])).to_owned();

    // Assert
    let expected = json!({"threads": [
        {"id": 1, "name": "Main Thread", "isCurrent": true, "isStopped": true},
        {"id": LEFT_WING, "name": "Left Wing", "isCurrent": false, "isStopped": false},
        {"id": 3, "isCurrent": false, "isStopped": false},
    ]});
    assert_eq!((listed, is_enabled, runs_on), (expected, json!(true), true));
    assert_eq!((shell.state("debug.threads"), thread_text(shell)), (json!({"threads": []}), json!("")));
    assert_eq!(control(shell, THREAD_LIST)["isEnabled"], json!(false));
    assert!(refused.contains("cannot run now"), "{refused}");
}

/// Covers DEBUGRUN-168: the choice of a thread makes its newest call with a source the current one and opens its file there, in the same pause; the next step
/// is one of that thread. The choice of the thread in which the program stopped shows its statement again.
#[test]
fn choose_thread_when_its_newest_call_has_no_source_should_show_the_first_one_that_has() {
    // Arrange
    let (statements, program) = paused_with_threads().expect("the program is paused");
    let debugging = &statements.debugging;
    let shell = &debugging.shell;
    let is_at_the_stop = wait_for_line(&statements, 7);

    // Act
    let outcome = run(shell, CHOOSE_THREAD, &[("thread", "90944")]);
    let shows_call = wait_for_line(&statements, 6);
    let (text, frame, session) = (thread_text(shell), control(shell, "debug.stack-frame-list")["text"].clone(), debugging.session());
    let back = run(shell, CHOOSE_THREAD, &[("thread", "1")]);
    let shows_stop = wait_for_line(&statements, 7);
    run(shell, CHOOSE_THREAD, &[("thread", "90944")]);
    let shows_call_again = wait_for_line(&statements, 6);
    shell.run(STEP_OVER);
    let step = program.wait_for_request(|request| matches!(request, AdapterRequest::StepOver { .. }));

    // Assert
    assert_eq!((is_at_the_stop, outcome, shows_call), (true, CommandOutcome::Completed, true), "{:?}", statements.caret());
    assert_eq!((text, frame), (json!("[90944] Left Wing"), json!("Shop.Cart.Total()")));
    assert_eq!((session["pauseCount"].clone(), session["pausedThread"].clone()), (json!(1), json!(1)));
    assert_eq!((back, shows_stop, shows_call_again), (CommandOutcome::Completed, true, true));
    assert_eq!(step, Some(AdapterRequest::StepOver { thread_id: DebuggedThreadId::new(LEFT_WING) }));
}

/// Covers DEBUGRUN-168: a thread that the program does not have, a word that is no number and no thread at all are refused with a reason.
#[test]
fn choose_thread_when_there_is_no_such_thread_should_say_so() {
    // Arrange
    let (statements, _program) = paused_with_threads().expect("the program is paused");
    let shell = &statements.debugging.shell;

    // Act
    let reasons = [Some("5"), Some("left"), None].map(|given| {
        let arguments = given.map(|thread| ("thread", thread));
        failure(&run(shell, CHOOSE_THREAD, arguments.as_ref().map_or(&[], slice::from_ref))).to_owned()
    });

    // Assert
    for (reason, part) in reasons.iter().zip(["number 5", "\"left\"", "thread"]) {
        assert!(reason.contains(part), "{reasons:?}");
    }
    assert_eq!(thread_text(shell), json!("[1] Main Thread"));
}

/// Covers DEBUGRUN-168: the list is as wide as its box and has a row for each thread. A click chooses the second one, and Escape closes the list and changes
/// nothing.
#[test]
fn thread_list_when_a_row_is_clicked_should_choose_that_thread() {
    // Arrange
    let (mut statements, _program) = paused_with_threads().expect("the program is paused");
    let mut window = statements.debugging.shell.open_window();
    window.run_until_parked();
    let is_open = |seen: &StatementShell| control(&seen.debugging.shell, THREAD_LIST)["isOpen"] == json!(true);

    // Act
    statements.debugging.shell.run(THREAD_LIST);
    window.run_until_parked();
    let opened = is_open(&statements);
    let drawn = ["debug-thread-box", "debug-toolbar-plain-panel", "debug-list-row-2"].map(|name| window.debug_bounds(name).expect("it is drawn"));
    window.simulate_keystrokes("down escape");
    window.run_until_parked();
    let (after_escape, text_after_escape) = (is_open(&statements), thread_text(&statements.debugging.shell));
    statements.debugging.shell.run(THREAD_LIST);
    window.run_until_parked();
    let row = window.debug_bounds("debug-list-row-1").expect("the row of the second thread is drawn");
    window.simulate_click(row.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    let [thread_box, panel, last_row] = drawn;
    assert!(opened && panel.size.width == thread_box.size.width, "{thread_box:?} {panel:?}");
    assert!(panel.contains(&last_row.center()) && panel.top() >= thread_box.center().y, "{last_row:?} {panel:?}");
    assert_eq!((after_escape, text_after_escape), (false, json!("[1] Main Thread")));
    assert_eq!((is_open(&statements), thread_text(&statements.debugging.shell)), (false, json!("[90944] Left Wing")));
}

/// Covers DEBUGRUN-168 with DEBUGRUN-082: an agent reads the names of threads only with the permission Read Program Output; without it, the numbers are there
/// and the state says what is withheld.
#[test]
fn threads_when_an_agent_reads_them_should_withhold_the_names_without_the_permission() {
    // Arrange
    let (statements, _program) = paused_with_threads().expect("the program is paused");
    let context = &statements.debugging.shell.context;
    let read_as_agent = |names_on: &[&'static str]| {
        let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
        let read = |app: &mut App| ["debug.threads", SECOND_ROW].map(|state| StateRegistry::read(app, state).unwrap_or_default());
        context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, read))
    };

    // Act
    let (withheld, allowed) = (read_as_agent(&[]), read_as_agent(&[READ_PROGRAM_OUTPUT.name]));

    // Assert
    let [threads, row] = &withheld;
    assert!(!threads.to_string().contains("Left Wing") && !row.to_string().contains("Main Thread"), "{threads} {row}");
    assert!(threads["withheld"].as_str().is_some_and(|reason| reason.contains(READ_PROGRAM_OUTPUT.name)), "{threads}");
    assert_eq!(threads["threads"][1]["id"], json!(LEFT_WING));
    assert!(row.to_string().contains("[1]"), "{row}");
    assert_eq!(allowed[0], statements.debugging.shell.state("debug.threads"));
}

/// Covers DEBUGRUN-168 with NOTDONE-006: the three buttons stand between the boxes Thread and Stack Frame, say that they are not implemented, and do nothing.
#[test]
fn thread_buttons_when_there_is_a_session_should_say_that_they_are_not_implemented() {
    // Arrange
    let (statements, _program) = paused_with_threads().expect("the program is paused");
    let shell = &statements.debugging.shell;
    let buttons = ["debug.flag-current-thread", "debug.show-flagged-threads", "debug.show-threads-of-program"];

    // Act
    let row = shell.state(SECOND_ROW);
    let outcomes = buttons.map(|command| shell.run(command));

    // Assert
    let commands: Vec<&str> = row.as_array().into_iter().flatten().filter_map(|item| item["command"].as_str()).collect();
    assert_eq!(commands, ["debug.process-list", THREAD_LIST, buttons[0], buttons[1], buttons[2], "debug.stack-frame-list"]);
    assert_eq!(buttons.map(|command| control(shell, command)["isImplemented"].clone()), [json!(false), json!(false), json!(false)]);
    assert!(outcomes.iter().all(|outcome| *outcome != CommandOutcome::Completed), "{outcomes:?}");
}
