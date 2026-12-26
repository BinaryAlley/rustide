//! The keys that open a context menu, and where the menu of a row opens with them.

use gpui::{Keystroke, Pixels, Point, ScrollStrategy, UniformListScrollHandle, point, px};

/// Returns whether `keystroke` asks for the context menu of what is selected: Shift+F10 or the menu key.
pub fn is_context_menu_key(keystroke: &Keystroke) -> bool {
    let modifiers = keystroke.modifiers;
    let is_plain = !modifiers.control && !modifiers.alt && !modifiers.platform;
    is_plain && (keystroke.key == "menu" || (keystroke.key == "f10" && modifiers.shift))
}

/// Scrolls the list of `scroll`, whose rows are all `row_height` high, just as far as it takes to show the row at `index`, and returns where in the window the
/// context menu of that row opens that a key asks for: at the left edge of the list, directly below the row (CTXMENU-010).
pub fn show_row_for_menu(scroll: &UniformListScrollHandle, index: usize, row_height: Pixels) -> Point<Pixels> {
    scroll.scroll_to_item(index, ScrollStrategy::Nearest);
    place_below_row(scroll, index, row_height)
}

/// Returns the left end of the lower edge of the row at `index` in the list of `scroll`, whose rows are all `row_height` high. That of a row that is not wholly
/// in view is where it is once the list was scrolled just as far as it takes to show the row.
pub(crate) fn place_below_row(scroll: &UniformListScrollHandle, index: usize, row_height: Pixels) -> Point<Pixels> {
    let handle = scroll.0.borrow().base_handle.clone();
    let bounds = handle.bounds();
    let lowest = (bounds.size.height - row_height).max(px(0.0));
    let top = (handle.offset().y + row_height * index).max(px(0.0)).min(lowest);
    point(bounds.left(), bounds.top() + top + row_height)
}

#[cfg(test)]
#[path = "../tests/unit/context_menu_key.rs"]
mod tests;
