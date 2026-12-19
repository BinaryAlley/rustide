//! Unit tests for [`TemporaryFile`].

use std::{fs, path::Path};

use crate::temporary_file::{TemporaryFile, is_temporary_file};

#[test]
fn create_beside_when_called_again_should_give_every_file_a_name_of_its_own() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let target = folder.path().join("notes.txt");
    let first = TemporaryFile::create_beside(&target).expect("a file can be created");

    // Act
    let second = TemporaryFile::create_beside(&target).expect("a file can be created");

    // Assert
    assert_ne!(first.path(), second.path());
    for temporary in [&first, &second] {
        assert_eq!(temporary.path().parent(), Some(folder.path()));
        assert!(temporary.path().is_file() && is_temporary_file(temporary.path()), "{temporary:?}");
    }
    assert!(!target.exists());
}

#[test]
fn create_beside_when_the_folder_is_missing_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let created = TemporaryFile::create_beside(&folder.path().join("missing").join("notes.txt"));

    // Assert
    assert!(created.is_err(), "{created:?}");
}

/// Covers FILECMD-038: a save that fails half way leaves nothing beside the file.
#[test]
fn drop_when_the_file_was_not_put_in_place_should_delete_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let temporary = TemporaryFile::create_beside(&folder.path().join("notes.txt")).expect("a file can be created");
    fs::write(temporary.path(), "half").expect("the file can be written");

    // Act
    drop(temporary);

    // Assert
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(0));
}

#[test]
fn put_in_place_when_there_is_a_file_already_should_replace_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let target = folder.path().join("notes.txt");
    fs::write(&target, "old").expect("the file can be written");
    let temporary = TemporaryFile::create_beside(&target).expect("a file can be created");
    fs::write(temporary.path(), "new").expect("the file can be written");

    // Act
    let replaced = temporary.put_in_place(&target);

    // Assert
    assert!(replaced.is_ok(), "{replaced:?}");
    assert_eq!(fs::read_to_string(&target).ok().as_deref(), Some("new"));
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1));
}

/// Covers FILECMD-038: a save that fails at its last step leaves nothing beside the file either.
#[test]
fn put_in_place_when_that_is_not_possible_should_delete_the_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let target = folder.path().join("a folder with something in it");
    fs::create_dir_all(target.join("inner")).expect("the folder can be created");
    let temporary = TemporaryFile::create_beside(&target).expect("a file can be created");

    // Act
    let replaced = temporary.put_in_place(&target);

    // Assert
    assert!(replaced.is_err(), "{replaced:?}");
    assert!(target.join("inner").is_dir());
    assert_eq!(fs::read_dir(folder.path()).map(Iterator::count).ok(), Some(1));
}

#[test]
fn is_temporary_file_when_a_name_only_looks_alike_should_return_false() {
    // Arrange
    let cases = [
        (".rustide-save-0123456789abcdef.tmp", true),
        ("project/.rustide-save-0123456789abcdef.tmp", true),
        (".rustide-save-0123456789abcdef.tmp/inner.txt", false),
        (".rustide-save-0123456789abcde.tmp", false),
        (".rustide-save-0123456789abcdeg.tmp", false),
        (".rustide-save-0123456789ABCDEF.tmp", false),
        (".rustide-save-.tmp", false),
        ("notes.txt.rustide-save", false),
        ("", false),
    ];

    for (path, expected) in cases {
        // Act
        let is_temporary = is_temporary_file(Path::new(path));

        // Assert
        assert_eq!(is_temporary, expected, "{path}");
    }
}
