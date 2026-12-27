//! Unit tests for [`CommitDetailsPane`](crate::commit_details_pane::CommitDetailsPane).

use crate::commit_details_pane::RESET_LINK_LABEL;

#[test]
fn reset_link_label_should_read_reset_followed_by_the_down_triangle() {
    // Arrange
    let expected = "Reset \u{25BE}";

    // Act
    let label = RESET_LINK_LABEL;

    // Assert
    assert_eq!(label, expected, "the Reset link label is Reset followed by U+25BE DOWN-POINTING SMALL TRIANGLE");
}
