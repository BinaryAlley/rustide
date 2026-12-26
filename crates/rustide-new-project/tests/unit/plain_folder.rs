//! Unit tests for [`plain_folder`].

use std::path::{MAIN_SEPARATOR, Path};

use crate::plain_folder::plain_folder;

/// Covers NEWPROJ-089 and NEWPROJ-094: a folder is written without `.` and `..`, and one that is no full path counts from the base, if there is one.
#[test]
fn plain_folder_when_a_text_names_a_folder_should_write_it_plainly() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let base = folder.path();
    let inner = base.join("Shop").join("New");
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let with_ways_up = format!("{}{MAIN_SEPARATOR}Shop{MAIN_SEPARATOR}.{MAIN_SEPARATOR}Old{MAIN_SEPARATOR}..{MAIN_SEPARATOR}New{MAIN_SEPARATOR}", text(base));
    let cases = [
        (text(&inner), None, Some(&inner)),
        (format!("  {}  ", text(&inner)), None, Some(&inner)),
        (with_ways_up, None, Some(&inner)),
        ("Shop/New".to_owned(), Some(base), Some(&inner)),
        ("Shop/Old/../New".to_owned(), Some(base), Some(&inner)),
        (text(&inner), Some(Path::new("elsewhere")), Some(&inner)),
        ("Shop/New".to_owned(), None, None),
        (" ".to_owned(), Some(base), None),
        (String::new(), None, None),
    ];
    for (given, counted_from, expected) in cases {
        // Act
        let named = plain_folder(&given, counted_from);

        // Assert
        assert_eq!(named.as_ref(), expected, "case: {given:?} from {counted_from:?}");
    }
}

/// Covers NEWPROJ-094: the long form of a path becomes the ordinary one, and a device is no folder.
#[cfg(windows)]
#[test]
fn plain_folder_when_the_text_has_a_prefix_should_leave_it_out_or_refuse_it() {
    let cases = [
        (r"\\?\C:\Shop\New", Some(r"C:\Shop\New")),
        (r"\\?\UNC\server\share\New", Some(r"\\server\share\New")),
        (r"\\server\share\New", Some(r"\\server\share\New")),
        (r"\\.\COM1\New", None),
        (r"\Shop", None),
        ("C:Shop", None),
    ];
    for (given, expected) in cases {
        // Act
        let named = plain_folder(given, None);

        // Assert
        assert_eq!(named.as_deref(), expected.map(Path::new), "case: {given}");
    }
}
