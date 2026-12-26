//! Tests for the two settings that decide about restoring packages (RESTORE-030 and RESTORE-031), each with both values and both together, as the host sees
//! them.

use rustide_commands::CommandOutcome;
use rustide_host_protocol::{BuildOutcome, RestoreChoice};
use rustide_user_interface::{SettingsRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    build_shell::BUILD_SOLUTION,
    restoring_shell::{RESTORE, RestoringShell},
};

/// Whether packages are downloaded at all.
const DOWNLOAD: &str = "packages.download-missing";

/// Whether a build restores.
const BEFORE_BUILD: &str = "packages.restore-before-build";

/// What the status bar says when packages are missing and may not be restored.
const SWITCHED_OFF: &str = "Packages are missing, and restoring them is switched off in Tools > Options.";

/// What another feature says in the status bar.
const OTHER_MESSAGE: &str = "Another feature says something";

#[test]
fn register_build_when_called_should_register_both_settings_with_a_description() {
    // Arrange
    let restoring = RestoringShell::new(&[]).expect("the shell can be set up");

    // Act
    let settings = restoring.shell.context.read(SettingsRegistry::settings);

    // Assert
    for name in [DOWNLOAD, BEFORE_BUILD] {
        let description = settings.iter().find(|(registered, _)| *registered == name).map(|(_, description)| *description);
        assert!(description.is_some_and(|text| !text.is_empty()), "{name} is not registered with a description");
    }
}

/// Every value of each with every value of the other. `None` leaves a setting at its default, which is on as captured (OPTNUGET-001).
#[test]
fn open_and_build_when_the_settings_have_values_should_restore_only_where_both_allow_it() {
    let cases = [
        (None, None, true, RestoreChoice::Run),
        (Some(true), Some(true), true, RestoreChoice::Run),
        (Some(true), Some(false), true, RestoreChoice::LeaveOut),
        (Some(false), Some(true), false, RestoreChoice::LeaveOut),
        (Some(false), Some(false), false, RestoreChoice::LeaveOut),
    ];
    for (download, before_build, restores_on_opening, choice_of_build) in cases {
        // Arrange
        let case = format!("download: {download:?}, before a build: {before_build:?}");
        let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
        for (name, value) in [(DOWNLOAD, download), (BEFORE_BUILD, before_build)] {
            if let Some(value) = value {
                restoring.choose(name, value);
            }
        }

        // Act
        restoring.open().expect("the solution loads");

        // Assert
        if restores_on_opening {
            let mut restore = restoring.take_restore().expect("the packages are restored");
            restoring.end(&mut restore, BuildOutcome::Failed).expect("the restore ends");
        } else {
            assert!(restoring.starts_nothing(), "{case}: a restore was started");
        }
        assert_eq!(restoring.shell.is_enabled(RESTORE), restores_on_opening, "{case}");
        let mut build = restoring.shell.start_build().expect("the build starts");
        assert_eq!(build.request.restore, choice_of_build, "{case}");
        build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
        assert_eq!(restoring.shell.wait_for_end(), "succeeded", "{case}");
    }
}

/// Covers RESTORE-030: the user learns why colors are missing, once for each opening, and only when something is missing.
#[test]
fn open_solution_when_restoring_is_switched_off_should_say_once_that_packages_are_missing() {
    for (is_missing, expected) in [(true, SWITCHED_OFF), (false, "Ready")] {
        // Arrange
        let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
        restoring.choose(DOWNLOAD, false);
        if !is_missing {
            restoring.write_all_results().expect("the files can be written");
        }

        // Act
        restoring.open().expect("the solution loads");

        // Assert
        restoring.shell.settle();
        assert_eq!(restoring.shell.status_bar(), expected, "packages are missing: {is_missing}");
        restoring.shell.context.update(|app| StatusMessage::set(app, OTHER_MESSAGE));
        restoring.shell.settle();
        assert_eq!(restoring.shell.status_bar(), OTHER_MESSAGE, "packages are missing: {is_missing}");
        restoring.open().expect("the solution loads again");
        restoring.shell.settle();
        assert_eq!(restoring.shell.status_bar(), expected, "packages are missing, opened again: {is_missing}");
    }
}

/// Covers RESTORE-022 and RESTORE-030: the command follows the setting while a solution is open.
#[test]
fn restore_command_when_the_setting_changes_should_follow_it() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.choose(DOWNLOAD, false);
    restoring.open().expect("the solution loads");
    let refused = restoring.shell.run(RESTORE);

    // Act
    restoring.choose(DOWNLOAD, true);

    // Assert
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "unexpected outcome: {refused:?}");
    assert!(restoring.shell.is_enabled(RESTORE), "the command is still disabled");
    assert_eq!(restoring.shell.run(RESTORE), CommandOutcome::Completed);
    assert!(restoring.take_restore().is_ok(), "nothing was restored");
}

/// Covers RESTORE-031: a change counts from the next build on.
#[test]
fn build_solution_when_the_setting_changes_should_use_it_from_the_next_build_on() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution loads");
    let (_path, saved) = restoring.shell.open_changed_document("Customer.cs");
    restoring.choose(BEFORE_BUILD, false);
    restoring.shell.run(BUILD_SOLUTION);

    // Act
    restoring.choose(BEFORE_BUILD, true);

    // Assert
    saved.try_send(Ok(())).expect("the document waits");
    restoring.shell.context.run_until_parked();
    let mut first = restoring.shell.take_started_build().expect("the build starts");
    assert_eq!(first.request.restore, RestoreChoice::LeaveOut);
    first.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
    restoring.shell.wait_for_end();
    assert_eq!(restoring.shell.start_build().expect("the next build starts").request.restore, RestoreChoice::Run);
}

/// The user may write any value into the settings file (ADR 0004). One that is neither on nor off counts as the default.
#[test]
fn open_solution_when_a_setting_has_no_value_it_can_have_should_use_the_default() {
    for value in [json!("false"), json!(0), Value::Null] {
        // Arrange
        let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
        restoring.choose_any(DOWNLOAD, &value);

        // Act
        let restore = restoring.open_and_restore();

        // Assert
        assert!(restore.is_ok(), "{value}: nothing was restored");
    }
}
