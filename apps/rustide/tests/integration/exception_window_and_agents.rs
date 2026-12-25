//! Integration tests for the window at an exception in the whole workbench: at the statement in the text editor, with the keyboard and the mouse, and as an
//! agent reads and runs it (specs/debugger/running-and-stepping.md, DEBUGRUN-060 to DEBUGRUN-062 and DEBUGRUN-125 to DEBUGRUN-128; AGENTS.md rules 61 to 63).

use gpui::{Modifiers, VisualTestContext};
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::READ_PROGRAM_OUTPUT;
use serde_json::{Value, json};

use crate::debug_limits_shell::{AGENT, DebugLimitsShell, INSIDE};

/// The state of the window.
const EXCEPTION: &str = "debug.exception";

/// The debug selector of the window.
const WINDOW: &str = "exception-window";

/// Opens the workbench with its main window and a program that is paused at the statement `Nail();` at an exception whose type, message, module and stack trace
/// hold a word that no other text has. The program paused because the type is checked.
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn throwing_shell() -> Result<(DebugLimitsShell, VisualTestContext, FakeDebuggedProgram), String> {
    let (shell, program) = DebugLimitsShell::paused_at("work/Pier.cs", 5, "breakpoint")?;
    let window = shell.open_window().ok_or("the main window does not open")?;
    shell.fake_adapter.set_exception(json!({
        "breakMode": "always", "description": "Walrus", "exceptionId": "CLR/Walrus",
        "details": {
            "evaluateName": "$exception", "formattedDescription": "Walrus", "fullTypeName": "Pier.WalrusException", "message": "a walrus is on the pier",
            "source": "Walrus", "stackTrace": "   at Walrus.Main()", "typeName": "WalrusException"
        },
    }));
    shell.lead_to("work/Pier.cs", 6);
    program.pause_saying("exception", "Exception thrown: 'Pier.WalrusException'");
    let is_told = shell.wait_until(|waiting| waiting.state(EXCEPTION).get("isWindowOpen") == Some(&json!(true)));
    if is_told { Ok((shell, window, program)) } else { Err(shell.state(EXCEPTION).to_string()) }
}

/// Covers DEBUGRUN-060 and DEBUGRUN-061: the window stands at the marked statement; Esc in the text closes it, and a click on the red mark opens it again. The
/// caret stays where it is.
#[test]
fn window_when_the_program_is_paused_at_an_exception_should_close_with_escape_and_open_with_the_mark() {
    // Arrange
    let (shell, mut window, _program) = throwing_shell().expect("the program pauses");
    let is_open = |waiting: &DebugLimitsShell| waiting.state(EXCEPTION).get("isWindowOpen").and_then(Value::as_bool);

    // Act
    let at_first = (window.debug_bounds("editor-mark-note"), window.debug_bounds(WINDOW));
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    let after_escape = (is_open(&shell), window.debug_bounds(WINDOW).is_some());
    let mark = window.debug_bounds("editor-mark-note").expect("the mark is drawn");
    window.simulate_click(mark.center(), Modifiers::none());
    window.run_until_parked();
    let after_click = (is_open(&shell), window.debug_bounds(WINDOW).is_some());

    // Assert
    let (icon, drawn) = (at_first.0.expect("the mark is drawn"), at_first.1.expect("the window is drawn"));
    assert!(drawn.top() > icon.bottom() || drawn.bottom() < icon.top(), "{icon:?}, {drawn:?}");
    assert_eq!((after_escape, after_click), ((Some(false), false), (Some(true), true)));
    assert_eq!(shell.active_file(), INSIDE);
}

/// Covers DEBUGRUN-127 and DEBUGRUN-128 with DEBUGRUN-082: without the permission to read, no state tells an agent a word of the exception, whether the window
/// is open or not, and what an agent does then brings none to light. With the permission it reads what a person sees.
#[test]
fn states_when_an_agent_may_not_read_the_program_should_hold_no_word_of_the_exception() {
    // Arrange
    let (shell, _window, _program) = throwing_shell().expect("the program pauses");

    // Act
    let while_open = shell.states_telling_an_agent("walrus");
    let refused = ["exception-window.copy-details", "exception-window.toggle-settings", "exception-window.toggle-break-when-thrown"]
        .map(|id| shell.run_as_an_agent(&[], id, &[]));
    let hiding = ["exception-window.toggle-pin", "exception-window.close"].map(|id| shell.run_as_an_agent(&[], id, &[]));
    let while_closed = shell.states_telling_an_agent("walrus");
    let withheld = shell.state_for(AGENT, EXCEPTION);
    let copying = shell.run_as_an_agent(&[READ_PROGRAM_OUTPUT.name], "exception-window.copy-details", &[]);
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();

    // Assert
    assert_eq!((while_open, while_closed), (Vec::<&str>::new(), Vec::<&str>::new()));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.contains("alrus"))), "{refused:?}");
    assert_eq!(hiding, [const { CommandOutcome::Completed }; 2]);
    assert!(withheld.get("withheld").is_some() && withheld.get("areSettingsOpen").is_none(), "{withheld}");
    assert_eq!((copying, copied.contains("Walrus.Main()")), (CommandOutcome::Completed, true), "{copied}");
}
