//! Unit tests for [`Selection`].

use rustide_text::ByteOffset;

use crate::Selection;

#[test]
fn range_when_the_head_is_before_the_anchor_should_be_in_text_order() {
    // Arrange
    let selection = Selection::new(ByteOffset::new(7), ByteOffset::new(2));

    // Act
    let range = selection.range();

    // Assert
    assert_eq!(range, ByteOffset::new(2)..ByteOffset::new(7));
    assert!(!selection.is_empty());
    assert!(Selection::caret(ByteOffset::new(3)).is_empty());
}
