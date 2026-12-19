//! The scroll bars of the text: how they are drawn, and what a press on one and a drag of its thumb do (OUTPUT-004, OUTPUT-022).

use gpui::{Context, Div, InteractiveElement as _, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Styled as _, div, px};
use rustide_theme::Theme;
use rustide_user_interface::{OutputReading, ScrollThumb, to_color, to_count, to_float};
use rustide_workspace::OutputSnapshot;

use crate::{OutputWindow, output_pointer::PointerDrag, text_geometry::TextGeometry};

/// The shortest a thumb gets, so that it can still be grabbed in a long text.
const MINIMUM_THUMB: f32 = 16.0;

/// The way a scroll bar scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScrollAxis {
    /// Through the lines.
    Vertical,
    /// Along them.
    Horizontal,
}

impl ScrollAxis {
    /// Returns the debug selectors of the bar and its thumb.
    const fn debug_names(self) -> [&'static str; 2] {
        match self {
            Self::Vertical => ["output-vertical-scroll-bar", "output-vertical-scroll-thumb"],
            Self::Horizontal => ["output-horizontal-scroll-bar", "output-horizontal-scroll-thumb"],
        }
    }

    /// Returns how long the track of the bar beside the text area of `geometry` is.
    fn track(self, geometry: &TextGeometry) -> f32 {
        match self {
            Self::Vertical => f32::from(geometry.area.size.height),
            Self::Horizontal => f32::from(geometry.area.size.width),
        }
    }

    /// Returns how far `position` in the window is from the start of the track.
    fn along(self, position: Point<Pixels>, geometry: &TextGeometry) -> f32 {
        match self {
            Self::Vertical => f32::from(position.y - geometry.area.top()),
            Self::Horizontal => f32::from(position.x - geometry.area.left()),
        }
    }

    /// Returns where the thumb is while `snapshot` is read as `reading` says.
    pub(crate) fn thumb(self, reading: &OutputReading, snapshot: &OutputSnapshot, geometry: &TextGeometry) -> ScrollThumb {
        let viewport = geometry.viewport();
        let scroll = reading.scroll(snapshot);
        let (position, visible_share) = match self {
            Self::Vertical => {
                let visible_share = viewport.rows / to_float(snapshot.line_count()).max(viewport.rows).max(1.0);
                (share_of(scroll.rows_above(), reading.scroll_at_end(snapshot).rows_above()), visible_share)
            }
            Self::Horizontal => {
                let (last, columns) = (to_float(reading.last_column(snapshot)), to_float(viewport.columns));
                (share_of(f64::from(to_float(scroll.column)), f64::from(last)), columns / (last + columns))
            }
        };
        ScrollThumb::new(position, visible_share, self.track(geometry), MINIMUM_THUMB)
    }
}

impl OutputWindow {
    /// Returns the scroll bar of `axis` with its `thumb`, for the side of the text area of `geometry`.
    pub(crate) fn render_scroll_bar(axis: ScrollAxis, thumb: ScrollThumb, geometry: &TextGeometry, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let (bar_width, thumb_width) = (theme.metrics.editor_scroll_bar_width.get(), theme.metrics.editor_scroll_thumb_width.get());
        let aside = px((bar_width - thumb_width) / 2.0);
        let [bar_name, thumb_name] = axis.debug_names();
        let shape = div().debug_selector(move || thumb_name.to_owned()).absolute().bg(to_color(theme.colors.scroll_bar_thumb));
        let bar = div().debug_selector(move || bar_name.to_owned()).absolute().bg(to_color(theme.colors.scroll_bar_track)).on_mouse_down(
            MouseButton::Left,
            context.listener(move |this, event: &MouseDownEvent, _, press_context| this.press_scroll_bar(axis, event, press_context)),
        );
        match axis {
            ScrollAxis::Vertical => bar
                .top_0()
                .left(geometry.area.size.width)
                .w(px(bar_width))
                .h(geometry.area.size.height)
                .child(shape.left(aside).w(px(thumb_width)).top(px(thumb.start)).h(px(thumb.length))),
            ScrollAxis::Horizontal => bar
                .left_0()
                .top(geometry.area.size.height)
                .h(px(bar_width))
                .w(geometry.area.size.width)
                .child(shape.top(aside).h(px(thumb_width)).left(px(thumb.start)).w(px(thumb.length))),
        }
    }

    /// Grabs the thumb of the scroll bar of `axis` when the press `event` is on it, or scrolls by a page towards the press.
    fn press_scroll_bar(&mut self, axis: ScrollAxis, event: &MouseDownEvent, context: &mut Context<'_, Self>) {
        let Some(geometry) = self.geometry else { return };
        let (shown, reading) = self.service.read(context).chosen_text();
        let thumb = axis.thumb(&reading, &shown, &geometry);
        let pressed = axis.along(event.position, &geometry);
        if thumb.contains(pressed) {
            self.drag = Some(PointerDrag::Thumb { axis, grabbed_at: pressed - thumb.start });
            context.notify();
            return;
        }
        let is_back = pressed < thumb.start;
        let viewport = geometry.viewport();
        self.change_reading(context, |changed, snapshot| match axis {
            ScrollAxis::Vertical => {
                let page = f64::from((viewport.rows.floor() - 1.0).max(1.0));
                changed.scroll_by(if is_back { -page } else { page }, 0, snapshot);
            }
            ScrollAxis::Horizontal => {
                let page = isize::try_from(viewport.columns).unwrap_or(isize::MAX);
                changed.scroll_by(0.0, if is_back { page.saturating_neg() } else { page }, snapshot);
            }
        });
    }

    /// Scrolls to where the thumb of the scroll bar of `axis`, grabbed `grabbed_at` from its start, is under the pointer at `position`.
    pub(crate) fn drag_thumb(&mut self, axis: ScrollAxis, grabbed_at: f32, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let Some(geometry) = self.geometry else { return };
        self.change_reading(context, |changed, snapshot| {
            let thumb = axis.thumb(changed, snapshot, &geometry);
            let reached = thumb.position_at(axis.along(position, &geometry) - grabbed_at, axis.track(&geometry));
            match axis {
                ScrollAxis::Vertical => changed.scroll_to_row(f64::from(reached) * changed.scroll_at_end(snapshot).rows_above(), snapshot),
                ScrollAxis::Horizontal => changed.scroll_to_column(to_count((reached * to_float(changed.last_column(snapshot))).round()), snapshot),
            }
        });
    }
}

/// Returns which part of the way to `end` the position `position` is, from 0 to 1.
fn share_of(position: f64, end: f64) -> f32 {
    #[expect(clippy::cast_possible_truncation, reason = "a share loses only digits that no scroll bar can show")]
    let share = if end > 0.0 { (position / end).clamp(0.0, 1.0) as f32 } else { 0.0 };
    share
}
