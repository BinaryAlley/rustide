//! Unit tests for [`ChangedFiles`].

use std::{
    fs,
    path::{Path, PathBuf},
};

use tempfile::TempDir;

use crate::{ChangedFiles, named_file::NamedFile, path_pattern::path_names};

/// Returns the paths of `files`.
fn paths(files: &[NamedFile]) -> Vec<PathBuf> {
    files.iter().map(|file| file.path().to_path_buf()).collect()
}

/// Covers OUTSIDE-066: a file is there or gone, whatever else has its name, and one on a drive that is not there is neither.
#[test]
fn on_disk_when_files_are_there_gone_or_out_of_reach_should_tell_them_apart() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be made");
    let [there, gone, now_a_folder] = ["There.cs", "Gone.cs", "Folder.cs"].map(|name| folder.path().join(name));
    fs::write(&there, "").expect("the file can be written");
    fs::create_dir_all(&now_a_folder).expect("the folder can be made");

    // Act
    let files = ChangedFiles::on_disk([&there, &gone, &now_a_folder, &there].map(PathBuf::as_path));

    // Assert
    assert_eq!(paths(files.present()), [there], "a file that is named twice is there once");
    assert_eq!(paths(files.gone()), [now_a_folder, gone]);
}

#[test]
fn below_when_other_folders_begin_with_the_same_letters_should_return_only_what_is_in_the_folder() {
    // Arrange
    let names = ["/a/App.Tests/One.cs", "/a/App/Two.cs", "/a/App/Models/Three.cs", "/a/App", "/a/Apps/Four.cs", "/b/App/Five.cs"];
    let files = ChangedFiles::new(names.iter().map(PathBuf::from), []);
    let cases: [(&str, &[&str]); 4] =
        [("/a/app", &["/a/App", "/a/App/Models/Three.cs", "/a/App/Two.cs"]), ("/b", &["/b/App/Five.cs"]), ("/c", &[]), ("/a/App/Two.cs", &["/a/App/Two.cs"])];

    for (folder, expected) in cases {
        // Act
        let found = NamedFile::below(files.present(), &path_names(Path::new(folder)));

        // Assert
        assert_eq!(paths(found), expected.iter().map(PathBuf::from).collect::<Vec<_>>(), "case: {folder}");
    }
}

/// Covers FILEOP-091: only what is there under its new name counts as renamed, a file as well as a folder.
#[test]
fn with_renames_on_disk_when_a_new_name_is_not_there_should_leave_it_out() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be made");
    let [old, new, new_folder, missing] = ["Old.cs", "New.cs", "Data", "Missing.cs"].map(|name| folder.path().join(name));
    fs::write(&new, "").expect("the file can be written");
    fs::create_dir_all(&new_folder).expect("the folder can be made");
    let renames = [(old.clone(), new), (old.clone(), new_folder), (old, missing)];

    // Act
    let files = ChangedFiles::new([], []).with_renames_on_disk(&renames);

    // Assert
    assert_eq!(files.renames(), &renames[..2]);
}
