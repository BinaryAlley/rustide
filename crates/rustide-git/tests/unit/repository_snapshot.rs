//! Unit tests for [`RepositorySnapshot`].

use std::fs;

use rustide_testkit::Override;
use tempfile::TempDir;

use crate::{
    RepositoryPath,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};

/// Covers GITBASE-013: a change in build output also changes the folder that holds it, which the operating system reports as well.
#[test]
fn is_ignored_when_a_path_is_given_should_be_true_only_for_ignored_folders_and_what_lies_in_them() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    fs::create_dir_all(folder.path().join("src").join("bin")).expect("the folder is writable");
    fs::write(folder.path().join("obj"), "a file").expect("the folder is writable");
    let mut snapshot_fixture = RepositorySnapshotFixture::default();
    let snapshot = snapshot_fixture.create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(folder.path().to_owned()),
        ignored_folders: Override::Fixed(["src/bin", "obj", "gone"].map(|name| RepositoryPath::from_bytes(name.as_bytes().to_vec())).to_vec()),
        ..RepositorySnapshotOverrides::default()
    });
    let cases = [
        ("inside", folder.path().join("src").join("bin").join("Shop.dll"), true),
        ("inside one that has gone", folder.path().join("gone").join("a.txt"), true),
        ("the folder itself", folder.path().join("src").join("bin"), true),
        ("a file in the place of the folder", folder.path().join("obj"), false),
        ("the folder, which has gone", folder.path().join("gone"), false),
        ("the folder around it", folder.path().join("src"), false),
        ("a name that only begins the same", folder.path().join("src").join("bind.txt"), false),
        ("the top folder", folder.path().to_owned(), false),
        ("elsewhere", folder.path().with_file_name("src").join("bin").join("a.txt"), false),
    ];

    for (case, path, expected) in cases {
        // Act
        let is_ignored = snapshot.is_ignored(&path);

        // Assert
        assert_eq!(is_ignored, expected, "case: {case}");
    }
}
