//! The [`copy_badge`] and [`link_badge`] functions: what stands beside the pointer while a drag copies something or links to it.

use gpui::{AnyElement, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, Window, anchored, deferred, div, point, px};
use rustide_theme::{LogicalPixels, Theme};

use crate::{icon_of_size, to_color};

/// The icon of the box for a copy.
const COPY_ICON: &str = "status-plus";

/// The icon of the box for a link. The arrow fills only a corner of it, so it is drawn at its whole size.
const LINK_ICON: &str = "linked-file-arrow";

/// Returns the small box with a plus beside the pointer at `pointer` in `window`, which says that what is dragged is copied and stays where it is
/// (TEXTDRAG-011). Tests find it as `selector`.
pub fn copy_badge(selector: &'static str, pointer: Point<Pixels>, theme: &Theme, window: &Window) -> AnyElement {
    pointer_badge(selector, (COPY_ICON, LogicalPixels::new(theme.metrics.icon_size.get() / 2.0)), pointer, theme, window)
}

/// Returns the small box with an arrow beside the pointer, as [`copy_badge`] does, which says that a drop links to what is dragged (FILEOP-150).
pub(crate) fn link_badge(selector: &'static str, pointer: Point<Pixels>, theme: &Theme, window: &Window) -> AnyElement {
    pointer_badge(selector, (LINK_ICON, theme.metrics.icon_size), pointer, theme, window)
}

/// Returns the small box with the icon `icon` of the size `size` beside the pointer at `pointer` in `window`.
fn pointer_badge(selector: &'static str, (icon, size): (&'static str, LogicalPixels), pointer: Point<Pixels>, theme: &Theme, window: &Window) -> AnyElement {
    let distance = theme.metrics.icon_size.get();
    let badge = div()
        .debug_selector(move || selector.to_owned())
        .bg(to_color(theme.colors.menu_fill))
        .border_1()
        .border_color(to_color(theme.colors.menu_border))
        .child(icon_of_size(icon, size, window));
    // Beside the arrow, which is about as large as an icon.
    let place = point(pointer.x + px(distance), pointer.y + px(distance));
    deferred(anchored().position(place).child(badge)).with_priority(2).into_any_element()
}
