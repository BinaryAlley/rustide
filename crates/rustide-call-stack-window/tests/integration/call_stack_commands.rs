//! Integration tests for the commands of the Call Stack without a window (DEBUGRUN-112 to DEBUGRUN-115).

use rustide_call_stack_window::CALL_STACK_WINDOW;
use rustide_commands::CommandOutcome;
use rustide_user_interface::ToolWindowId;
use serde_json::{Value, json};

use crate::call_stack_shell::{CallStackShell, FRAMES, external, failure, frame};

/// The command that makes a frame the current one.
const SET_CURRENT: &str = "debug.set-current-frame";

/// The command that selects a row.
const SELECT: &str = "call-stack.select-row";

/// Covers DEBUGRUN-112 and DEBUGRUN-113: a frame that is not there, one without a source and an argument that is none are refused with a reason in the status
/// bar, and the current frame stays.
#[test]
fn set_current_frame_when_the_frame_cannot_be_the_current_one_should_be_refused() {
    // Arrange
    let frames = vec![frame("Total()", "Cart.cs", 5), external("Start()"), frame("Main()", "Cart.cs", 9)];
    let (shell, _program) = CallStackShell::paused_with(frames).expect("the program pauses");
    let chosen = shell.run(SET_CURRENT, &[("frame", "3")]);
    let before = shell.state(FRAMES);

    for (arguments, words) in [
        (&[("frame", "2")][..], "source"),
        (&[("frame", "4")], "4"),
        (&[("frame", "0")], "0"),
        (&[("frame", "18446744073709551616")], "18446744073709551616"),
        (&[("frame", "-1")], "-1"),
        (&[], "missing"),
    ] {
        // Act
        let outcome = shell.run(SET_CURRENT, arguments);

        // Assert
        assert!(failure(&outcome).contains(words), "{arguments:?}: {outcome:?}");
        assert_eq!(shell.status_bar(), failure(&outcome), "{arguments:?}");
        assert_eq!(shell.state(FRAMES), before, "{arguments:?}");
    }
    assert_eq!((chosen, shell.current()), (CommandOutcome::Completed, Some(3)));
}

/// Covers DEBUGRUN-112 and DEBUGRUN-114: without a pause, and when the debugger did not list the frames, there is no frame to choose or select.
#[test]
fn frame_commands_when_there_are_no_frames_should_be_refused() {
    // Arrange
    let shell = CallStackShell::new().expect("the shell can be set up");
    shell.fake_adapter.refuse("stackTrace", "no");
    let refused = |of: &CallStackShell| [SET_CURRENT, SELECT].map(|command| !failure(&of.run(command, &[("frame", "1")])).is_empty());

    // Act
    let without_a_session = refused(&shell);
    let program = shell.begin().expect("the program runs");
    let while_running = refused(&shell);
    shell.pause(&program).expect("the program pauses");
    let without_frames = refused(&shell);

    // Assert
    assert_eq!([without_a_session, while_running, without_frames], [[true, true]; 3]);
}

/// Covers DEBUGRUN-111 and DEBUGRUN-115: the parts of a later stage say that they are not implemented, and no command needs a permission.
#[test]
fn commands_of_a_later_stage_when_run_should_say_that_they_are_not_implemented() {
    // Arrange
    let shell = CallStackShell::new().expect("the shell can be set up");

    for command in ["call-stack.search", "call-stack.find-previous", "call-stack.find-next", "call-stack.view-all-threads"] {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{command}: {outcome:?}");
    }
}

/// Covers DEBUGRUN-110: the window is closed until something opens it, under the id that a session opens.
#[test]
fn window_when_registered_should_be_closed_until_it_is_shown() {
    // Arrange
    let shell = CallStackShell::new().expect("the shell can be set up");
    let is_open = |of: &CallStackShell| {
        let state = of.state("shell.docking");
        let windows = state.get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
        windows.iter().any(|window| window.get("id") == Some(&json!("call-stack")) && window.get("isOpen") == Some(&json!(true)))
    };
    let before = is_open(&shell);

    // Act
    let shown = shell.run("view.call-stack", &[]);

    // Assert
    assert_eq!((CALL_STACK_WINDOW, before, shown, is_open(&shell)), (ToolWindowId::new("call-stack"), false, CommandOutcome::Completed, true));
}
