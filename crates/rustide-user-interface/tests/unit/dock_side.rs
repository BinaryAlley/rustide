//! Unit tests for [`DockSide`].

use crate::{DockSide, SplitAxis};

#[test]
fn name_when_read_back_should_give_the_same_side() {
    for side in DockSide::ALL {
        // Act
        let read = DockSide::from_name(side.name());

        // Assert
        assert_eq!(read, Some(side));
    }
    assert_eq!(DockSide::from_name("middle"), None);
}

#[test]
fn axis_and_comes_first_when_called_should_place_the_pane_on_that_side() {
    // Arrange
    let cases = [
        (DockSide::Left, SplitAxis::Row, true),
        (DockSide::Right, SplitAxis::Row, false),
        (DockSide::Top, SplitAxis::Column, true),
        (DockSide::Bottom, SplitAxis::Column, false),
    ];

    for (side, axis, comes_first) in cases {
        // Act
        let placement = (side.axis(), side.comes_first());

        // Assert
        assert_eq!(placement, (axis, comes_first), "case: {side:?}");
    }
}
