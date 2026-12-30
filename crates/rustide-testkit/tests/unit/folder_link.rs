//! Unit tests for [`link_folder`].

use std::fs;

use crate::folder_link::link_folder;

#[test]
fn link_folder_when_the_folder_exists_or_comes_later_should_lead_to_it() {
    for is_there_first in [true, false] {
        // Arrange
        let root = tempfile::tempdir().expect("a temporary folder can be created");
        let (folder, link) = (root.path().join("folder"), root.path().join("link"));
        if is_there_first {
            fs::create_dir_all(&folder).expect("a folder can be created");
        }

        // Act
        let linked = link_folder(&folder, &link);

        // Assert
        assert!(linked.is_ok(), "there first: {is_there_first}, {linked:?}");
        assert_eq!(link.exists(), is_there_first);
        fs::create_dir_all(&folder).expect("a folder can be created");
        fs::write(folder.join("notes.txt"), "text").expect("a file can be written");
        assert_eq!(fs::read_to_string(link.join("notes.txt")).ok().as_deref(), Some("text"), "there first: {is_there_first}");
    }
}

#[test]
fn link_folder_when_something_is_there_already_should_fail_and_leave_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let taken = root.path().join("taken");
    fs::write(&taken, "text").expect("a file can be written");

    // Act
    let linked = link_folder(root.path(), &taken);

    // Assert
    assert!(linked.is_err());
    assert_eq!(fs::read_to_string(&taken).ok().as_deref(), Some("text"));
}

#[test]
fn link_folder_when_the_paths_are_written_with_slashes_should_lead_to_the_folder() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    fs::create_dir_all(root.path().join("one/folder")).expect("a folder can be created");
    fs::write(root.path().join("one/folder/notes.txt"), "text").expect("a file can be written");

    // Act
    let linked = link_folder(&root.path().join("one/folder"), &root.path().join("one/link"));

    // Assert
    assert!(linked.is_ok(), "{linked:?}");
    assert_eq!(fs::read_to_string(root.path().join("one/link/notes.txt")).ok().as_deref(), Some("text"));
}
