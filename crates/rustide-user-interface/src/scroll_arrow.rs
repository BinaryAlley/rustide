//! The [`ScrollArrow`] enum: the arrows at the ends of scroll bars.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Canvas, Div, ElementId, Hsla, InteractiveElement as _, MouseButton, ParentElement as _, PathBuilder, Pixels, Point, Stateful, Styled as _,
    Window, canvas, div, point, px, size,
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

    /// Returns the arrow in the middle of an element whose size and place the scroll bar sets. The element is called `id` among those around it. A press of the
    /// left button on it calls `on_press` with where it is in the window. While the arrow is held, which `is_held` says, it looks as under the pointer,
    /// wherever that is (SCROLLBAR-001).
    pub fn element(
        self,
        id: impl Into<ElementId>,
        is_held: bool,
        theme: &Theme,
        on_press: impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let drawn_place = Rc::new(Cell::new(Bounds::default()));
        let pressed_place = Rc::clone(&drawn_place);
        let place = canvas(move |bounds, _, _| drawn_place.set(bounds), |_, (), _, _| {}).absolute().top_0().left_0().size_full();
        self.lit_element(id, is_held, (theme.metrics.scroll_arrow_length.get(), theme.metrics.scroll_arrow_breadth.get()), theme)
            .child(place)
            .on_mouse_down(MouseButton::Left, move |_, window, app| on_press(&pressed_place.get(), window, app))
    }

    /// Returns the arrow, which is as long and as broad as `extent` says, in the middle of an element called `id` that is filled while the pointer is on it or
    /// `is_held` says that the arrow is held (SCROLLBAR-001).
    pub(crate) fn lit_element(self, id: impl Into<ElementId>, is_held: bool, extent: (f32, f32), theme: &Theme) -> Stateful<Div> {
        let (color, lit, lit_fill) =
            (to_color(theme.colors.scroll_bar_arrow), to_color(theme.colors.scroll_bar_arrow_lit), to_color(theme.colors.scroll_bar_arrow_lit_fill));
        // The triangle has the color of text in its element, which changes with the pointer.
        let shape = self.colored_shape(extent, |window| window.text_style().color);
        let arrow = div().id(id).text_color(if is_held { lit } else { color }).hover(move |style| style.bg(lit_fill).text_color(lit)).child(shape.size_full());
        if is_held { arrow.bg(lit_fill) } else { arrow }
    }

    /// Returns the triangle, `length` long and `breadth` across, in the middle of an element. It is not drawn when the element is too small for it
    /// (SCROLLBAR-003).
    pub fn shape(self, length: f32, breadth: f32, color: Hsla) -> Canvas<()> {
        self.colored_shape((length, breadth), move |_| color)
    }

    /// Returns the triangle, `length` long and `breadth` across, in the color that `color` returns when it is painted.
    fn colored_shape(self, (length, breadth): (f32, f32), color: impl Fn(&Window) -> Hsla + 'static) -> Canvas<()> {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                if let Some(corners) = self.corners(bounds, length, breadth) {
                    let painted = color(window);
                    paint_polygon(PathBuilder::fill(), &corners, painted, window);
                }
            },
        )
    }

    /// Returns what tests call the arrow after the name of its scroll bar.
    pub(crate) const fn part_name(self) -> &'static str {
        match self {
            Self::Up => "arrow-up",
            Self::Down => "arrow-down",
            Self::Left => "arrow-left",
            Self::Right => "arrow-right",
        }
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
