//! Unit tests for [`runtime_diagnostics_path`].

use std::{
    fs::{self, File},
    time::{Duration, SystemTime},
};

use tempfile::TempDir;

use crate::{runtime_diagnostics_path, runtime_diagnostics_path::newest_socket};

#[test]
fn newest_socket_when_an_older_process_had_the_same_number_should_return_the_newer_one() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let now = SystemTime::now();
    let names = ["dotnet-diagnostic-42-900-socket", "dotnet-diagnostic-42-100-socket", "dotnet-diagnostic-421-5-socket", "dotnet-diagnostic-42-7-other", "x"];
    for (name, age) in names.into_iter().zip([50, 100, 0, 0, 0]) {
        let file = File::create(folder.path().join(name)).expect("the file can be created");
        file.set_modified(now - Duration::from_secs(age)).expect("its time can be set");
    }

    // Act
    let found = newest_socket(folder.path(), 42);

    // Assert
    assert_eq!(found, Some(folder.path().join("dotnet-diagnostic-42-900-socket")));
}

#[test]
fn newest_socket_when_there_is_none_should_return_none() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let missing = folder.path().join("missing");
    fs::write(folder.path().join("dotnet-diagnostic-43-1-socket"), "").expect("the file can be written");

    // Act
    let found = [newest_socket(folder.path(), 42), newest_socket(&missing, 42)];

    // Assert
    assert_eq!(found, [None, None]);
}

#[cfg(windows)]
#[test]
fn runtime_diagnostics_path_when_called_should_name_the_documented_pipe() {
    // Act
    let path = runtime_diagnostics_path(42);

    // Assert
    assert_eq!(path, Some(r"\\.\pipe\dotnet-diagnostic-42".into()));
}

#[cfg(unix)]
#[test]
fn runtime_diagnostics_path_when_no_runtime_has_this_number_should_return_none() {
    // Act
    let path = runtime_diagnostics_path(u32::MAX);

    // Assert
    assert_eq!(path, None);
}
