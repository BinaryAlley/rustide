//! The [`ScrollSource`] trait: what a scroll bar scrolls.

use gpui::{Along as _, App, Axis, Bounds, Context, ListState, Pixels, Point, ScrollHandle, px};

use crate::{ActiveTheme, ScrollMovement};

/// How far something is scrolled, and how much of it is in view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollExtent {
    /// Which part of the way from its start, at 0, to its end, at 1, it is scrolled.
    pub position: f32,
    /// The share of it that is in view, from 0 to 1.
    pub visible_share: f32,
}

/// What a [`ListScrollBar`](crate::ListScrollBar) in a view `V` scrolls. Whatever is [`Scrolled`] is one; a text or a list that counts its own rows
/// implements it itself.
pub trait ScrollSource<V>: Clone + 'static {
    /// Returns how far it is scrolled along `axis`, or `None` when there is nothing to scroll, so that no scroll bar is drawn. This is asked while the view is
    /// being updated too, so it must not read the view.
    fn extent(&self, axis: Axis, app: &App) -> Option<ScrollExtent>;

    /// Scrolls it along `axis` as `movement` says, no further than it goes, and returns whether it moved.
    fn scroll(&self, axis: Axis, movement: ScrollMovement, view: &mut V, context: &mut Context<'_, V>) -> bool;
}

/// Something that gpui scrolls: its rows are laid out all at once or have one height, or it is a list whose parts have heights of their own.
pub trait Scrolled: Clone + 'static {
    /// Returns how far it can be scrolled.
    fn maximum_offset(&self) -> Point<Pixels>;
    /// Returns how far it is scrolled now; the numbers are negative.
    fn current_offset(&self) -> Point<Pixels>;
    /// Scrolls it to `offset`, which is negative.
    fn scroll_to_offset(&self, offset: Point<Pixels>);
    /// Returns where it was drawn last.
    fn viewport(&self) -> Bounds<Pixels>;

    /// Returns the height of its rows when they all have one, which is how far an arrow scrolls it (SCROLLBAR-010).
    fn row_height(&self) -> Option<Pixels> {
        None
    }

    /// Returns the same thing, whose rows are all `row_height` high.
    fn with_rows_of(&self, row_height: Pixels) -> RowsOfOneHeight<Self> {
        RowsOfOneHeight { scrolled: self.clone(), row_height }
    }
}

impl Scrolled for ScrollHandle {
    fn maximum_offset(&self) -> Point<Pixels> {
        self.max_offset()
    }

    fn current_offset(&self) -> Point<Pixels> {
        self.offset()
    }

    fn scroll_to_offset(&self, offset: Point<Pixels>) {
        self.set_offset(offset);
    }

    fn viewport(&self) -> Bounds<Pixels> {
        self.bounds()
    }
}

impl Scrolled for ListState {
    fn maximum_offset(&self) -> Point<Pixels> {
        self.max_offset_for_scrollbar()
    }

    fn current_offset(&self) -> Point<Pixels> {
        self.scroll_px_offset_for_scrollbar()
    }

    fn scroll_to_offset(&self, offset: Point<Pixels>) {
        self.set_offset_from_scrollbar(offset);
    }

    fn viewport(&self) -> Bounds<Pixels> {
        self.viewport_bounds()
    }
}

/// Something [`Scrolled`] whose rows all have one height.
#[derive(Debug, Clone)]
pub struct RowsOfOneHeight<S> {
    /// What is scrolled.
    scrolled: S,
    /// The height of a row.
    row_height: Pixels,
}

impl<S: Scrolled> Scrolled for RowsOfOneHeight<S> {
    fn maximum_offset(&self) -> Point<Pixels> {
        self.scrolled.maximum_offset()
    }

    fn current_offset(&self) -> Point<Pixels> {
        self.scrolled.current_offset()
    }

    fn scroll_to_offset(&self, offset: Point<Pixels>) {
        self.scrolled.scroll_to_offset(offset);
    }

    fn viewport(&self) -> Bounds<Pixels> {
        self.scrolled.viewport()
    }

    fn row_height(&self) -> Option<Pixels> {
        Some(self.row_height)
    }
}

impl<V: 'static, S: Scrolled> ScrollSource<V> for S {
    fn extent(&self, axis: Axis, _: &App) -> Option<ScrollExtent> {
        extent_of(self, axis)
    }

    fn scroll(&self, axis: Axis, movement: ScrollMovement, _: &mut V, context: &mut Context<'_, V>) -> bool {
        let metrics = ActiveTheme::of(context).metrics;
        let step = match axis {
            Axis::Vertical => self.row_height().map_or_else(|| metrics.scroll_arrow_row_step.get(), f32::from),
            Axis::Horizontal => metrics.scroll_arrow_side_step.get(),
        };
        let offset = self.current_offset();
        let (before, maximum) = (f32::from(offset.along(axis)), f32::from(self.maximum_offset().along(axis)).max(0.0));
        let wanted = match movement {
            ScrollMovement::Step(direction) => before - direction.sign() * step,
            ScrollMovement::Page(direction) => before - direction.sign() * f32::from(self.viewport().size.along(axis)),
            ScrollMovement::To(position) => -maximum * position,
        };
        let reached = px(wanted.clamp(-maximum, 0.0));
        if reached == px(before) {
            return false;
        }
        self.scroll_to_offset(offset.apply_along(axis, |_| reached));
        true
    }
}

/// Returns how far `scrolled` was scrolled along `axis` when it was laid out last, or `None` when everything fitted.
pub(crate) fn extent_of(scrolled: &impl Scrolled, axis: Axis) -> Option<ScrollExtent> {
    let maximum = f32::from(scrolled.maximum_offset().along(axis));
    let viewport = f32::from(scrolled.viewport().size.along(axis));
    let is_needed = maximum > 0.0 && viewport > 0.0;
    is_needed.then(|| ScrollExtent { position: -f32::from(scrolled.current_offset().along(axis)) / maximum, visible_share: viewport / (viewport + maximum) })
}

#[cfg(test)]
#[path = "../tests/unit/scroll_source.rs"]
mod tests;
