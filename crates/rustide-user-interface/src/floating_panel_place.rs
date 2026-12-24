//! The [`FloatingPanelPlace`] type: where floating panels can be in the main window, and how large (DOCK-070).

use gpui::{Pixels, Point, ResizeEdge, Size};
use rustide_theme::ThemeMetrics;

use crate::FloatingBounds;

/// The room that the main window has for floating panels. Every place counts from its upper left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FloatingPanelPlace {
    /// The width of the main window.
    width: f32,
    /// Its height.
    height: f32,
    /// How much of the height of a panel is always inside: its title bar with the border line above.
    bar: f32,
    /// The least width of a panel.
    least_width: f32,
    /// The least height.
    least_height: f32,
}

impl FloatingPanelPlace {
    /// Creates the room of a main window whose contents take `room`.
    pub(crate) fn new(room: Size<Pixels>, metrics: &ThemeMetrics) -> Self {
        Self {
            width: f32::from(room.width),
            height: f32::from(room.height),
            bar: metrics.tool_window_title_height.get() + metrics.pane_border_width.get(),
            least_width: metrics.floating_panel_smallest_width.get(),
            least_height: metrics.slid_out_smallest_size.get(),
        }
    }

    /// Returns where a panel is shown whose own place is `own`: there, or moved inward until its title bar is inside, and no larger than the main window.
    pub(crate) fn shown(&self, own: FloatingBounds) -> FloatingBounds {
        let width = own.width.max(self.least_width).min(self.width);
        let height = own.height.max(self.least_height).min(self.height);
        FloatingBounds { x: own.x.min(self.width - width).max(0.0), y: own.y.min(self.height - self.bar).max(0.0), width, height }
    }

    /// Returns where a panel that was shown at `from` is once the pointer has moved it by `way`.
    pub(crate) fn moved(&self, from: FloatingBounds, way: Point<Pixels>) -> FloatingBounds {
        self.shown(FloatingBounds { x: (from.x + f32::from(way.x)).round(), y: (from.y + f32::from(way.y)).round(), ..from })
    }

    /// Returns where a panel that was shown at `from` is once the pointer has moved its `edge` by `way`. The opposite edges stay where they are.
    pub(crate) fn resized(&self, from: FloatingBounds, edge: ResizeEdge, way: Point<Pixels>) -> FloatingBounds {
        let (across, down) = (f32::from(way.x).round(), f32::from(way.y).round());
        let (right, bottom) = (from.x + from.width, from.y + from.height);
        let mut place = from;
        match edge {
            ResizeEdge::Left | ResizeEdge::TopLeft | ResizeEdge::BottomLeft => {
                place.x = (from.x + across).min(right - self.least_width).max(0.0);
                place.width = right - place.x;
            }
            ResizeEdge::Right | ResizeEdge::TopRight | ResizeEdge::BottomRight => {
                place.width = (from.width + across).min(self.width - from.x).max(self.least_width);
            }
            ResizeEdge::Top | ResizeEdge::Bottom => {}
        }
        match edge {
            ResizeEdge::Top | ResizeEdge::TopLeft | ResizeEdge::TopRight => {
                let lowest = (bottom - self.least_height).min(self.height - self.bar);
                place.y = (from.y + down).min(lowest).max(bottom - self.height).max(0.0);
                place.height = bottom - place.y;
            }
            ResizeEdge::Bottom | ResizeEdge::BottomLeft | ResizeEdge::BottomRight => {
                place.height = (from.height + down).min(self.height).max(self.least_height);
            }
            ResizeEdge::Left | ResizeEdge::Right => {}
        }
        self.shown(place)
    }
}

#[cfg(test)]
#[path = "../tests/unit/floating_panel_place.rs"]
mod tests;
