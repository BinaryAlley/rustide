//! The [`ErrorListArrangement`] type.

use std::{collections::HashMap, mem, path::Path};

use rustide_workspace::{ErrorListSnapshot, ListedEntry, NodeId, Severity, SolutionNode};

use crate::{ErrorColumn, ErrorGroup, ErrorRowKey, FileKey, ScopeFiles, SortValue, contains_ignoring_capitals, error_list_view::ErrorListView};

/// A row as the arrangement keeps it.
#[derive(Debug, Clone, Copy)]
enum ArrangedRow {
    /// The entry at this position of the snapshot.
    Entry(usize),
    /// The group at this position among the groups.
    Group(usize),
    /// A further line of the description of an entry.
    Line {
        /// The position of the entry in the snapshot.
        entry: usize,
        /// Which line it is, from 1 on.
        line: usize,
    },
    /// A line of the details of an entry.
    Detail {
        /// The position of the entry in the snapshot.
        entry: usize,
        /// Which line it is.
        line: usize,
    },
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
    /// The lines of the details that are shown, by the positions of their entries in the snapshot.
    details: HashMap<usize, Vec<String>>,
    /// Where each row is.
    positions: HashMap<ErrorRowKey, usize>,
    /// How many entries of each severity are shown, in the order of [`severity_index`].
    counts: [usize; 3],
    /// The text that was searched for, in small letters.
    search: String,
}

/// What is known of the files that entries name, each worked out once: many entries are in one file.
#[derive(Debug, Default)]
struct KnownFiles<'list> {
    /// Their keys.
    keys: HashMap<&'list Path, FileKey>,
    /// Whether each is in the project that the scope means, for those that were asked about.
    in_project: HashMap<&'list Path, bool>,
}

