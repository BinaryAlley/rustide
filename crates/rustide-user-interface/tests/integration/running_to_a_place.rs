//! Integration tests for [`DebugService::run_to`] and [`DebugService::begin_to`], and for [`PlaceStarter`] (DEBUGRUN-120).

use std::rc::Rc;

use gpui::TestAppContext;
use rustide_user_interface::{DebugService, DebugServiceError, PlaceStarter, RegistrationError, RunPlace, register_place_starter};
use rustide_workspace::SourcePosition;
use serde_json::json;

use crate::{
    breakpoint_service::{BreakpointShell, told_lines},
    debug_service::start,
};

/// Covers DEBUGRUN-120: a program runs to a place from its start and from a pause, by the lines of the program that was started. The pause there is told as one
/// of a step, and the list of breakpoints stays empty.
#[test]
fn begin_to_and_run_to_when_the_text_was_edited_should_pause_at_the_lines_of_the_program() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.shell().open("Cart.txt");
    let place = |line| RunPlace { path: path.clone(), start: SourcePosition { line, column: Some(9) }, is_forced: false };
    let source = json!({"name": "Cart.txt", "path": path.to_string_lossy()});
    shell.debugged.fake_adapter.set_frames(vec![json!({"id": 1, "name": "Shop.Cart.Add()", "line": 5, "column": 9, "source": source})]);
    let beginning = start(&shell.debugged.fake_adapter, 1, false);

    // Act
    let begun = shell.debugged.command(|service, context| service.begin_to(beginning, &place(5), context));
    let is_running = shell.debugged.wait_for_state("running");
    let program = shell.debugged.fake_adapter.next_program().expect("the debugger was started");
    program.pause("breakpoint");
    let has_paused = shell.debugged.wait_for_state("paused");
    let paused = shell.debugged.session();
    shell.shell().insert_lines(&path, 0, 2);
    let asked = shell.debugged.command(|service, context| service.run_to(&place(9), context));
    let is_told = shell.debugged.wait_until(|_| told_lines(&program).len() == 3);

    // Assert
    assert_eq!((begun, is_running, has_paused, asked, is_told), (Ok(()), true, true, Ok(()), true), "the session: {paused}");
    assert_eq!((paused.get("pauseReason"), paused.get("pauseCount")), (Some(&json!("step")), Some(&json!(1))));
    assert_eq!(told_lines(&program), [vec![5], Vec::new(), vec![7]]);
    assert_eq!(shell.list(), []);
}

/// Covers DEBUGRUN-120: without a session there is no program to run to a place.
#[test]
fn run_to_when_there_is_no_session_should_fail() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let place = RunPlace { path: shell.settings.path().join("Cart.txt"), start: SourcePosition { line: 5, column: Some(9) }, is_forced: false };

    // Act
    let asked = shell.debugged.command(|service: &mut DebugService, context| service.run_to(&place, context));

    // Assert
    assert_eq!(asked, Err(DebugServiceError::NoSession));
    assert_eq!(shell.debugged.fake_adapter.start_count(), 0);
}

/// The contract of [`PlaceStarter`]: there is none until a feature registers one, and a second one is refused and leaves the first.
#[test]
fn register_place_starter_when_there_is_one_should_refuse_and_keep_the_first() {
    // Arrange
    let context = TestAppContext::single();
    let starter = |number| PlaceStarter { can_start: Rc::new(|_| true), check: Rc::new(|_| Ok(())), start: Rc::new(move |_, _| Ok(number)) };
    let place = RunPlace { path: "Cart.txt".into(), start: SourcePosition { line: 5, column: None }, is_forced: false };

    // Act
    let before = context.read(|app| PlaceStarter::of(app).is_some());
    let first = context.update(|app| register_place_starter(app, starter(1)));
    let second = context.update(|app| register_place_starter(app, starter(2)));
    let answer = context.update(|app| PlaceStarter::of(app).map(|registered| (registered.start)(place, app)));

    // Assert
    assert_eq!((before, first, second), (false, Ok(()), Err(RegistrationError::PlaceStarterTaken)));
    assert_eq!(answer, Some(Ok(1)));
}
