//! Unit tests for [`crate::DockArea`].

use gpui::{CursorStyle, Styled as _, div};
use rustide_theme::Theme;

use crate::{
    DockSide, SplitAxis,
    dock_area::{resizing_along, splitter_strip},
};

/// Covers DOCK-019: over a splitter the pointer says which way the splitter moves.
#[test]
fn splitter_strip_when_called_should_have_the_pointer_that_resizes_along_its_axis() {
    // Arrange
    let theme = Theme::dark();
    let cases = [(SplitAxis::Row, CursorStyle::ResizeColumn), (SplitAxis::Column, CursorStyle::ResizeRow)];

    for (axis, pointer) in cases {
        // Act
        let mut strip = splitter_strip("splitter".to_owned(), axis, &theme);

        // Assert
        assert_eq!(strip.style().mouse_cursor, Some(pointer), "{axis:?}");
    }
}

/// Covers DOCK-060: over the splitter beside a window that is slid into view the pointer is the one for resizing up and down at the bottom and top edge of the
/// main window and the one for resizing left and right at its left and right edge, the same as over the splitter beside a pane that is docked at that edge.
#[test]
fn resizing_along_when_given_the_axis_of_an_edge_should_have_the_pointer_of_the_splitter_beside_a_pane_docked_there() {
    // Arrange
    let theme = Theme::dark();
    let cases = [
        (DockSide::Bottom, CursorStyle::ResizeRow),
        (DockSide::Top, CursorStyle::ResizeRow),
        (DockSide::Left, CursorStyle::ResizeColumn),
        (DockSide::Right, CursorStyle::ResizeColumn),
    ];

    for (side, pointer) in cases {
        // Act
        let mut zone = resizing_along(div(), side.axis());

        // Assert
        let beside_docked_pane = splitter_strip("splitter".to_owned(), side.axis(), &theme).style().mouse_cursor;
        assert_eq!(zone.style().mouse_cursor, Some(pointer), "{side:?}");
        assert_eq!(zone.style().mouse_cursor, beside_docked_pane, "{side:?}");
    }
}
