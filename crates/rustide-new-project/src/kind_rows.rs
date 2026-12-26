//! The [`KindRows`] type.

use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

use rustide_host_protocol::OfferedProjectKind;
use rustide_user_interface::ListRows;

use crate::{
    kind_filters::{KindFilter, KindFilters},
    kind_listings::{is_called, is_of_group},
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
    /// Whether those are in the order of all kinds, so that one is found among many at once.
    is_in_order: bool,
    /// What was searched for, whose words are marked in the rows.
    search: Arc<KindSearch>,
}

impl KindRows {
    /// Creates the rows of `kinds`, which are all shown.
    pub(crate) fn new(kinds: &[OfferedProjectKind]) -> Self {
        let names_of = |kind: &OfferedProjectKind| {
            let language = kind.language.as_ref().map(|own| own.to_lowercase());
            let names: BTreeSet<String> = kind.short_names.iter().map(|name| name.to_lowercase()).collect();
            names.into_iter().map(move |name| (name, language.clone()))
        };
        let mut counts: HashMap<(String, Option<String>), usize> = HashMap::new();
        for name in kinds.iter().flat_map(names_of) {
            *counts.entry(name).or_default() += 1;
        }
        let has_double = |kind: &OfferedProjectKind| names_of(kind).any(|name| counts.get(&name).is_some_and(|count| *count > 1));
        let all: Arc<[KindRow]> = kinds.iter().map(|kind| KindRow { has_double: has_double(kind), ..KindRow::new(kind) }).collect();
        Self { shown: (0..all.len()).collect(), is_in_order: true, all, search: Arc::default() }
    }

    /// Shows those that `search` finds and `filters` let through.
    pub(crate) fn show(&mut self, search: &Arc<KindSearch>, filters: &KindFilters) {
        let is_shown = |row: &KindRow| filters.lets_through(row) && search.is_found_in(&row.texts());
        self.shown = self.all.iter().enumerate().filter(|(_, row)| is_shown(row)).map(|(key, _)| key).collect();
        self.is_in_order = true;
        self.search = Arc::clone(search);
    }

    /// Returns the rows of the kinds called `names`, in that order and each once, without those that are not among these kinds. The keys are the same.
    pub(crate) fn only(&self, names: &[KindName]) -> Self {
        let mut shown = Vec::with_capacity(names.len());
        for key in names.iter().filter_map(|name| self.find(name)) {
            if !shown.contains(&key) {
                shown.push(key);
            }
        }
        Self { all: Arc::clone(&self.all), shown: shown.into(), is_in_order: false, search: Arc::default() }
    }

    /// Returns the row `key`, also when it is not shown.
    pub(crate) fn row(&self, key: usize) -> Option<&KindRow> {
        self.all.get(key)
    }

    /// Returns the row at `position` of those that are shown.
    pub(crate) fn row_at(&self, position: usize) -> Option<&KindRow> {
        self.row(self.key_at(position)?)
    }

    /// Returns whether `other` shows the same rows of the same kinds because it is a clone of this, which costs nothing to tell.
    pub(crate) fn is_clone_of(&self, other: &Self) -> bool {
        self.has_kinds_of(other) && Arc::ptr_eq(&self.shown, &other.shown)
    }

    /// Returns whether `other` was made of the same kinds, so that their keys mean the same.
    pub(crate) fn has_kinds_of(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.all, &other.all)
    }

    /// Returns the keys of the rows that are shown.
    pub(crate) fn shown_keys(&self) -> &[usize] {
        &self.shown
    }

    /// Returns the rows that are shown.
    pub(crate) fn shown_rows(&self) -> impl Iterator<Item = &KindRow> {
        self.shown.iter().filter_map(|key| self.row(*key))
    }

    /// Returns the key of the kind called `name`, also when it is not shown. Without a group any of its short names counts, in any letter
    /// case, and the first kind that has it (NEWPROJ-117).
    pub(crate) fn find(&self, name: &KindName) -> Option<usize> {
        let is_same_language = |language: Option<&String>| language.map(|own| own.to_lowercase()) == name.language.as_ref().map(|own| own.to_lowercase());
        let is_named = |kind: &OfferedProjectKind| name.group.as_ref().map_or_else(|| is_called(kind, &name.kind), |group| is_of_group(kind, group));
        self.all.iter().position(|row| is_named(&row.kind) && is_same_language(row.kind.language.as_ref()))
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
        if self.is_in_order { self.shown.binary_search(&key).ok() } else { self.shown.iter().position(|shown| *shown == key) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/kind_rows.rs"]
mod tests;
