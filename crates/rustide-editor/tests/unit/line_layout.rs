//! Unit tests for [`LineLayout`].

use rustide_text::ByteOffset;

use crate::{ColumnLayout, InvisibleCharacters, LineLayout};

#[test]
fn name_at_when_the_line_has_names_should_return_their_bytes_on_the_line() {
    // Arrange
    let places = [ByteOffset::new(12)..ByteOffset::new(14), ByteOffset::new(14)..ByteOffset::new(16)];
    let layout = LineLayout::with_names(ColumnLayout::from(4), ByteOffset::new(10), &places, "x", 1);

    // Act
    let names = [0, 1, 2, 3, 4, 5, 6].map(|offset| layout.name_at(offset));

    // Assert
    assert_eq!(names, [None, None, Some(2..4), Some(2..4), Some(4..6), Some(4..6), None]);
}

#[test]
fn placeholder_at_when_the_character_is_in_a_name_should_return_none() {
    // Arrange
    let shown = InvisibleCharacters { should_show_zero_width: true, ..InvisibleCharacters::default() };
    let places = [ByteOffset::new(0)..ByteOffset::new(4)];
    let layout = LineLayout::with_names(ColumnLayout::new(4, shown), ByteOffset::default(), &places, "x", 1);

    // Act
    let placeholders = [1, 4].map(|offset| layout.placeholder_at(offset, '\u{200b}').is_some());

    // Assert
    assert_eq!(placeholders, [false, true]);
}

#[test]
fn name_letters_when_the_name_has_a_control_character_should_replace_it() {
    // Arrange
    let places = [ByteOffset::new(0)..ByteOffset::new(1)];
    let layout = LineLayout::with_names(ColumnLayout::from(4), ByteOffset::default(), &places, "a\tb", 3);

    // Act
    let letters: String = layout.name_letters().collect();

    // Assert
    assert_eq!(letters, "a\u{fffd}b");
}
