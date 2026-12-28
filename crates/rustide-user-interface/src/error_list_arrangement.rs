//! The [`ErrorListArrangement`] type.

use std::{collections::HashMap, path::Path};

use rustide_workspace::{ErrorListSnapshot, ListedEntry, Severity};

use crate::{ErrorColumn, ErrorGroup, ErrorRowKey, FileKey, SortValue, contains_ignoring_capitals, error_list_view::ErrorListView};

/// A row as the arrangement keeps it.
#[derive(Debug, Clone, Copy)]
enum ArrangedRow {
    /// The entry at this position of the snapshot.
    Entry(usize),
    /// The group at this position among the groups.
    Group(usize),
}

/// Which entries of a snapshot are shown while the user has narrowed the list, in which order and in which groups. Working it out looks at every entry, so it
/// is work for the background (ERRORLIST-040).
#[derive(Debug, Default)]
pub(crate) struct ErrorListArrangement {
    /// The positions in the snapshot of the entries that the filters leave, in the order of the rows, those in collapsed groups included.
    entries: Vec<usize>,
    /// The rows, top down.
    rows: Vec<ArrangedRow>,
    /// The groups, top down.
    groups: Vec<ErrorGroup>,
    /// Where each row is.
    positions: HashMap<ErrorRowKey, usize>,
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
            arrangement.entries.push(position);
            if let Some(count) = arrangement.counts.get_mut(severity_index(severity)) {
                *count = count.saturating_add(1);
            }
        }
        arrangement.sort(snapshot, view);
        arrangement.group(snapshot, view);
        let keys_of_rows = arrangement.rows.iter().enumerate().filter_map(|(position, row)| Some((arrangement.key_of(*row, snapshot)?, position)));
        arrangement.positions = keys_of_rows.collect();
        arrangement
    }

    /// Sorts the entries by the columns that `view` names. What is equal in all of them keeps the order of the list (ERRORLIST-016).
    fn sort(&mut self, snapshot: &ErrorListSnapshot, view: &ErrorListView) {
        // The column that decides first is sorted by last, since equal ones keep their order.
        for (column, direction) in view.showing.sortings.iter().rev() {
            let values: Vec<SortValue<'_>> = snapshot.entries().iter().map(|listed| column.sort_value(listed)).collect();
            direction.sort_by_key(&mut self.entries, |position| values.get(*position).copied().unwrap_or(SortValue::Number(0)));
        }
    }

    /// Makes the rows of the entries, in the groups that `view` names, if any (ERRORLIST-021).
    fn group(&mut self, snapshot: &ErrorListSnapshot, view: &ErrorListView) {
        let Some(column) = view.showing.grouping.column() else {
            self.rows = self.entries.iter().copied().map(ArrangedRow::Entry).collect();
            return;
        };
        let groups = ErrorGroup::of(snapshot, &self.entries, column, &view.showing.collapsed);
        self.entries.clear();
        for (index, (group, members)) in groups.into_iter().enumerate() {
            self.rows.push(ArrangedRow::Group(index));
            if group.is_expanded {
                self.rows.extend(members.iter().copied().map(ArrangedRow::Entry));
            }
            self.entries.extend(members);
            self.groups.push(group);
        }
    }

    /// Returns what tells `row` apart from the others.
    fn key_of(&self, row: ArrangedRow, snapshot: &ErrorListSnapshot) -> Option<ErrorRowKey> {
        match row {
            ArrangedRow::Entry(position) => snapshot.entries().get(position).map(|listed| ErrorRowKey::Entry(listed.id)),
            ArrangedRow::Group(index) => self.groups.get(index).map(|group| ErrorRowKey::Group(group.key)),
        }
    }

    /// Returns what tells the row at `position` apart from the others.
    pub(crate) fn key_at(&self, position: usize, snapshot: &ErrorListSnapshot) -> Option<ErrorRowKey> {
        self.key_of(*self.rows.get(position)?, snapshot)
    }

    /// Returns the text that was searched for, in small letters.
    pub(crate) fn search(&self) -> &str {
        &self.search
    }

    /// Returns how many rows there are.
    pub(crate) const fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Returns the positions in the snapshot of the entries that the filters leave, in the order of the rows, those in collapsed groups included.
    pub(crate) fn entries(&self) -> &[usize] {
        &self.entries
    }

    /// Returns the groups, top down.
    pub(crate) fn groups(&self) -> &[ErrorGroup] {
        &self.groups
    }

    /// Returns the position in the snapshot of the entry in the row at `position`, or `None` for the row of a group.
    pub(crate) fn entry_at(&self, position: usize) -> Option<usize> {
        match *self.rows.get(position)? {
            ArrangedRow::Entry(in_snapshot) => Some(in_snapshot),
            ArrangedRow::Group(_) => None,
        }
    }

    /// Returns the group whose row is at `position`, or `None` for the row of an entry.
    pub(crate) fn group_at(&self, position: usize) -> Option<&ErrorGroup> {
        match *self.rows.get(position)? {
            ArrangedRow::Entry(_) => None,
            ArrangedRow::Group(index) => self.groups.get(index),
        }
    }

    /// Returns where the row `key` is, or `None` when there is none.
    pub(crate) fn position(&self, key: ErrorRowKey) -> Option<usize> {
        self.positions.get(&key).copied()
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
        ErrorColumn::Code
        | ErrorColumn::Project
        | ErrorColumn::Path
        | ErrorColumn::File
        | ErrorColumn::Line
        | ErrorColumn::Column
        | ErrorColumn::Source
        | ErrorColumn::Tool => true,
    };
    let has_text = |column: ErrorColumn| contains_ignoring_capitals(&column.text(listed), &showing.search) && is_searched(column);
    showing.search.is_empty() || showing.columns.iter().copied().any(has_text)
}

/// Returns where `severity` stands among the others, from errors to messages.
pub(crate) const fn severity_index(severity: Severity) -> usize {
    match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Message => 2,
    }
}
