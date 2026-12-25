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

#[test]
fn extend_when_a_path_is_there_under_another_spelling_should_keep_it_once() {
    // Arrange
    let (first, second) = ("/work/Order.cs", "/WORK/order.cs");
    let mut set: PathSet = [PathBuf::from(first)].into_iter().collect();

    // Act
    set.extend([PathBuf::from(first), PathBuf::from(second)]);

    // Assert
    let expected_count = if is_same_path(Path::new(first), Path::new(second)) { 1 } else { 2 };
    assert_eq!((set.len(), set.is_empty(), PathSet::default().is_empty()), (expected_count, false, true));
}

#[test]
fn append_when_the_sets_share_a_path_should_hold_the_paths_of_both() {
    for (first, second) in [(&["/work/A"][..], &["/work/A", "/work/B", "/work/C"][..]), (&["/work/A", "/work/B", "/work/C"], &["/work/C"]), (&[], &[])] {
        // Arrange
        let [mut set, other] = [first, second].map(|paths| paths.iter().map(PathBuf::from).collect::<PathSet>());

        // Act
        set.append(other);

        // Assert
        assert!([first, second].concat().iter().all(|path| set.contains(Path::new(path))), "case: {first:?} and {second:?}");
        assert_eq!(set.len(), first.len().max(second.len()), "case: {first:?} and {second:?}");
    }
}

#[test]
fn intersects_when_asked_from_either_side_should_say_whether_a_path_is_in_both() {
    let large = ["/work/A", "/work/B", "/work/C"];
    for (small, expected) in [(&["/work/B"][..], true), (&["/other/B"], false), (&[], false)] {
        // Arrange
        let [small_set, large_set] = [small, &large[..]].map(|paths| paths.iter().map(PathBuf::from).collect::<PathSet>());

        // Act
        let seen = (small_set.intersects(&large_set), large_set.intersects(&small_set));

        // Assert
        assert_eq!(seen, (expected, expected), "case: {small:?}");
    }
}
