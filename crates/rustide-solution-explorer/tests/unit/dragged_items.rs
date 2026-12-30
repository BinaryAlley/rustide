//! Unit tests for [`DraggedItems`].

use std::{fs, path::PathBuf};

use gpui::Modifiers;
use tempfile::TempDir;

use crate::dragged_items::{DraggedItems, DropKeys};

/// Covers FILEOP-152: Ctrl copies, Shift moves and both link.
#[test]
fn of_when_keys_are_held_should_say_what_they_mean() {
    for (is_secondary, modifiers, expected) in [
        (false, Modifiers::none(), DropKeys::None),
        (true, Modifiers::none(), DropKeys::Copy),
        (false, Modifiers::shift(), DropKeys::Move),
        (true, Modifiers::shift(), DropKeys::Link),
    ] {
        // Act
        let keys = DropKeys::of(modifiers, is_secondary);

        // Assert
        assert_eq!(keys, expected, "{modifiers:?}, {is_secondary}");
    }
}

/// Covers FILEOP-151 and FILEOP-153: folders are told from files, everything above them is known, and only files of one folder have a home.
#[test]
fn of_paths_when_files_and_folders_are_named_should_note_where_they_are() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    let inner = folder.path().join("Parts");
    fs::create_dir_all(&inner).expect("the folder can be made");
    let (first, second, deep) = (folder.path().join("One.cs"), folder.path().join("Two.cs"), inner.join("Deep.cs"));

    // Act
    let of_one_folder = DraggedItems::of_paths(&[first.clone(), second, inner.clone()]).expect("something is named");
    let of_several_folders = DraggedItems::of_paths(&[first, deep]).expect("something is named");

    // Assert
    assert_eq!(of_one_folder.home.as_deref(), Some(folder.path()));
    assert!(of_one_folder.is_inside(&inner) && of_one_folder.is_inside(&inner.join("Deeper")) && !of_one_folder.is_inside(folder.path()));
    assert!(of_one_folder.above.contains(folder.path()) && !of_one_folder.above.contains(&inner));
    assert_eq!((of_several_folders.home, of_several_folders.project), (None, None));
    assert!(of_several_folders.folders.is_empty() && of_several_folders.above.contains(&inner));
}

#[test]
fn of_paths_when_nothing_is_named_should_return_nothing() {
    // Act
    let items = DraggedItems::of_paths(&Vec::<PathBuf>::new());

    // Assert
    assert!(items.is_none());
}
