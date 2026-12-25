//! The functions [`drag_heading_before`] and [`drag_column_line`], for the windows with a [`crate::ColumnList`].

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px};

/// Drags the heading of the column `column` of the list called `list` in `window` over the left half of the heading of `before`, and releases it there
/// (LISTCOL-002).
///
/// # Panics
///
/// Panics when one of the two headings is not drawn.
pub fn drag_heading_before(window: &mut VisualTestContext, list: &str, column: &str, before: &str) {
    let [from, to] = [column, before].map(|id| heading_bounds(window, list, id));
    drag(window, from.center(), point(to.left() + to.size.width * 0.25, to.center().y));
}

/// Drags the line at the right edge of the heading of the column `column` of the list called `list` in `window` by `distance` pixels to the right, or to the
/// left when that is negative, and returns how wide the column is then (LISTCOL-001).
///
/// # Panics
///
/// Panics when the heading is not drawn.
pub fn drag_column_line(window: &mut VisualTestContext, list: &str, column: &str, distance: f32) -> Pixels {
    let heading = heading_bounds(window, list, column);
    let start = point(heading.right() - px(2.0), heading.center().y);
    drag(window, start, start + point(px(distance), px(0.0)));
    heading_bounds(window, list, column).size.width
}

/// Presses the left button at `start`, moves the pointer to `end` in two steps and releases the button.
fn drag(window: &mut VisualTestContext, start: Point<Pixels>, end: Point<Pixels>) {
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    for position in [start + (end - start) * 0.5, end] {
        window.simulate_mouse_move(position, MouseButton::Left, Modifiers::none());
    }
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Returns where the heading of the column `column` of the list called `list` is drawn.
#[expect(clippy::panic, reason = "a heading that is not drawn must fail the test that drags it")]
fn heading_bounds(window: &mut VisualTestContext, list: &str, column: &str) -> Bounds<Pixels> {
    let selector: &'static str = Box::leak(format!("{list}-heading-{column}").into_boxed_str());
    window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn"))
}
