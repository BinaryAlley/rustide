//! Unit tests for [`RememberedConfigurationsFile`].

use std::fs;

use crate::RememberedConfigurationsFile;

#[test]
fn read_when_file_does_not_exist_should_return_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());

    // Act
    let remembered = file.read();

    // Assert
    assert_eq!(remembered, Ok(Vec::new()));
}

#[test]
fn remember_when_called_should_put_the_pair_first_and_replace_the_earlier_one() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    let first = folder.path().join("First.sln");
    let second = folder.path().join("Second.sln");

    // Act
    file.remember(&first, "Debug", "Any CPU").expect("the file can be written");
    file.remember(&second, "Release", "x64").expect("the file can be written");
    file.remember(&first, "Release", "x64").expect("the file can be written");
    let read = file.read();

    // Assert
    let remembered = read.expect("the file reads");
    assert_eq!(remembered.len(), 2);
    assert_eq!(remembered[0].solution_path, first);
    assert_eq!((remembered[0].configuration.as_str(), remembered[0].platform.as_str()), ("Release", "x64"));
    assert_eq!(remembered[1].solution_path, second);
}

#[test]
fn read_when_entries_are_incomplete_should_leave_them_out() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    let ok = folder.path().join("Ok.sln");
    let incomplete = serde_json::json!({
        "format": 1,
        "solutions": [
            { "path": "relative.sln", "configuration": "Debug", "platform": "Any CPU" },
            { "path": ok.to_string_lossy(), "configuration": "Debug", "platform": "Any CPU" },
            { "path": folder.path().join("NoName.sln").to_string_lossy() },
        ],
    });
    fs::write(file.path(), incomplete.to_string()).expect("the file can be written");

    // Act
    let remembered = file.read().expect("the file reads");

    // Assert
    assert_eq!(remembered.len(), 1);
    assert_eq!(remembered[0].solution_path, ok);
}

#[test]
fn read_when_a_newer_rustide_wrote_the_file_should_return_newer_and_leave_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    fs::write(file.path(), r#"{"format":99,"solutions":[]}"#).expect("the file can be written");

    // Act
    let result = file.read();

    // Assert
    assert!(matches!(result, Err(crate::RememberedConfigurationsFileError::Newer { format: 99, .. })), "unexpected result: {result:?}");
}

#[test]
fn read_when_file_makes_no_sense_should_keep_it_under_another_name() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    fs::write(file.path(), "not json").expect("the file can be written");

    // Act
    let result = file.read();

    // Assert
    assert!(matches!(result, Err(crate::RememberedConfigurationsFileError::Unusable { .. })), "unexpected result: {result:?}");
    assert!(folder.path().join("solution-configurations.broken.json").exists());
}

#[test]
fn remember_when_solution_paths_differ_only_in_case_should_replace_the_entry() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    let path = folder.path().join("Shop.sln");

    // Act
    file.remember(&path, "Debug", "Any CPU").expect("the file can be written");
    file.remember(&path, "Release", "x64").expect("the file can be written");
    let remembered = file.read().expect("the file reads");

    // Assert
    assert_eq!(remembered.len(), 1);
    assert_eq!(remembered[0].configuration, "Release");
}
