//! Where the caret of a text field is among its rows, and where the keys and the pointer take it (TEXTFIELD-001, TEXTFIELD-002, TEXTFIELD-021,
//! TEXTFIELD-022).

use gpui::{Bounds, Pixels, Point, ShapedLine, SharedString, TextStyle, Window, point, px, size};
use rustide_editor::{Movement, character_length_after, character_length_before, home_offset, word_step_after, word_step_before};

use crate::{
    TextField,
    text_wrapping::{offset_of_shown, shown_offset, shown_text},
    to_count,
};

/// A place for the caret.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CaretPlace {
    /// The byte of the text the caret is before.
    pub(crate) offset: usize,
    /// Whether the caret is at the end of a row whose line goes on in the next one. The start of that row is the same byte, and where the caret is otherwise.
    pub(crate) is_at_row_end: bool,
}

impl CaretPlace {
    /// Returns the place before the byte `offset`, at the start of its row when a row starts there.
    pub(crate) const fn before(offset: usize) -> Self {
        Self { offset, is_at_row_end: false }
    }
}

/// How a text field draws its text, as it was drawn last.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DrawnText {
    /// The font, its color and what else the element around the field says.
    pub(crate) style: TextStyle,
    /// The size of the font.
    pub(crate) font_size: Pixels,
    /// The height of a row.
    pub(crate) line_height: Pixels,
}

impl DrawnText {
    /// Returns `text`, a row of the field, ready to be drawn.
    pub(crate) fn shape(&self, text: &str, window: &Window) -> ShapedLine {
        let shown = SharedString::from(shown_text(text).into_owned());
        let run = self.style.to_run(shown.len());
        window.text_system().shape_line(shown, self.font_size, &[run], None)
    }
}

impl TextField {
    /// Returns the row the caret is in.
    pub(crate) fn caret_row(&self) -> usize {
        let row = self.rows.row_of(self.head.offset);
        let is_at_start = self.rows.range(row, &self.text).start == self.head.offset;
        row.saturating_sub(usize::from(is_at_start && self.head.is_at_row_end))
    }

    /// Returns the text of the row `row`.
    pub(crate) fn row_text(&self, row: usize) -> &str {
        self.text.get(self.rows.range(row, &self.text)).unwrap_or_default()
    }

    /// Returns where `movement` takes the caret, and the horizontal place that further movements up and down keep to. Such a movement leaves the caret where it
    /// is until the field has been drawn.
    pub(crate) fn target_of(&self, movement: Movement, window: &Window) -> (CaretPlace, Option<Pixels>) {
        let head = self.head.offset;
        let (before, after) = self.text.split_at_checked(head).unwrap_or_default();
        let place = match movement {
            Movement::Left => CaretPlace::before(head.saturating_sub(character_length_before(before.chars().rev()))),
            Movement::Right => CaretPlace::before(head.saturating_add(character_length_after(after.chars()))),
            Movement::WordLeft => CaretPlace::before(head.saturating_sub(word_step_before(before.chars().rev()))),
            Movement::WordRight => CaretPlace::before(head.saturating_add(word_step_after(after.chars()))),
            Movement::LineStart => {
                let row = self.caret_row();
                let start = self.rows.range(row, &self.text).start;
                CaretPlace::before(start.saturating_add(home_offset(self.row_text(row).chars(), head.saturating_sub(start))))
            }
            Movement::LineEnd => self.end_of_row(self.caret_row()),
            Movement::DocumentStart => CaretPlace::before(0),
            Movement::DocumentEnd => CaretPlace::before(self.text.len()),
            Movement::Up => return self.target_in_row(self.caret_row().saturating_sub(1), window),
            Movement::Down => return self.target_in_row(self.caret_row().saturating_add(1), window),
            Movement::PageUp(rows) => return self.target_in_row(self.caret_row().saturating_sub(rows), window),
            Movement::PageDown(rows) => return self.target_in_row(self.caret_row().saturating_add(rows), window),
            Movement::Row(row) => return self.target_in_row(row.get(), window),
        };
        (place, None)
    }

