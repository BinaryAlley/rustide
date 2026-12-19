//! Unit tests for [`PathSet`].

use std::path::{Path, PathBuf};

use crate::{PathSet, is_same_path};

/// Paths of which some are other spellings of each other on some operating systems. `Σ` has two small forms, and which one it gets depends on its place.
const PATHS: [&str; 9] =
    ["/work/Order.cs", "/work/order.cs", "/WORK/Order.cs", "/work/Order.cs/", "/work/ΟΔΟΣ", "/work/οδος", "/work/οδοσ", "/other/Order.cs", "/"];

#[test]
fn contains_when_paths_are_spelled_differently_should_agree_with_is_same_path() {
    for known in PATHS {
        // Arrange
        let set: PathSet = [PathBuf::from(known)].into_iter().collect();

        for asked in PATHS {
            // Act
            let is_known = set.contains(Path::new(asked));

            // Assert
            assert_eq!(is_known, is_same_path(Path::new(known), Path::new(asked)), "case: {known} and {asked}");
        }
    }
}

#[test]
fn extend_when_paths_are_added_should_keep_the_earlier_ones() {
    // Arrange
    let mut set = PathSet::default();
    let is_empty = !set.contains(Path::new("/work/First"));

    // Act
    set.extend([PathBuf::from("/work/First")]);
    set.extend([PathBuf::from("/work/Second"), PathBuf::from("/other/First")]);

    // Assert
    assert!(is_empty);
    assert!(["/work/First", "/work/Second", "/other/First"].iter().all(|path| set.contains(Path::new(path))));
    assert!(!set.contains(Path::new("/other/Second")));
}
