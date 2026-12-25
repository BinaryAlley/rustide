//! The [`ColumnArrangement`] type.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The widest that a column can be kept, which no screen reaches. It keeps nonsense in a settings file away.
pub(crate) const WIDEST: f32 = 10_000.0;

/// How the user arranged the columns of a [`crate::ColumnList`]: which are hidden, how wide those are that were dragged, in which order they stand, and
/// whether the widths are locked (FINDFILES-074, LISTCOL-010). A feature keeps it in a setting. Columns are named by their ids; one that the list does not
/// have counts for nothing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ColumnArrangement {
    /// The ids of the columns that are not shown.
    hidden: BTreeSet<String>,
    /// The ids of the columns that are shown although the list hides them at first.
    shown: BTreeSet<String>,
    /// The widths of the columns that the user dragged, in pixels, by their ids.
    widths: BTreeMap<String, f32>,
    /// The ids of the columns from left to right, once the user moved one, and before that none.
    order: Vec<String>,
    /// Whether the widths cannot be dragged.
    are_widths_locked: bool,
}

impl ColumnArrangement {
    /// The arrangement until the user changes it: every column is there in the place and with the width that the list gives it, and all can be dragged.
    pub const DEFAULT: Self = Self { hidden: BTreeSet::new(), shown: BTreeSet::new(), widths: BTreeMap::new(), order: Vec::new(), are_widths_locked: false };

    /// Returns whether the column `id` is hidden.
    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.contains(id)
    }

    /// Returns whether the column `id`, which the list hides at first, is hidden.
    pub fn is_still_hidden(&self, id: &str) -> bool {
        !self.shown.contains(id)
    }

    /// Returns whether the widths of the columns cannot be dragged.
    pub const fn are_widths_locked(&self) -> bool {
        self.are_widths_locked
    }

    /// Returns the arrangement with the column `id` hidden if it is shown, and shown if it is hidden.
    #[must_use]
    pub fn with_toggled(mut self, id: &str) -> Self {
        if !self.hidden.remove(id) {
            self.hidden.insert(id.to_owned());
        }
        self
    }

    /// Returns the same for the column `id` that the list hides at first.
    #[must_use]
    pub fn with_toggled_of_hidden(mut self, id: &str) -> Self {
        if !self.shown.remove(id) {
            self.shown.insert(id.to_owned());
        }
        self
    }

    /// Returns the arrangement with the widths locked if they are free, and free if they are locked.
    #[must_use]
    pub const fn with_toggled_lock(mut self) -> Self {
        self.are_widths_locked = !self.are_widths_locked;
        self
    }

    /// Returns the positions in `ids` from left to right as the user ordered the columns, where `ids` are those of a list in its own order. Each is there once:
    /// a column that the user's order does not name stands behind the one before it in `ids`, or first when there is none (LISTCOL-010).
    pub fn order_of(&self, ids: &[&str]) -> Vec<usize> {
        if self.order.is_empty() {
            return (0..ids.len()).collect();
        }
        let mut order: Vec<usize> = Vec::with_capacity(ids.len());
        for index in self.order.iter().filter_map(|named| ids.iter().position(|id| id == named)) {
            if !order.contains(&index) {
                order.push(index);
            }
        }
        for index in 0..ids.len() {
            if !order.contains(&index) {
                let before = index.checked_sub(1).and_then(|left| order.iter().position(|placed| *placed == left));
                order.insert(before.map_or(0, |place| place.saturating_add(1)), index);
            }
        }
        order
    }

    /// Returns the arrangement with the column `id` directly before the column `before`, or behind all others without one. `ids` are the columns of the list in
    /// its own order. Nothing changes when one of the two is not among them, or when they are the same.
    #[must_use]
    pub(crate) fn with_moved(mut self, id: &str, before: Option<&str>, ids: &[&str]) -> Self {
        if !ids.contains(&id) || before.is_some_and(|other| other == id || !ids.contains(&other)) {
            return self;
        }
        let mut order: Vec<&str> = self.order_of(ids).into_iter().filter_map(|index| ids.get(index).copied()).filter(|other| *other != id).collect();
        let place = before.and_then(|other| order.iter().position(|placed| *placed == other)).unwrap_or(order.len());
        order.insert(place, id);
        // What another table of the same list has stays as it is.
        let others = self.order.iter().filter(|named| !ids.contains(&named.as_str())).cloned();
        self.order = order.iter().map(|named| (*named).to_owned()).chain(others).collect();
        self
    }

    /// Returns the width that the user gave the column `id`, if that makes sense.
    pub(crate) fn width_of(&self, id: &str) -> Option<f32> {
        self.widths.get(id).copied().filter(|width| (0.0..=WIDEST).contains(width))
    }

    /// Makes the column `id` `width` wide.
    pub(crate) fn set_width(&mut self, id: &str, width: f32) {
        self.widths.insert(id.to_owned(), width);
    }
}

#[cfg(test)]
#[path = "../tests/unit/column_arrangement.rs"]
mod tests;
