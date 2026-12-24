//! The [`SlidOutPlace`] type: where a tool window that is slid into view stands, and how large it can be (DOCK-060).

use gpui::{Pixels, Size, Styled, px};
use rustide_theme::ThemeMetrics;

use crate::{DockSide, SplitAxis, splitter_drag::SizeLimits};

/// Where a tool window that is slid into view stands in the dock area, and between which sizes. A size is the way from border line to border line, across the
/// edge of the main window that the window is at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SlidOutPlace {
    /// The edge of the main window that the window is at.
    side: DockSide,
    /// How far the outer border line of the window is from that edge.
    outer: f32,
    /// How far the window is from the top edge, or from the left one when it is at the top or bottom.
    start: f32,
    /// How far the window is from the bottom edge, or from the right one when it is at the top or bottom.
    end: f32,
    /// How wide the splitter outside the inner border line is.
    splitter: f32,
    /// The size of a window that nobody has resized.
    usual: f32,
    /// The least and the greatest size. The greatest leaves some of what lies behind visible, and is the least one where there is no room for more.
    limits: SizeLimits,
}

impl SlidOutPlace {
    /// Creates the place at `side` in a dock area whose panes take `area` and that has a strip of names at the edges that `has_strip` says.
    pub(crate) fn new(side: DockSide, area: Size<Pixels>, has_strip: impl Fn(DockSide) -> bool, metrics: &ThemeMetrics) -> Self {
        let (strip, margin) = (metrics.auto_hide_strip.get(), metrics.frame_margin.get());
        let offset = |edge: DockSide| if has_strip(edge) { strip } else { margin };
        let (room, start, end) = match side.axis() {
            // Nothing is above the panes but a strip.
            SplitAxis::Row => (f32::from(area.width), if has_strip(DockSide::Top) { strip } else { 0.0 }, offset(DockSide::Bottom)),
            SplitAxis::Column => (f32::from(area.height), offset(DockSide::Left), offset(DockSide::Right)),
        };
        let splitter = if side == DockSide::Left { metrics.slid_out_left_splitter_width } else { metrics.slid_out_splitter_width }.get();
        let least = metrics.slid_out_smallest_size.get();
        Self {
            side,
            outer: strip - margin,
            start,
            end,
            splitter,
            usual: (room * metrics.side_pane_width_fraction).round(),
            limits: SizeLimits { least, greatest: (room + margin - splitter - metrics.slid_out_visible_behind.get()).max(least) },
        }
    }

    /// Returns how wide the splitter is.
    pub(crate) const fn splitter(&self) -> f32 {
        self.splitter
    }

    /// Returns the size that a window is shown with to which the user has given the size `own`, if any: as much of it as there is room for.
    pub(crate) fn shown_size(&self, own: Option<f32>) -> f32 {
        own.unwrap_or(self.usual).clamp(self.limits.least, self.limits.greatest)
    }

    /// Returns between which sizes the window can be.
    pub(crate) const fn limits(&self) -> SizeLimits {
        self.limits
    }

    /// Returns `element` along the whole edge, `length` pixels wide or high, beginning `from` pixels inside the outer border line of the window.
    pub(crate) fn put<E: Styled>(&self, element: E, from: f32, length: f32) -> E {
        let (from, length, start, end) = (px(self.outer + from), px(length), px(self.start), px(self.end));
        let element = element.absolute();
        match self.side {
            DockSide::Left => element.left(from).w(length).top(start).bottom(end),
            DockSide::Right => element.right(from).w(length).top(start).bottom(end),
            DockSide::Top => element.top(from).h(length).left(start).right(end),
            DockSide::Bottom => element.bottom(from).h(length).left(start).right(end),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/slid_out_place.rs"]
mod tests;
