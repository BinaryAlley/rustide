//! Tests for the setting `build.maximum-parallel-projects` (BUILD-016, OPTPROJ-004), as the host sees it in the request of the next build.

use std::{fs, io, num::NonZeroUsize, thread};

use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::build_shell::{BUILD_SOLUTION, BuildShell};

/// The setting's name.
const NAME: &str = "build.maximum-parallel-projects";

/// The setting as the settings file holds it, where it can have any value.
const ANY_VALUE: Setting<Value> = Setting { name: NAME, default: Value::Null, description: "The test's own view of it." };

/// The most projects that are ever built at the same time.
const LIMIT: usize = 32;

/// Returns the setting's default: the number of processors, at most [`LIMIT`].
fn default_count() -> Option<u32> {
    u32::try_from(thread::available_parallelism().map_or(1, NonZeroUsize::get).min(LIMIT)).ok()
}

/// Gives the setting the value `value`, whatever it is.
fn choose(shell: &BuildShell, value: Value) {
    shell.context.update(|app| SettingsRegistry::set(app, &ANY_VALUE, value));
}

/// Builds the solution, and returns how many projects the host was told to build at the same time.
///
/// # Errors
///
/// Returns what did not happen.
fn count_in_next_build(shell: &BuildShell) -> io::Result<u32> {
    let mut build = shell.start_build()?;
    build.send_response(BuildOutcome::Succeeded, [0; 4])?;
    shell.wait_for_end();
    Ok(build.request.maximum_parallel_project_count.get())
}

#[test]
fn register_build_when_called_should_register_the_setting_with_the_number_of_processors_as_default() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    // Act
    let count = count_in_next_build(&shell).expect("the build runs");

    // Assert
    assert_eq!(Some(count), default_count());
    let settings = shell.context.read(SettingsRegistry::settings);
    let description = settings.iter().find(|(name, _)| *name == NAME).map(|(_, description)| *description);
    assert!(description.is_some_and(|text| !text.is_empty()), "the setting is not registered with a description: {settings:?}");
}

#[test]
fn build_solution_when_the_setting_has_a_value_should_pass_it_to_the_host() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");

    for value in [1, 2, 7, 31, 32] {
        choose(&shell, json!(value));

        // Act
        let count = count_in_next_build(&shell).expect("the build runs");

        // Assert
        assert_eq!(count, value);
    }
}

#[test]
fn build_solution_when_the_setting_has_no_value_it_can_have_should_use_the_default() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let values = [
        json!(0),
        json!(33),
        json!(-1),
        json!(4_294_967_297_u64),
        json!(u64::MAX),
        json!(1.5),
        json!("1"),
        json!(true),
        json!([1]),
        json!({ "value": 1 }),
        Value::Null,
    ];

    for value in values {
        choose(&shell, value.clone());

        // Act
        let count = count_in_next_build(&shell).expect("the build runs");

        // Assert
        assert_eq!(Some(count), default_count(), "value: {value}");
    }
    choose(&shell, json!(1));
    assert_eq!(count_in_next_build(&shell).ok(), Some(1), "a value it can have counts again");
}

/// The user may write any value into the file (ADR 0004).
#[test]
fn build_solution_when_the_settings_file_has_a_value_should_use_it_if_it_can() {
    for (value, expected) in [(json!(3), Some(3)), (json!(64), default_count()), (json!("3"), default_count())] {
        // Arrange
        let shell = BuildShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        fs::write(folder.path().join("settings.json"), json!({ NAME: value }).to_string()).expect("the file can be written");
        shell.context.update(|app| SettingsRegistry::start(app, Some(folder.path().to_path_buf())));
        shell.context.run_until_parked();

        // Act
        let count = count_in_next_build(&shell).expect("the build runs");

        // Assert
        assert_eq!(Some(count), expected, "value: {value}");
    }
}

/// A change counts from the next build on. A build runs from the moment its command has returned, also while files are still being saved (BUILD-030).
#[test]
fn build_solution_when_the_setting_changes_during_a_build_should_use_the_new_value_from_the_next_one_on() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    choose(&shell, json!(3));
    let (_path, saved) = shell.open_changed_document("Customer.cs");
    shell.run(BUILD_SOLUTION);

    // Act
    choose(&shell, json!(5));

    // Assert
    saved.try_send(Ok(())).expect("the document waits");
    shell.context.run_until_parked();
    let mut running = shell.take_started_build().expect("the build starts once the file is saved");
    assert_eq!(running.request.maximum_parallel_project_count.get(), 3);
    choose(&shell, json!(6));
    running.send_response(BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
    assert_eq!(shell.wait_for_end(), "succeeded");
    assert_eq!(count_in_next_build(&shell).ok(), Some(6));
}
