//! Unit tests for [`SettingsFile`] (ADR 0004).

use std::{fs, thread};

use serde_json::{Map, Value, json};

use crate::{SettingsFile, SettingsFileError};

/// Returns the object that gives `name` the value `value`.
fn one(name: &str, value: Value) -> Map<String, Value> {
    [(name.to_owned(), value)].into_iter().collect()
}

#[test]
fn read_when_the_file_starts_with_a_byte_order_mark_should_give_its_values() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let cases = [("an object", "\u{feff}{ \"explorer.is-on\": true }", one("explorer.is-on", json!(true))), ("nothing else", "\u{feff}", Map::new())];

    for (case, text, expected) in cases {
        fs::write(file.path(), text).expect("the file can be written");

        // Act
        let read = file.read();

        // Assert
        assert_eq!(read, Ok(expected), "case: {case}");
        assert_eq!(fs::read_to_string(file.path()).ok().as_deref(), Some(text), "case: {case}");
    }
}

#[test]
fn read_when_a_file_was_kept_aside_before_should_replace_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let kept = folder.path().join("settings.broken.json");
    fs::write(&kept, "the earlier one").expect("the file can be written");
    fs::write(file.path(), "{} // the later one").expect("the file can be written");

    // Act
    let read = file.read();

    // Assert
    assert!(matches!(read, Err(SettingsFileError::Broken { .. })), "{read:?}");
    assert_eq!(fs::read_to_string(&kept).ok().as_deref(), Some("{} // the later one"));
}

/// Covers the lock of ADR 0004: changes that instances write at the same moment are all in the file afterwards.
#[test]
fn write_when_instances_write_at_once_should_lose_no_change() {
    // Arrange
    const CHANGE_COUNT: usize = 25;
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let start = |instance: usize| {
        let file = SettingsFile::new(folder.path());
        thread::spawn(move || (0..CHANGE_COUNT).filter(|change| file.write(&one(&format!("{instance}.{change}"), json!(change))).is_ok()).count())
    };

    // Act
    let instances = [0, 1, 2, 3].map(start);

    // Assert
    let written = instances.map(|instance| instance.join().unwrap_or_default());
    let names = SettingsFile::new(folder.path()).read().map(|values| values.len());
    assert_eq!((written, names), ([CHANGE_COUNT; 4], Ok(CHANGE_COUNT * 4)));
}

/// A number that nobody here knows does not drift a little with every write.
#[test]
fn write_when_the_file_has_fractions_should_keep_them_exactly() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    let fractions: Vec<f64> = (1..=1_000_u32).map(|divisor| 1.0e-7 / f64::from(divisor)).collect();
    fs::write(file.path(), format!("{{\"unknown.fractions\": {fractions:?}}}")).expect("the file can be written");

    // Act
    let written = file.write(&one("explorer.is-on", json!(true)));

    // Assert
    let kept = file.read().ok().and_then(|values| values.get("unknown.fractions").cloned()).and_then(|list| serde_json::from_value::<Vec<f64>>(list).ok());
    assert_eq!(written, Ok(()));
    assert!(kept == Some(fractions), "a fraction changed");
}

#[test]
fn write_when_the_new_file_cannot_be_put_in_place_should_fail_and_keep_the_old_one() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = SettingsFile::new(folder.path());
    fs::write(file.path(), "{\"explorer.is-on\": false}").expect("the file can be written");
    let usual = fs::metadata(file.path()).expect("the file is there").permissions();
    let mut protected = usual.clone();
    protected.set_readonly(true);
    fs::set_permissions(file.path(), protected).expect("the file can be protected against writing");

    // Act
    let written = file.write(&one("explorer.is-on", json!(true)));

    // Assert
    fs::set_permissions(file.path(), usual).expect("the protection can be taken away, so that the folder can be deleted");
    assert!(matches!(&written, Err(SettingsFileError::Unwritable { path, .. }) if path == file.path()), "{written:?}");
    assert_eq!(file.read(), Ok(one("explorer.is-on", json!(false))));
}

/// Covers MCPOPTIONS-044 and MCPOPTIONS-046: a look gives what the file holds and nothing else, and leaves a broken file where it is.
#[test]
fn peek_when_the_file_cannot_be_understood_should_give_nothing_and_leave_it() {
    let cases = [
        ("an object", Some("{ \"mcp.enabled\": true }"), Some(one("mcp.enabled", json!(true)))),
        ("half", Some("{ \"mcp.en"), None),
        ("a list", Some("[]"), None),
    ];
    for (case, text, expected) in cases.into_iter().chain([("no file", None, Some(Map::new()))]) {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = SettingsFile::new(folder.path());
        if let Some(written) = text {
            fs::write(file.path(), written).expect("the file can be written");
        }

        // Act
        let peeked = file.peek();

        // Assert
        assert_eq!(peeked, expected, "case: {case}");
        assert_eq!(fs::read_to_string(file.path()).ok().as_deref(), text, "case: {case}");
        assert!(!folder.path().join("settings.broken.json").exists(), "case: {case}");
    }
}
