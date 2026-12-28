//! Integration tests for going to the next and the previous entry (ERRORLIST-027).

use std::path::PathBuf;

use gpui::App;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{ListUsedLast, StatusMessage};
use rustide_workspace::Severity;

use crate::error_list_shell::{ErrorListShell, ORDERS, homeless, is_in_view, located, numbered, press, row_selector};

/// The command that goes to the next entry.
const NEXT: &str = "error-list.next-entry";

/// The command that goes to the previous entry.
const PREVIOUS: &str = "error-list.previous-entry";

/// Returns the shell with four entries, of which the second names no file.
fn shell() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([
        located(Severity::Error, "Shop", ORDERS, 3, "one"),
        homeless(Severity::Error, "without a place"),
        located(Severity::Error, "Shop", ORDERS, 7, "three"),
        located(Severity::Warning, "Shop", ORDERS, 9, "four"),
    ])
}

/// Returns the status bar's text.
fn status(shell: &ErrorListShell) -> String {
    shell.context.read(StatusMessage::text).to_string()
}

/// Covers ERRORLIST-027: next goes through the entries with a place, selects and opens each, and stops at the last one, where the status bar says so. Previous
/// does the same the other way.
#[test]
fn next_and_previous_when_run_should_go_through_the_entries_and_stop_at_the_ends() {
    for (command, expected) in [(NEXT, [("one", 2), ("three", 6), ("four", 8)]), (PREVIOUS, [("four", 8), ("three", 6), ("one", 2)])] {
        // Arrange
        let shell = shell().expect("the shell can be set up");

        for (description, line) in expected {
            // Act
            let outcome = shell.run(command, &[]);

            // Assert
            assert_eq!((outcome, shell.selected()), (CommandOutcome::Completed, vec![description.to_owned()]), "command: {command}");
            assert_eq!(shell.active_document().map(|(path, at, _)| (path, at)), Some((PathBuf::from(ORDERS), line)), "command: {command}");
        }
        let last = shell.selected();
        shell.run(command, &[]);
        assert_eq!(shell.selected(), last, "command: {command}");
        assert!(status(&shell).contains("Error List"), "status: {}", status(&shell));
    }
}

/// Covers ERRORLIST-027: only the entries shown count, in the order shown.
#[test]
fn next_when_the_list_is_sorted_and_searched_should_follow_what_is_shown() {
    // Arrange
    let entries = [(3, "one found"), (7, "three"), (9, "four found")].map(|(line, description)| located(Severity::Error, "Shop", ORDERS, line, description));
    let shell = ErrorListShell::with_entries(entries).expect("the shell can be set up");
    shell.run("error-list.sort", &[("column", "line"), ("direction", "down")]);
    shell.run("error-list.search", &[("text", "found")]);

    // Act
    let gone_to = [(); 3].map(|()| {
        shell.run(NEXT, &[]);
        shell.selected().concat()
    });

    // Assert
    assert_eq!(gone_to, ["four found", "one found", "one found"]);
}

/// Covers ERRORLIST-027 and OUTPUT-055: the keys work from the document too. F8 is for the list that was used last, and Ctrl+Shift+F12 always for this one.
#[test]
fn keys_when_pressed_in_a_document_should_go_on() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.open_document(ORDERS);
    let mut gone_to = Vec::new();

    // Act
    for keys in ["f8", "ctrl-shift-f12", "f8", "shift-f8"] {
        press(&mut window, keys);
        gone_to.push(shell.selected().concat());
    }
    shell.context.update(|app| ListUsedLast::use_list(app, "another-list"));
    for keys in ["shift-f8", "ctrl-shift-f12", "shift-f8"] {
        press(&mut window, keys);
        gone_to.push(shell.selected().concat());
    }

    // Assert
    assert_eq!(gone_to, ["one", "three", "four", "three", "three", "four", "three"]);
}

/// Covers ERRORLIST-027: the entry is scrolled into view.
#[test]
fn next_when_the_entry_is_out_of_view_should_scroll_to_it() {
    // Arrange
    let mut shell = ErrorListShell::with_entries(numbered(200)).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.select("error 150", "only");
    shell.run("error-list.select-entry", &[("entry", &shell.id_of("error 1"))]);

    // Act
    shell.run(PREVIOUS, &[]);
    shell.context.update(App::refresh_windows);
    let at_the_top = is_in_view(&mut window, row_selector(0));
    shell.select("error 100", "only");
    shell.run(NEXT, &[]);
    window.run_until_parked();

    // Assert
    assert!(at_the_top);
    assert_eq!(shell.selected(), ["error 101"]);
    assert!(is_in_view(&mut window, row_selector(100)));
}
