//! The [`copy_badge`] function: what stands beside the pointer while a drag copies something.

use gpui::{AnyElement, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, Window, anchored, deferred, div, point, px};
use rustide_theme::{LogicalPixels, Theme};

use crate::{icon_of_size, to_color};

/// The icon of the box.
const COPY_ICON: &str = "status-plus";

/// Returns the small box with a plus beside the pointer at `pointer` in `window`, which says that what is dragged is copied and stays where it is
/// (TEXTDRAG-011). Tests find it as `selector`.
pub fn copy_badge(selector: &'static str, pointer: Point<Pixels>, theme: &Theme, window: &Window) -> AnyElement {
    let side = theme.metrics.icon_size.get();
    let badge = div()
        .debug_selector(move || selector.to_owned())
        .bg(to_color(theme.colors.menu_fill))
        .border_1()
        .border_color(to_color(theme.colors.menu_border))
        .child(icon_of_size(COPY_ICON, LogicalPixels::new(side / 2.0), window));
    // Beside the arrow, which is about as large as an icon.
    let place = point(pointer.x + px(side), pointer.y + px(side));
    deferred(anchored().position(place).child(badge)).with_priority(2).into_any_element()
}
