//! The [`ErrorListArrangement`] type.

use std::{collections::HashMap, path::Path};

use rustide_workspace::{ErrorListEntryId, ErrorListSnapshot, ListedEntry, Severity};

use crate::{ErrorColumn, FileKey, SortValue, contains_ignoring_capitals, error_list_view::ErrorListView};

/// Which entries of a snapshot are shown while the user has narrowed the list, and in which order. Working it out looks at every entry, so it is work for the
/// background (ERRORLIST-040).
#[derive(Debug, Default)]
pub(crate) struct ErrorListArrangement {
    /// The positions of the entries in the snapshot, top down.
    rows: Vec<usize>,
    /// Where the row of each entry is.
    positions: HashMap<ErrorListEntryId, usize>,
    /// How many entries of each severity are shown, in the order of [`severity_index`].
    counts: [usize; 3],
    /// The text that was searched for, in small letters.
    search: String,
}

/// The keys of the files that entries name, each worked out once: many entries are in one file.
#[derive(Debug, Default)]
struct FileKeys<'list>(HashMap<&'list Path, FileKey>);

impl ErrorListArrangement {
    /// Works out which entries of `snapshot` are shown with `view`.
    pub(crate) fn new(snapshot: &ErrorListSnapshot, view: &ErrorListView) -> Self {
        let mut keys = FileKeys::default();
        let mut arrangement = Self { search: view.showing.search.clone(), ..Self::default() };
        for (position, listed) in snapshot.entries().iter().enumerate() {
            let (severity, showing) = (listed.entry.severity, &view.showing);
            if !showing.shown.contains(&Some(severity)) || showing.filters.hides(listed) || !is_in_scope(listed, view, &mut keys) || !is_found(listed, view) {
                continue;
            }
            arrangement.rows.push(position);

            if let Some(count) = arrangement.counts.get_mut(severity_index(severity)) {
                *count = count.saturating_add(1);
            }
        }
        arrangement.sort(snapshot, view);
        let ids = arrangement.rows.iter().enumerate().filter_map(|(row, position)| Some((snapshot.entries().get(*position)?.id, row)));
        arrangement.positions = ids.collect();
        arrangement
    }

    /// Sorts the rows by the columns that `view` names. What is equal in all of them keeps the order of the list (ERRORLIST-016).
    fn sort(&mut self, snapshot: &ErrorListSnapshot, view: &ErrorListView) {
        // The column that decides first is sorted by last, since equal ones keep their order.
        for (column, direction) in view.showing.sortings.iter().rev() {
            let values: Vec<SortValue<'_>> = snapshot.entries().iter().map(|listed| column.sort_value(listed)).collect();
            direction.sort_by_key(&mut self.rows, |position| values.get(*position).copied().unwrap_or(SortValue::Number(0)));
        }
    }

    /// Returns the text that was searched for, in small letters.
    pub(crate) fn search(&self) -> &str {
        &self.search
    }

    /// Returns how many rows there are.
    pub(crate) const fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Returns the position in the snapshot of the entry in the row at `position`.
    pub(crate) fn entry_at(&self, position: usize) -> Option<usize> {
        self.rows.get(position).copied()
    }

    /// Returns where the row of the entry `id` is, or `None` when it has none.
    pub(crate) fn position(&self, id: ErrorListEntryId) -> Option<usize> {
        self.positions.get(&id).copied()
    }

    /// Returns how many entries of `severity` are shown.
    pub(crate) fn count(&self, severity: Severity) -> usize {
        self.counts.get(severity_index(severity)).copied().unwrap_or_default()
    }
}

impl<'list> FileKeys<'list> {
    /// Returns the key of the file at `path`.
    fn of(&mut self, path: &'list Path) -> FileKey {
        self.0.entry(path).or_insert_with(|| FileKey::of(path)).clone()
    }
}

/// Returns whether the scope of `view` shows `listed`.
fn is_in_scope<'list>(listed: &'list ListedEntry, view: &ErrorListView, keys: &mut FileKeys<'list>) -> bool {
    let file = listed.entry.place.as_ref().map(|place| keys.of(&place.path));
    let project = listed.entry.project.as_ref().map(|known| keys.of(&known.path));
    view.scope.holds(file.as_ref(), project.as_ref())
}

/// Returns whether `listed` has the text that `view` searches for in a column shown. The glyph is no text, and a description that whoever searched is not told
/// is passed over (ERRORLIST-022, MCPOPTIONS-054).
fn is_found(listed: &ListedEntry, view: &ErrorListView) -> bool {
    let showing = &view.showing;
    let is_searched = |column: ErrorColumn| match column {
        ErrorColumn::Severity => false,
        ErrorColumn::Description => listed.entry.place.as_ref().is_none_or(|place| (showing.is_told)(&place.path)),
        ErrorColumn::Code | ErrorColumn::Project | ErrorColumn::File | ErrorColumn::Line => true,
    };
    let has_text = |column: ErrorColumn| contains_ignoring_capitals(&column.text(listed), &showing.search) && is_searched(column);
    showing.search.is_empty() || showing.columns.iter().copied().any(has_text)
}

/// Returns where the count of `severity` is.
const fn severity_index(severity: Severity) -> usize {
    match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Message => 2,
    }
}
