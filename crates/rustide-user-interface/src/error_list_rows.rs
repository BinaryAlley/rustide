//! The [`ErrorListRows`] type.

use std::{ops::Range, sync::Arc};

use rustide_workspace::{ErrorListSnapshot, ListedEntry, Severity};

use crate::{ErrorGroup, ErrorRowKey, ListRows, RowExpansion, error_list_arrangement::ErrorListArrangement};

/// The entries that the Error List shows at one moment: those of a snapshot whose severities are not hidden (ERRORLIST-010), or, once the user has narrowed the
/// list in another way, those of an arrangement that was worked out in the background (ERRORLIST-040). Nothing it answers takes noticeably longer the more
/// entries there are, because hiding a severity leaves out one range of the snapshot. A clone shares everything.
///
/// The further lines of a description have rows of their own below that of the entry (ERRORLIST-004), as do the lines of its details (ERRORLIST-029).
#[derive(Debug, Clone)]
pub struct ErrorListRows {
    /// All entries.
    snapshot: ErrorListSnapshot,
    /// The severities shown, in the order their entries have.
    shown: [Option<Severity>; 3],
    /// Whether the further lines of descriptions have rows, when the severities alone decide what is shown.
    has_further_lines: bool,
    /// Which entries are shown, when the severities alone do not decide it.
    arrangement: Option<Arc<ErrorListArrangement>>,
}

impl ErrorListRows {
    /// Creates the rows of `snapshot` with the severities for which `is_shown` returns `true`. The further lines of descriptions have rows when
    /// `has_further_lines`, which is while their column is shown.
    pub(crate) fn new(snapshot: ErrorListSnapshot, has_further_lines: bool, is_shown: impl Fn(Severity) -> bool) -> Self {
        Self { snapshot, shown: shown_severities(is_shown), has_further_lines, arrangement: None }
    }

    /// Creates the rows of `snapshot` that `arrangement` shows, which was worked out for it with the severities `shown`.
    pub(crate) const fn arranged(snapshot: ErrorListSnapshot, shown: [Option<Severity>; 3], arrangement: Arc<ErrorListArrangement>) -> Self {
        Self { snapshot, shown, has_further_lines: true, arrangement: Some(arrangement) }
    }

    /// Returns all entries, the hidden ones included.
    pub const fn snapshot(&self) -> &ErrorListSnapshot {
        &self.snapshot
    }

    /// Returns the text that these entries were searched for, in small letters. It is empty when nothing was searched for.
    pub fn search(&self) -> &str {
        self.arrangement.as_ref().map_or("", |arrangement| arrangement.search())
    }

    /// Returns whether entries of `severity` are shown.
    pub fn shows(&self, severity: Severity) -> bool {
        self.shown.contains(&Some(severity))
    }

    /// Returns how many entries of `severity` are shown. Those that were left out because there are too many are included while the severities alone decide
    /// what is shown (ERRORLIST-041).
    pub fn shown_count(&self, severity: Severity) -> usize {
        match &self.arrangement {
            Some(arrangement) => arrangement.count(severity),
            None if self.shows(severity) => self.snapshot.count(severity),
            None => 0,
        }
    }

    /// Returns the groups that the entries stand in, top down (ERRORLIST-021).
    pub fn groups(&self) -> &[ErrorGroup] {
        self.arrangement.as_ref().map_or(&[], |arrangement| arrangement.groups())
    }

    /// Returns the group whose row is at `position`, or `None` for every other row.
    pub fn group_at(&self, position: usize) -> Option<&ErrorGroup> {
        self.arrangement.as_ref()?.group_at(position)
    }

    /// Returns the line of details in the row at `position` with its entry, or `None` for every other row (ERRORLIST-029).
    pub fn detail_at(&self, position: usize) -> Option<(&ListedEntry, &str)> {
        let (in_snapshot, line) = self.arrangement.as_ref()?.detail_at(position)?;
        Some((self.snapshot.entries().get(in_snapshot)?, line))
    }

    /// Returns whether `listed` has details and whether they are below its row (ERRORLIST-029).
    pub fn details_of(&self, listed: &ListedEntry) -> RowExpansion {
        if !listed.entry.has_explanation() {
            return RowExpansion::None;
        }
        match self.arrangement.as_ref().and_then(|arrangement| arrangement.position(ErrorRowKey::Detail { entry: listed.id, line: 0 })) {
            Some(_) => RowExpansion::Expanded,
            None => RowExpansion::Collapsed,
        }
    }

    /// Returns how many entries the filters leave, those in collapsed groups included.
    pub fn entry_count(&self) -> usize {
        let of_severities = || self.shown_ranges().map(|range| range.len()).sum();
        self.arrangement.as_ref().map_or_else(of_severities, |arrangement| arrangement.entries().len())
    }

    /// Returns the entry at `index` among those that the filters leave, in the order of the rows, those in collapsed groups included.
    pub fn listed_entry(&self, index: usize) -> Option<&ListedEntry> {
        if let Some(arrangement) = &self.arrangement {
            return self.snapshot.entries().get(*arrangement.entries().get(index)?);
        }
        let mut before = 0_usize;
        for range in self.shown_ranges() {
            let in_range = index.saturating_sub(before);
            if in_range < range.len() {
                return self.snapshot.entries().get(range.start.saturating_add(in_range));
            }
            before = before.saturating_add(range.len());
        }
        None
    }

