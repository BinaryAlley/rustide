//! The [`ScrolledPage`] type.

use gpui::{
    Bounds, Context, Div, InteractiveElement as _, ParentElement as _, Pixels, ScrollHandle, StatefulInteractiveElement as _, Styled as _, div, point, px,
};
use rustide_theme::Theme;
use rustide_user_interface::ListScrollBar;

/// A page that scrolls as a whole when its room is too low, with the scroll bar of the lists then (MEMPROF-009).
#[derive(Debug, Default)]
pub(crate) struct ScrolledPage {
    /// How far it is scrolled.
    scroll: ScrollHandle,
    /// Its scroll bar.
    bar: ListScrollBar,
}

impl ScrolledPage {
    /// Returns what scrolls it. All clones scroll the same page.
    pub(crate) const fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// Returns the page, which fills its room and has `content` in its full height. Tests call it `name`, and its scroll bar the same with an ending. `page_of`
    /// returns the page of the view that it is drawn in.
    pub(crate) fn render<V: 'static>(
        &self,
        name: &'static str,
        content: Div,
        page_of: impl for<'view> Fn(&'view mut V) -> &'view mut Self + Clone + 'static,
        theme: &Theme,
        context: &Context<'_, V>,
    ) -> Div {
        let is_needed = self.bar.is_needed(&self.scroll);
        let width = px(if is_needed { ListScrollBar::WIDTH } else { 0.0 });
        let bar = is_needed.then(|| self.bar.render(&self.scroll, format!("{name}-scroll-bar"), move |view: &mut V| &mut page_of(view).bar, theme, context));
        let scrolled = div().id(name).absolute().top_0().left_0().bottom_0().right(width).overflow_y_scroll().track_scroll(&self.scroll);
        div()
            .debug_selector(move || name.to_owned())
            .relative()
            .size_full()
            .child(scrolled.child(content))
            .child(self.bar.keep_in_step(&self.scroll, is_needed, context))
            .children(bar)
    }
}

/// Scrolls what `scroll` scrolls as little as is needed to have `part`, which is drawn in it, in view. Returns whether it moved.
pub(crate) fn bring_into_view(scroll: &ScrollHandle, part: Bounds<Pixels>) -> bool {
    let offset = scroll.offset();
    let moved = way_into_view(scroll.bounds(), part);
    scroll.set_offset(point(offset.x, offset.y + moved));
    moved != px(0.0)
}

/// Returns how far `part` has to move down to be inside of `room`. Of a part that is higher than the room, the upper end is what has to be seen.
fn way_into_view(room: Bounds<Pixels>, part: Bounds<Pixels>) -> Pixels {
    if part.top() < room.top() || part.size.height > room.size.height { room.top() - part.top() } else { (room.bottom() - part.bottom()).min(px(0.0)) }
}

#[cfg(test)]
#[path = "../tests/unit/scrolled_page.rs"]
mod tests;
