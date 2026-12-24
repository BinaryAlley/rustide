//! Integration tests for [`write_private_file`] and [`put_whole_file`]: files of Rustide's own, which are replaced as a whole.

use std::{fs, io, path::Path};

use rustide_platform::{put_whole_file, write_private_file};

/// A function that writes a file.
type WriteFile = fn(&Path, &[u8]) -> io::Result<()>;

/// The two functions, which differ only in who can read the file and in how safe it is from a power failure.
const FUNCTIONS: [(&str, WriteFile); 2] = [("write_private_file", write_private_file), ("put_whole_file", put_whole_file)];

#[test]
fn write_private_file_and_put_whole_file_when_called_should_replace_everything_and_leave_nothing_else() {
    for (name, write) in FUNCTIONS {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("key");

        for content in ["a longer content", "", "new"] {
            // Act
            let written = write(&path, content.as_bytes());

            // Assert
            assert!(written.is_ok(), "case: {name}: {written:?}");
            assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some(content), "case: {name}");
            assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1), "case: {name}");
        }
    }
}

#[test]
fn write_private_file_and_put_whole_file_when_a_folder_has_the_name_or_none_is_there_should_fail_and_change_nothing() {
    for (name, write) in FUNCTIONS {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let taken = folder.path().join("key");
        fs::create_dir_all(taken.join("inside")).expect("the folder can be created");

        // Act
        let results = [write(&taken, b"new"), write(&folder.path().join("missing").join("key"), b"new")];

        // Assert
        assert!(results.iter().all(Result::is_err), "case: {name}: {results:?}");
        assert!(taken.join("inside").is_dir(), "case: {name}");
        assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1), "case: {name}");
    }
}

/// Covers ADR 0007, point 5.
#[cfg(unix)]
#[test]
fn write_private_file_when_others_could_read_the_earlier_one_should_let_only_the_user_read_the_new_one() {
    use std::{fs::Permissions, os::unix::fs::PermissionsExt as _};

    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("key");
    fs::write(&path, "old").expect("the file can be written");
    fs::set_permissions(&path, Permissions::from_mode(0o644)).expect("the rights can be changed");

    // Act
    write_private_file(&path, b"new").expect("the folder is writable");

    // Assert
    let mode = fs::metadata(&path).expect("the file is there").permissions().mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
}
