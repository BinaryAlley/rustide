//! Integration tests for a search that is refused before it begins, as with a folder that does not exist (FINDFILES-081, FINDFILES-083).
//!
//! What the tests had to settle: the reason is gone as soon as the command that begins the next search, step or replacement returns, not only at its end; and
//! "as it was before any message" is [`StatusMessage::READY`], also when there was a message before the refused search.

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::StatusMessage;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::{
    find_shell::{FIND_ALL, FIND_NEXT, FindShell, shop},
    folders::look_in,
    replace_shell::{REPLACE_ALL, REPLACE_NEXT},
    window_shell::WindowShell,
};

/// What stands behind the numbers.
const NOTHING_SEARCHED: &str = "Nothing was searched.";

/// A search, a step and both replacements. Each can be refused, and each takes the reason of a refused one away when it begins.
const ALL: [&str; 4] = [FIND_ALL, FIND_NEXT, REPLACE_NEXT, REPLACE_ALL];

/// What another feature says in the status bar.
const OTHER_MESSAGE: &str = "another feature says this";

/// Runs `command` in the folder `name` of `files`, which is not there, to its end, and returns what the status bar says then.
///
/// # Panics
///
/// Panics when the status bar does not name the folder, which makes the test fail.
fn refused(shell: &FindShell, files: &SolutionOnDisk, command: &'static str, name: &str) -> String {
    let outcome = start(shell, command, &look_in(files, &[name]));
    shell.settle();
    let status = shell.status();
    assert!(status.contains(name), "{command} was not refused: {outcome:?}, {status:?}");
    status
}

/// Starts `command` for the text `Total` in `look_in`, with a new text when it replaces. What it starts in the background has not run yet.
fn start(shell: &FindShell, command: &'static str, look_in: &str) -> CommandOutcome {
    let options = [("lookIn", look_in)];
    if [REPLACE_NEXT, REPLACE_ALL].contains(&command) {
        shell.start_replacing(command, ("Total", "Sum"), &options)
    } else {
        shell.start(command, &[("text", "Total"), options[0]])
    }
}

/// Starts `command` in the whole solution, and returns what the status bar says as soon as it has begun, and at its end.
///
/// # Panics
///
/// Panics when nothing begins, which makes the test fail.
fn status_after_beginning(shell: &FindShell, command: &'static str) -> (String, String) {
    let outcome = start(shell, command, "entire-solution");
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{command}: {outcome:?}");
    let at_first = shell.status();
    shell.settle();
    (at_first, shell.status())
}

/// Covers FINDFILES-083: the line below the results says behind the numbers that nothing was searched, and not that something was stopped. The status bar has
/// the reason. The next search takes the sentence away.
#[test]
fn find_all_when_a_folder_is_missing_should_say_that_nothing_was_searched() {
    let files = shop();
    for (command, name) in [(FIND_ALL, "Nowhere"), (FIND_ALL, "Loose.txt"), (REPLACE_ALL, "Nowhere")] {
        // Arrange
        let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.find("class", &[]);
        let folders = look_in(&files, &["Shop/Library", &format!("Outside/{name}")]);
        let mut arguments = vec![("text", "Total"), ("lookIn", folders.as_str())];
        if command == REPLACE_ALL {
            arguments.push(("newText", "Sum"));
        }

        // Act
        let outcome = windows.shell.run(command, &arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{command}, {name}: {outcome:?}");
        let summary = windows.results_window("summary").as_str().unwrap_or_default().to_owned();
        assert!(summary.starts_with("Matching lines: 0") && summary.ends_with(NOTHING_SEARCHED), "{command}, {name}: {summary:?}");
        assert!(!summary.contains("stopped"), "{command}, {name}: {summary:?}");
        assert!(windows.shell.status().contains(name), "{command}, {name}: {}", windows.shell.status());
        assert_eq!(windows.shown(), Vec::<String>::new(), "{command}, {name}");
        windows.shell.find("Total", &[]);
        assert_ne!(windows.results_window("summary"), Value::Null);
        assert!(!windows.results_window("summary").as_str().is_some_and(|line| line.contains(NOTHING_SEARCHED)), "{command}, {name}");
    }
}

/// Covers FINDFILES-083: the reason goes with the next search, step or replacement that begins, whichever of them was refused. The status bar is then as it was
/// before any message. Replacing everything says at its end how much it has replaced.
#[test]
fn run_when_the_last_search_was_refused_should_take_its_reason_away() {
    for refused_command in ALL {
        for command in ALL {
            // Arrange
            let files = shop();
            let shell = FindShell::new(&files).expect("the shell can be set up");
            shell.context.update(|app| StatusMessage::set(app, OTHER_MESSAGE));
            refused(&shell, &files, refused_command, "Nowhere");

            // Act
            let (at_first, at_the_end) = status_after_beginning(&shell, command);

            // Assert
            let case = format!("{refused_command}, then {command}");
            assert_eq!(at_first, StatusMessage::READY, "{case}");
            assert!(!at_the_end.contains("Nowhere"), "{case}: {at_the_end:?}");
            assert!(command == REPLACE_ALL || at_the_end == StatusMessage::READY, "{case}: {at_the_end:?}");
        }
    }
}

/// Covers FINDFILES-083: what another feature has written into the status bar since stays, with the command that a click on it runs.
#[test]
fn run_when_another_feature_has_said_something_since_should_leave_it_there() {
    for command in ALL {
        // Arrange
        let files = shop();
        let shell = FindShell::new(&files).expect("the shell can be set up");
        refused(&shell, &files, FIND_ALL, "Nowhere");
        let clicked = CommandId::new(FIND_ALL);
        shell.context.update(|app| StatusMessage::set_with_command(app, OTHER_MESSAGE, clicked));

        // Act
        start(&shell, command, "entire-solution");
        let at_first = (shell.status(), shell.context.read(StatusMessage::command));
        shell.settle();

        // Assert
        assert_eq!(at_first, (OTHER_MESSAGE.to_owned(), Some(clicked)), "{command}");
        assert!(command == REPLACE_ALL || shell.status() == OTHER_MESSAGE, "{command}: {:?}", shell.status());
    }
}

/// Covers FINDFILES-083: a second refused search shows its own reason, also when it is the same one again, and that goes with the next search as well.
#[test]
fn run_when_two_searches_were_refused_should_show_the_reason_of_the_second() {
    for command in ALL {
        for second in ["Elsewhere", "Nowhere"] {
            // Arrange
            let files = shop();
            let shell = FindShell::new(&files).expect("the shell can be set up");
            let first_reason = refused(&shell, &files, FIND_ALL, "Nowhere");

            // Act
            let second_reason = refused(&shell, &files, command, second);
            let (after_both, _) = status_after_beginning(&shell, FIND_ALL);

            // Assert
            assert_eq!(second_reason.contains("Nowhere"), second == "Nowhere", "{command}, {second}: {second_reason:?} after {first_reason:?}");
            assert_eq!(after_both, StatusMessage::READY, "{command}, {second}");
        }
    }
}
