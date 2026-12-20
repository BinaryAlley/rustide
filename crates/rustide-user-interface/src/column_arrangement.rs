//! The [`ColumnArrangement`] type.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The widest that a column can be kept, which no screen reaches. It keeps nonsense in a settings file away.
const WIDEST: f32 = 10_000.0;

/// How the user arranged the columns of a [`crate::ColumnList`]: which are hidden, how wide those are that were dragged, and whether the widths are locked
/// (FINDFILES-074). A feature keeps it in a setting. Columns are named by their ids; one that the list does not have counts for nothing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ColumnArrangement {
    /// The ids of the columns that are not shown.
    hidden: BTreeSet<String>,
    /// The ids of the columns that are shown although the list hides them at first.
    shown: BTreeSet<String>,
    /// The widths of the columns that the user dragged, in pixels, by their ids.
    widths: BTreeMap<String, f32>,
    /// Whether the columns cannot be dragged.
    are_widths_locked: bool,
}

impl ColumnArrangement {
    /// The arrangement until the user changes it: every column is there with the width that the list gives it, and all can be dragged.
    pub const DEFAULT: Self = Self { hidden: BTreeSet::new(), shown: BTreeSet::new(), widths: BTreeMap::new(), are_widths_locked: false };

    /// Returns whether the column `id` is hidden.
    pub fn is_hidden(&self, id: &str) -> bool {
        self.hidden.contains(id)
    }

    /// Returns whether the column `id`, which the list hides at first, is hidden.
    pub fn is_still_hidden(&self, id: &str) -> bool {
        !self.shown.contains(id)
    }

    /// Returns whether the columns cannot be dragged.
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
