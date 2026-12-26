//! Unit tests for [`PaneCarets`].

use rustide_text::{ByteOffset, TextBuffer, TextEdit, TextVersion};

use crate::{PaneCarets, Selection, Selections};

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

/// Covers COMPARE-049: carets of one model stand at the same places in another one that holds the same text at another version.
#[test]
fn for_same_text_when_the_versions_differ_should_keep_the_places() {
    // Arrange
    let mut buffer = TextBuffer::new("one two");
    let first = buffer.version();
    buffer.apply(&[TextEdit::new(ByteOffset::new(0)..ByteOffset::new(3), "six")]).expect("the edit is inside the text");
    let kept = Selection::new(ByteOffset::new(4), ByteOffset::new(7));
    let carets = PaneCarets::new(Selections::from_selections([kept], 0), first);

    // Act
    let moved = carets.for_same_text(buffer.version());

    // Assert
    assert_eq!(moved.version(), buffer.version());
    assert_eq!(moved.selections_in(&buffer).all().collect::<Vec<Selection>>(), [kept]);
}
