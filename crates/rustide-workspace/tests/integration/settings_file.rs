//! Integration tests for [`SettingsFile`] (ADR 0004). Every file is in a temporary folder.

use std::{
    fs::{self, File},
    io,
    path::Path,
    thread,
};

use rustide_workspace::{SettingsFile, SettingsFileError};
use serde_json::{Map, Value, json};

/// Returns the names and values of the JSON object `object`.
fn values(object: Value) -> Map<String, Value> {
    match object {
        Value::Object(values) => values,
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => Map::new(),
    }
}

/// Returns what the file at `path` holds, or null when it cannot be read or is not JSON.
fn json_in(path: &Path) -> Value {
    fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Returns the names of what is in `folder`, sorted.
fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
    let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort_unstable();
    names
}

#[test]
fn path_when_called_should_name_settings_json_in_the_folder() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let path = SettingsFile::new(folder.path()).path().to_path_buf();

    // Assert
    assert_eq!(path, folder.path().join("settings.json"));
    assert_eq!(names_in(folder.path()), Vec::<String>::new(), "naming the file does not create it");
}

#[test]
fn read_when_there_is_no_file_should_give_no_values_and_create_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let missing = folder.path().join("missing");

    for (case, settings_folder) in [("the file is missing", folder.path()), ("the folder is missing", missing.as_path())] {
        // Act
        let read = SettingsFile::new(settings_folder).read();

        // Assert
        assert_eq!(read, Ok(Map::new()), "case: {case}");
        assert_eq!(names_in(folder.path()), Vec::<String>::new(), "case: {case}");
    }
}

#[test]
fn read_when_the_file_holds_an_object_should_give_its_names_and_values_and_leave_it_as_it_is() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let text = "{\r\n  \"explorer.is-on\": true,\n\n  \"other.list\": [1, { \"deep\": null }], \"other.text\": \"\u{65e5}\u{1f600}\" }\n";
    fs::write(file.path(), text).expect("the file can be written");

    // Act
    let read = file.read();

    // Assert
    assert_eq!(read, Ok(values(json!({ "explorer.is-on": true, "other.list": [1, { "deep": null }], "other.text": "\u{65e5}\u{1f600}" }))));
    assert_eq!(fs::read_to_string(file.path()).ok().as_deref(), Some(text));
}

#[test]
fn write_when_there_is_no_file_should_create_the_folder_and_the_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let settings_folder = folder.path().join("configuration").join("Rustide");
    let file = SettingsFile::new(&settings_folder);
    let changes = values(json!({ "explorer.is-on": true, "editor.size": 12 }));

    // Act
    let written = file.write(&changes);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(file.read(), Ok(changes));
    assert_eq!(names_in(&settings_folder), ["settings.json"], "nothing else is left behind");
}

#[test]
fn write_when_the_file_has_other_names_should_replace_only_the_names_that_changed() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let before = json!({ "explorer.is-on": false, "unknown.nested": { "list": [1, 2.5, "three", null], "deep": { "is": true } }, "unknown.number": 18_446_744_073_709_551_615_u64 });
    fs::write(file.path(), before.to_string()).expect("the file can be written");

    // Act
    let written = file.write(&values(json!({ "explorer.is-on": true, "editor.size": 12 })));

    // Assert
    assert_eq!(written, Ok(()));
    let expected = json!({
        "explorer.is-on": true,
        "editor.size": 12,
        "unknown.nested": { "list": [1, 2.5, "three", null], "deep": { "is": true } },
        "unknown.number": 18_446_744_073_709_551_615_u64,
    });
    assert_eq!(json_in(file.path()), expected, "names that nobody here knows are kept as they were");
    assert_eq!(names_in(folder.path()), ["settings.json"]);
}

#[test]
fn write_when_another_instance_wrote_since_the_last_read_should_keep_what_it_wrote() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (first, second) = (SettingsFile::new(folder.path()), SettingsFile::new(folder.path()));
    let both_read = (first.read(), second.read());

    // Act
    let written = [
        first.write(&values(json!({ "first.choice": 1 }))),
        second.write(&values(json!({ "second.choice": 1 }))),
        first.write(&values(json!({ "first.choice": 2 }))),
    ];

    // Assert
    assert_eq!(both_read, (Ok(Map::new()), Ok(Map::new())));
    assert_eq!(written, [Ok(()), Ok(()), Ok(())]);
    assert_eq!(json_in(first.path()), json!({ "first.choice": 2, "second.choice": 1 }));
}

/// A file that is open while it is replaced still holds all of the old text, which it would not if the new one were written into it.
#[test]
fn write_when_the_file_exists_should_put_a_new_file_in_its_place_in_one_step() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let old_text = json!({ "explorer.is-on": false, "unknown.text": "x".repeat(10_000) }).to_string();
    fs::write(file.path(), &old_text).expect("the file can be written");
    let old_file = File::open(file.path()).expect("the file can be opened");

    // Act
    let written = file.write(&values(json!({ "explorer.is-on": true, "unknown.text": "y" })));

    // Assert
    let still_there = io::read_to_string(old_file).expect("the old file can still be read");
    assert_eq!(written, Ok(()));
    assert!(still_there == old_text, "the old file was changed instead of replaced");
    assert_eq!(json_in(file.path()), json!({ "explorer.is-on": true, "unknown.text": "y" }));
}

