//! Unit tests for [`crate::DockArea`].

use gpui::{CursorStyle, Styled as _};
use rustide_theme::Theme;

use crate::{
    DockSide, SplitAxis,
    dock_area::{slid_out_splitter, splitter_strip},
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
fn slid_out_splitter_when_called_should_have_the_pointer_of_the_splitter_beside_a_pane_docked_at_that_edge() {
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
        let mut splitter = slid_out_splitter(side, &theme);

        // Assert
        let beside_docked_pane = splitter_strip("splitter".to_owned(), side.axis(), &theme).style().mouse_cursor;
        assert_eq!(splitter.style().mouse_cursor, Some(pointer), "{side:?}");
        assert_eq!(splitter.style().mouse_cursor, beside_docked_pane, "{side:?}");
    }
}
