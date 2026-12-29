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
fn get_when_drives_shares_and_separators_are_written_differently_should_agree_with_is_same_path() {
    let paths = [
        r"C:\work\Order.cs",
        "c:/work/Order.cs",
        r"\\?\C:\work\Order.cs",
        r"D:\work\Order.cs",
        r"\\server\share\Order.cs",
        r"\\SERVER\Share\Order.cs",
        r"\\?\UNC\server\share\Order.cs",
        r"\work\Order.cs",
        "work/Order.cs",
        "workOrder.cs",
        "Order.cs",
        "",
    ];
    for known in paths {
        // Arrange
        let mut map = PathMap::default();
        map.insert(Path::new(known), 1);

        for asked in paths {
            // Act
            let is_known = map.contains(Path::new(asked));

            // Assert
            assert_eq!(is_known, is_same_path(Path::new(known), Path::new(asked)), "case: {known} and {asked}");
        }
    }
}

#[test]
fn paths_when_a_path_was_inserted_under_two_spellings_should_give_the_first_one_once() {
    // Arrange
    let (first, second, other) = (Path::new("/work/Order.cs"), Path::new("/WORK/order.cs"), Path::new("/other/Order.cs"));
    let mut map = PathMap::default();
    let is_empty_before = map.is_empty();

    // Act
    for path in [first, second, other] {
        map.insert(path, ());
    }

    // Assert
    let mut paths: Vec<&Path> = map.paths().collect();
    paths.sort_unstable();
    let mut expected = if is_same_path(first, second) { vec![first, other] } else { vec![first, second, other] };
    expected.sort_unstable();
    assert_eq!((is_empty_before, map.is_empty(), map.len()), (true, false, expected.len()));
    assert_eq!(paths, expected);
}

#[test]
fn entries_when_called_should_give_each_path_with_its_value() {
    // Arrange
    let mut map = PathMap::default();
    map.insert(Path::new("/work/Order.cs"), 1);
    map.insert(Path::new("/other/Order.cs"), 2);

    // Act
    let mut entries: Vec<(&Path, &i32)> = map.entries().collect();

    // Assert
    entries.sort_unstable();
    assert_eq!(entries, [(Path::new("/other/Order.cs"), &2), (Path::new("/work/Order.cs"), &1)]);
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
    assert_eq!((map.get(first), map.get(second), map.len()), (None, Some(&2), 1));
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
    assert_eq!((values, map.len()), ([Some(10), None, Some(30)], 2));
}

/// Covers FILEOP-078: what is known of the files below a folder goes along with it, and takes the place of what was known there.
#[test]
fn rename_when_a_folder_has_files_should_move_all_of_them_and_no_other() {
    // Arrange
    let mut map = PathMap::default();
    for (path, value) in [("/work/Models/Order.cs", 1), ("/work/Models/Deep/Basket.cs", 2), ("/work/ModelsOld.cs", 3), ("/work/Entities/Order.cs", 4)] {
        map.insert(Path::new(path), value);
    }

    // Act
    map.rename(Path::new("/work/Models"), Path::new("/work/Entities"));

    // Assert
    let mut entries: Vec<(&Path, &i32)> = map.entries().collect();
    entries.sort_unstable();
    let expected = [("/work/Entities/Deep/Basket.cs", 2), ("/work/Entities/Order.cs", 1), ("/work/ModelsOld.cs", 3)];
    assert_eq!(entries, expected.each_ref().map(|(path, value)| (Path::new(path), value)));
    assert_eq!(map.len(), 3);
}

/// Covers FILEOP-076: a value stays when only the letter case of its path changes.
#[test]
fn rename_when_only_the_letter_case_changes_should_keep_the_value() {
    // Arrange
    let mut map = PathMap::default();
    map.insert(Path::new("/work/order.cs"), 1);

    // Act
    map.rename(Path::new("/work/order.cs"), Path::new("/work/Order.cs"));

    // Assert
    assert_eq!(map.entries().collect::<Vec<_>>(), [(Path::new("/work/Order.cs"), &1)]);
}
