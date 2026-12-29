//! Integration tests for the shortcuts of the debugger's windows that begin with Ctrl+D, which does nothing by itself (DEBUGRUN-013, DEBUGRUN-014).

use std::{error::Error, rc::Rc};

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::Value;

use crate::edit_shell::{EditShell, Place};

/// The text of the document.
const TEXT: &str = "one\ntwo\n";

/// The second keys after Ctrl+D, with the command that each runs. Quick Watch is not among them: it is there only while a program is paused (DEBUGRUN-013).
const SECOND_KEYS: [(&str, &str); 11] = [
    ("b", "view.breakpoints"),
    ("s", "view.parallel-stacks"),
    ("a", "view.autos"),
    ("l", "view.locals"),
    ("w", "view.watch-1"),
    ("i", "view.immediate"),
    ("c", "view.call-stack"),
    ("t", "view.threads"),
    ("m", "view.modules"),
    ("p", "view.processes"),
    ("r", "view.registers"),
];

/// The places from which the keys are pressed: the text editor, and a list and a text field in a tool window.
const PLACES: [Place; 3] = [Place::Document, Place::Tree, Place::SearchBox];

/// Opens the workbench with a document.
///
/// # Errors
///
/// Returns why the workbench or the document could not be made.
fn shell_with_a_document() -> Result<EditShell, Box<dyn Error>> {
    let shell = EditShell::new()?;
    shell.open("notes.txt", TEXT)?;
    Ok(shell)
}

/// Returns what a command can change that opens a window, or that only says that it does nothing yet: the status bar and the tool windows.
fn effect_of_commands(shell: &EditShell) -> (Value, Value) {
    (shell.state("shell.status-bar"), shell.state("shell.docking"))
}

/// Makes the status bar speak of another command, and gives `place` the focus.
fn start_over(shell: &mut EditShell, place: Place) {
    shell.run("edit.encapsulate-field", &[]);
    shell.focus(place);
}

/// Covers DEBUGRUN-013 and DEBUGRUN-014: Ctrl+D and a second key do what the command does, wherever the focus is, and neither key gets into a text.
#[test]
fn press_when_ctrl_d_and_a_second_key_are_pressed_should_run_the_command_of_the_debugger() {
    for place in PLACES {
        // Arrange
        let mut pressed = shell_with_a_document().expect("the document opens");
        let mut run = shell_with_a_document().expect("the document opens");

        for (key, command) in SECOND_KEYS {
            start_over(&mut pressed, place);
            start_over(&mut run, place);
            let before = effect_of_commands(&pressed);

            // Act
            pressed.press("ctrl-d");
            let after_one_key = effect_of_commands(&pressed);
            pressed.press(key);
            let outcome = run.run(command, &[]);

            // Assert
            assert_ne!(outcome, CommandOutcome::Unknown, "{command}");
            assert_eq!(after_one_key, before, "{command} from {place:?}: Ctrl+D did something by itself");
            assert_ne!(effect_of_commands(&pressed), before, "{command} from {place:?}: the keys did nothing");
            assert_eq!(effect_of_commands(&pressed), effect_of_commands(&run), "{command} from {place:?}");
            assert_eq!((pressed.text().as_str(), pressed.search_text().as_str()), (TEXT, ""), "{command} from {place:?}");
        }
    }
}

/// Covers EDITOR-106 and MENUBAR-029: Ctrl+D without a second key changes no text, also when it is not followed by anything for a while.
#[test]
fn press_when_ctrl_d_is_pressed_alone_should_change_no_text() {
    for place in PLACES {
        // Arrange
        let mut shell = shell_with_a_document().expect("the document opens");
        shell.focus(place);

        // Act
        shell.press("ctrl-d");
        shell.settle();

        // Assert
        assert_eq!((shell.text().as_str(), shell.search_text().as_str()), (TEXT, ""), "{place:?}");
    }
}

/// Covers TESTEXP-002: Ctrl+D, Ctrl+F goes on working in the Test Explorer beside the shortcuts of the debugger, which work there too.
#[test]
fn press_when_the_test_explorer_has_the_focus_should_run_its_own_shortcut_and_those_of_the_debugger() {
    for (keys, command) in [("ctrl-d ctrl-f", "test.clear-all-filters"), ("ctrl-d b", "view.breakpoints")] {
        // Arrange
        let mut pressed = shell_with_a_document().expect("the document opens");
        let run = shell_with_a_document().expect("the document opens");
        for shell in [&pressed, &run] {
            // There is no filter to clear yet, so the command is disabled, and the key of a disabled command does nothing.
            shell.context.update(|app| CommandDispatcher::set_enablement(app, CommandId::new("test.clear-all-filters"), Rc::new(|_| true)));
            shell.run("edit.encapsulate-field", &[]);
            shell.run("view.test-explorer", &[]);
        }
        let before = effect_of_commands(&pressed);

        // Act
        pressed.press(keys);
        run.run(command, &[]);

        // Assert
        assert_ne!(effect_of_commands(&pressed), before, "{keys} did nothing");
        assert_eq!(effect_of_commands(&pressed), effect_of_commands(&run), "{keys}");
    }
}
