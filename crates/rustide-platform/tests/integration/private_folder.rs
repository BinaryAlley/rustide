//! Tests for the folders that only the user can look into.

use std::{fs, io};

use rustide_platform::{create_new_private_folder, create_private_folder, is_private_folder};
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

/// Covers MCPOPTIONS-063: what is made for the user alone is known as that, however it was made.
#[test]
fn is_private_folder_when_the_folder_was_made_private_should_return_true() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let (new, deep) = (root.path().join("new"), root.path().join("deeper").join("folder"));
    create_new_private_folder(&new).expect("the folder can be created");
    create_private_folder(&deep).expect("the folders can be created");

    // Act
    let found = [&new, &deep].map(|folder| is_private_folder(folder).ok());

    // Assert
    assert_eq!(found, [Some(true); 2]);
}

/// Covers MCPOPTIONS-063: nothing and a file are no such folder.
#[test]
fn is_private_folder_when_there_is_no_folder_should_not_return_true() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let file = root.path().join("file");
    fs::write(&file, "text").expect("the file can be written");

    // Act
    let (missing, of_file) = (is_private_folder(&root.path().join("missing")), is_private_folder(&file));

    // Assert
    assert!(missing.is_err());
    assert_eq!(of_file.ok(), Some(false));
}

/// Covers MCPOPTIONS-063: any right of anybody else makes the folder one that others can use.
#[cfg(unix)]
#[test]
fn is_private_folder_when_others_have_a_right_should_return_false() {
    use std::os::unix::fs::PermissionsExt as _;

    for mode in [0o710, 0o701, 0o740, 0o777] {
        // Arrange
        let folder = TempDir::new().expect("a temporary folder can be created");
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(mode)).expect("the folder is there");

        // Act
        let is_private = is_private_folder(folder.path());

        // Assert
        assert_eq!(is_private.ok(), Some(false), "mode: {mode:o}");
    }
}
