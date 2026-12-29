//! Integration tests for arguments and texts that make no sense: the box refuses them or finds nothing, and goes on.

use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::go_shell::{GO_TO_ALL, GO_TO_TEXT, GoShell, shop};

/// Covers GOTOALL-019.
#[test]
fn run_when_an_argument_is_wrong_should_fail_and_change_nothing() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_ALL, &[("text", "cart")]);
    let before = shell.go_to_all();

    for (command, arguments) in [
        ("go-to-all.set-filter", &[("filter", "Files")][..]),
        ("go-to-all.set-filter", &[]),
        ("go-to-all.set-scope", &[("scope", "")]),
        ("go-to-all.toggle-option", &[("option", "matchcase")]),
        ("go-to-all.select-row", &[("row", "4")]),
        ("go-to-all.select-row", &[("row", "-1")]),
        ("go-to-all.select-row", &[("row", "99999999999999999999999")]),
        ("go-to-all.select-next", &[("count", "-1")]),
        ("go-to-all.select-next", &[("count", "one")]),
        ("go-to-all.set-text", &[]),
    ] {
        // Act
        let outcome = shell.run(command, arguments);

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Completed), "{command} {arguments:?}: {outcome:?}");
        assert_eq!(shell.go_to_all(), before, "{command} {arguments:?}");
    }
}

/// Covers GOTOALL-019: the commands of an open box do nothing while it is closed.
#[test]
fn run_when_the_box_is_closed_should_be_disabled() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");

    for command in ["go-to-all.set-text", "go-to-all.select-next", "go-to-all.go", "go-to-all.toggle-preview", "go-to-all.close"] {
        // Act
        let outcome = shell.run(command, &[("text", "cart")]);

        // Assert
        assert!(!shell.is_enabled(command), "{command}");
        assert!(!matches!(outcome, CommandOutcome::Completed), "{command}: {outcome:?}");
    }
}

/// Covers GOTOALL-008: an expression that is not valid is said in the box, and the next text is searched again.
#[test]
fn set_text_when_the_expression_is_not_valid_should_say_so_and_go_on() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_TEXT, &[("text", "cart")]);
    shell.run("go-to-all.toggle-option", &[("option", "useRegularExpressions")]);

    // Act
    shell.run("go-to-all.set-text", &[("text", "x:cart(")]);

    // Assert
    let state = shell.go_to_all();
    assert_eq!((&state["rowCount"], state["message"].is_string()), (&json!(0), true), "{state}");
    shell.run("go-to-all.set-text", &[("text", "x:cart")]);
    let after = shell.go_to_all();
    assert_eq!((&after["rowCount"], after["message"].is_null()), (&json!(2), true), "{after}");
}

/// Texts of any length and with any characters find nothing here, without failing.
#[test]
fn set_text_when_the_text_is_unusual_should_find_nothing() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_ALL, &[("text", "cart")]);
    let long = "q".repeat(200_000);

    for text in ["\u{1f600}\u{301}", "\0", "q)(", "....", long.as_str(), "f:\n", "zzz:99999999999999999999"] {
        // Act
        shell.run("go-to-all.set-text", &[("text", text)]);

        // Assert
        let state = shell.go_to_all();
        assert_eq!((&state["isSearching"], &state["rowCount"]), (&json!(false), &json!(0)), "{} characters", text.len());
    }
}
