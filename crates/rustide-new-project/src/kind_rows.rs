//! The [`KindRows`] type.

use std::{collections::BTreeSet, sync::Arc};

use rustide_host_protocol::OfferedProjectKind;
use rustide_user_interface::ListRows;

use crate::{
    kind_filters::{KindFilter, KindFilters},
    kind_listings::is_called,
    kind_name::KindName,
    kind_row::KindRow,
    kind_search::KindSearch,
};

/// The rows of the list of the kinds: those that the search and the filters leave, in the order of the .NET SDK (NEWPROJ-014, NEWPROJ-015). The key of a row
/// is its place among all kinds. A clone shares everything.
#[derive(Debug, Clone, Default)]
pub(crate) struct KindRows {
    /// All kinds.
    all: Arc<[KindRow]>,
    /// The keys of the rows that are shown.
    shown: Arc<[usize]>,
    /// What was searched for, whose words are marked in the rows.
    search: Arc<KindSearch>,
}

impl KindRows {
    /// Creates the rows of `kinds`, which are all shown.
    pub(crate) fn new(kinds: &[OfferedProjectKind]) -> Self {
        let all: Arc<[KindRow]> = kinds.iter().map(KindRow::new).collect();
        Self { shown: (0..all.len()).collect(), all, search: Arc::default() }
    }

    /// Shows those that `search` finds and `filters` let through.
    pub(crate) fn show(&mut self, search: &Arc<KindSearch>, filters: &KindFilters) {
        let is_shown = |row: &KindRow| filters.lets_through(row) && search.is_found_in(&row.texts());
        self.shown = self.all.iter().enumerate().filter(|(_, row)| is_shown(row)).map(|(key, _)| key).collect();
        self.search = Arc::clone(search);
    }

    /// Returns the rows of the kinds called `names`, in that order, without those that are not among these kinds. The keys are the same.
    pub(crate) fn only(&self, names: &[KindName]) -> Self {
        Self { all: Arc::clone(&self.all), shown: names.iter().filter_map(|name| self.find(name)).collect(), search: Arc::default() }
    }

    /// Returns the row `key`, also when it is not shown.
    pub(crate) fn row(&self, key: usize) -> Option<&KindRow> {
        self.all.get(key)
    }

    /// Returns the row at `position` of those that are shown.
    pub(crate) fn row_at(&self, position: usize) -> Option<&KindRow> {
        self.row(self.key_at(position)?)
    }

    /// Returns the rows that are shown.
    pub(crate) fn shown_rows(&self) -> impl Iterator<Item = &KindRow> {
        self.shown.iter().filter_map(|key| self.row(*key))
    }

    /// Returns the key of the kind called `name`, also when it is not shown. Any of its short names counts, in any letter case.
    pub(crate) fn find(&self, name: &KindName) -> Option<usize> {
        let is_same_language = |language: Option<&String>| language.map(|own| own.to_lowercase()) == name.language.as_ref().map(|own| own.to_lowercase());
        self.all.iter().position(|row| is_called(&row.kind, &name.kind) && is_same_language(row.kind.language.as_ref()))
    }

    /// Returns the values that occur for `filter` in all kinds, by name.
    pub(crate) fn values(&self, filter: KindFilter) -> Vec<String> {
        let known: BTreeSet<(String, &str)> = self.all.iter().flat_map(|row| filter.values_of(row)).map(|value| (value.to_lowercase(), value)).collect();
        known.into_iter().map(|(_, value)| value.to_owned()).collect()
    }

    /// Returns whether there are no kinds at all.
    pub(crate) fn has_none(&self) -> bool {
        self.all.is_empty()
    }

    /// Returns what was searched for.
    pub(crate) fn search(&self) -> &KindSearch {
        &self.search
    }
}

impl ListRows for KindRows {
    type Key = usize;

    fn row_count(&self) -> usize {
        self.shown.len()
    }

    fn key_at(&self, position: usize) -> Option<usize> {
        self.shown.get(position).copied()
    }

    fn position(&self, key: usize) -> Option<usize> {
        self.shown.iter().position(|shown| *shown == key)
    }
}

#[cfg(test)]
#[path = "../tests/unit/kind_rows.rs"]
mod tests;
