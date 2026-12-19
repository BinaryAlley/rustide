//! The [`TextGeometry`] type.

use gpui::{Bounds, Pixels, Point};
use rustide_editor::offset_at_column;
use rustide_user_interface::{OutputPlace, OutputScroll, OutputViewport, to_count, to_float};
use rustide_workspace::{OUTPUT_TAB_SIZE, OutputSnapshot};

/// Where the rows and columns of the text are in the window, as they were drawn last.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TextGeometry {
    /// The area of the text, without the scroll bars.
    pub(crate) area: Bounds<Pixels>,
    /// The height of a row.
    pub(crate) row_height: f32,
    /// The width of a column.
    pub(crate) column_width: f32,
    /// The space between the area's left side and the first column.
    pub(crate) inset: f32,
}

impl TextGeometry {
    /// Returns how much of an output fits in the area.
    pub(crate) fn viewport(&self) -> OutputViewport {
        let (width, height) = (f32::from(self.area.size.width), f32::from(self.area.size.height));
        OutputViewport { rows: height / self.row_height, columns: to_count(((width - self.inset) / self.column_width).floor()).max(1) }
    }

    /// Returns where the row of the line `line` starts below the top of the area while the text is scrolled to `scroll`.
    pub(crate) fn row_top(&self, line: usize, scroll: OutputScroll) -> f32 {
        to_float(line.saturating_sub(scroll.line)) * self.row_height - self.hidden_height(scroll)
    }

    /// Returns where `column` starts right of the left side of the area while the text is scrolled to `scroll`. One further left counts as the first visible.
    pub(crate) fn column_left(&self, column: usize, scroll: OutputScroll) -> f32 {
        self.inset + to_float(column.saturating_sub(scroll.column)) * self.column_width
    }

    /// Returns the place in `snapshot` nearest to `position` in the window, which may be outside the area, while the text is scrolled to `scroll`.
    pub(crate) fn place_at(&self, position: Point<Pixels>, scroll: OutputScroll, snapshot: &OutputSnapshot) -> OutputPlace {
        let last_pixel = (f32::from(self.area.size.height) - 1.0).max(0.0);
        let down = f32::from(position.y - self.area.top()).clamp(0.0, last_pixel) + self.hidden_height(scroll);
        let line = scroll.line.saturating_add(to_count(down / self.row_height)).min(snapshot.line_count().saturating_sub(1));
        let across = (f32::from(position.x - self.area.left()) - self.inset) / self.column_width;
        let column = scroll.column.saturating_add(to_count(across.round()));
        OutputPlace { line, offset: snapshot.line(line).map_or(0, |found| offset_at_column(found.text, column, OUTPUT_TAB_SIZE)) }
    }

    /// Returns how much of the first visible row is above the area, in whole pixels, so that the text is sharp.
    fn hidden_height(&self, scroll: OutputScroll) -> f32 {
        (scroll.hidden_part * self.row_height).round()
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_geometry.rs"]
mod tests;
