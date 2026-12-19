//! The edges and corners that resize a window without a frame of the system.

use gpui::{AnyElement, CursorStyle, Decorations, InteractiveElement as _, IntoElement as _, MouseButton, ResizeEdge, Styled as _, Window, div, px};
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
        strip
            .occlude()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_, press_window, press_app| {
                press_app.stop_propagation();
                press_window.start_window_resize(edge);
            })
            .into_any_element()
    };
    EDGES.map(strip).into()
}
