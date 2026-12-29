//! Unit tests for [`RememberedConfigurationsFile`].

use std::fs;

use crate::{LaunchProfileKey, RememberedConfigurationsFile, StartupChoice};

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

/// Covers STARTBAR-013: the startup project is remembered with the solution.
#[test]
fn remember_startup_project_when_called_should_keep_the_project_with_the_pair() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    let solution = folder.path().join("Shop.sln");
    let project = folder.path().join("App").join("App.csproj");

    // Act
    let result = file.remember_startup_project(&solution, "Debug", "Any CPU", &project);

    // Assert
    assert_eq!(result, Ok(()));
    let remembered = file.read().expect("the file reads");
    assert_eq!(remembered.len(), 1);
    assert_eq!(remembered[0].startup_project.as_deref(), Some(project.as_path()));
    assert_eq!((remembered[0].configuration.as_str(), remembered[0].platform.as_str()), ("Debug", "Any CPU"));
}

/// Covers STARTBAR-013 and BUILDCONFIG-022: choosing another pair leaves the remembered startup project alone.
#[test]
fn remember_when_a_startup_project_is_remembered_should_keep_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    let solution = folder.path().join("Shop.sln");
    let project = folder.path().join("App").join("App.csproj");
    file.remember_startup_project(&solution, "Debug", "Any CPU", &project).expect("the file can be written");

    // Act
    let result = file.remember(&solution, "Release", "x64");

    // Assert
    assert_eq!(result, Ok(()));
    let remembered = file.read().expect("the file reads");
    assert_eq!(remembered.len(), 1);
    assert_eq!(remembered[0].startup_project.as_deref(), Some(project.as_path()));
    assert_eq!((remembered[0].configuration.as_str(), remembered[0].platform.as_str()), ("Release", "x64"));
}

#[test]
fn read_when_no_startup_project_was_chosen_should_return_none_for_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    let solution = folder.path().join("Shop.sln");
    file.remember(&solution, "Debug", "Any CPU").expect("the file can be written");

    // Act
    let remembered = file.read().expect("the file reads");

    // Assert
    assert_eq!(remembered.len(), 1);
    assert_eq!(remembered[0].startup_project, None);
}

#[test]
fn read_when_the_startup_project_is_not_an_absolute_path_should_leave_it_out_and_keep_the_pair() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    let solution = folder.path().join("Shop.sln");
    let cases = [("a relative path", serde_json::json!("App/App.csproj")), ("a number", serde_json::json!(7)), ("an empty text", serde_json::json!(""))];

    for (case, startup_project) in cases {
        let written = serde_json::json!({
            "format": 1,
            "solutions": [{ "path": solution.to_string_lossy(), "configuration": "Debug", "platform": "Any CPU", "startupProject": startup_project }],
        });
        fs::write(file.path(), written.to_string()).expect("the file can be written");

        // Act
        let remembered = file.read().expect("the file reads");

        // Assert
        assert_eq!(remembered.len(), 1, "case: {case}");
        assert_eq!(remembered[0].startup_project, None, "case: {case}");
        assert_eq!(remembered[0].configuration, "Debug", "case: {case}");
    }
}

/// Covers REFS-058: each startup choice is remembered with the solution.
#[test]
fn remember_startup_choice_when_called_should_keep_the_choice_with_everything_else() {
    let profile = LaunchProfileKey { name: "Both".to_owned(), is_shared: true };
    for choice in [StartupChoice::CurrentSelection, StartupChoice::Profile(profile), StartupChoice::Single] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = RememberedConfigurationsFile::new(folder.path());
        let solution = folder.path().join("Shop.sln");
        let project = folder.path().join("App").join("App.csproj");
        file.remember_startup_project(&solution, "Debug", "Any CPU", &project).expect("the file can be written");

        // Act
        let result = file.remember_startup_choice(&solution, "Debug", "Any CPU", &choice);
        file.remember(&solution, "Release", "x64").expect("the file can be written");

        // Assert
        assert_eq!(result, Ok(()));
        let remembered = file.read().expect("the file reads");
        assert_eq!(remembered[0].startup_choice, choice);
        assert_eq!(remembered[0].startup_project.as_deref(), Some(project.as_path()));
    }
}

/// Covers REFS-058: a solution without a choice that makes sense has the single startup project.
#[test]
fn read_when_the_startup_choice_makes_no_sense_should_return_the_single_project() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = RememberedConfigurationsFile::new(folder.path());
    let solution = folder.path().join("Shop.sln");
    let cases = [serde_json::json!(null), serde_json::json!("other"), serde_json::json!({ "profile": 7 }), serde_json::json!({ "isShared": true })];

    for startup_choice in cases {
        let written = serde_json::json!({
            "format": 1,
            "solutions": [{ "path": solution.to_string_lossy(), "configuration": "Debug", "platform": "Any CPU", "startupChoice": startup_choice }],
        });
        fs::write(file.path(), written.to_string()).expect("the file can be written");

        // Act
        let remembered = file.read().expect("the file reads");

        // Assert
        assert_eq!(remembered[0].startup_choice, StartupChoice::Single, "case: {startup_choice}");
    }
}
