//! Unit tests for [`FollowedPlace`].

use std::{fs, path::Path};

use rustide_platform::PathDestination;
use rustide_testkit::link_folder;
use tempfile::TempDir;

use super::FollowedPlace;

/// Covers FILEOP-212: what is reached through a link is where the link leads, and a link itself is where it lies.
#[test]
fn follow_all_when_a_folder_is_a_link_should_follow_what_is_in_it_and_not_the_link() {
    // Arrange
    let root = TempDir::new().expect("a folder can be made");
    let (elsewhere, inside) = (root.path().join("elsewhere"), root.path().join("inside"));
    for folder in [&elsewhere, &inside] {
        fs::create_dir_all(folder).expect("a folder can be made");
    }
    fs::write(elsewhere.join("a.txt"), "").expect("a file can be written");
    let link = inside.join("link");
    link_folder(&elsewhere, &link).expect("the link can be made");

    // Act
    let places = FollowedPlace::follow_all([link.join("a.txt"), link.clone(), inside.join("later.txt")]);

    // Assert
    let real = |folder: &Path| PathDestination::of(folder).path().expect("the folder is there").to_path_buf();
    let expected = [real(&elsewhere).join("a.txt"), real(&inside).join("link"), real(&inside).join("later.txt")];
    let found: Vec<_> = places.iter().filter_map(|place| place.destination().path()).collect();
    assert_eq!(found, expected);
    assert_eq!(places.first().map(FollowedPlace::path), Some(link.join("a.txt").as_path()));
}

/// Covers FILEOP-212: what lies in the data of Git is known to do so.
#[test]
fn follow_all_when_the_folder_is_that_of_git_should_say_so() {
    // Arrange
    let root = TempDir::new().expect("a folder can be made");
    fs::create_dir_all(root.path().join(".git")).expect("a folder can be made");

    // Act
    let places = FollowedPlace::follow_all([root.path().join(".git").join("config"), root.path().join("a.txt")]);

    // Assert
    assert_eq!(places.iter().map(|place| place.destination().is_in_git_folder()).collect::<Vec<_>>(), [true, false]);
}
