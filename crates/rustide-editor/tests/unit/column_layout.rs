//! Unit tests for which characters have a placeholder.

use crate::{ColumnLayout, InvisibleCharacters, Placeholder};

/// The characters that turn the direction of text (INVISCHAR-010).
const DIRECTION_CONTROLS: [char; 12] =
    ['\u{61c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}'];

/// Returns every character that has a placeholder in `layout`, in order.
fn with_placeholder(layout: ColumnLayout) -> Vec<char> {
    ('\0'..=char::MAX).filter(|character| layout.placeholder_of(*character).is_some()).collect()
}

/// Covers INVISCHAR-010 and INVISCHAR-013: exactly the characters that turn the direction of text have a placeholder, and only while the setting is on.
#[test]
fn placeholder_of_when_direction_controls_are_shown_should_replace_exactly_these() {
    // Arrange
    let layout = |is_on| ColumnLayout::new(4, InvisibleCharacters { should_show_bidirectional_controls: is_on, should_show_white_space: true });

    // Act
    let (on, off, tab_size_alone) = (with_placeholder(layout(true)), with_placeholder(layout(false)), with_placeholder(4.into()));

    // Assert
    assert_eq!(on, DIRECTION_CONTROLS);
    assert_eq!((off, tab_size_alone), (vec![], vec![]));
    assert_eq!(layout(true).placeholder_of('\u{202e}'), Some(Placeholder::new('\u{202e}')));
}
