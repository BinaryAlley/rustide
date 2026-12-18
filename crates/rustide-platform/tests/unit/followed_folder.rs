//! Unit tests for [`FollowedFolder`].

use std::path::{Path, PathBuf};

use crate::{FolderDepth, followed_folder::FollowedFolder};

#[test]
fn reported_path_when_given_a_place_in_or_around_the_folder_should_go_by_its_depth() {
    // Arrange
    let cases = [
        ("the folder itself", "real", None, None),
        ("directly in the folder", "real/file.txt", Some("given/file.txt"), Some("given/file.txt")),
        ("in a subfolder", "real/inner/file.txt", None, Some("given/inner/file.txt")),
        ("around the folder", "", None, None),
        ("a folder whose name begins alike", "real-too/file.txt", None, None),
    ];

    for (case, real_path, expected_alone, expected_with_subfolders) in cases {
        for (depth, expected) in [(FolderDepth::FolderOnly, expected_alone), (FolderDepth::WithSubfolders, expected_with_subfolders)] {
            let followed = FollowedFolder { path: PathBuf::from("given"), real_path: PathBuf::from("real"), depth };

            // Act
            let reported = followed.reported_path(Path::new(real_path));

            // Assert
            assert_eq!(reported, expected.map(PathBuf::from), "case: {case}, {depth:?}");
        }
    }
}
