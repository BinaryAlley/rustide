//! Integration tests for the setting `debug.bring-to-front-on-pause`: when a pause of the program brings Rustide to the front, and when it does not
//! (DEBUGRUN-004, OPTDEBUG-001).

use gpui::VisualTestContext;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::{DebugService, Setting, SettingsRegistry};

use crate::debugging_shell::{CONTINUE, DebuggingShell};

/// The setting's name.
const NAME: &str = "debug.bring-to-front-on-pause";

/// The setting, as the test changes it.
const SETTING: Setting<bool> = Setting { name: NAME, default: true, description: "The test's own view of it." };

/// Sets up a session whose program runs, with the main window open and the user in another program.
///
/// # Errors
///
/// Returns what did not happen.
fn running_behind_another_program() -> Result<(DebuggingShell, VisualTestContext, FakeDebuggedProgram), String> {
    let mut debugging = DebuggingShell::new()?;
    let mut window = debugging.shell.open_window();
    let program = debugging.start_running()?;
    window.deactivate_window();
    Ok((debugging, window, program))
}

/// Returns whether `window` is in front.
fn is_in_front(window: &mut VisualTestContext) -> bool {
    window.update(|shown, _| shown.is_window_active())
}

/// Gives the setting the value `is_on`.
fn choose(debugging: &DebuggingShell, is_on: bool) {
    debugging.shell.context.update(|app| SettingsRegistry::set(app, &SETTING, is_on));
}

/// Covers DEBUGRUN-004: the setting is registered with a description, so that it can be changed in the settings file.
#[test]
fn register_build_when_called_should_register_the_setting_with_a_description() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let settings = debugging.shell.context.read(SettingsRegistry::settings);

    // Assert
    let description = settings.iter().find(|(name, _)| *name == NAME).map(|(_, description)| *description);
    assert!(description.is_some_and(|text| !text.is_empty()), "the setting is not registered with a description: {settings:?}");
}

/// Covers DEBUGRUN-004: with the setting off Rustide stays behind the other program. A change counts from the next pause on, and does nothing by itself.
#[test]
fn pause_when_the_setting_changes_should_follow_it_from_the_next_pause_on() {
    // Arrange
    let (debugging, mut window, program) = running_behind_another_program().expect("the program runs");
    choose(&debugging, false);

    // Act
    program.pause("breakpoint");
    let has_paused = debugging.wait_for_pause(1);
    debugging.shell.settle();
    let is_in_front_while_off = is_in_front(&mut window);
    choose(&debugging, true);
    debugging.shell.settle();
    let is_in_front_after_the_change = is_in_front(&mut window);
    debugging.shell.run(CONTINUE);
    let has_run_on = debugging.wait_for_session("running");
    program.pause("breakpoint");
    let has_paused_again = debugging.wait_for_pause(2);
    debugging.shell.settle();

    // Assert
    assert!(has_paused && has_run_on && has_paused_again, "session: {}", debugging.session());
    assert_eq!((is_in_front_while_off, is_in_front_after_the_change), (false, false));
    assert!(is_in_front(&mut window), "the setting is on again and Rustide stays behind the other program");
}

/// Covers DEBUGRUN-004: a pause brings Rustide forward once. A user who has gone back to the other program is not called again when the session tells more of
/// the same pause.
#[test]
fn pause_when_the_session_tells_more_of_it_should_not_bring_rustide_to_the_front_again() {
    // Arrange
    let (debugging, mut window, program) = running_behind_another_program().expect("the program runs");
    program.pause("breakpoint");
    let has_paused = debugging.wait_for_pause(1);
    debugging.shell.settle();
    let was_in_front = is_in_front(&mut window);
    window.deactivate_window();

    // Act
    debugging.shell.context.update(|app| DebugService::global(app).update(app, |_, context| context.notify()));
    debugging.shell.settle();

    // Assert
    assert!(has_paused && was_in_front, "session: {}", debugging.session());
    assert!(!is_in_front(&mut window), "the user went back to the other program and is called again");
}

/// Covers DEBUGRUN-004: a pause that follows a command of an agent brings Rustide forward like any other.
#[test]
fn pause_when_an_agent_let_the_program_run_should_bring_rustide_to_the_front() {
    // Arrange
    let (debugging, mut window, program) = running_behind_another_program().expect("the program runs");
    program.pause("breakpoint");
    let has_paused = debugging.wait_for_pause(1);
    debugging.shell.settle();
    window.deactivate_window();
    let outcome = debugging.run_as_allowed_agent(CONTINUE);
    let has_run_on = debugging.wait_for_session("running");

    // Act
    program.pause("breakpoint");
    let has_paused_again = debugging.wait_for_pause(2);
    debugging.shell.settle();

    // Assert
    assert!(has_paused && has_run_on && has_paused_again, "outcome: {outcome:?}, session: {}", debugging.session());
    assert!(is_in_front(&mut window), "Rustide stays behind the other program");
}
