//! Integration tests for the commands of the Call Stack without a window (DEBUGRUN-112 to DEBUGRUN-115, DEBUGRUN-118).

use rustide_call_stack_window::CALL_STACK_WINDOW;
use rustide_commands::CommandOutcome;
use rustide_user_interface::ToolWindowId;
use serde_json::{Value, json};

use crate::call_stack_shell::{CallStackShell, FRAMES, WINDOW, external, failure, frame};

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

/// Covers DEBUGRUN-111 and DEBUGRUN-115: the parts of a later stage say that they are not implemented.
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

/// Covers DEBUGRUN-114, DEBUGRUN-115 and DEBUGRUN-118: Select All takes every frame but not the row that says how many are not listed, and Copy puts a line for
/// each selected row on the clipboard, in the order of the list and not in that of the selecting.
#[test]
fn copy_when_rows_are_selected_should_put_them_on_the_clipboard_in_their_order() {
    // Arrange
    let mut frames = vec![frame("Total()", "Cart.cs", 5), external("Start()"), frame("Apply()", "Rules.fs", 7)];
    frames.extend((0..1_000).map(|_| frame("Again()", "Cart.cs", 8)));
    let (shell, _program) = CallStackShell::paused_with(frames).expect("the program pauses");

    // Act
    let all = shell.run("call-stack.select-all", &[]);
    shell.run("call-stack.copy", &[]);
    let whole = shell.clipboard();
    shell.run(SELECT, &[("frame", "3")]);
    shell.run(SELECT, &[("frame", "1"), ("selection", "toggle")]);
    shell.run(SELECT, &[("frame", "2"), ("selection", "toggle")]);
    let copied = shell.run("call-stack.copy", &[]);

    // Assert
    assert_eq!((all, copied), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!((whole.lines().count(), whole.lines().last()), (1_000, Some("Again() Line 8\tC#")));
    assert_eq!(shell.clipboard(), "Total() Line 5\tC#\n[External Code]\t\nApply() Line 7\tF#");
}

/// Covers DEBUGRUN-114 and DEBUGRUN-115: a way to select that does not exist is refused with those that do, and nothing changes.
#[test]
fn select_row_when_the_selection_is_unknown_should_be_refused() {
    // Arrange
    let (shell, _program) = CallStackShell::paused_with(vec![frame("Total()", "Cart.cs", 5), frame("Main()", "Cart.cs", 9)]).expect("the program pauses");
    shell.run(SELECT, &[("frame", "1")]);

    // Act
    let refused = shell.run(SELECT, &[("frame", "2"), ("selection", "all")]);
    shell.run("call-stack.copy", &[]);

    // Assert
    let message = failure(&refused);
    assert!(["only", "toggle", "range", "all"].iter().all(|word| message.contains(word)), "{refused:?}");
    assert_eq!(shell.clipboard(), "Total() Line 5\tC#");
}

/// Covers DEBUGRUN-118 with DEBUGRUN-113: Switch To Frame takes the row that was selected last, says for external code that there is no source, and is disabled
/// as Copy is while no row is selected.
#[test]
fn switch_to_frame_when_run_should_act_on_the_row_that_was_selected_last() {
    // Arrange
    let frames = vec![frame("Total()", "Cart.cs", 5), external("Start()"), frame("Main()", "Cart.cs", 9)];
    let (shell, _program) = CallStackShell::paused_with(frames).expect("the program pauses");
    let enabled = |of: &CallStackShell| {
        let state = of.state(WINDOW);
        [0, 3].map(|row| state.pointer(&format!("/contextMenu/{row}/isEnabled")).cloned())
    };
    let before = (enabled(&shell), ["call-stack.copy", "call-stack.switch-to-frame"].map(|command| failure(&shell.run(command, &[])).is_empty()));

    // Act
    shell.run(SELECT, &[("frame", "1")]);
    shell.run(SELECT, &[("frame", "3"), ("selection", "toggle")]);
    let with_rows = enabled(&shell);
    let switched = (shell.run("call-stack.switch-to-frame", &[]), shell.current());
    shell.run(SELECT, &[("frame", "2")]);
    let external_code = shell.run("call-stack.switch-to-frame", &[]);

    // Assert
    assert_eq!(before, ([Some(json!(false)), Some(json!(false))], [false, false]));
    assert_eq!(with_rows, [Some(json!(true)), Some(json!(true))]);
    assert_eq!(switched, (CommandOutcome::Completed, Some(3)));
    assert!(failure(&external_code).contains("knows no source"), "{external_code:?}");
    assert_eq!((shell.current(), shell.clipboard()), (Some(3), String::new()));
}