    /// Returns the entry of the row at `position`, or `None` for the row of a group, for a further line of a description and for a line of details.
    pub fn entry_at(&self, position: usize) -> Option<&ListedEntry> {
        self.entry_line_at(position).filter(|(_, line)| *line == 0).map(|(listed, _)| listed)
    }

    /// Returns the entry whose description has a line in the row at `position`, and which line, counted from 0, or `None` for the row of a group and for a line
    /// of details. The line 0 stands in the row of the entry.
    pub fn entry_line_at(&self, position: usize) -> Option<(&ListedEntry, usize)> {
        let (in_snapshot, line) = match &self.arrangement {
            Some(arrangement) => arrangement.entry_line_at(position)?,
            None => self.plain_line_at(position)?,
        };
        Some((self.snapshot.entries().get(in_snapshot)?, line))
    }

    /// Returns where the entries of the severities shown are in the snapshot.
    fn shown_ranges(&self) -> impl Iterator<Item = Range<usize>> {
        self.shown.into_iter().flatten().map(|severity| self.snapshot.range(severity))
    }

    /// Returns how many rows the entries at `range` of the snapshot have when the severities alone decide what is shown.
    fn rows_of(&self, range: Range<usize>) -> usize {
        let further = self.snapshot.further_lines_before(range.end).saturating_sub(self.snapshot.further_lines_before(range.start));
        range.len().saturating_add(if self.has_further_lines { further } else { 0 })
    }

    /// Returns the position in the snapshot of the entry that the row at `position` belongs to, and which line of its description stands there, when the
    /// severities alone decide what is shown.
    fn plain_line_at(&self, position: usize) -> Option<(usize, usize)> {
        let mut before = 0_usize;
        for range in self.shown_ranges() {
            let (in_range, row_count) = (position.saturating_sub(before), self.rows_of(range.clone()));
            if in_range >= row_count {
                before = before.saturating_add(row_count);
                continue;
            }
            // The entry is the last one whose row is not below the one meant.
            let (mut found, mut end) = (range.start, range.end);
            while found.saturating_add(1) < end {
                let middle = found.midpoint(end);
                if self.rows_of(range.start..middle) <= in_range {
                    found = middle;
                } else {
                    end = middle;
                }
            }
            return Some((found, in_range.saturating_sub(self.rows_of(range.start..found))));
        }
        None
    }
}

impl ListRows for ErrorListRows {
    type Key = ErrorRowKey;

    fn row_count(&self) -> usize {
        match &self.arrangement {
            Some(arrangement) => arrangement.row_count(),
            None => self.shown_ranges().map(|range| self.rows_of(range)).sum(),
        }
    }

    fn key_at(&self, position: usize) -> Option<ErrorRowKey> {
        match &self.arrangement {
            Some(arrangement) => arrangement.key_at(position, &self.snapshot),
            None => self.entry_line_at(position).map(|(listed, line)| match line {
                0 => ErrorRowKey::Entry(listed.id),
                further => ErrorRowKey::Line { entry: listed.id, line: further },
            }),
        }
    }

    fn position(&self, key: ErrorRowKey) -> Option<usize> {
        if let Some(arrangement) = &self.arrangement {
            return arrangement.position(key);
        }
        let (id, line) = match key {
            ErrorRowKey::Entry(id) => (id, 0),
            ErrorRowKey::Line { entry, line } => (entry, line),
            ErrorRowKey::Group(_) | ErrorRowKey::Detail { .. } => return None,
        };
        let in_snapshot = self.snapshot.position(id)?;
        if line >= self.rows_of(in_snapshot..in_snapshot.saturating_add(1)) {
            return None;
        }
        let mut before = 0_usize;
        for range in self.shown_ranges() {
            if range.contains(&in_snapshot) {
                return Some(before.saturating_add(self.rows_of(range.start..in_snapshot)).saturating_add(line));
            }
            before = before.saturating_add(self.rows_of(range));
        }
        None
    }

    fn can_be_selected(&self, key: ErrorRowKey) -> bool {
        match key {
            ErrorRowKey::Entry(_) | ErrorRowKey::Group(_) => true,
            ErrorRowKey::Line { .. } | ErrorRowKey::Detail { .. } => false,
        }
    }

    fn part_of(&self, key: ErrorRowKey) -> ErrorRowKey {
        match key {
            ErrorRowKey::Entry(_) | ErrorRowKey::Group(_) => key,
            ErrorRowKey::Line { entry, .. } | ErrorRowKey::Detail { entry, .. } => ErrorRowKey::Entry(entry),
        }
    }
}

/// Returns the severities for which `is_shown` returns `true`, in the order their entries have.
pub(crate) fn shown_severities(is_shown: impl Fn(Severity) -> bool) -> [Option<Severity>; 3] {
    [Severity::Error, Severity::Warning, Severity::Message].map(|severity| is_shown(severity).then_some(severity))
}

#[cfg(test)]
#[path = "../tests/unit/error_list_rows.rs"]
mod tests;
