//! Unit tests for what is drawn of an open rename.

use std::path::{Path, PathBuf};

use rustide_language::{RenameConflict, Utf16Place};

use crate::rename_preview::{by_file, drawn_part};

/// Covers RENAME-011: of a text longer than a name may be, the first 512 code units are drawn, and no half character.
#[test]
fn drawn_part_when_the_name_is_long_should_end_with_a_whole_character() {
    for (name, expected) in [("Hamper".to_owned(), 6), ("a".repeat(600), 512), (format!("a{}", "\u{1f600}".repeat(300)), 511), (String::new(), 0)] {
        // Act
        let drawn = drawn_part(&name);

        // Assert
        assert_eq!(drawn.encode_utf16().count(), expected);
        assert!(name.starts_with(&*drawn));
    }
}

/// Covers RENAME-016: the conflicts of a file are in the order of the text.
#[test]
fn by_file_when_conflicts_are_in_any_order_should_order_them() {
    // Arrange
    let conflict = |path: &str, start: u32| RenameConflict { path: PathBuf::from(path), range: Utf16Place::new(start)..Utf16Place::new(start + 1) };

    // Act
    let files = by_file(&[conflict("b", 9), conflict("a", 5), conflict("b", 2)]);

    // Assert
    let starts = |path: &str| files.get(Path::new(path)).map(|ranges| ranges.iter().map(|range| range.start.get()).collect::<Vec<_>>());
    assert_eq!((starts("a"), starts("b"), starts("c")), (Some(vec![5]), Some(vec![2, 9]), None));
}
