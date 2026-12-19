//! Where a menu and its submenus open, so that all of each can be seen (MENUBAR-051).

use gpui::{Bounds, Pixels, Point, Size, point, px};

/// How far a submenu overlaps the border of its parent menu.
const SUBMENU_OVERLAP: Pixels = px(2.0);

/// Returns the place of a menu of the size `panel` that was asked to open with its top left corner at `origin`: there, or as far to the left and up as it takes
/// to be inside a window of the size `window`. A menu that is larger than the window starts at the window's edge.
pub(crate) fn menu_place(origin: Point<Pixels>, panel: Size<Pixels>, window: Size<Pixels>) -> Bounds<Pixels> {
    let inside = |start: Pixels, length: Pixels, room: Pixels| start.min(room - length).max(px(0.0));
    Bounds::new(point(inside(origin.x, panel.width, window.width), inside(origin.y, panel.height, window.height)), panel)
}

/// Returns the place of a submenu of the size `panel` whose row is `row_top` below the top of the parent menu, which is drawn at `parent`: level with the row
/// and at the right of the parent menu, or at the left of it when only that side has room. Where neither has, it covers a part of the parent menu.
pub(crate) fn submenu_place(parent: Bounds<Pixels>, row_top: Pixels, panel: Size<Pixels>, window: Size<Pixels>) -> Bounds<Pixels> {
    let at_right = parent.right() - SUBMENU_OVERLAP;
    let at_left = parent.left() + SUBMENU_OVERLAP - panel.width;
    let has_only_left = at_right + panel.width > window.width && at_left >= px(0.0);
    menu_place(point(if has_only_left { at_left } else { at_right }, parent.top() + row_top), panel, window)
}