    /// Returns the place in the row `row`, or in the last one, at the horizontal place the caret keeps. In its own row the caret stays where it is.
    fn target_in_row(&self, row: usize, window: &Window) -> (CaretPlace, Option<Pixels>) {
        let (row, caret_row) = (row.min(self.rows.count().saturating_sub(1)), self.caret_row());
        let Some(left) = self.goal_left.or_else(|| self.left_of(caret_row, self.head.offset, window)) else { return (self.head, None) };
        let place = if row == caret_row { Some(self.head) } else { self.place_in_row(row, left, window) };
        (place.unwrap_or(self.head), Some(left))
    }

    /// Returns the place at the end of the row `row`.
    fn end_of_row(&self, row: usize) -> CaretPlace {
        CaretPlace { offset: self.rows.range(row, &self.text).end, is_at_row_end: self.rows.goes_on(row, &self.text) }
    }

    /// Returns how far the byte `offset`, which is in the row `row`, is from the left side of the text, or `None` before the field was drawn.
    pub(crate) fn left_of(&self, row: usize, offset: usize, window: &Window) -> Option<Pixels> {
        Some(self.left_in_row(row, offset, &self.drawn.as_ref()?.shape(self.row_text(row), window)))
    }

    /// Returns where the byte `offset` of a field with one line was drawn last in the window: a place without width, as high as the field. It is at the side
    /// of the field when the text there is scrolled out of view. Returns `None` before the field was drawn.
    pub fn place_of(&self, offset: usize, window: &Window) -> Option<Bounds<Pixels>> {
        let field = self.scrolling.handle.bounds();
        let left = field.left() + self.scrolling.handle.offset().x + self.left_of(self.rows.row_of(offset), offset, window)?;
        Some(Bounds::new(point(left.max(field.left()).min(field.right()), field.top()), size(px(0.0), field.size.height)))
    }

    /// Returns how far the byte `offset`, which is in the row `row` drawn as `line`, is from the left side of the text.
    pub(crate) fn left_in_row(&self, row: usize, offset: usize, line: &ShapedLine) -> Pixels {
        line.x_for_index(shown_offset(self.row_text(row), offset.saturating_sub(self.rows.range(row, &self.text).start)))
    }

    /// Returns the place in the row `row` nearest to `left`, measured from the left side of the text, or `None` before the field was drawn.
    fn place_in_row(&self, row: usize, left: Pixels, window: &Window) -> Option<CaretPlace> {
        let text = self.row_text(row);
        let in_row = nearest_offset(&self.drawn.as_ref()?.shape(text, window), text, left);
        if in_row == text.len() {
            return Some(self.end_of_row(row));
        }
        Some(CaretPlace::before(self.rows.range(row, &self.text).start.saturating_add(in_row)))
    }

    /// Returns the place nearest to `position` in the window, or `None` before the field was drawn.
    pub(crate) fn place_at(&self, position: Point<Pixels>, window: &Window) -> Option<CaretPlace> {
        let line_height = self.drawn.as_ref()?.line_height;
        let in_text = position - self.scrolling.handle.bounds().origin - self.scrolling.handle.offset();
        // One line stands in the middle of the field, and is the nearest one wherever the pointer is.
        let row = to_count(in_text.y / line_height).min(self.rows.count().saturating_sub(1));
        self.place_in_row(row, in_text.x, window)
    }
}

/// Returns the byte of `text`, a row drawn as `line`, whose left side is nearest to `left`: the one after a character for its right half.
fn nearest_offset(line: &ShapedLine, text: &str, left: Pixels) -> usize {
    let Some(shown) = line.index_for_x(left) else { return text.len() };
    let offset = offset_of_shown(text, shown);
    let next = offset.saturating_add(text.get(offset..).map_or(0, |after| character_length_after(after.chars())));
    let [start, end] = [offset, next].map(|place| line.x_for_index(shown_offset(text, place)));
    if left - start > end - left { next } else { offset }
}
