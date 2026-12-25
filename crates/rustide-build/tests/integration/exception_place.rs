//! Integration tests for where a pause at an exception is shown: the note of the pause at the next statement, or at the newest call with a source when code
//! without one threw (DEBUGRUN-060, DEBUGRUN-126), in the shell of the tests of the next statement. What the note holds is tested with the feature that gives
//! it.

use std::{fs, path::Path};

use gpui::VisualTestContext;
use rustide_commands::CommandId;
use rustide_user_interface::{DebugService, MarkNote};
use serde_json::{Value, json};

use crate::{
    debugging_shell::{CONTINUE, START, STOP_DEBUGGING},
    next_statement::{EIGHTH, SEVENTH, StatementShell, frame_at},
};

/// The debug selector of the icon of a note.
const NOTE: &str = "editor-mark-note";

/// Returns a call of code without a source, such as the framework's.
fn external() -> Value {
    frame_at(None, [0, 0, 0, 0])
}

/// Gives the pause a note, as the feature does that tells the exception.
fn give_note(shell: &StatementShell) {
    let note = MarkNote { icon: "error", tooltip: "thrown here".into(), command: CommandId::new("test.note"), popup: None };
    shell.debugging.shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.set_pause_note(Some(note), context)));
}

/// Returns the place of the current frame among the frames of the pause.
fn current_frame(shell: &StatementShell) -> Option<usize> {
    shell.debugging.shell.context.update(|app| DebugService::global(app).read(app).current_frame_index())
}

/// Waits until a note is drawn in `window`, or none when `is_there` is false, and returns whether that happened in time.
fn wait_for_note(shell: &StatementShell, window: &VisualTestContext, is_there: bool) -> bool {
    shell.debugging.shell.wait_until_shown(|_| {
        let mut drawn = window.clone();
        drawn.update(|shown, _| shown.refresh());
        drawn.run_until_parked();
        drawn.debug_bounds(NOTE).is_some() == is_there
    })
}

/// Covers DEBUGRUN-060: the note of the pause stands at the next statement, comes again with the document that is closed and opened, and goes when the program
/// runs on.
#[test]
fn pause_note_when_the_newest_call_has_a_source_should_stand_at_the_next_statement_until_the_program_runs_on() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let window = shell.debugging.shell.open_window();
    shell.set_place(SEVENTH);
    let program = shell.debugging.start_running().expect("the program runs");
    program.pause("exception");
    let is_marked = shell.wait_for(&shell.told(SEVENTH, true));
    let is_empty = wait_for_note(&shell, &window, false);

    // Act
    give_note(&shell);
    let is_noted = wait_for_note(&shell, &window, true);
    shell.run_on_cart("window.close-document");
    let is_closed = wait_for_note(&shell, &window, false);
    shell.run_on_cart("file.open-file");
    let is_noted_again = wait_for_note(&shell, &window, true);
    shell.debugging.shell.run(CONTINUE);
    let is_gone = wait_for_note(&shell, &window, false);

    // Assert
    assert_eq!((is_marked, is_empty, is_noted), (true, true, true));
    assert_eq!((is_closed, is_noted_again, is_gone), (true, true, true));
}

/// Covers DEBUGRUN-126: when code without a source threw, the newest call with a source becomes the current one, with the caret at it and the note behind it.
/// It does so once: another call that the user chooses stays, and takes the note away until the first one is chosen again.
#[test]
fn pause_at_an_exception_when_the_newest_calls_have_no_source_should_choose_the_first_with_one_and_note_it() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let window = shell.debugging.shell.open_window();
    let frames = vec![external(), external(), frame_at(Some(&shell.cart), SEVENTH), frame_at(Some(&shell.cart), EIGHTH)];
    shell.debugging.fake_adapter.set_frames(frames);
    let program = shell.debugging.start_running().expect("the program runs");
    let choose = |waiting: &StatementShell, index: usize| {
        let chosen =
            waiting.debugging.shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.choose_frame(index, context)));
        waiting.debugging.shell.settle();
        chosen
    };

    // Act
    program.pause("exception");
    let is_shown = shell.debugging.shell.wait_until_shown(|_| shell.caret() == Some((shell.cart.clone(), 6, 8)));
    let at_first = current_frame(&shell);
    give_note(&shell);
    let is_noted = wait_for_note(&shell, &window, true);
    let other = choose(&shell, 3);
    let is_away = wait_for_note(&shell, &window, false);
    let stays = current_frame(&shell);
    let back = choose(&shell, 2);
    let is_noted_again = wait_for_note(&shell, &window, true);

    // Assert
    assert_eq!((is_shown, at_first, is_noted), (true, Some(2), true));
    assert_eq!((other, is_away, stays), (Ok(()), true, Some(3)));
    assert_eq!((back, is_noted_again), (Ok(()), true));
}

