//! The edges and corners that resize a window without a frame of the system, and a floating panel inside the main window.

use std::rc::Rc;

use gpui::{
    AnyElement, App, CursorStyle, Decorations, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ResizeEdge, Styled as _, Window, div, px,
};
use rustide_theme::Theme;

/// The edges and then the corners, which lie over their ends.
const EDGES: [ResizeEdge; 8] = [
    ResizeEdge::Top,
    ResizeEdge::Right,
    ResizeEdge::Bottom,
    ResizeEdge::Left,
    ResizeEdge::TopLeft,
    ResizeEdge::TopRight,
    ResizeEdge::BottomRight,
    ResizeEdge::BottomLeft,
];

/// Returns what the user drags to resize `window`, for the root element of a window that draws its own frame. There is nothing when the size is fixed, and
/// where the system has edges of its own outside the window's contents, as on Windows and macOS.
pub(crate) fn resize_edges(theme: &Theme, window: &Window) -> Vec<AnyElement> {
    if !window.is_resizable() || matches!(window.window_decorations(), Decorations::Server) {
        return Vec::new();
    }
    edge_strips(theme, |edge, _, press_window, _| press_window.start_window_resize(edge))
}

/// Returns strips over the edges and corners of the element that they are put in, with the pointer that says which way each one moves. `press` is called with
/// the one that is pressed, and nothing below hears of that.
pub(crate) fn edge_strips(theme: &Theme, press: impl Fn(ResizeEdge, &MouseDownEvent, &mut Window, &mut App) + 'static) -> Vec<AnyElement> {
    let press = Rc::new(press);
    let width = px(theme.metrics.dialog_resize_edge.get());
    let strip = |edge: ResizeEdge| {
        let strip = div().absolute();
        let (strip, cursor) = match edge {
            ResizeEdge::Top => (strip.top_0().left_0().w_full().h(width), CursorStyle::ResizeUpDown),
            ResizeEdge::Bottom => (strip.bottom_0().left_0().w_full().h(width), CursorStyle::ResizeUpDown),
            ResizeEdge::Left => (strip.top_0().left_0().h_full().w(width), CursorStyle::ResizeLeftRight),
            ResizeEdge::Right => (strip.top_0().right_0().h_full().w(width), CursorStyle::ResizeLeftRight),
            ResizeEdge::TopLeft => (strip.top_0().left_0().size(width * 2.0), CursorStyle::ResizeUpLeftDownRight),
            ResizeEdge::BottomRight => (strip.bottom_0().right_0().size(width * 2.0), CursorStyle::ResizeUpLeftDownRight),
            ResizeEdge::TopRight => (strip.top_0().right_0().size(width * 2.0), CursorStyle::ResizeUpRightDownLeft),
            ResizeEdge::BottomLeft => (strip.bottom_0().left_0().size(width * 2.0), CursorStyle::ResizeUpRightDownLeft),
        };
        let press = Rc::clone(&press);
        strip
            .occlude()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |event, press_window, press_app| {
                press_app.stop_propagation();
                press(edge, event, press_window, press_app);
            })
            .into_any_element()
    };
    EDGES.map(strip).into()
}
