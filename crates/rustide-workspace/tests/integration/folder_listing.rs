//! Integration tests for [`FolderListing`] (specs/solution-explorer/toolbar.md, SETOOL-024).

use std::{fs, path::Path};

use rustide_workspace::FolderListing;
use tempfile::TempDir;

/// Returns a temporary folder with the empty files `files`, written with `/`.
///
/// # Panics
///
/// Panics when they cannot be made, which makes the test fail.
#[expect(clippy::expect_used, reason = "files that cannot be made must fail the test")]
fn folder_with(files: &[&str]) -> TempDir {
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    for name in files {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap_or_else(|| folder.path())).expect("the folder can be made");
        fs::write(path, "").expect("the file can be written");
    }
    folder
}

/// Covers SETOOL-024: only what is directly in the folder is listed, and what Rustide itself keeps is not.
#[test]
fn read_when_a_folder_holds_files_and_folders_should_list_only_its_own_files() {
    // Arrange
    let folder = folder_with(&["words.txt", "Fern.cs", "bin/Debug/Shop.dll", ".rt/all-files.json"]);

    // Act
    let listing = FolderListing::read(folder.path());

    // Assert
    assert_eq!(listing.files(), ["Fern.cs", "words.txt"]);
}

/// Covers SETOOL-024: a folder that is not there holds nothing.
#[test]
fn read_when_the_folder_is_missing_should_be_empty() {
    // Act
    let listing = FolderListing::read(Path::new("this-folder-does-not-exist-anywhere"));

    // Assert
    assert_eq!(listing, FolderListing::default());
}
