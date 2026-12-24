//! Unit tests for which characters have a placeholder.

use std::ops::RangeInclusive;

use crate::{ColumnLayout, InvisibleCharacters, Placeholder};

/// The characters that turn the direction of text (INVISCHAR-010).
const DIRECTION_CONTROLS: [char; 12] =
    ['\u{61c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}'];

/// The characters without a width (INVISCHAR-020), as ranges.
const ZERO_WIDTH: [RangeInclusive<char>; 8] = [
    '\u{34f}'..='\u{34f}',
    '\u{180e}'..='\u{180e}',
    '\u{200b}'..='\u{200d}',
    '\u{2060}'..='\u{2064}',
    '\u{206a}'..='\u{206f}',
    '\u{feff}'..='\u{feff}',
    '\u{e0001}'..='\u{e0001}',
    '\u{e0020}'..='\u{e007f}',
];

/// Returns every character that has a placeholder in `layout`, in order.
fn with_placeholder(layout: ColumnLayout) -> Vec<char> {
    ('\0'..=char::MAX).filter(|character| layout.placeholder_of(*character).is_some()).collect()
}

/// Covers INVISCHAR-010 and INVISCHAR-013: exactly the characters that turn the direction of text have a placeholder, and only while the setting is on.
#[test]
fn placeholder_of_when_direction_controls_are_shown_should_replace_exactly_these() {
    // Arrange
    let layout = |is_on| {
        ColumnLayout::new(4, InvisibleCharacters { should_show_bidirectional_controls: is_on, should_show_white_space: true, should_show_zero_width: false })
    };

    // Act
    let (on, off, tab_size_alone) = (with_placeholder(layout(true)), with_placeholder(layout(false)), with_placeholder(4.into()));

    // Assert
    assert_eq!(on, DIRECTION_CONTROLS);
    assert_eq!((off, tab_size_alone), (vec![], vec![]));
    assert_eq!(layout(true).placeholder_of('\u{202e}'), Some(Placeholder::new('\u{202e}')));
}

/// Covers INVISCHAR-020 and INVISCHAR-021: exactly the characters without a width have a placeholder, only while the setting is on, and without the other
/// setting having a part in it.
#[test]
fn placeholder_of_when_zero_width_characters_are_shown_should_replace_exactly_these() {
    // Arrange
    let layout = |is_on| {
        ColumnLayout::new(4, InvisibleCharacters { should_show_bidirectional_controls: false, should_show_white_space: false, should_show_zero_width: is_on })
    };

    // Act
    let (on, off) = (with_placeholder(layout(true)), with_placeholder(layout(false)));

    // Assert
    assert_eq!(on, ZERO_WIDTH.into_iter().flatten().collect::<Vec<char>>());
    assert_eq!(off, Vec::<char>::new());
}
