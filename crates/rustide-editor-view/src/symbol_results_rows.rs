//! The [`SymbolResultsRows`] type: the rows of the Find Symbol Results window, with their project groups and keys.

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use rustide_language::{DescriptionPart, SymbolLocation};
use rustide_user_interface::ListRows;

/// The heading of the group for places that belong to no project.
pub(crate) const MISCELLANEOUS_PROJECT: &str = "Miscellaneous Files";

/// A place shown in the Find Symbol Results window (GODEF-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SymbolResultEntry {
    /// The declaration's label shown in the Code column, such as `class Shelf`: the texts of its parts, joined (GODEF-015).
    pub(crate) code: String,
    /// The parts of the label, in reading order, each with what colors it as code.
    pub(crate) code_parts: Vec<DescriptionPart>,
    /// The file of the place.
    pub(crate) path: PathBuf,
    /// The file's name without its folder.
    pub(crate) file_name: String,
    /// The whole path as text, as the Path column and the state show it.
    pub(crate) path_text: String,
    /// The line where the name begins, counted from 1.
    pub(crate) start_line: u32,
    /// The column where the name begins, counted from 1 in UTF-16 code units.
    pub(crate) start_column: u32,
    /// The line behind the last character of the name, counted from 1.
    pub(crate) end_line: u32,
    /// The column behind the last character of the name, counted from 1 in UTF-16 code units.
    pub(crate) end_column: u32,
    /// The name of the project the file belongs to, or [`MISCELLANEOUS_PROJECT`].
    pub(crate) project: String,
}

impl SymbolResultEntry {
    /// Creates the entry of `location`, whose file belongs to `project`.
    pub(crate) fn new(location: &SymbolLocation, project: String) -> Self {
        let path_text = location.path.to_string_lossy().into_owned();
        let file_name = location.path.file_name().map_or_else(|| path_text.clone(), |name| name.to_string_lossy().into_owned());
        Self {
            code: location.code.iter().map(|part| part.text.as_str()).collect(),
            code_parts: location.code.clone(),
            path: location.path.clone(),
            file_name,
            path_text,
            start_line: location.start_line,
            start_column: location.start_column,
            end_line: location.end_line,
            end_column: location.end_column,
            project,
        }
    }
}

/// A project's places in the results, which stand together under its heading (GODEF-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SymbolResultGroup {
    /// The project's name, or [`MISCELLANEOUS_PROJECT`].
    pub(crate) project: String,
    /// The position of the group's first place among all entries.
    pub(crate) first: usize,
    /// How many places the group holds.
    pub(crate) count: usize,
}

/// What tells a row of the results apart from every other row (GODEF-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SymbolResultKey {
    /// The heading of the group with this position among the groups.
    Group(usize),
    /// The place with this position among the entries.
    Location(usize),
}

/// What a row of the results shows.
#[derive(Debug, Clone, Copy)]
pub(crate) enum SymbolResultRowRef<'rows> {
    /// A project's heading.
    Group(&'rows SymbolResultGroup),
    /// A place.
    Location(&'rows SymbolResultEntry),
}

/// The rows that the Find Symbol Results window shows at one moment: one heading per group and, unless the group is collapsed, its places. Only the rows of
/// the headings are kept, so that collapsing a group costs the number of groups and not that of the places (GODEF-020).
#[derive(Debug, Clone, Default)]
pub(crate) struct SymbolResultsRows {
    /// All places, in group order.
    entries: Arc<[SymbolResultEntry]>,
    /// All groups, in the order they show.
    groups: Arc<[SymbolResultGroup]>,
    /// The row of each group's heading. The rows up to the next heading are its places, or none when it is collapsed.
    headings: Arc<[usize]>,
    /// How many rows are shown.
    row_count: usize,
}

impl SymbolResultsRows {
    /// Creates the rows of `entries` and `groups`, leaving out the places of the groups whose project is in `collapsed`.
    pub(crate) fn new(entries: Arc<[SymbolResultEntry]>, groups: Arc<[SymbolResultGroup]>, collapsed: &HashSet<String>) -> Self {
        let mut row_count = 0_usize;
        let headings = groups
            .iter()
            .map(|group| {
                let heading = row_count;
                let shown = if collapsed.contains(&group.project) { 0 } else { group.count };
                row_count = row_count.saturating_add(1).saturating_add(shown);
                heading
            })
            .collect();
        Self { entries, groups, headings, row_count }
    }

    /// Returns the row behind the last one of the group with the position `group_index`: that of the next heading, or the number of rows.
    fn end_of_group(&self, group_index: usize) -> usize {
        self.headings.get(group_index.saturating_add(1)).copied().unwrap_or(self.row_count)
    }

    /// Returns what the row at `position` shows, or `None` past the last row.
    pub(crate) fn row_at(&self, position: usize) -> Option<SymbolResultRowRef<'_>> {
        match self.key_at(position)? {
            SymbolResultKey::Group(index) => self.groups.get(index).map(SymbolResultRowRef::Group),
            SymbolResultKey::Location(index) => self.entries.get(index).map(SymbolResultRowRef::Location),
        }
    }

    /// Returns whether the row at `position` is the heading of a group whose places are hidden: no place follows it then (GODEF-017).
    pub(crate) fn is_collapsed_at(&self, position: usize) -> bool {
        match self.key_at(position) {
            Some(SymbolResultKey::Group(index)) => self.end_of_group(index) == position.saturating_add(1),
            Some(SymbolResultKey::Location(_)) | None => false,
        }
    }

    /// Returns the place shown at `position`, or `None` when the row is a heading or past the last row.
    pub(crate) fn entry_at(&self, position: usize) -> Option<&SymbolResultEntry> {
        match self.row_at(position)? {
            SymbolResultRowRef::Location(entry) => Some(entry),
            SymbolResultRowRef::Group(_) => None,
        }
    }
}

impl ListRows for SymbolResultsRows {
    type Key = SymbolResultKey;

    fn row_count(&self) -> usize {
        self.row_count
    }

    fn key_at(&self, position: usize) -> Option<Self::Key> {
        if position >= self.row_count {
            return None;
        }
        let group_index = self.headings.partition_point(|heading| *heading <= position).checked_sub(1)?;
        let below = position.checked_sub(*self.headings.get(group_index)?)?;
        match below.checked_sub(1) {
            None => Some(SymbolResultKey::Group(group_index)),
            Some(place) => Some(SymbolResultKey::Location(self.groups.get(group_index)?.first.saturating_add(place))),
        }
    }

    fn position(&self, key: Self::Key) -> Option<usize> {
        match key {
            SymbolResultKey::Group(index) => self.headings.get(index).copied(),
            SymbolResultKey::Location(index) => {
                let group_index = self.groups.partition_point(|group| group.first <= index).checked_sub(1)?;
                let place = index.checked_sub(self.groups.get(group_index)?.first)?;
                let position = self.headings.get(group_index)?.saturating_add(1).saturating_add(place);
                (position < self.end_of_group(group_index)).then_some(position)
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbol_results_rows.rs"]
mod tests;
