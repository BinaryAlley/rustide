//! Unit tests for [`TrashFolder`].

use std::{ffi::OsStr, fs};

use crate::{
    recycle_bin::trash_folder::{INFORMATION_ENDING, TrashFolder, encoded, numbered},
    temporary_file::is_short_enough,
};

/// Covers FILEOP-052: also an item whose name is as long as a name can be has room for the ending of its info file, and stays recognizable.
#[test]
fn numbered_when_the_name_is_long_should_shorten_it_and_keep_its_beginning_and_ending() {
    let long_names = [
        (format!("{}.txt", "n".repeat(251)), ".txt"),
        ("n".repeat(255), ""),
        (format!("{}.cs", "\u{68da}".repeat(84)), ".cs"),
        (format!("n.{}", "t".repeat(253)), ""),
    ];
    for (name, ending) in long_names {
        for (number, mark) in [(1, ""), (2, " (2)"), (10_000, " (10000)")] {
            // Act
            let given = numbered(OsStr::new(&name), number).to_string_lossy().into_owned();

            // Assert
            assert!(is_short_enough(&format!("{given}{INFORMATION_ENDING}")), "{given}");
            assert!(given.chars().next() == name.chars().next() && given.ends_with(&format!("{mark}{ending}")), "{given}");
        }
    }
}

#[test]
fn numbered_when_the_name_has_room_should_put_the_number_before_the_ending() {
    let cases = [
        ("Shelf.cs", 1, "Shelf.cs"),
        ("Shelf.cs", 2, "Shelf (2).cs"),
        ("x.csproj", 2, "x (2).csproj"),
        ("App", 3, "App (3)"),
        (".hidden", 2, ".hidden (2)"),
        ("a.b.c", 2, "a.b (2).c"),
    ];
    for (name, number, expected) in cases {
        // Act
        let given = numbered(OsStr::new(name), number);

        // Assert
        assert_eq!(given, expected, "{name}, {number}");
    }
}

#[test]
fn encoded_when_a_byte_has_a_meaning_in_an_address_should_write_it_as_digits() {
    for (path, expected) in [("/a-b_c.d!~*'()/1", "/a-b_c.d!~*'()/1"), ("a b", "a%20b"), ("100%", "100%25"), ("\u{f6}", "%C3%B6"), ("a\\b?#", "a%5Cb%3F%23")] {
        // Act
        let text = encoded(OsStr::new(path));

        // Assert
        assert_eq!(text, expected);
    }
}

/// Covers FILEOP-052: a file in the place of one of the two folders inside means that there is no trash, and what is there stays.
#[test]
fn can_be_made_when_something_is_in_the_way_should_return_false() {
    for (name, expected) in [("files", false), ("info", false), ("files/inner", true), ("other", true)] {
        // Arrange
        let root = tempfile::tempdir().expect("a temporary folder can be created");
        let path = root.path().join("Trash").join(name);
        fs::create_dir_all(path.parent().expect("the file is in a folder")).expect("the folder can be created");
        fs::write(&path, "in the way").expect("the file can be written");

        // Act
        let can_be_made = TrashFolder::new(root.path().join("Trash"), None).can_be_made();

        // Assert
        assert_eq!(can_be_made, expected, "{name}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("in the way"), "{name}");
    }
}
