//! Integration tests for the time of the last step (DEBUGRUN-042): the note behind the next statement, its setting `debug.show-elapsed-time`, and the field
//! `elapsedMilliseconds` of the state (DEBUGRUN-045). How long a step took is never compared with a time of the test's own.

use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::json;

use crate::{
    debugging_shell::{CONTINUE, STEP_OVER},
    next_statement::{EIGHTH, SEVENTH, StatementShell},
};

/// The setting's name.
const NAME: &str = "debug.show-elapsed-time";

/// The setting, as the test changes it.
const SETTING: Setting<bool> = Setting { name: NAME, default: true, description: "The test's own view of it." };

/// The note behind the eighth line.
const NOTE: &str = "editor-line-note-8";

/// Covers DEBUGRUN-042 and OPTDEBUG-001: the setting is registered with a description, so that it can be changed in the settings file.
#[test]
fn register_build_when_called_should_register_the_setting_of_the_elapsed_time() {
    // Arrange
    let shell = StatementShell::new().expect("the shell can be set up");

    // Act
    let settings = shell.debugging.shell.context.read(SettingsRegistry::settings);

    // Assert
    let description = settings.iter().find(|(name, _)| *name == NAME).map(|(_, description)| *description);
    assert!(description.is_some_and(|text| !text.is_empty()), "the setting is not registered with a description: {settings:?}");
}

/// Covers DEBUGRUN-042 and DEBUGRUN-045: the first pause has neither a note nor the field. A step has both, the note behind the line of the next statement,
/// and so has a pause after Continue. Neither is there while the program runs.
#[test]
fn step_and_continue_when_the_program_pauses_should_show_how_long_they_took() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let mut window = shell.debugging.shell.open_window();
    shell.set_place(EIGHTH);
    let program = shell.debugging.start_paused().expect("the program pauses");
    let has_no_time_at_first = shell.wait_for(&shell.told(EIGHTH, true));
    window.run_until_parked();
    let is_noted_at_first = window.debug_bounds(NOTE).is_some();

    // Act
    shell.debugging.shell.run(STEP_OVER);
    let after_the_step = shell.wait_for_with_time(&shell.told(EIGHTH, true));
    window.run_until_parked();
    let is_noted_after_the_step = window.debug_bounds(NOTE).is_some();
    shell.debugging.shell.run(CONTINUE);
    let has_run_on = shell.wait_for(&json!({}));
    window.run_until_parked();
    let is_noted_while_running = window.debug_bounds(NOTE).is_some();
    program.pause("breakpoint");
    let after_continuing = shell.wait_for_with_time(&shell.told(EIGHTH, true));

    // Assert
    assert!(has_no_time_at_first && has_run_on, "state: {}", shell.statement());
    assert!(after_the_step.is_some() && after_continuing.is_some(), "state: {}", shell.statement());
    assert_eq!((is_noted_at_first, is_noted_after_the_step, is_noted_while_running), (false, true, false));
}

/// Covers DEBUGRUN-042, DEBUGRUN-045 and OPTDEBUG-001: with the setting off there is no note, and the state tells the time all the same. A change of the
/// setting counts at once while the program is paused.
#[test]
fn step_when_the_setting_is_off_should_show_no_note_and_tell_the_time_in_the_state() {
    // Arrange
    let mut shell = StatementShell::new().expect("the shell can be set up");
    let mut window = shell.debugging.shell.open_window();
    shell.set_place(SEVENTH);
    shell.debugging.start_paused().expect("the program pauses");
    let was_marked = shell.wait_for(&shell.told(SEVENTH, true));
    let mut choose = |is_on: bool| {
        shell.debugging.shell.context.update(|app| SettingsRegistry::set(app, &SETTING, is_on));
        window.run_until_parked();
        window.debug_bounds(NOTE).is_some()
    };

    // Act
    choose(false);
    shell.set_place(EIGHTH);
    shell.debugging.shell.run(STEP_OVER);
    let time = shell.wait_for_with_time(&shell.told(EIGHTH, true));
    let noted = [choose(false), choose(true), choose(false)];

    // Assert
    assert!(was_marked && time.is_some(), "state: {}", shell.statement());
    assert_eq!(noted, [false, true, false], "with the setting off, on and off again");
}
