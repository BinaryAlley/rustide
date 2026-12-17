//! The [`TabStripLayout`] type: which document tabs go in which row of the tab strip, and which are hidden
//! (DOCWELL-017, DOCWELL-026, DOCWELL-027, DOCWELL-035).

use std::ops::Range;

use crate::TabLayout;

/// One tab, as far as laying out the strip goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TabSlot {
    /// The tab's width, in logical pixels.
    pub width: f32,
    /// Whether the tab is pinned.
    pub is_pinned: bool,
}

/// The room the tabs have, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StripRoom {
    /// The width of a row, from its first tab's left edge to the strip's right end.
    pub row_width: f32,
    /// The room the buttons at the right end of the last row take, the gap before them included.
    pub end_buttons: f32,
    /// The gap between neighboring tabs.
    pub gap: f32,
}

/// The rows of the tab strip, each a list of tab indexes in tab order, and the tabs that are hidden.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct TabStripLayout {
    /// The rows, top to bottom; each holds the indexes of its tabs, left to right.
    pub rows: Vec<Vec<usize>>,
    /// The indexes of the tabs that do not fit, in tab order.
    pub hidden: Vec<usize>,
}

impl TabStripLayout {
    /// Lays out `tabs`, given in tab order, in `room`, as `layout` says.
    ///
    /// In one row, the tabs that fit before the buttons at the right end are shown, in order, and the rest are
    /// hidden; the first tab is always shown. In several rows, the pinned tabs take rows of their own, then the
    /// unpinned ones fill the rows left to right; a tab that does not fit in the rest of a row starts the next one,
    /// and the last row keeps room for the buttons.
    pub(crate) fn new(tabs: &[TabSlot], room: StripRoom, layout: TabLayout) -> Self {
        if tabs.is_empty() {
            return Self::default();
        }
        match layout {
            TabLayout::SingleRow => Self::single_row(tabs, room),
            TabLayout::MultipleRows => Self::multiple_rows(tabs, room),
        }
    }

    /// Lays out `tabs` in one row.
    fn single_row(tabs: &[TabSlot], room: StripRoom) -> Self {
        let available = room.row_width - room.end_buttons;
        let mut used = 0.0;
        let mut shown = 0;
        for tab in tabs {
            let needed = if shown == 0 { tab.width } else { used + room.gap + tab.width };
            if shown > 0 && needed > available {
                break;
            }
            used = needed;
            shown += 1;
        }
        Self { rows: vec![(0..shown).collect()], hidden: (shown..tabs.len()).collect() }
    }

    /// Lays out `tabs` in as many rows as they need.
    fn multiple_rows(tabs: &[TabSlot], room: StripRoom) -> Self {
        let pinned_count = tabs.iter().take_while(|tab| tab.is_pinned).count();
        let mut rows = Self::fill_rows(tabs, 0..pinned_count, room);
        rows.extend(Self::fill_rows(tabs, pinned_count..tabs.len(), room));
        let last_row_overflows = rows.last().is_some_and(|row| row.len() > 1 && Self::row_width(tabs, row, room) + room.end_buttons > room.row_width);
        if last_row_overflows && let Some(moved) = rows.last_mut().and_then(Vec::pop) {
            rows.push(vec![moved]);
        }
        Self { rows, hidden: Vec::new() }
    }

    /// Returns the rows the tabs at `indexes` fill, each row as full as it can be.
    fn fill_rows(tabs: &[TabSlot], indexes: Range<usize>, room: StripRoom) -> Vec<Vec<usize>> {
        let mut rows: Vec<Vec<usize>> = Vec::new();
        let mut used = 0.0;
        for index in indexes {
            let width = tabs.get(index).map_or(0.0, |tab| tab.width);
            match rows.last_mut() {
                Some(row) if used + room.gap + width <= room.row_width => {
                    row.push(index);
                    used += room.gap + width;
                }
                Some(_) | None => {
                    rows.push(vec![index]);
                    used = width;
                }
            }
        }
        rows
    }

    /// Returns how wide the tabs at `row` are together, the gaps between them included.
    fn row_width(tabs: &[TabSlot], row: &[usize], room: StripRoom) -> f32 {
        let widths: f32 = row.iter().filter_map(|index| tabs.get(*index)).map(|tab| tab.width).sum();
        let gap_count = u16::try_from(row.len().saturating_sub(1)).unwrap_or(u16::MAX);
        widths + room.gap * f32::from(gap_count)
    }
}

#[cfg(test)]
#[path = "../tests/unit/tab_strip_layout.rs"]
mod tests;
