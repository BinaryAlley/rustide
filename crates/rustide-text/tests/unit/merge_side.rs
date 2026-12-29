//! Unit tests for [`MergeSide`].

use crate::MergeSide;

#[test]
fn other_should_return_the_side_that_is_not_this_one() {
    // Act
    let others = [MergeSide::Incoming.other(), MergeSide::Current.other()];

    // Assert
    assert_eq!(others, [MergeSide::Current, MergeSide::Incoming]);
}
