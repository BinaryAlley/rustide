//! The [`ScrollArrow`] enum: the arrows at the ends of scroll bars.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Div, InteractiveElement as _, MouseButton, ParentElement as _, PathBuilder, Pixels, Point, Styled as _, Window, canvas, div, point, px, size,
};
use rustide_theme::{Theme, ThemeMetrics};

use crate::{to_color, triangle::paint_polygon};

/// An arrow at an end of a scroll bar, by where it points (EDITOR-036, EDITOR-039).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollArrow {
    /// At the top of a vertical scroll bar.
    Up,
    /// At the bottom of a vertical scroll bar.
    Down,
    /// At the left end of a horizontal scroll bar.
    Left,
    /// At the right end of a horizontal scroll bar.
    Right,
}

impl ScrollArrow {
    /// Returns how much of the length of a scroll bar an arrow takes at its end: the triangle with the same distance on both sides of it.
    pub const fn room(metrics: &ThemeMetrics) -> f32 {
        metrics.scroll_arrow_length.get() + 2.0 * metrics.scroll_arrow_inset.get()
    }

    /// Returns the arrow in the middle of an element whose size and place the scroll bar sets. A press of the left button on the element calls `on_press` with
    /// where it is in the window.
    pub fn element(self, theme: &Theme, on_press: impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static) -> Div {
        let color = to_color(theme.colors.scroll_bar_arrow);
        let (length, breadth) = (theme.metrics.scroll_arrow_length.get(), theme.metrics.scroll_arrow_breadth.get());
        let drawn_place = Rc::new(Cell::new(Bounds::default()));
        let pressed_place = Rc::clone(&drawn_place);
        let shape = canvas(
            move |bounds, _, _| drawn_place.set(bounds),
            move |bounds, (), window, _| {
                if let Some(corners) = self.corners(bounds, length, breadth) {
                    paint_polygon(PathBuilder::fill(), &corners, color, window);
                }
            },
        );
        div().child(shape.size_full()).on_mouse_down(MouseButton::Left, move |_, window, app| on_press(&pressed_place.get(), window, app))
    }

    /// Returns the corners of a triangle `length` long and `breadth` across in the middle of `room`, or `None` when it does not fit in there.
    fn corners(self, room: Bounds<Pixels>, length: f32, breadth: f32) -> Option<[Point<Pixels>; 3]> {
        let extent = match self {
            Self::Up | Self::Down => size(px(breadth), px(length)),
            Self::Left | Self::Right => size(px(length), px(breadth)),
        };
        if room.size.width < extent.width || room.size.height < extent.height {
            return None;
        }
        let place = Bounds::centered_at(room.center(), extent);
        let (center, top_right, bottom_left) = (place.center(), point(place.right(), place.top()), point(place.left(), place.bottom()));
        Some(match self {
            Self::Up => [point(center.x, place.top()), place.bottom_right(), bottom_left],
            Self::Down => [place.origin, top_right, point(center.x, place.bottom())],
            Self::Left => [point(place.left(), center.y), top_right, place.bottom_right()],
            Self::Right => [place.origin, point(place.right(), center.y), bottom_left],
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/scroll_arrow.rs"]
mod tests;
