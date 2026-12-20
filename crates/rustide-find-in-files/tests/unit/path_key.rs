//! Unit tests for [`PathKey`].

use std::path::{Path, PathBuf};

use rustide_platform::is_same_path;

use crate::path_key::PathKey;

/// Returns the key of the path with the names `names`.
fn key(names: &[&str]) -> PathKey {
    PathKey::new(&names.iter().collect::<PathBuf>())
}

/// Covers FINDFILES-041: a folder's files come together, also when the name of a neighbor goes on with a character that sorts before a separator.
#[test]
fn new_when_paths_are_sorted_should_go_folder_by_folder_without_regard_to_capitals() {
    // Arrange
    let in_order = [key(&["Shop", "a", "z.txt"]), key(&["Shop", "a b", "a.txt"]), key(&["Shop", "a.txt"]), key(&["Shop", "B.txt"]), key(&["shop", "c.txt"])];
    let mut sorted = in_order.to_vec();
    sorted.reverse();

    // Act
    sorted.sort();

    // Assert
    assert_eq!(sorted, in_order);
}

/// Covers FINDFILES-041: a file is found once, however its path is written, and the keys agree about that with the open documents.
#[test]
fn new_when_paths_are_written_in_two_ways_should_be_equal_when_the_paths_are_the_same() {
    // Arrange
    let pairs = [
        ("/Shop/cart.cs", "/Shop/cart.cs"),
        ("/Shop/cart.cs", "/Shop/CART.cs"),
        ("/Shop/cart.cs", "/Shop/cart"),
        (r"C:\Shop\Cart.cs", r"\\?\c:\Shop\Cart.cs"),
        (r"C:\Shop\Cart.cs", r"D:\Shop\Cart.cs"),
        (r"\\server\share\Cart.cs", r"\\?\UNC\server\share\Cart.cs"),
    ];

    for (first, second) in pairs.map(|(first, second)| (Path::new(first), Path::new(second))) {
        // Act
        let keys = [first, second].map(PathKey::new);

        // Assert
        let is_same = is_same_path(first, second);
        assert_eq!(keys[0] == keys[1], is_same, "{first:?} and {second:?}");
        assert_eq!(keys[0].as_path() == keys[1].as_path(), is_same, "{first:?} and {second:?}");
    }
}

#[test]
fn folders_below_when_the_file_is_in_the_folder_should_return_the_names_between() {
    // Arrange
    let base = key(&["Work", "Shop"]);
    let cases = [
        ("in the folder itself", key(&["Work", "Shop", "Cart.cs"]), Some(vec![])),
        ("deeper", key(&["Work", "shop", "App", "Models", "Item.cs"]), Some(vec!["app", "models"])),
        ("in a neighbor whose name begins alike", key(&["Work", "Shop2", "Cart.cs"]), None),
        ("somewhere else", PathKey::new(Path::new("Cart.cs")), None),
    ];

    for (case, file, expected) in cases {
        // Act
        let folders = file.folders_below(&base);

        // Assert
        assert_eq!(folders, expected, "{case}");
    }
}

/// Covers FINDFILES-088: files in the same folder have the same folder, and it is found as the folder itself is.
#[test]
fn folder_when_called_should_return_the_key_of_the_folder() {
    // Act
    let folders = [key(&["Shop", "App", "a.cs"]), key(&["Shop", "App", "b.cs"]), key(&["Shop", "Apps", "a.cs"])].map(|file| file.folder());

    // Assert
    assert_eq!((&folders[0], &folders[0]), (&folders[1], &key(&["Shop", "App"])));
    assert_ne!(folders[0], folders[2]);
}
