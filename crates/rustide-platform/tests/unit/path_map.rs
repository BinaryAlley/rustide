//! Unit tests for [`PathMap`].

use std::path::Path;

use crate::{PathMap, is_same_path};

/// Paths of which some are other spellings of each other on some operating systems. `Σ` has two small forms, and which one it gets depends on its place.
const PATHS: [&str; 9] =
    ["/work/Order.cs", "/work/order.cs", "/WORK/Order.cs", "/work/Order.cs/", "/work/ΟΔΟΣ", "/work/οδος", "/work/οδοσ", "/other/Order.cs", "/"];

#[test]
fn get_when_paths_are_spelled_differently_should_agree_with_is_same_path() {
    for known in PATHS {
        // Arrange
        let mut map = PathMap::default();
        map.insert(Path::new(known), 1);

        for asked in PATHS {
            // Act
            let found = (map.get(Path::new(asked)).copied(), map.get_mut(Path::new(asked)).copied(), map.contains(Path::new(asked)));

            // Assert
            let is_same = is_same_path(Path::new(known), Path::new(asked));
            assert_eq!(found, (is_same.then_some(1), is_same.then_some(1), is_same), "case: {known} and {asked}");
        }
    }
}

#[test]
fn insert_when_the_path_has_a_value_should_replace_only_that() {
    // Arrange
    let (first, second) = (Path::new("/work/Order.cs"), Path::new("/other/Order.cs"));
    let mut map = PathMap::default();
    map.insert(first, 1);
    map.insert(second, 2);

    // Act
    let earlier = map.insert(first, 3);

    // Assert
    assert_eq!((earlier, map.get(first), map.get(second)), (Some(1), Some(&3), Some(&2)));
}

#[test]
fn remove_when_another_path_has_the_same_name_should_take_out_only_the_one() {
    // Arrange
    let (first, second) = (Path::new("/work/Order.cs"), Path::new("/other/Order.cs"));
    let mut map = PathMap::default();
    map.insert(first, 1);
    map.insert(second, 2);

    // Act
    let removed = [first, first, Path::new("/work/Unknown.cs")].map(|path| map.remove(path));

    // Assert
    assert_eq!(removed, [Some(1), None, None]);
    assert_eq!((map.get(first), map.get(second)), (None, Some(&2)));
}

#[test]
fn retain_when_called_should_keep_what_is_wanted_and_let_values_change() {
    // Arrange
    let mut map = PathMap::default();
    for (path, value) in [("/work/Order.cs", 1), ("/other/Order.cs", 2), ("/work/Basket.cs", 3)] {
        map.insert(Path::new(path), value);
    }

    // Act
    map.retain(|path, value| {
        *value *= 10;
        path.starts_with("/work")
    });

    // Assert
    let values = ["/work/Order.cs", "/other/Order.cs", "/work/Basket.cs"].map(|path| map.get(Path::new(path)).copied());
    assert_eq!(values, [Some(10), None, Some(30)]);
}