/// Covers DEBUGRUN-129, DEBUGRUN-060 and DEBUGRUN-126: when the debugger lists calls out of the text of the exception first, the statement that threw is the
/// next statement all the same, and below code without a source the call becomes the current one.
#[test]
fn pause_at_an_exception_when_the_first_calls_come_from_its_text_should_show_the_call_of_the_stopped_program() {
    for (external_count, expected) in [(2, 0), (4, 2)] {
        // Arrange
        let mut shell = StatementShell::new().expect("the shell can be set up");
        let window = shell.debugging.shell.open_window();
        let stopped = (0..external_count).map(|_| external()).chain([frame_at(Some(&shell.cart), SEVENTH), frame_at(Some(&shell.cart), EIGHTH)]);
        shell.debugging.fake_adapter.set_frames(stopped.collect());
        let from_text = |line: u32| {
            let mut call = frame_at(Some(&shell.cart), [line, 0, line, 0]);
            call["moduleId"] = json!("");
            call
        };
        shell.debugging.fake_adapter.set_frames_from_text(vec![from_text(7), from_text(8), from_text(9)]);
        let program = shell.debugging.start_running().expect("the program runs");

        // Act
        program.pause("exception");
        let is_shown = shell.debugging.shell.wait_until_shown(|_| shell.caret() == Some((shell.cart.clone(), 6, 8)));
        give_note(&shell);
        let is_noted = wait_for_note(&shell, &window, true);

        // Assert
        assert_eq!((is_shown, current_frame(&shell), is_noted), (true, Some(expected), true), "{external_count} calls without a source");
    }
}

/// Covers DEBUGRUN-126: each pause at an exception chooses again, also the first one of a later session, whose number is the same.
#[test]
fn pause_at_an_exception_when_it_is_that_of_another_session_should_choose_a_call_again() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.debugging.fake_adapter.set_frames(vec![external(), frame_at(Some(&shell.cart), SEVENTH)]);

    for session in 1..=2 {
        // Act
        let program = shell.debugging.start_running().expect("the program runs");
        program.pause("exception");
        let is_chosen = shell.debugging.shell.wait_until_shown(|_| current_frame(&shell) == Some(1));
        shell.debugging.shell.run(STOP_DEBUGGING);
        let has_ended = shell.debugging.wait_for_session("stopped");

        // Assert
        assert_eq!((is_chosen, has_ended), (true, true), "session {session}");
    }
}

/// Covers DEBUGRUN-126: a pause of another kind, and one at an exception in which no call has a source, choose none.
#[test]
fn pause_when_it_is_no_exception_or_no_call_has_a_source_should_choose_no_call() {
    for (reason, has_source) in [("breakpoint", true), ("exception", false)] {
        // Arrange
        let shell = StatementShell::new().expect("the shell can be set up");
        let called = if has_source { frame_at(Some(&shell.cart), SEVENTH) } else { external() };
        shell.debugging.fake_adapter.set_frames(vec![external(), called]);
        let program = shell.debugging.start_running().expect("the program runs");

        // Act
        program.pause(reason);
        let is_told = !shell.wait_for_reason().is_empty();
        shell.debugging.shell.settle();

        // Assert
        assert_eq!((is_told, current_frame(&shell), shell.caret()), (true, Some(0), None), "{reason}");
    }
}

/// Covers DEBUGRUN-126 with DEBUGRUN-081: for an agent that let the program run, a file outside its folders is not opened.
#[test]
fn pause_at_an_exception_when_an_agent_started_the_program_should_open_no_file_that_is_closed_to_it() {
    // Arrange
    let elsewhere = tempfile::tempdir().expect("a folder can be made");
    let closed = elsewhere.path().join("Order.cs");
    fs::write(&closed, "void Pay()\n{\n    cart.Total();\n}\n").expect("the file can be written");
    let shell = StatementShell::new().expect("the shell can be set up");
    shell.debugging.fake_adapter.set_frames(vec![external(), frame_at(Some(&closed), [3, 5, 3, 18])]);
    // The permission is asked again when the build has ended and the program starts (MCPOPTIONS-066).
    shell.debugging.let_agents_run_programs();
    let starting = shell.debugging.run_as_allowed_agent(START);
    let program = shell.debugging.finish_start(&starting).expect("the agent starts the program");
    assert!(shell.debugging.wait_for_session("running"), "{}", shell.debugging.session());

    // Act
    program.pause("exception");
    let is_refused = shell.debugging.shell.wait_until_shown(|waiting| waiting.status_bar().contains("Order.cs, which cannot be opened"));

    // Assert
    assert!(is_refused, "{}", shell.debugging.shell.status_bar());
    assert!(!is_open(&shell, &closed), "the file is open");
}

/// Returns whether a document of the file at `path` is open.
fn is_open(shell: &StatementShell, path: &Path) -> bool {
    let documents = shell.debugging.shell.state("shell.documents");
    let listed = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    listed.iter().any(|document| document.get("path") == Some(&json!(path.to_string_lossy())))
}
