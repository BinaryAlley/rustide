//! Unit tests for [`ComparedSide`].

use crate::ComparedSide;

#[test]
fn other_when_called_should_return_the_side_of_the_other_text() {
    // Act
    let others = [ComparedSide::Left, ComparedSide::Right].map(ComparedSide::other);

    // Assert
    assert_eq!(others, [ComparedSide::Right, ComparedSide::Left]);
}
