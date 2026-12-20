//! Integration tests for [`rustide_platform::is_hidden_folder`] and [`rustide_platform::hide_folder`].

use std::{fs, process::Command};

use rustide_platform::{hide_folder, is_hidden_folder};
use tempfile::TempDir;

/// Covers FINDFILES-012.
#[test]
fn is_hidden_folder_when_called_should_tell_hidden_and_system_folders_from_others() {
    for (name, mark, expected) in [("shown", None, false), ("hidden", Some("+h"), true), ("system", Some("+s"), true)] {
        // Arrange
        let root = TempDir::new().expect("a temporary folder can be created");
        let folder = root.path().join(if expected && !cfg!(windows) { format!(".{name}") } else { name.to_owned() });
        fs::create_dir_all(&folder).expect("the folder can be created");
        if let Some(mark) = mark.filter(|_| cfg!(windows)) {
            let status = Command::new("attrib").arg(mark).arg(&folder).status().expect("attrib can be started");
            assert!(status.success(), "{name}: attrib ended with {status}");
        }
        let metadata = fs::metadata(&folder).expect("the folder exists");

        // Act
        let is_hidden = is_hidden_folder(&folder, &metadata);

        // Assert
        assert_eq!(is_hidden, expected, "{name}");
    }
}

/// Covers SOLSTATE-002.
#[test]
fn hide_folder_when_the_name_begins_with_a_dot_should_hide_it_on_every_system() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let folder = root.path().join(".rt");
    fs::create_dir_all(&folder).expect("the folder can be created");

    // Act
    let hidden = hide_folder(&folder);

    // Assert
    assert!(hidden.is_ok(), "{hidden:?}");
    assert!(fs::metadata(&folder).is_ok_and(|metadata| is_hidden_folder(&folder, &metadata)));
}

#[cfg(windows)]
#[test]
fn hide_folder_when_the_folder_is_missing_should_fail() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");

    // Act
    let hidden = hide_folder(&root.path().join(".rt"));

    // Assert
    assert!(hidden.is_err(), "{hidden:?}");
}
