//! The [`ScrollBarSizes`] type.

use rustide_theme::ThemeMetrics;

use crate::{ListScrollBar, ScrollExtent, ScrollThumb, ScrollTrack};

/// The width of the thumb in the scroll bar of a list.
const LIST_THUMB_WIDTH: f32 = 9.0;

/// The shortest the thumb gets in the scroll bar of a list.
const LIST_MINIMUM_THUMB: f32 = 20.0;

/// The shortest the thumb gets beside a text, so that it can still be grabbed in a long one.
const TEXT_MINIMUM_THUMB: f32 = 16.0;

/// How large the parts of a scroll bar are. A horizontal bar has the same sizes, lying on its side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollBarSizes {
    /// The width of the bar.
    pub width: f32,
    /// The width of the thumb, which is in the middle of the bar.
    pub thumb_width: f32,
    /// The shortest the thumb gets.
    pub minimum_thumb: f32,
    /// How long the triangle of an arrow is, from its base to where it points.
    pub arrow_length: f32,
    /// How broad its base is.
    pub arrow_breadth: f32,
    /// The distance of the triangle from the end of the bar, and from the track on its other side.
    pub arrow_inset: f32,
}

impl ScrollBarSizes {
    /// Returns the sizes of the scroll bars of lists, trees and pages (SETREE-014).
    pub const fn of_lists(metrics: &ThemeMetrics) -> Self {
        Self {
            width: ListScrollBar::WIDTH,
            thumb_width: LIST_THUMB_WIDTH,
            minimum_thumb: LIST_MINIMUM_THUMB,
            arrow_length: metrics.scroll_arrow_length.get(),
            arrow_breadth: metrics.scroll_arrow_breadth.get(),
            arrow_inset: metrics.scroll_arrow_inset.get(),
        }
    }

    /// Returns the sizes of the scroll bars beside a text, which are those of the editor (OUTPUT-004).
    pub const fn of_texts(metrics: &ThemeMetrics) -> Self {
        Self {
            width: metrics.editor_scroll_bar_width.get(),
            thumb_width: metrics.editor_scroll_thumb_width.get(),
            minimum_thumb: TEXT_MINIMUM_THUMB,
            ..Self::of_lists(metrics)
        }
    }

    /// Returns how much of the length of the bar an arrow takes at its end: the triangle with the same distance on both sides of it.
    pub const fn arrow_room(&self) -> f32 {
        self.arrow_length + 2.0 * self.arrow_inset
    }

    /// Returns the track of a bar `length` long.
    pub fn track(&self, length: f32) -> ScrollTrack {
        ScrollTrack::between(self.arrow_room(), self.arrow_room(), length)
    }

    /// Returns the thumb in `track` for `extent`, counted from the start of the track.
    pub fn thumb(&self, extent: ScrollExtent, track: ScrollTrack) -> ScrollThumb {
        ScrollThumb::new(extent.position, extent.visible_share, track.length, self.minimum_thumb)
    }
}

#[cfg(test)]
#[path = "../tests/unit/scroll_bar_sizes.rs"]
mod tests;
