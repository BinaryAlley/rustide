//! The [`ToolbarFit`] type.

use gpui::{Pixels, px};

/// How wide an entry of a toolbar is, before it is known whether it has a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EntryWidth {
    /// The width, with the space around the entry.
    pub(crate) width: Pixels,
    /// Whether the entry is a separator.
    pub(crate) is_separator: bool,
}

/// How narrow and how wide the search box at the end of a toolbar can be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxWidth {
    /// The least width.
    pub(crate) least: Pixels,
    /// The width where there is room.
    pub(crate) wanted: Pixels,
}

/// What of a toolbar has a place in the room there is (SETOOL-022).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ToolbarFit {
    /// How many entries are shown, counted from the left.
    pub(crate) shown_count: usize,
    /// How wide the search box at the end is, or `None` when there is none or it is left out too.
    pub(crate) box_width: Option<Pixels>,
    /// Whether something else than separators is left out, so that the mark is there.
    pub(crate) has_mark: bool,
}

impl ToolbarFit {
    /// Works out what fits into `room`: the `entries` from the left, and at the end `search_box`, if there is one. Where not everything fits, a mark `mark`
    /// wide takes its part of the room, no separator ends what is left, and the search box gives way last.
    pub(crate) fn new(entries: &[EntryWidth], search_box: Option<BoxWidth>, mark: Pixels, room: Pixels) -> Self {
        let least = search_box.map_or(px(0.0), |shown| shown.least);
        let entries_width = entries.iter().fold(px(0.0), |sum, entry| sum + entry.width);
        let width_in = |left: Pixels| search_box.map(|shown| shown.wanted.min(left).max(shown.least));
        if entries_width + least <= room {
            return Self { shown_count: entries.len(), box_width: width_in(room - entries_width), has_mark: false };
        }
        let beside_mark = room - mark;
        if search_box.is_some() && least > beside_mark {
            return Self { shown_count: 0, box_width: None, has_mark: true };
        }
        let (mut shown_count, mut shown_width, mut reached) = (0, px(0.0), px(0.0));
        for (count, entry) in (1..).zip(entries) {
            reached += entry.width;
            if reached + least > beside_mark {
                break;
            }
            if !entry.is_separator {
                (shown_count, shown_width) = (count, reached);
            }
        }
        let has_mark = entries.iter().skip(shown_count).any(|entry| !entry.is_separator);
        let left = if has_mark { beside_mark } else { room };
        Self { shown_count, box_width: width_in(left - shown_width), has_mark }
    }
}

#[cfg(test)]
#[path = "../tests/unit/toolbar_fit.rs"]
mod tests;
