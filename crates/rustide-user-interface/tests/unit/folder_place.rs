//! Unit tests for [`FolderPlace`].

use std::path::{Path, PathBuf};

use rustide_platform::PathDestination;

use crate::FolderPlace;

/// Returns a place whose name leads to the folder `real` next to it, as a link does.
fn linked_place(parent: &Path) -> FolderPlace {
    FolderPlace { path: parent.join("link"), followed_path: Some(parent.join("real")) }
}

#[test]
fn follow_when_the_folder_exists_should_find_out_where_it_leads_and_keep_its_name() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let named = FolderPlace::new(folder.path());

    // Act
    let followed = named.clone().follow();

    // Assert
    assert_eq!((named.path(), named.followed_path()), (folder.path(), None));
    assert_eq!(followed.path(), folder.path());
    assert_eq!(followed.followed_path(), PathDestination::of(folder.path()).path());
}

/// Covers the case that the disk can no longer tell: what was found out before stays.
#[test]
fn follow_when_nobody_can_say_where_the_name_leads_should_keep_what_was_known() {
    // Arrange
    let known = PathBuf::from("known");
    let place = FolderPlace { path: PathBuf::new(), followed_path: Some(known.clone()) };

    // Act
    let followed = place.follow();

    // Assert
    assert_eq!(followed.followed_path(), Some(known.as_path()));
}

/// Covers MCPOPTIONS-059: without the disk both names of a folder count, and with it only where it leads.
#[test]
fn holds_when_the_name_leads_elsewhere_should_go_by_where_it_leads() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let place = linked_place(folder.path());
    let cases =
        [("link/file.txt", true, false), ("real/file.txt", true, true), ("real", true, true), ("really/file.txt", false, false), ("other", false, false)];

    for (name, expected_by_name, expected_on_disk) in cases {
        let destination = PathDestination::by_name(&folder.path().join(name));

        // Act
        let answers = (place.may_hold(&destination), place.holds(&destination));

        // Assert
        assert_eq!(answers, (expected_by_name, expected_on_disk), "case: {name}");
    }
}

#[test]
fn holds_when_nobody_looked_where_the_name_leads_should_go_by_the_name() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let place = FolderPlace::new(folder.path().join("named"));

    // Act
    let answers = ["named/file.txt", "other/file.txt"].map(|name| place.holds(&PathDestination::by_name(&folder.path().join(name))));

    // Assert
    assert_eq!(answers, [true, false]);
}
