//! Unit tests for the forms that lists of files have on the clipboards of the systems. Nothing here touches a clipboard.

use std::path::PathBuf;

use crate::file_list_forms::{
    address_list, drop_effect, drop_files, file_manager_list, files_of_file_manager, is_moving_effect, names_of_drop_files, paths_of_addresses,
};

/// Returns `text` in UTF-16.
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Covers FILEOP-120: the head says where the names begin and that they are in UTF-16, and the list ends with an empty name.
#[test]
fn drop_files_when_read_again_should_have_the_same_names() {
    let cases = [vec![], vec![units("C:\\a.cs")], vec![units("C:\\Models\\Größe \u{1F600}.cs"), units("D:\\b")]];
    for names in cases {
        // Act
        let bytes = drop_files(&names);

        // Assert
        assert_eq!(bytes.first_chunk(), Some(&[20, 0, 0, 0]), "{names:?}");
        assert!(bytes.ends_with(&[0, 0]), "{names:?}");
        assert_eq!(names_of_drop_files(&bytes), Some(names));
    }
}

/// Covers FILEOP-120: another program can put anything on the clipboard, which is no reason to fail.
#[test]
fn names_of_drop_files_when_the_bytes_are_no_such_list_should_return_none() {
    let whole = drop_files(&[units("C:\\a.cs")]);
    let mut in_another_alphabet = whole.clone();
    in_another_alphabet.splice(16..20, [0, 0, 0, 0]);
    let mut beginning_too_late = whole.clone();
    beginning_too_late.splice(0..4, [0xFF, 0xFF, 0xFF, 0xFF]);
    let short = whole.iter().copied().take(19).collect();
    for bytes in [Vec::new(), short, in_another_alphabet, beginning_too_late] {
        // Act
        let names = names_of_drop_files(&bytes);

        // Assert
        assert_eq!(names, None, "{bytes:?}");
    }
}

/// Covers FILEOP-120: files that were cut are moved, and a program that offers both has not cut them.
#[test]
fn is_moving_effect_when_asked_should_tell_cut_files_from_copied_ones() {
    let cases: [(&[u8], bool); 6] =
        [(&drop_effect(true), true), (&drop_effect(false), false), (&[2, 0, 0, 0, 9], true), (&[3, 0, 0, 0], false), (&[2, 0], false), (&[], false)];
    for (bytes, expected) in cases {
        // Act
        let is_moving = is_moving_effect(bytes);

        // Assert
        assert_eq!(is_moving, expected, "{bytes:?}");
    }
}

/// Covers FILEOP-120: an address has only the characters that it can have, and each is on a line of its own.
#[test]
fn address_list_when_names_have_other_characters_should_write_them_with_digits() {
    // Act
    let list = address_list(&[PathBuf::from("/home/a b/ä#%.cs"), PathBuf::from("/c")]);

    // Assert
    assert_eq!(list, "file:///home/a%20b/%C3%A4%23%25.cs\r\nfile:///c\r\n");
    assert_eq!(paths_of_addresses(&list), [PathBuf::from("/home/a b/ä#%.cs"), PathBuf::from("/c")]);
}

/// Covers FILEOP-120: what names no file of this computer is left out.
#[test]
fn paths_of_addresses_when_lines_name_no_file_here_should_leave_them_out() {
    // Arrange
    let list = "# a comment\nfile://localhost/a\nfile://other/b\nhttps://example.org/c\nfile:///d%\nfile:///e%zz\nfile:///f%00\nfile:///g%2f\n\n";

    // Act
    let paths = paths_of_addresses(list);

    // Assert
    assert_eq!(paths, [PathBuf::from("/a"), PathBuf::from("/g/")]);
}

/// Covers FILEOP-120: the list of the file managers says whether the files were cut.
#[test]
fn files_of_file_manager_when_read_again_should_have_the_same_files() {
    for is_cut in [true, false] {
        // Arrange
        let paths = vec![PathBuf::from("/a b"), PathBuf::from("/c")];

        // Act
        let list = file_manager_list(&paths, is_cut);

        // Assert
        assert_eq!(files_of_file_manager(&list), Some((paths, is_cut)), "{list}");
    }
    assert_eq!(files_of_file_manager("move\nfile:///a"), None);
    assert_eq!(files_of_file_manager("copy"), None);
}
