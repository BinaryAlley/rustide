//! Integration tests for the commands for the breakpoints of a line (BREAKPOINT-002, BREAKPOINT-003, BREAKPOINT-050, BREAKPOINT-053, BREAKPOINT-056).

use rustide_commands::{CommandOrigin, CommandOutcome};
use serde_json::json;

use crate::breakpoints_shell::{BreakpointsShell, CART};

/// Sets a breakpoint on a line, or removes the ones there.
const TOGGLE: &str = "debug.toggle-breakpoint";
/// Sets a breakpoint on a line.
const SET: &str = "debug.set-breakpoint";
/// Removes the breakpoints of a line.
const REMOVE: &str = "debug.remove-breakpoint";
/// Switches the breakpoints of a line on.
const ENABLE: &str = "debug.enable-breakpoint";
/// Switches the breakpoints of a line off.
const DISABLE: &str = "debug.disable-breakpoint";
/// Switches the breakpoints of a line off, or on when all are off.
const SWITCH: &str = "debug.switch-breakpoint";

/// Covers BREAKPOINT-003, BREAKPOINT-050 and BREAKPOINT-056: a breakpoint is set in a file that no editor shows, at the statement of the line or the next one,
/// and the state tells its place. Setting it once more changes nothing.
#[test]
fn set_when_a_file_and_a_line_are_given_should_set_it_at_the_statement() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let cart = shell.cart();

    // Act
    let outcomes = [5, 6, 3, 5].map(|line| shell.run_at(SET, &cart, line));

    // Assert
    assert_eq!(outcomes, [const { CommandOutcome::Completed }; 4], "status: {}", shell.status());
    assert_eq!(shell.lines(), [(4, true), (5, true), (7, true)]);
    let entry = json!({ "file": cart.to_string_lossy(), "line": 5, "character": 9, "isEnabled": true, "binding": "none", "hits": 0 });
    assert_eq!(shell.breakpoints().get(1), Some(&entry));
}

/// Covers BREAKPOINT-053: when there is no statement, no such line, no such file or no language that knows, nothing is set and the user is told.
#[test]
fn set_when_no_statement_can_be_found_should_say_why() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let notes = shell.files.write("Shop/notes.txt", "one;\n");
    let missing = shell.files.path("Shop/Missing.cs");
    let cases = [(shell.cart(), 11, "no statement"), (shell.cart(), 400, "no line 400"), (missing, 1, "does not exist"), (notes, 1, "does not know")];

    for (path, line, reason) in cases {
        // Act
        shell.run_at(SET, &path, line);

        // Assert
        assert!(shell.status().contains(reason), "path: {}, line: {line}, status: {}", path.display(), shell.status());
        assert_eq!(shell.lines(), []);
    }
}

/// Covers BREAKPOINT-053: the file and the line go together, the line is a number from one on, and the path is absolute.
#[test]
fn commands_when_the_arguments_make_no_sense_should_fail() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let cart = shell.cart().to_string_lossy().into_owned();
    let cases: [&[(&str, &str)]; 7] = [
        &[],
        &[("file", &cart)],
        &[("line", "5")],
        &[("file", &cart), ("line", "0")],
        &[("file", &cart), ("line", "-3")],
        &[("file", &cart), ("line", "99999999999")],
        &[("file", "Cart.cs"), ("line", "5")],
    ];

    for command in [TOGGLE, SET, REMOVE, ENABLE, DISABLE, SWITCH] {
        for arguments in cases {
            // Act
            let outcome = shell.run(command, arguments);

            // Assert
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} {arguments:?}: {outcome:?}");
            assert_eq!(shell.lines(), []);
        }
    }
}

/// Covers BREAKPOINT-002: without arguments the command acts at the caret, sets and removes, also from the line above the statement.
#[test]
fn toggle_when_the_caret_is_on_a_line_should_set_and_remove_there() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let before = shell.offers(TOGGLE).0;
    shell.open_cart();

    for caret in ["unt();", "    count();", "\n        total"] {
        shell.put_caret(caret);

        // Act
        shell.run(TOGGLE, &[]);
        let set = shell.lines();
        shell.run(TOGGLE, &[]);

        // Assert
        assert_eq!(set.len(), 1, "caret: {caret:?}, status: {}", shell.status());
        assert_eq!(shell.lines(), [], "caret: {caret:?}");
    }
    assert_eq!((before, shell.offers(TOGGLE).0), (false, true), "it needs a caret");
}

/// Covers BREAKPOINT-050 and BREAKPOINT-053: the breakpoints that begin on a line are switched and removed, and the commands fail where none begins.
#[test]
fn change_when_a_breakpoint_begins_on_the_line_should_switch_and_remove_it() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let cart = shell.cart();
    shell.run_at(SET, &cart, 5);
    let steps = [(DISABLE, Some(false)), (DISABLE, Some(false)), (SWITCH, Some(true)), (SWITCH, Some(false)), (ENABLE, Some(true)), (REMOVE, None)];

    for (command, expected) in steps {
        // Act
        let elsewhere = shell.run_at(command, &cart, 6);
        let outcome = shell.run_at(command, &cart, 5);

        // Assert
        assert!(matches!(&elsewhere, CommandOutcome::Failed { .. }), "{command}: {elsewhere:?}");
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(shell.lines().first().map(|(_, is_enabled)| *is_enabled), expected, "{command}");
    }
}

/// Covers BREAKPOINT-018: a breakpoint that is looked for while the text changes is set at its statement in the text as it is then.
#[test]
fn set_when_the_text_changes_before_the_statement_is_found_should_follow_it() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    shell.open_cart();
    shell.put_caret("class Cart");
    let cart = shell.cart().to_string_lossy().into_owned();

    // Act
    shell.start_for(CommandOrigin::User, SET, &[("file", &cart), ("line", "5")]);
    let before = shell.lines();
    shell.run("editor.insert-text", &[("text", "// first\n")]);

    // Assert
    assert_eq!(before, [], "the search does not hold up the command");
    assert_eq!(shell.lines(), [(6, true)]);
}

/// Covers BREAKPOINT-018 as ERRORLIST-033 has it: breakpoints between the carets of an edit of three places stay at their statements, also when it is undone.
#[test]
fn insert_text_when_carets_are_around_breakpoints_should_move_each_with_its_statement() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    shell.open_cart();
    shell.run_at(SET, &shell.cart(), 5);
    shell.run_at(SET, &shell.cart(), 7);
    shell.put_caret("class Cart");
    for text in ["        total", "// end"] {
        let offset = CART.find(text).unwrap_or_default().to_string();
        shell.run("edit.insert-caret", &[("anchor", &offset)]);
    }

    // Act
    shell.run("editor.insert-text", &[("text", "// new\n")]);
    let edited = shell.lines();
    shell.run("edit.undo", &[]);

    // Assert
    assert_eq!(edited, [(6, true), (9, true)]);
    assert_eq!(shell.lines(), [(5, true), (7, true)]);
}
