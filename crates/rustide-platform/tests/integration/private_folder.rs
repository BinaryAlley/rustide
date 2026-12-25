//! Integration tests for [`create_new_private_folder`].

use std::{fs, io};

use rustide_platform::create_new_private_folder;
use tempfile::TempDir;

/// Covers MEMPROF-100: nobody else can look into the folder with what a runtime tells.
#[test]
fn create_new_private_folder_when_nothing_is_there_should_create_it_for_this_user_alone() {
    // Arrange
    let parent = TempDir::new().expect("a temporary folder can be created");
    let path = parent.path().join("new");

    // Act
    create_new_private_folder(&path).expect("the folder can be created");

    // Assert
    assert!(path.is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;

        let mode = fs::metadata(&path).expect("the folder is there").permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
}

/// Covers MEMPROF-100: a folder that somebody else has put there is not used.
#[test]
fn create_new_private_folder_when_something_is_there_should_leave_it_and_say_so() {
    // Arrange
    let parent = TempDir::new().expect("a temporary folder can be created");
    let (folder, file) = (parent.path().join("folder"), parent.path().join("file"));
    fs::create_dir_all(&folder).expect("a folder can be created");
    fs::write(&file, "kept").expect("a file can be written");

    for path in [&folder, &file] {
        // Act
        let result = create_new_private_folder(path);

        // Assert
        assert_eq!(result.map_err(|error| error.kind()), Err(io::ErrorKind::AlreadyExists), "{path:?}");
    }
    assert_eq!(fs::read_to_string(&file).expect("the file is still there"), "kept");
}

#[test]
fn create_new_private_folder_when_its_parent_is_missing_should_return_not_found() {
    // Arrange
    let parent = TempDir::new().expect("a temporary folder can be created");

    // Act
    let result = create_new_private_folder(&parent.path().join("missing").join("new"));

    // Assert
    assert_eq!(result.map_err(|error| error.kind()), Err(io::ErrorKind::NotFound));
}
