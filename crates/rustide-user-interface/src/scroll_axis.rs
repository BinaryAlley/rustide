//! The [`ScrollAxis`] type.

use gpui::{Div, InteractiveElement as _, ParentElement as _, Pixels, Point, Styled as _, div, px};
use rustide_theme::Theme;

use crate::{OutputReading, ScrollThumb, TextGeometry, TextLines, to_color, to_count, to_float};

/// The shortest a thumb gets, so that it can still be grabbed in a long text.
const MINIMUM_THUMB: f32 = 16.0;

/// The way a scroll bar beside a text of [`TextLines`] scrolls: where its thumb is, how it is drawn, and what a press on it and a drag do (OUTPUT-004,
/// OUTPUT-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollAxis {
    /// Through the lines.
    Vertical,
    /// Along them.
    Horizontal,
}

impl ScrollAxis {
    /// Returns how long the track of the bar beside the text area of `geometry` is.
    fn track(self, geometry: &TextGeometry) -> f32 {
        match self {
            Self::Vertical => f32::from(geometry.area.size.height),
            Self::Horizontal => f32::from(geometry.area.size.width),
        }
    }

    /// Returns how far `position` in the window is from the start of the track.
    pub fn along(self, position: Point<Pixels>, geometry: &TextGeometry) -> f32 {
        match self {
            Self::Vertical => f32::from(position.y - geometry.area.top()),
            Self::Horizontal => f32::from(position.x - geometry.area.left()),
        }
    }

    /// Returns where the thumb is while `lines` are read as `reading` says.
    pub fn thumb(self, reading: &OutputReading, lines: &impl TextLines, geometry: &TextGeometry) -> ScrollThumb {
        let viewport = geometry.viewport();
        let scroll = reading.scroll(lines);
        let (position, visible_share) = match self {
            Self::Vertical => {
                let visible_share = viewport.rows / to_float(lines.line_count()).max(viewport.rows).max(1.0);
                (share_of(scroll.rows_above(), reading.scroll_at_end(lines).rows_above()), visible_share)
            }
            Self::Horizontal => {
                let (last, columns) = (to_float(reading.last_column(lines)), to_float(viewport.columns));
                (share_of(f64::from(to_float(scroll.column)), f64::from(last)), columns / (last + columns))
            }
        };
        ScrollThumb::new(position, visible_share, self.track(geometry), MINIMUM_THUMB)
    }

    /// Returns the bar with its `thumb`, for the side of the text area of `geometry`. `debug_names` are the debug selectors of the two. Whoever draws it adds
    /// what a press does.
    pub fn render(self, thumb: ScrollThumb, geometry: &TextGeometry, theme: &Theme, debug_names: [&'static str; 2]) -> Div {
        let (bar_width, thumb_width) = (theme.metrics.editor_scroll_bar_width.get(), theme.metrics.editor_scroll_thumb_width.get());
        let aside = px((bar_width - thumb_width) / 2.0);
        let [bar_name, thumb_name] = debug_names;
        let shape = div().debug_selector(move || thumb_name.to_owned()).absolute().bg(to_color(theme.colors.scroll_bar_thumb));
        let bar = div().debug_selector(move || bar_name.to_owned()).absolute().bg(to_color(theme.colors.scroll_bar_track));
        match self {
            Self::Vertical => bar
                .top_0()
                .left(geometry.area.size.width)
                .w(px(bar_width))
                .h(geometry.area.size.height)
                .child(shape.left(aside).w(px(thumb_width)).top(px(thumb.start)).h(px(thumb.length))),
            Self::Horizontal => bar
                .left_0()
                .top(geometry.area.size.height)
                .h(px(bar_width))
                .w(geometry.area.size.width)
                .child(shape.top(aside).h(px(thumb_width)).left(px(thumb.start)).w(px(thumb.length))),
        }
    }

    /// Scrolls `lines` by a page towards `pressed`, which is this far from the start of the track and not on the thumb.
    pub fn scroll_towards(self, pressed: f32, reading: &mut OutputReading, lines: &impl TextLines, geometry: &TextGeometry) {
        let is_back = pressed < self.thumb(reading, lines, geometry).start;
        let viewport = geometry.viewport();
        match self {
            Self::Vertical => {
                let page = f64::from((viewport.rows.floor() - 1.0).max(1.0));
                reading.scroll_by(if is_back { -page } else { page }, 0, lines);
            }
            Self::Horizontal => {
                let page = isize::try_from(viewport.columns).unwrap_or(isize::MAX);
                reading.scroll_by(0.0, if is_back { page.saturating_neg() } else { page }, lines);
            }
        }
    }

    /// Scrolls `lines` to where the thumb begins `start` from the start of the track.
    pub fn drag_to(self, start: f32, reading: &mut OutputReading, lines: &impl TextLines, geometry: &TextGeometry) {
        let reached = self.thumb(reading, lines, geometry).position_at(start, self.track(geometry));
        match self {
            Self::Vertical => reading.scroll_to_row(f64::from(reached) * reading.scroll_at_end(lines).rows_above(), lines),
            Self::Horizontal => reading.scroll_to_column(to_count((reached * to_float(reading.last_column(lines))).round()), lines),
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
#[path = "../tests/unit/scroll_axis.rs"]
mod tests;
