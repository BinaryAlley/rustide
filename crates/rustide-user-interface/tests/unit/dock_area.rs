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