impl ErrorListArrangement {
    /// Works out which entries of `snapshot` are shown with `view`.
    pub(crate) fn new(snapshot: &ErrorListSnapshot, view: &ErrorListView) -> Self {
        let mut files = KnownFiles::default();
        let mut arrangement = Self { search: view.showing.search.clone(), ..Self::default() };
        for (position, listed) in snapshot.entries().iter().enumerate() {
            let (severity, showing) = (listed.entry.severity, &view.showing);
            if !showing.shown.contains(&Some(severity)) || showing.filters.hides(listed) || !is_in_scope(listed, view, &mut files) || !is_found(listed, view) {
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
            let entries = mem::take(&mut self.entries);
            for position in &entries {
                self.add_entry(*position, snapshot, view);
            }
            self.entries = entries;
            return;
        };
        let groups = ErrorGroup::of(snapshot, &self.entries, column, &view.showing.collapsed);
        self.entries.clear();
        for (index, (group, members)) in groups.into_iter().enumerate() {
            self.rows.push(ArrangedRow::Group(index));
            if group.is_expanded {
                for position in &members {
                    self.add_entry(*position, snapshot, view);
                }
            }
            self.entries.extend(members);
            self.groups.push(group);
        }
    }

    /// Adds the row of the entry at `position` of `snapshot`, and below it the further lines of its description while `view` shows that column (ERRORLIST-004)
    /// and the lines of its details if `view` shows them (ERRORLIST-029).
    fn add_entry(&mut self, position: usize, snapshot: &ErrorListSnapshot, view: &ErrorListView) {
        self.rows.push(ArrangedRow::Entry(position));
        if view.showing.columns.contains(&ErrorColumn::Description) {
            let further = snapshot.further_lines_before(position.saturating_add(1)).saturating_sub(snapshot.further_lines_before(position));
            self.rows.extend((1..=further).map(|line| ArrangedRow::Line { entry: position, line }));
        }
        let Some(listed) = snapshot.entries().get(position).filter(|listed| view.showing.detailed.contains(&listed.id)) else { return };
        let lines: Vec<String> = listed.entry.explanation_lines().into_iter().map(str::to_owned).collect();
        self.rows.extend((0..lines.len()).map(|line| ArrangedRow::Detail { entry: position, line }));
        self.details.insert(position, lines);
    }

    /// Returns what tells `row` apart from the others.
    fn key_of(&self, row: ArrangedRow, snapshot: &ErrorListSnapshot) -> Option<ErrorRowKey> {
        match row {
            ArrangedRow::Entry(position) => snapshot.entries().get(position).map(|listed| ErrorRowKey::Entry(listed.id)),
            ArrangedRow::Group(index) => self.groups.get(index).map(|group| ErrorRowKey::Group(group.key)),
            ArrangedRow::Line { entry, line } => snapshot.entries().get(entry).map(|listed| ErrorRowKey::Line { entry: listed.id, line }),
            ArrangedRow::Detail { entry, line } => snapshot.entries().get(entry).map(|listed| ErrorRowKey::Detail { entry: listed.id, line }),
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

    /// Returns the position in the snapshot of the entry in the row at `position`, with which line of its description stands there, counted from 0, or `None`
    /// for the row of a group and for a line of details.
    pub(crate) fn entry_line_at(&self, position: usize) -> Option<(usize, usize)> {
        match *self.rows.get(position)? {
            ArrangedRow::Entry(in_snapshot) => Some((in_snapshot, 0)),
            ArrangedRow::Line { entry, line } => Some((entry, line)),
            ArrangedRow::Group(_) | ArrangedRow::Detail { .. } => None,
        }
    }

    /// Returns the line of details in the row at `position` with the position in the snapshot of its entry, or `None` for every other row.
    pub(crate) fn detail_at(&self, position: usize) -> Option<(usize, &str)> {
        match *self.rows.get(position)? {
            ArrangedRow::Detail { entry, line } => Some((entry, self.details.get(&entry)?.get(line)?)),
            ArrangedRow::Entry(_) | ArrangedRow::Group(_) | ArrangedRow::Line { .. } => None,
        }
    }

    /// Returns the group whose row is at `position`, or `None` for every other row.
    pub(crate) fn group_at(&self, position: usize) -> Option<&ErrorGroup> {
        match *self.rows.get(position)? {
            ArrangedRow::Entry(_) | ArrangedRow::Line { .. } | ArrangedRow::Detail { .. } => None,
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

impl<'list> KnownFiles<'list> {
    /// Returns the key of the file at `path`.
    fn key_of(&mut self, path: &'list Path) -> FileKey {
        self.keys.entry(path).or_insert_with(|| FileKey::of(path)).clone()
    }

    /// Returns whether the project that the scope of `view` means has the file at `path`, whichever other projects have it too.
    fn is_in_project(&mut self, path: &'list Path, view: &ErrorListView) -> bool {
        let (ScopeFiles::Project(Some(meant)), Some(tree)) = (&view.scope, &view.tree) else { return false };
        let is_meant = |project: NodeId| tree.node(project).and_then(SolutionNode::path).is_some_and(|file| FileKey::of(file) == *meant);
        *self.in_project.entry(path).or_insert_with(|| tree.projects_of(path).into_iter().any(is_meant))
    }
}

/// Returns whether the scope of `view` shows `listed`. An entry found while typing whose file is in several projects names none, and is in each of them
/// (ERRORLIST-019, DIAG-052).
fn is_in_scope<'list>(listed: &'list ListedEntry, view: &ErrorListView, files: &mut KnownFiles<'list>) -> bool {
    let place = listed.entry.place.as_ref();
    let file = place.map(|known| files.key_of(&known.path));
    let project = listed.entry.project.as_ref().map(|known| files.key_of(&known.path));
    let is_held = view.scope.holds(file.as_ref(), project.as_ref());
    is_held || (project.is_none() && listed.is_live() && place.is_some_and(|known| files.is_in_project(&known.path, view)))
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