/// Two instances may write at the same moment. Whatever becomes of their changes, nobody ever sees a part of a file.
#[test]
fn write_when_two_instances_write_at_once_should_never_show_a_part_of_a_file() {
    // Arrange
    const WRITE_COUNT: usize = 50;
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    fs::write(file.path(), "{}").expect("the file can be written");
    let start_writer = |name: &'static str, length: usize| {
        let written = SettingsFile::new(folder.path());
        thread::spawn(move || (0..WRITE_COUNT).filter(|index| written.write(&values(json!({ name: index.to_string().repeat(length) }))).is_ok()).count())
    };

    // Act
    let writers = [start_writer("first.choice", 1), start_writer("second.choice", 20_000)];
    let mut partial = Vec::new();
    while writers.iter().any(|writer| !writer.is_finished()) {
        if let Ok(bytes) = fs::read(file.path())
            && serde_json::from_slice::<Map<String, Value>>(&bytes).is_err()
        {
            partial.push(bytes.len());
        }
    }

    // Assert
    let successes = writers.map(|writer| writer.join().unwrap_or_default());
    assert_eq!(partial, Vec::<usize>::new(), "the lengths of the parts that were seen");
    assert!(successes.iter().all(|count| *count > 0), "writes that worked: {successes:?}");
    assert!(json_in(file.path()).is_object());
    assert!(!folder.path().join("settings.broken.json").exists(), "neither took the other's file for a broken one");
}

#[test]
fn read_when_the_file_is_broken_should_keep_it_as_settings_broken_json_and_say_why() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let broken_path = folder.path().join("settings.broken.json");
    let text = "{ \"explorer.is-on\": true, ";
    fs::write(file.path(), text).expect("the file can be written");

    // Act
    let read = file.read();

    // Assert
    assert!(matches!(&read, Err(SettingsFileError::Broken { path, kept_as, .. }) if path == file.path() && *kept_as == broken_path), "{read:?}");
    assert_eq!(fs::read_to_string(&broken_path).ok().as_deref(), Some(text));
    assert_eq!(names_in(folder.path()), ["settings.broken.json"]);
    assert_eq!(file.read(), Ok(Map::new()), "from then on there is no file");
}

#[test]
fn write_when_the_file_is_broken_should_keep_it_and_start_a_new_one() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let text = "these are not settings";
    fs::write(file.path(), text).expect("the file can be written");

    // Act
    let written = file.write(&values(json!({ "explorer.is-on": true })));

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(json_in(file.path()), json!({ "explorer.is-on": true }));
    assert_eq!(fs::read_to_string(folder.path().join("settings.broken.json")).ok().as_deref(), Some(text));
}

/// A broken file that cannot be kept under its other name, because something that cannot be replaced has that name, stays where it is.
#[test]
fn write_when_the_broken_file_cannot_be_kept_should_fail_and_not_overwrite_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let in_the_way = folder.path().join("settings.broken.json");
    fs::create_dir_all(&in_the_way).expect("the folder can be created");
    fs::write(in_the_way.join("notes.txt"), "mine").expect("the file can be written");
    fs::write(file.path(), "{ broken").expect("the file can be written");

    // Act
    let read = file.read();
    let written = file.write(&values(json!({ "explorer.is-on": true })));

    // Assert
    assert!(read.is_err(), "{read:?}");
    assert!(written.is_err(), "{written:?}");
    assert_eq!(fs::read_to_string(file.path()).ok().as_deref(), Some("{ broken"));
    assert_eq!(names_in(folder.path()), ["settings.broken.json", "settings.json"]);
}

/// A folder with the file's name is something that exists and cannot be read as a file, on every platform.
#[test]
fn read_and_write_when_the_file_cannot_be_read_should_fail_and_change_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    fs::create_dir_all(file.path()).expect("the folder can be created");

    // Act
    let read = file.read();
    let written = file.write(&values(json!({ "explorer.is-on": true })));

    // Assert
    assert!(matches!(&read, Err(SettingsFileError::Unreadable { path, .. }) if path == file.path()), "{read:?}");
    assert!(written.is_err(), "{written:?}");
    assert!(file.path().is_dir());
    assert_eq!(names_in(folder.path()), ["settings.json"], "it is not taken for a broken file");
}

#[test]
fn write_when_the_folder_cannot_be_created_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let in_the_way = folder.path().join("Rustide");
    fs::write(&in_the_way, "a file, not a folder").expect("the file can be written");

    // Act
    let written = SettingsFile::new(&in_the_way).write(&values(json!({ "explorer.is-on": true })));

    // Assert
    assert!(written.is_err(), "{written:?}");
    assert_eq!(fs::read_to_string(&in_the_way).ok().as_deref(), Some("a file, not a folder"));
}
