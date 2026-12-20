//! Unit tests for [`UnfinishedSaves`].

use std::path::PathBuf;

use gpui::TestAppContext;
use rustide_platform::SaveRecovery;
use rustide_workspace::{OutputText, RecoveredSave};
use serde_json::Value;

use crate::{OutputService, RegistrationError, UnfinishedSaves, register_unfinished_saves};

/// Returns a save of the file `name` that came to `recovery`.
fn save(name: &str, recovery: SaveRecovery) -> RecoveredSave {
    RecoveredSave { target: PathBuf::from(name), temporary_path: PathBuf::from(format!("{name}.temporary")), recovery }
}

/// Returns the files in the state with their results, in order.
fn results(context: &TestAppContext) -> Vec<(String, String)> {
    let state = context.read(UnfinishedSaves::state);
    let text = |entry: &Value, name: &str| entry.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    state.as_array().into_iter().flatten().map(|entry| (text(entry, "path"), text(entry, "result"))).collect()
}

/// Returns the lines of the output.
fn lines(context: &TestAppContext) -> Vec<String> {
    let snapshot = context.read(|app| app.global::<UnfinishedSaves>().output.as_ref().map(OutputText::snapshot)).unwrap_or_default();
    (0..snapshot.line_count()).filter_map(|index| snapshot.line(index)).map(|line| line.text.to_owned()).filter(|text| !text.is_empty()).collect()
}

/// Covers FILECMD-042.
#[test]
fn report_when_a_save_was_found_should_name_both_files_in_a_line_of_its_own() {
    let failed = SaveRecovery::Failed { reason: "Access is denied".to_owned() };
    let cases = [
        (SaveRecovery::Finished, "finished", "notes.txt"),
        (SaveRecovery::StillRunning, "stillRunning", "notes.txt.temporary"),
        (SaveRecovery::Incomplete, "incomplete", "notes.txt.temporary"),
        (failed, "failed", "Access is denied"),
    ];
    for (recovery, expected, part) in cases {
        // Arrange
        let context = TestAppContext::single();
        context.update(register_unfinished_saves).expect("nothing has the names yet");

        // Act
        context.update(|app| UnfinishedSaves::report(app, save("notes.txt", recovery)));

        // Assert
        assert_eq!(results(&context), [("notes.txt".to_owned(), expected.to_owned())]);
        let written = lines(&context);
        assert!(matches!(written.as_slice(), [line] if line.contains("notes.txt") && line.contains(part)), "{expected}: {written:?}");
    }
}

#[test]
fn report_when_the_save_is_known_should_tell_only_what_is_new() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_unfinished_saves).expect("nothing has the names yet");
    let report = |recovery: SaveRecovery| context.update(|app| UnfinishedSaves::report(app, save("notes.txt", recovery)));
    report(SaveRecovery::Incomplete);

    // Act
    report(SaveRecovery::Incomplete);

    // Assert
    assert_eq!(lines(&context).len(), 1);
    report(SaveRecovery::Finished);
    assert_eq!(lines(&context).len(), 2);
    assert_eq!(results(&context), [("notes.txt".to_owned(), "finished".to_owned())]);
}

/// The settings are read before anything is registered, and they belong to no solution.
#[test]
fn clear_when_a_save_of_the_settings_was_reported_should_keep_only_that() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| UnfinishedSaves::report_settings(app, save("settings.json", SaveRecovery::Incomplete)));
    context.update(register_unfinished_saves).expect("nothing has the names yet");
    let written = lines(&context);
    context.update(|app| UnfinishedSaves::report(app, save("notes.txt", SaveRecovery::Finished)));

    // Act
    context.update(|app| {
        OutputService::clear(app);
        UnfinishedSaves::clear(app);
    });

    // Assert
    assert_eq!(results(&context), [("settings.json".to_owned(), "incomplete".to_owned())]);
    assert_eq!(written.len(), 1);
    assert_eq!(lines(&context), written);
}

#[test]
fn register_unfinished_saves_when_called_twice_should_fail() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_unfinished_saves).expect("nothing has the names yet");

    // Act
    let registered = context.update(register_unfinished_saves);

    // Assert
    assert_eq!(registered, Err(RegistrationError::DuplicateOutput { name: "Files" }));
}
