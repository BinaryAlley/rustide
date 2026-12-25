//! Integration tests for the menu of the empty margin and the commands that insert a breakpoint with a setting (BREAKPOINT-100, BREAKPOINT-104).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::breakpoints_shell::BreakpointsShell;

/// The commands, each with whether it opens the box.
const INSERTING: [(&str, bool); 4] = [
    ("debug.insert-conditional-breakpoint", true),
    ("debug.insert-tracepoint", true),
    ("debug.insert-temporary-breakpoint", false),
    ("debug.insert-dependent-breakpoint", true),
];

/// Returns the shell with its file open.
fn shell_with_cart() -> Result<BreakpointsShell, String> {
    let shell = BreakpointsShell::new()?;
    shell.open_cart();
    Ok(shell)
}

/// Returns the open box, or null when there is none.
fn open_box(shell: &BreakpointsShell) -> Value {
    shell.state("debug.breakpoint-settings").pointer("/boxes/0").cloned().unwrap_or_default()
}

/// Covers BREAKPOINT-100: each command sets a breakpoint, and all but the temporary one open its box with what makes it that breakpoint.
#[test]
fn insert_when_a_line_has_no_breakpoint_should_set_one_and_open_its_box() {
    for (command, opens_box) in INSERTING {
        // Arrange
        let shell = shell_with_cart().expect("the shell can be set up");

        // Act
        let outcome = shell.run_at(command, &shell.cart(), 5);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}, status: {}", shell.status());
        assert_eq!(shell.lines(), [(5, true)], "{command}");
        let shown = open_box(&shell);
        assert_eq!(shown != Value::Null, opens_box, "{command}: {shown}");
        let is_once_hit = shell.breakpoints().first().is_some_and(|entry| entry.get("isDisabledOnceHit") == Some(&json!(true)));
        assert_eq!(is_once_hit, command == "debug.insert-temporary-breakpoint", "{command}");
        let is_editing = |place: &str| shown.pointer(place) == Some(&json!(true));
        let edited = [is_editing("/conditions/0/isEditing"), is_editing("/message/isEditing"), is_editing("/isWaiting")];
        let expected = ["debug.insert-conditional-breakpoint", "debug.insert-tracepoint", "debug.insert-dependent-breakpoint"].map(|name| name == command);
        assert_eq!(edited, expected, "{command}: {shown}");
    }
}

/// Covers BREAKPOINT-100: closing the box without anything in it leaves a plain breakpoint.
#[test]
fn insert_when_the_box_is_closed_with_nothing_in_it_should_leave_a_plain_breakpoint() {
    for (command, _) in INSERTING.into_iter().filter(|(_, opens_box)| *opens_box) {
        // Arrange
        let shell = shell_with_cart().expect("the shell can be set up");
        shell.run_at(command, &shell.cart(), 5);

        // Act
        shell.run("debug.close-breakpoint-settings", &[]);

        // Assert
        let entry = shell.breakpoints().into_iter().next().unwrap_or_default();
        let settings = ["expression", "message", "waitsFor", "isDisabledOnceHit"].map(|name| entry.get(name).is_some());
        assert_eq!((open_box(&shell), settings), (Value::Null, [false; 4]), "{command}: {entry}");
        assert_eq!(shell.lines(), [(5, true)], "{command}");
    }
}

/// Covers BREAKPOINT-100: a breakpoint that is there already is changed, and keeps what it has.
#[test]
fn insert_when_a_breakpoint_is_there_should_change_that_one() {
    // Arrange
    let shell = shell_with_cart().expect("the shell can be set up");
    let cart = shell.cart().to_string_lossy().into_owned();
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);
    shell.run("debug.set-breakpoint-conditions", &[("file", &cart), ("line", "5"), ("expression", "isFull")]);

    // Act
    shell.run_at("debug.insert-temporary-breakpoint", &shell.cart(), 5);
    shell.run_at("debug.insert-tracepoint", &shell.cart(), 5);

    // Assert
    let entry = shell.breakpoints().into_iter().next().unwrap_or_default();
    assert_eq!(shell.lines().len(), 1);
    assert_eq!((entry.get("expression"), entry.get("isDisabledOnceHit")), (Some(&json!("isFull")), Some(&json!(true))));
    assert_eq!(open_box(&shell).pointer("/message/isEditing"), Some(&json!(true)));
}

/// Covers BREAKPOINT-053 and BREAKPOINT-100: a line that the file does not have gets no breakpoint, and the user is told.
#[test]
fn insert_when_the_line_is_not_there_should_say_so() {
    for (command, _) in INSERTING {
        // Arrange
        let shell = shell_with_cart().expect("the shell can be set up");

        // Act
        let outcome = shell.run_at(command, &shell.cart(), 400);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("400")), "{command}: {outcome:?}");
        assert_eq!((shell.lines(), open_box(&shell)), (Vec::new(), Value::Null), "{command}");
    }
}

/// Covers BREAKPOINT-088 and BREAKPOINT-104: the commands need nothing of an agent, except where a breakpoint is there that runs code: that one becomes a
/// temporary one only with the permission.
#[test]
fn insert_when_an_agent_runs_it_should_need_nothing_but_for_a_breakpoint_that_runs_code() {
    for (command, _) in INSERTING {
        // Arrange
        let shell = shell_with_cart().expect("the shell can be set up");
        let place = [("file", shell.cart().to_string_lossy().into_owned()), ("line", "5".to_owned())];
        let place = place.each_ref().map(|(name, value)| (*name, value.as_str()));

        // Act
        let outcome = shell.run_as_agent(&[], command, &place);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}, status: {}", shell.status());
        assert_eq!(shell.lines(), [(5, true)], "{command}");
    }

    // Arrange
    let shell = shell_with_cart().expect("the shell can be set up");
    let cart = shell.cart().to_string_lossy().into_owned();
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);
    shell.run("debug.set-breakpoint-action", &[("file", &cart), ("line", "5"), ("message", "here")]);

    // Act
    shell.run_as_agent(&[], "debug.insert-temporary-breakpoint", &[("file", &cart), ("line", "5")]);

    // Assert
    assert_eq!(shell.breakpoints().first().and_then(|entry| entry.get("isDisabledOnceHit").cloned()), None);
    assert!(shell.status().contains("Run Programs"), "status: {}", shell.status());
}
