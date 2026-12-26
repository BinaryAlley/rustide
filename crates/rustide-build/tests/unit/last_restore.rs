//! Unit tests for [`LastRestore`], [`written_files`] and [`content_mark`]: what a restore leaves behind, and files that only look like that.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use serde_json::json;

use crate::last_restore::{LastRestore, MAXIMUM_RESULTS_LENGTH, RESULTS_FILE, content_mark, written_files};

#[test]
fn read_when_the_file_is_as_nuget_writes_it_should_return_how_it_ended_and_the_packages() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let package = folder.path().join("tiny.1.0.0.nupkg.sha512");
    let noted = json!({ "version": 2, "dgSpecHash": "3yvgIR8hJLI=", "success": false, "expectedPackageFiles": [package], "logs": [{ "code": "NU1102" }] });
    fs::write(folder.path().join(RESULTS_FILE), noted.to_string()).expect("the file can be written");

    // Act
    let last = LastRestore::read(folder.path());

    // Assert
    assert_eq!(last, Some(LastRestore { has_succeeded: false, package_files: vec![package] }));
}

/// A repository can come with such a file. Asking another computer for a package that the file names would tell that computer who opened the repository.
#[test]
fn read_when_a_package_is_elsewhere_than_the_project_should_not_believe_the_file() {
    for path in [r"\\server\share\tiny.nupkg.sha512", r"\\?\UNC\server\share\tiny.nupkg.sha512", "//server/share/tiny.nupkg.sha512", "tiny.nupkg.sha512"] {
        if cfg!(not(windows)) && Path::new(path).is_absolute() {
            continue;
        }
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let noted = json!({ "success": true, "expectedPackageFiles": [path] });
        fs::write(folder.path().join(RESULTS_FILE), noted.to_string()).expect("the file can be written");

        // Act
        let last = LastRestore::read(folder.path());

        // Assert
        assert_eq!(last, None, "{path}");
    }
}

#[test]
fn read_when_the_file_is_longer_than_any_real_one_should_not_read_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = File::create(folder.path().join(RESULTS_FILE)).expect("the file can be created");
    file.set_len(MAXIMUM_RESULTS_LENGTH + 1).expect("the file can be made long");

    // Act
    let last = LastRestore::read(folder.path());

    // Assert
    assert_eq!(last, None);
}

#[test]
fn read_when_there_is_no_file_should_return_none() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let last = LastRestore::read(folder.path());

    // Assert
    assert_eq!(last, None);
}

#[test]
fn written_files_when_the_project_has_a_name_with_dots_should_keep_all_of_it() {
    // Act
    let written = written_files(Path::new("obj"), Path::new("Shop/Shop.Web.csproj"));

    // Assert
    let expected = ["project.assets.json", "Shop.Web.csproj.nuget.g.props", "Shop.Web.csproj.nuget.g.targets"].map(|name| PathBuf::from("obj").join(name));
    assert_eq!(written, expected);
}

#[test]
fn content_mark_when_files_are_read_should_tell_contents_apart_and_not_files() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let long = "0123456789".repeat(20_000);
    let write = |name: &str, content: &str| {
        let path = folder.path().join(name);
        fs::write(&path, content).map(|()| path)
    };
    let first = write("first", &long).expect("the file can be written");
    let same = write("same", &long).expect("the file can be written");
    let other = write("other", &format!("{long}.")).expect("the file can be written");

    // Act
    let marks = [first, same, other, folder.path().join("missing")].map(|path| content_mark(&path));

    // Assert
    let [first_mark, same_mark, other_mark, missing_mark] = marks;
    assert!(first_mark.is_some() && first_mark == same_mark, "{marks:?}");
    assert!(other_mark.is_some() && other_mark != first_mark, "{marks:?}");
    assert_eq!(missing_mark, None);
}
