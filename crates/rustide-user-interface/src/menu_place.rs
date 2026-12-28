//! Where a menu and its submenus open, so that all of each can be seen (MENUBAR-051).

use gpui::{Bounds, Pixels, Point, Size, point, px, size};

/// How far a submenu overlaps the border of its parent menu.
const SUBMENU_OVERLAP: Pixels = px(2.0);

/// How far the box beside a menu overlaps it: by the frame that they share.
const SIDE_OVERLAP: Pixels = px(1.0);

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

/// Returns the place of a menu of the size `panel` that belongs to a line of a text (QUICKACT-006): with its top left corner at `below`, or right above
/// `line_top` when it has room only there. Where neither side has room for all of it, it takes what the larger one has, and scrolls.
pub(crate) fn place_beside_line(below: Point<Pixels>, line_top: Pixels, panel: Size<Pixels>, window: Size<Pixels>) -> Bounds<Pixels> {
    let (room_below, room_above) = (window.height - below.y, line_top);
    let is_below = panel.height <= room_below || (panel.height > room_above && room_below >= room_above);
    let height = panel.height.min(room_below.max(room_above));
    let top = if is_below { below.y } else { line_top - height };
    menu_place(point(below.x, top), size(panel.width, height), window)
}

/// Returns the size that a box beside the menu at `menu` may have at most (QUICKACT-010): as wide as the larger side beside the menu and as high as the window,
/// whose size is `window`, below `upper_edge`.
pub(crate) fn room_beside(menu: Bounds<Pixels>, upper_edge: Pixels, window: Size<Pixels>) -> Size<Pixels> {
    size((window.width - menu.right()).max(menu.left()) + SIDE_OVERLAP, (window.height - upper_edge).max(px(0.0)))
}

/// Returns where a box of the size `panel` goes that belongs to the menu at `menu` (QUICKACT-010): at the right of it, or at the left when it has room only
/// there, sharing its frame, and with its upper edge at `top`, or as much higher as it takes to be inside a window of the size `window`, but not above
/// `upper_edge`.
pub(crate) fn place_beside_menu(menu: Bounds<Pixels>, top: Pixels, upper_edge: Pixels, panel: Size<Pixels>, window: Size<Pixels>) -> Point<Pixels> {
    let at_right = menu.right() - SIDE_OVERLAP;
    let has_only_left = at_right + panel.width > window.width && menu.left() + SIDE_OVERLAP >= panel.width;
    let left = if has_only_left { menu.left() + SIDE_OVERLAP - panel.width } else { at_right };
    point(left, top.min(window.height - panel.height).max(upper_edge))
}
