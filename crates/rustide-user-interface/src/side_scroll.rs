//! The [`SideScroll`] type.

use gpui::{
    Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, ScrollHandle, Stateful, StatefulInteractiveElement as _, Styled as _, div,
    point, px,
};
use rustide_theme::Theme;

use crate::list_scroll_bar::ListScrollBar;

/// How far a list or a tree with virtual rows is scrolled to the side, with its scroll bar.
///
/// The rows are not inside of anything that scrolls to the side, because only those in view are there. The list draws them [`Self::offset`] further to the
/// right, which is never more than zero, and says with [`Self::track`] how wide the widest one is.
#[derive(Debug)]
pub(crate) struct SideScroll {
    /// The scroll position. Only its part to the side is used.
    handle: ScrollHandle,
    /// The scroll bar.
    pub(crate) bar: ListScrollBar,
}

impl SideScroll {
    /// Creates the scroll position of a list that is not scrolled to the side.
    pub(crate) fn new() -> Self {
        Self { handle: ScrollHandle::new(), bar: ListScrollBar::horizontal() }
    }

    /// Returns how far to the right the rows are drawn: zero, or less when the list is scrolled.
    pub(crate) fn offset(&self) -> Pixels {
        self.handle.offset().x
    }

    /// Returns whether the scroll bar shows: something did not fit when the list was laid out last.
    pub(crate) fn is_bar_needed(&self) -> bool {
        self.bar.is_needed(&self.handle)
    }

    /// Scrolls back to where there is something, where `needed_width` is what the widest row needs now: there can be less to scroll to than before, and a wheel
    /// goes too far at first. The rows are drawn where the list is scrolled to, before anybody else looks at that.
    pub(crate) fn stay_inside(&self, needed_width: Pixels) {
        let offset = self.handle.offset();
        let most = (needed_width - self.handle.bounds().size.width).max(px(0.0));
        let inside = offset.x.clamp(-most, px(0.0));
        if offset.x != inside {
            self.handle.set_offset(point(inside, offset.y));
        }
    }

    /// Returns the part of the list's area that takes the wheel to the side and knows how far one can scroll: the widest row needs the room `needed_width`, and
    /// `right_inset` is that of the vertical scroll bar. It comes before the rows, which must not take that wheel themselves.
    pub(crate) fn track(&self, needed_width: Pixels, right_inset: Pixels) -> Stateful<Div> {
        div()
            .id("to-the-side")
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .right(right_inset)
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&self.handle)
            .child(div().flex_none().h(px(1.0)).w(needed_width))
    }

    /// Returns an element without a size that draws the view of `context` again when the scroll bar has to come or go. It comes after [`Self::track`].
    pub(crate) fn keep_in_step<V: 'static>(&self, context: &Context<'_, V>) -> impl IntoElement + use<V> {
        self.bar.keep_in_step(&self.handle, self.is_bar_needed(), context)
    }

    /// Returns the scroll bar of the list called `name`, if there is anything to scroll to, in a row of its own that ends where the vertical one begins, which
    /// is `right_inset` wide. `bar_of` returns the scroll bar of the view it is drawn in.
    pub(crate) fn render_bar<V: 'static>(
        &self,
        name: &str,
        right_inset: Pixels,
        bar_of: fn(&mut V) -> &mut ListScrollBar,
        theme: &Theme,
        context: &Context<'_, V>,
    ) -> Option<Div> {
        self.is_bar_needed().then(|| {
            let bar = self.bar.render(&self.handle, format!("{name}-horizontal-scroll-bar"), bar_of, theme, context);
            div().relative().flex_none().h(px(ListScrollBar::WIDTH)).mr(right_inset).child(bar)
        })
    }
}
