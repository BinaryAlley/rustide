//! The [`ErrorFilters`] type: which values of the columns the Error List does not show (ERRORLIST-020).

use std::{borrow::Cow, collections::HashMap};

use rustide_workspace::{ErrorListSnapshot, ListedEntry};

use crate::{ErrorColumn, FilterValue, HiddenValues};

/// What the user did in the list of the values of a column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FilterChange {
    /// The column.
    pub(crate) column: ErrorColumn,
    /// The value, or `None` for all that there are.
    pub(crate) value: Option<String>,
    /// Whether its entries are to be shown.
    pub(crate) is_shown: bool,
}

/// The values that the user unchecked, by their columns. A clone shares them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ErrorFilters(HashMap<ErrorColumn, HiddenValues<String>>);

impl ErrorFilters {
    /// Returns the columns of which something is hidden, from left to right.
    pub(crate) fn columns(&self) -> impl Iterator<Item = ErrorColumn> {
        ErrorColumn::FILTERED.into_iter().filter(|column| self.0.get(column).is_some_and(|hidden| !hidden.is_empty()))
    }

    /// Returns whether nothing is hidden.
    pub(crate) fn is_empty(&self) -> bool {
        self.columns().next().is_none()
    }

    /// Returns whether the entries with `value` in `column` are hidden.
    pub(crate) fn hides_value(&self, column: ErrorColumn, value: &str) -> bool {
        self.0.get(&column).is_some_and(|hidden| hidden.contains(value))
    }

    /// Returns whether `listed` is hidden.
    pub(crate) fn hides(&self, listed: &ListedEntry) -> bool {
        self.0.iter().any(|(column, hidden)| hidden.contains(column.text(listed).as_ref()))
    }

    /// Does `change`. All values are those of the entries of `snapshot`, at every one of which this looks then, so it is work for the background.
    pub(crate) fn apply(&mut self, change: FilterChange, snapshot: &ErrorListSnapshot) {
        let FilterChange { column, value, is_shown } = change;
        let hidden = self.0.entry(column).or_default();
        match (value, is_shown) {
            (Some(one), true) => hidden.show(one),
            (Some(one), false) => hidden.hide(one),
            (None, true) => *hidden = HiddenValues::default(),
            (None, false) => hidden.hide_all(snapshot.entries().iter().map(|listed| column.text(listed).into_owned())),
        }
    }

    /// Returns the values that the entries of `snapshot` have in `column`, shown or not, in the order of the alphabet without regard to capitals, with an empty
    /// one first, each with the number of its entries. This looks at every entry, so it is work for the background.
    pub(crate) fn values(&self, column: ErrorColumn, snapshot: &ErrorListSnapshot) -> Vec<FilterValue> {
        let mut counts: HashMap<Cow<'_, str>, usize> = HashMap::new();
        for listed in snapshot.entries() {
            let count = counts.entry(column.text(listed)).or_default();
            *count = count.saturating_add(1);
        }
        let value = |(text, count): (Cow<'_, str>, usize)| {
            let is_shown = !self.hides_value(column, &text);
            FilterValue { text: text.into_owned().into(), count, is_shown }
        };
        let mut values: Vec<FilterValue> = counts.into_iter().map(value).collect();
        values.sort_by_cached_key(|listed| (listed.text.to_lowercase(), listed.text.clone()));
        values
    }
}
