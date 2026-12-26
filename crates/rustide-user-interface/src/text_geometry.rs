//! The [`TextGeometry`] type.

use std::ops::Range;

use gpui::{Bounds, Pixels, Point, ScrollEvent, point, px};
use rustide_editor::{offset_at_column, text_columns};
use rustide_workspace::OUTPUT_TAB_SIZE;

use crate::{OutputPlace, OutputReading, OutputScroll, OutputViewport, TextLines, to_count, to_float};

/// Where the rows and columns of a text of [`TextLines`] are in the window, as they were drawn last.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextGeometry {
    /// The area of the text, without the scroll bars.
    pub area: Bounds<Pixels>,
    /// The height of a row.
    pub row_height: f32,
    /// The width of a column.
    pub column_width: f32,
    /// The space between the area's left side and the first column.
    pub inset: f32,
}

impl TextGeometry {
    /// Returns how much of an output fits in the area.
    pub fn viewport(&self) -> OutputViewport {
        let (width, height) = (f32::from(self.area.size.width), f32::from(self.area.size.height));
        OutputViewport { rows: height / self.row_height, columns: to_count(((width - self.inset) / self.column_width).floor()).max(1) }
    }

    /// Returns where the row of the line `line` starts below the top of the area while the text is scrolled to `scroll`.
    pub fn row_top(&self, line: usize, scroll: OutputScroll) -> f32 {
        to_float(line.saturating_sub(scroll.line)) * self.row_height - self.hidden_height(scroll)
    }

    /// Returns where `column` starts right of the left side of the area while the text is scrolled to `scroll`. One further left counts as the first visible.
    pub fn column_left(&self, column: usize, scroll: OutputScroll) -> f32 {
        self.inset + to_float(column.saturating_sub(scroll.column)) * self.column_width
    }

    /// Returns the place in `snapshot` nearest to `position` in the window, which may be outside the area, while the text is scrolled to `scroll`.
    pub fn place_at(&self, position: Point<Pixels>, scroll: OutputScroll, snapshot: &impl TextLines) -> OutputPlace {
        let last_pixel = (f32::from(self.area.size.height) - 1.0).max(0.0);
        let down = f32::from(position.y - self.area.top()).clamp(0.0, last_pixel) + self.hidden_height(scroll);
        let line = scroll.line.saturating_add(to_count(down / self.row_height)).min(snapshot.line_count().saturating_sub(1));
        let across = (f32::from(position.x - self.area.left()) - self.inset) / self.column_width;
        let column = scroll.column.saturating_add(to_count(across.round()));
        OutputPlace { line, offset: snapshot.line_text(line).map_or(0, |text| offset_at_column(text, column, OUTPUT_TAB_SIZE)) }
    }

    /// Returns the column behind the last one that is drawn when the text is scrolled to `scroll`: one more than fits, which is cut off at the right.
    pub fn end_column(&self, scroll: OutputScroll) -> usize {
        scroll.column.saturating_add(self.viewport().columns).saturating_add(1)
    }

    /// Returns from where to where, right of the left side of the area, the line at `index` with the text `text` is selected as far as it is drawn, with one
    /// column for the line break when that is selected too. `selection` is where the selected text starts and ends.
    pub fn selection_in(&self, selection: (OutputPlace, OutputPlace), (index, text): (usize, &str), scroll: OutputScroll) -> Option<Range<f32>> {
        let (start, end) = selection;
        if !(start.line..=end.line).contains(&index) {
            return None;
        }
        let first = if start.line == index { columns_before(text, start.offset) } else { 0 }.max(scroll.column);
        let last = if end.line == index { columns_before(text, end.offset) } else { columns_before(text, text.len()).saturating_add(1) };
        let (left, right) = (self.column_left(first, scroll), self.column_left(last.min(self.end_column(scroll)), scroll));
        (right > left).then_some(left..right)
    }

    /// Returns where the caret before the byte `offset` of a line with the text `text` is right of the left side of the area, when it is drawn.
    pub fn caret_in(&self, offset: usize, text: &str, scroll: OutputScroll) -> Option<f32> {
        let column = columns_before(text, offset);
        (scroll.column..self.end_column(scroll)).contains(&column).then(|| self.column_left(column, scroll))
    }

    /// Returns where in the window the context menu opens that a key asks for ([`crate::is_context_menu_key`]) in `text`, which is read as `reading` says:
    /// directly below the caret, or in the upper left corner of the area when the caret is not drawn (CTXMENU-010).
    pub fn menu_place(&self, reading: &OutputReading, text: &impl TextLines) -> Point<Pixels> {
        let (caret, scroll) = (reading.caret(text), reading.scroll(text));
        let line = text.line_text(caret.line).filter(|_| reading.visible_lines(text).contains(&caret.line));
        let left = line.and_then(|shown| self.caret_in(caret.offset, shown, scroll));
        let below = |across: f32| self.area.origin + point(px(across), px(self.row_top(caret.line, scroll) + self.row_height));
        left.map_or(self.area.origin, below)
    }

    /// Returns how many rows and columns to scroll for a drag whose pointer is at `position`: none while it is over the text, and one towards it otherwise.
    pub fn steps_towards(&self, position: Point<Pixels>) -> (f64, isize) {
        let area = self.area;
        let rows = if position.y < area.top() { -1.0 } else { f64::from(u8::from(position.y >= area.bottom())) };
        let columns = if position.x < area.left() { -1 } else { isize::from(position.x >= area.right()) };
        (rows, columns)
    }

    /// Returns how many rows and columns the wheel scrolls with `event`, along the lines with Shift, as in the editor. Touchpads send parts of a column, which
    /// add up in `rest` until they make a whole one.
    pub fn wheel_steps(&self, event: &ScrollEvent, rest: &mut f32) -> (f64, isize) {
        let delta = event.delta.pixel_delta(px(self.row_height));
        let (across, down) = if event.modifiers.shift { (delta.x + delta.y, px(0.0)) } else { (delta.x, delta.y) };
        *rest -= f32::from(across) / self.column_width;
        let whole = rest.trunc();
        *rest -= whole;
        #[expect(clippy::cast_possible_truncation, reason = "a float cast to an integer saturates, and no wheel turns that far")]
        let columns = whole as isize;
        (f64::from(-f32::from(down) / self.row_height), columns)
    }

    /// Returns how much of the first visible row is above the area, in whole pixels, so that the text is sharp.
    fn hidden_height(&self, scroll: OutputScroll) -> f32 {
        (scroll.hidden_part * self.row_height).round()
    }
}

/// Returns the columns that the first `offset` bytes of `text` take.
fn columns_before(text: &str, offset: usize) -> usize {
    text_columns(text.get(..offset).unwrap_or_default(), OUTPUT_TAB_SIZE)
}

#[cfg(test)]
#[path = "../tests/unit/text_geometry.rs"]
mod tests;
