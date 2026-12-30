//! How the scroll bars beside a text of [`TextLines`] scroll it (OUTPUT-004, OUTPUT-022, SCROLLBAR-010, SCROLLBAR-011).

use gpui::{AnyElement, Axis, Div, ParentElement as _, Styled as _, div, px};

use crate::{OutputReading, ScrollBarSizes, ScrollExtent, ScrollMovement, TextGeometry, TextLines, to_count, to_float};

impl TextGeometry {
    /// Returns how far `lines`, read as `reading` says, are scrolled along `axis`.
    pub fn scroll_extent(&self, axis: Axis, reading: &OutputReading, lines: &impl TextLines) -> ScrollExtent {
        let viewport = self.viewport();
        let scroll = reading.scroll(lines);
        match axis {
            Axis::Vertical => ScrollExtent {
                position: share_of(scroll.rows_above(), reading.scroll_at_end(lines).rows_above()),
                visible_share: viewport.rows / to_float(lines.line_count()).max(viewport.rows).max(1.0),
            },
            Axis::Horizontal => {
                let (last, columns) = (to_float(reading.last_column(lines)), to_float(viewport.columns));
                ScrollExtent { position: share_of(f64::from(to_float(scroll.column)), f64::from(last)), visible_share: columns / (last + columns) }
            }
        }
    }

    /// Scrolls `lines` along `axis` as `movement` says: a line or a character, or as much as is in view, less one line. Returns whether that changed what is in
    /// view.
    pub fn scroll_text(&self, axis: Axis, movement: ScrollMovement, reading: &mut OutputReading, lines: &impl TextLines) -> bool {
        let before = reading.scroll(lines);
        let viewport = self.viewport();
        match (axis, movement) {
            (Axis::Vertical, ScrollMovement::Step(direction)) => reading.scroll_by(f64::from(direction.sign()), 0, lines),
            (Axis::Vertical, ScrollMovement::Page(direction)) => {
                reading.scroll_by(f64::from(direction.sign() * (viewport.rows.floor() - 1.0).max(1.0)), 0, lines);
            }
            (Axis::Vertical, ScrollMovement::To(position)) => {
                reading.scroll_to_row(f64::from(position) * reading.scroll_at_end(lines).rows_above(), lines);
            }
            (Axis::Horizontal, ScrollMovement::Step(direction)) => reading.scroll_by(0.0, direction.of_count(1), lines),
            (Axis::Horizontal, ScrollMovement::Page(direction)) => reading.scroll_by(0.0, direction.of_count(viewport.columns), lines),
            (Axis::Horizontal, ScrollMovement::To(position)) => {
                reading.scroll_to_column(to_count((position * to_float(reading.last_column(lines))).round()), lines);
            }
        }
        before != reading.scroll(lines)
    }

    /// Returns the place beside or below the area of the text with `bar`, the scroll bar along `axis`, whose parts are as large as `sizes` says.
    pub fn place_scroll_bar(&self, axis: Axis, bar: AnyElement, sizes: ScrollBarSizes) -> Div {
        let place = div().absolute().child(bar);
        let (width, height) = (self.area.size.width, self.area.size.height);
        match axis {
            Axis::Vertical => place.top_0().left(width).w(px(sizes.width)).h(height),
            Axis::Horizontal => place.left_0().top(height).h(px(sizes.width)).w(width),
        }
    }
}

/// Returns which part of the way to `end` the position `position` is, from 0 to 1.
fn share_of(position: f64, end: f64) -> f32 {
    #[expect(clippy::cast_possible_truncation, reason = "a share loses only digits that no scroll bar can show")]
    let share = if end > 0.0 { (position / end).clamp(0.0, 1.0) as f32 } else { 0.0 };
    share
}

#[cfg(test)]
#[path = "../tests/unit/text_scroll.rs"]
mod tests;
