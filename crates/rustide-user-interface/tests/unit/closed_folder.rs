//! Unit tests for [`ClosedFolder`].

use std::path::Path;

use rustide_platform::PathDestination;

use crate::ClosedFolder;

/// Covers MCPOPTIONS-054: the folder is closed with everything in it, also before it exists, and whether or not somebody looked where its name leads.
#[test]
fn contains_when_the_folder_was_named_or_followed_should_include_what_is_in_it() {
    // Arrange
    let parent = tempfile::tempdir().expect("a temporary folder can be created");
    let path = parent.path().join("settings");
    let named = ClosedFolder::new(&path, "refused");
    let followed = named.clone().follow();

    for (rest, expected) in [("settings", true), ("settings/new/file.json", true), ("settings.json", false), ("", false)] {
        let wanted = parent.path().join(Path::new(rest));

        // Act
        let by_name = [&named, &followed].map(|folder| folder.contains(&PathDestination::by_name(&wanted)));
        let on_disk = followed.contains(&PathDestination::of(&wanted));

        // Assert
        assert_eq!(by_name, [expected; 2], "case: {rest}");
        assert_eq!(on_disk, expected, "case: {rest}");
    }
}
