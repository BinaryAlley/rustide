//! Unit tests for [`PaneCarets`].

use rustide_text::{ByteOffset, TextVersion};

use crate::{PaneCarets, Selection};

/// Covers SPLIT-005: a new pane has one caret, at the beginning of the text.
#[test]
fn at_start_when_a_pane_is_new_should_hold_one_caret_at_the_beginning() {
    // Arrange
    let version = TextVersion::default();

    // Act
    let carets = PaneCarets::at_start(version);

    // Assert
    let all: Vec<Selection> = carets.selections().all().collect();
    assert_eq!(all, [Selection::caret(ByteOffset::new(0))]);
    assert_eq!(carets.version(), version);
}
