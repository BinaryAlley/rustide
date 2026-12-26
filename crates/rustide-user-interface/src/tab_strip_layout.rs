//! The [`TabStripLayout`] type: which document tabs go in which row of the tab strip, and which are hidden
//! (DOCWELL-017, DOCWELL-026, DOCWELL-027, DOCWELL-035).

use std::{ops::Range, slice};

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
    /// Lays out `tabs`, given in tab order, in `room`, as `layout` says. The unpinned tabs follow right after the pinned ones, in the same row.
    ///
    /// In one row, the tabs that fit before the buttons at the right end are shown, in order, and the rest are
    /// hidden; the first tab is always shown. In several rows, the tabs fill the rows left to right; a tab that does not
    /// fit in the rest of a row starts the next one, and the last row keeps room for the buttons.
    pub(crate) fn new(tabs: &[TabSlot], room: StripRoom, layout: TabLayout) -> Self {
        if tabs.is_empty() {
            return Self::default();
        }
        match layout {
            TabLayout::SingleRow => Self::single_rows(tabs, slice::from_ref(&(0..tabs.len())), room),
            TabLayout::MultipleRows => Self::multiple_rows(tabs, slice::from_ref(&(0..tabs.len())), room),
        }
    }

    /// Lays out `tabs` as [`Self::new`] does, but with the pinned ones in a row of their own above the others, which they take also when the others have only
    /// one row (DOCWELL-027). In one row each, the last pinned tabs that do not fit are hidden like the last unpinned ones. There is no row without tabs.
    pub(crate) fn with_pinned_row(tabs: &[TabSlot], room: StripRoom, layout: TabLayout) -> Self {
        let pinned_count = tabs.iter().take_while(|tab| tab.is_pinned).count();
        if pinned_count == 0 || pinned_count == tabs.len() {
            return Self::new(tabs, room, layout);
        }
        let groups = [0..pinned_count, pinned_count..tabs.len()];
        match layout {
            TabLayout::SingleRow => Self::single_rows(tabs, &groups, room),
            TabLayout::MultipleRows => Self::multiple_rows(tabs, &groups, room),
        }
    }

    /// Returns the layout with the tab at `index`, the preview, at the end of the last row, which was given less room for it (DOCWELL-023).
    pub(crate) fn with_last_tab(mut self, index: usize) -> Self {
        match self.rows.last_mut() {
            Some(row) => row.push(index),
            None => self.rows.push(vec![index]),
        }
        self
    }

    /// Lays out each of the `groups` of `tabs` in one row. Only the last row has the buttons at its end.
    fn single_rows(tabs: &[TabSlot], groups: &[Range<usize>], room: StripRoom) -> Self {
        let mut layout = Self::default();
        for (index, group) in groups.iter().enumerate() {
            let buttons = if index + 1 == groups.len() { room.end_buttons } else { 0.0 };
            let shown_end = Self::end_of_row(tabs, group.clone(), room.row_width - buttons, room.gap);
            layout.rows.push((group.start..shown_end).collect());
            layout.hidden.extend(shown_end..group.end);
        }
        layout
    }

    /// Returns the index after the last of the tabs at `indexes` that fit in one row with `available` room; the first one always does.
    fn end_of_row(tabs: &[TabSlot], indexes: Range<usize>, available: f32, gap: f32) -> usize {
        let mut used = 0.0;
        for index in indexes.clone() {
            let width = tabs.get(index).map_or(0.0, |tab| tab.width);
            used += if index == indexes.start { width } else { gap + width };
            if index > indexes.start && used > available {
                return index;
            }
        }
        indexes.end
    }

    /// Lays out the `groups` of `tabs` in as many rows as they need, each group starting a new row.
    fn multiple_rows(tabs: &[TabSlot], groups: &[Range<usize>], room: StripRoom) -> Self {
        let mut rows: Vec<Vec<usize>> = groups.iter().flat_map(|group| Self::fill_rows(tabs, group.clone(), room)).collect();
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
