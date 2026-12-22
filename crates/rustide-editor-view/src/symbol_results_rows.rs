//! The [`SymbolResultsRows`] type: the rows of the Find Symbol Results window, with their project groups and keys.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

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

/// The row at a position of the results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResultRow {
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

/// The rows that the Find Symbol Results window shows at one moment: one heading per group and, unless the group is collapsed, its places.
#[derive(Debug, Clone, Default)]
pub(crate) struct SymbolResultsRows {
    /// All places, in group order.
    entries: Arc<[SymbolResultEntry]>,
    /// All groups, in the order they show.
    groups: Arc<[SymbolResultGroup]>,
    /// The rows shown, top down.
    rows: Arc<[ResultRow]>,
    /// The position of each row's key, so that a key finds its row in one step.
    positions: Arc<HashMap<SymbolResultKey, usize>>,
}

impl SymbolResultsRows {
    /// Creates the rows of `entries` and `groups`, leaving out the places of the groups whose project is in `collapsed`.
    pub(crate) fn new(entries: Arc<[SymbolResultEntry]>, groups: Arc<[SymbolResultGroup]>, collapsed: &HashSet<String>) -> Self {
        let mut rows = Vec::new();
        for (group_index, group) in groups.iter().enumerate() {
            rows.push(ResultRow::Group(group_index));
            if collapsed.contains(&group.project) {
                continue;
            }
            let end = group.first.saturating_add(group.count);
            for index in group.first..end {
                rows.push(ResultRow::Location(index));
            }
        }
        let positions = rows
            .iter()
            .enumerate()
            .map(|(position, row)| {
                let key = match *row {
                    ResultRow::Group(index) => SymbolResultKey::Group(index),
                    ResultRow::Location(index) => SymbolResultKey::Location(index),
                };
                (key, position)
            })
            .collect();
        Self { entries, groups, rows: Arc::from(rows), positions: Arc::new(positions) }
    }

    /// Returns what the row at `position` shows, or `None` past the last row.
    pub(crate) fn row_at(&self, position: usize) -> Option<SymbolResultRowRef<'_>> {
        match self.rows.get(position)? {
            ResultRow::Group(index) => self.groups.get(*index).map(SymbolResultRowRef::Group),
            ResultRow::Location(index) => self.entries.get(*index).map(SymbolResultRowRef::Location),
        }
    }

    /// Returns whether the row at `position` is the heading of a group whose places are hidden: no place follows it then (GODEF-017).
    pub(crate) fn is_collapsed_at(&self, position: usize) -> bool {
        let is_heading = matches!(self.rows.get(position), Some(ResultRow::Group(_)));
        let next = position.checked_add(1).and_then(|following| self.rows.get(following));
        is_heading && !matches!(next, Some(ResultRow::Location(_)))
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
        self.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<Self::Key> {
        match self.rows.get(position)? {
            ResultRow::Group(index) => Some(SymbolResultKey::Group(*index)),
            ResultRow::Location(index) => Some(SymbolResultKey::Location(*index)),
        }
    }

    fn position(&self, key: Self::Key) -> Option<usize> {
        self.positions.get(&key).copied()
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbol_results_rows.rs"]
mod tests;
