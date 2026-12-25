//! Integration tests for what [`DebugService`] tells of the exception that the program is paused at, and for the note that a feature gives to the pause
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-060 and DEBUGRUN-125), with the shell and the fake debugger of the tests in `debug_service.rs`.

use std::{cell::RefCell, rc::Rc};

use rustide_commands::CommandId;
use rustide_user_interface::{DebugService, MarkNote};
use serde_json::{Value, json};

use crate::debug_service::DebuggedShell;

/// Returns what the fake debugger tells of an exception with the text `message` that nothing handles.
fn exception(message: &str) -> Value {
    json!({
        "breakMode": "unhandled", "description": "An unhandled exception", "exceptionId": "CLR/Shop.EmptyCartException",
        "details": {
            "evaluateName": "$exception", "formattedDescription": "**Shop.EmptyCartException**", "fullTypeName": "Shop.EmptyCartException",
            "message": message, "source": "Shop.App", "stackTrace": "   at Shop.App.Program.Main()", "typeName": "EmptyCartException"
        },
    })
}

/// Returns what the service tells of the exception now: its message, or why it is not known.
fn told(debugged: &DebuggedShell) -> Option<Result<Option<String>, String>> {
    debugged.command(|service, _| {
        let thrown = service.thrown_exception()?;
        Some(thrown.map(|exception| exception.details.message.clone()).map_err(ToOwned::to_owned))
    })
}

/// Returns a note that runs `command`.
fn note(command: &'static str) -> MarkNote {
    MarkNote { icon: "exception", tooltip: "An exception was thrown here.".into(), command: CommandId::new(command), popup: None }
}

/// Covers DEBUGRUN-060 and DEBUGRUN-125: the observers hear of the exception when the debugger has told it, and of the reason when it does not, which the
/// output "Debug" has too. What the debugger said of the pause is told beside it. Nothing of it is left when the program runs on.
#[test]
fn thrown_exception_when_the_debugger_tells_it_or_not_should_be_told_to_the_observers_until_the_program_runs_on() {
    let refused = "The debugger did not tell the exception: the thread is not paused at an exception";
    let cases =
        [(Some(exception("the cart is empty")), Ok(Some("the cart is empty".to_owned())), "the cart is empty"), (None, Err(refused.to_owned()), refused)];
    for (answer, expected, line) in cases {
        // Arrange
        let debugged = DebuggedShell::new().expect("the shell can be set up");
        if let Some(thrown) = answer {
            debugged.fake_adapter.set_exception(thrown);
        }
        let heard = Rc::new(RefCell::new(Vec::new()));
        let hearing = Rc::clone(&heard);
        let _subscription = debugged.shell.context.update(|app| {
            let service = DebugService::global(app);
            app.observe(&service, move |observed, observer_app| hearing.borrow_mut().push(observed.read(observer_app).thrown_exception().is_some()))
        });
        let program = debugged.begin_running(1).expect("the program runs");
        let before = told(&debugged);

        // Act
        program.pause_saying("exception", "Exception thrown");
        let is_heard = debugged.wait_until(|_| heard.borrow().last() == Some(&true));
        let (while_paused, pause_text) = (told(&debugged), debugged.command(|service, _| service.pause_text().map(ToOwned::to_owned)));
        let kind = debugged.wait_for_line(line);
        debugged.command(DebugService::resume).expect("the program is paused");
        let has_run_on = debugged.wait_for_state("running");
        let afterwards = (told(&debugged), debugged.command(|service, _| service.pause_text().map(ToOwned::to_owned)));

        // Assert
        assert_eq!((before, is_heard, while_paused), (None, true, Some(expected)), "{line}");
        assert_eq!((pause_text.as_deref(), kind.is_some()), (Some("Exception thrown"), true), "{line}");
        assert_eq!((has_run_on, afterwards), (true, (None, None)), "{line}");
    }
}

/// Covers DEBUGRUN-060: a feature gives the pause a note, which the observers are told when it changes and not when it is the same. It belongs to that pause
/// and is gone with it, and none is taken while the program is not paused.
#[test]
fn set_pause_note_when_the_program_is_paused_should_keep_it_until_the_pause_is_over() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let program = debugged.begin_running(1).expect("the program runs");
    let kept = || debugged.command(|service, _| service.pause_note().cloned());
    let give = |given: Option<MarkNote>| debugged.command(|service, context| service.set_pause_note(given, context));
    give(Some(note("test.early")));
    let while_running = kept();
    program.pause("breakpoint");
    let has_paused = debugged.wait_for_state("paused");
    debugged.shell.context.run_until_parked();
    let heard = Rc::new(RefCell::new(0));
    let hearing = Rc::clone(&heard);
    let _subscription = debugged.shell.context.update(|app| {
        let service = DebugService::global(app);
        app.observe(&service, move |_, _| *hearing.borrow_mut() += 1)
    });

    // Act
    give(Some(note("test.first")));
    let first = (kept(), *heard.borrow());
    give(Some(note("test.first")));
    let same = *heard.borrow();
    give(Some(note("test.second")));
    let second = (kept(), *heard.borrow());
    debugged.command(DebugService::resume).expect("the program is paused");
    let has_run_on = debugged.wait_for_state("running");

    // Assert
    assert_eq!((while_running, has_paused), (None, true));
    assert_eq!((first, same), ((Some(note("test.first")), 1), 1));
    assert_eq!(second, (Some(note("test.second")), 2));
    assert_eq!((has_run_on, kept()), (true, None));
}
