//! The [`ErrorListRows`] type.

use std::sync::Arc;

use rustide_workspace::{ErrorListSnapshot, ListedEntry, Severity};

use crate::{ErrorGroup, ErrorRowKey, ListRows, RowExpansion, error_details::has_details, error_list_arrangement::ErrorListArrangement};

/// The entries that the Error List shows at one moment: those of a snapshot whose severities are not hidden (ERRORLIST-010), or, once the user has narrowed the
/// list in another way, those of an arrangement that was worked out in the background (ERRORLIST-040). Nothing it answers takes longer the more entries there
/// are, because hiding a severity leaves out one range of the snapshot. A clone shares everything.
#[derive(Debug, Clone)]
pub struct ErrorListRows {
    /// All entries.
    snapshot: ErrorListSnapshot,
    /// The severities shown, in the order their entries have.
    shown: [Option<Severity>; 3],
    /// Which entries are shown, when the severities alone do not decide it.
    arrangement: Option<Arc<ErrorListArrangement>>,
}

impl ErrorListRows {
    /// Creates the rows of `snapshot` with the severities for which `is_shown` returns `true`.
    pub(crate) fn new(snapshot: ErrorListSnapshot, is_shown: impl Fn(Severity) -> bool) -> Self {
        Self { snapshot, shown: shown_severities(is_shown), arrangement: None }
    }

    /// Creates the rows of `snapshot` that `arrangement` shows, which was worked out for it with the severities `shown`.
    pub(crate) const fn arranged(snapshot: ErrorListSnapshot, shown: [Option<Severity>; 3], arrangement: Arc<ErrorListArrangement>) -> Self {
        Self { snapshot, shown, arrangement: Some(arrangement) }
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
        if !has_details(&listed.entry.description) {
            return RowExpansion::None;
        }
        match self.arrangement.as_ref().and_then(|arrangement| arrangement.position(ErrorRowKey::Detail { entry: listed.id, line: 0 })) {
            Some(_) => RowExpansion::Expanded,
            None => RowExpansion::Collapsed,
        }
    }

    /// Returns how many entries the filters leave, those in collapsed groups included.
    pub fn entry_count(&self) -> usize {
        self.arrangement.as_ref().map_or_else(|| self.row_count(), |arrangement| arrangement.entries().len())
    }

    /// Returns the entry at `index` among those that the filters leave, in the order of the rows, those in collapsed groups included.
    pub fn listed_entry(&self, index: usize) -> Option<&ListedEntry> {
        match &self.arrangement {
            Some(arrangement) => self.snapshot.entries().get(*arrangement.entries().get(index)?),
            None => self.entry_at(index),
        }
    }

    /// Returns the entry of the row at `position`, or `None` for the row of a group and for a line of details.
    pub fn entry_at(&self, position: usize) -> Option<&ListedEntry> {
        if let Some(arrangement) = &self.arrangement {
            return self.snapshot.entries().get(arrangement.entry_at(position)?);
        }
        let mut before = 0_usize;
        for range in self.shown.into_iter().flatten().map(|severity| self.snapshot.range(severity)) {
            let in_range = position.saturating_sub(before);
            if in_range < range.len() {
                return self.snapshot.entries().get(range.start.saturating_add(in_range));
            }
            before = before.saturating_add(range.len());
        }
        None
    }
}

impl ListRows for ErrorListRows {
    type Key = ErrorRowKey;

    fn row_count(&self) -> usize {
        match &self.arrangement {
            Some(arrangement) => arrangement.row_count(),
            None => self.shown.into_iter().flatten().map(|severity| self.snapshot.range(severity).len()).sum(),
        }
    }

    fn key_at(&self, position: usize) -> Option<ErrorRowKey> {
        match &self.arrangement {
            Some(arrangement) => arrangement.key_at(position, &self.snapshot),
            None => self.entry_at(position).map(|listed| ErrorRowKey::Entry(listed.id)),
        }
    }

    fn position(&self, key: ErrorRowKey) -> Option<usize> {
        if let Some(arrangement) = &self.arrangement {
            return arrangement.position(key);
        }
        let in_snapshot = self.snapshot.position(key.entry()?)?;
        let mut before = 0_usize;
        for range in self.shown.into_iter().flatten().map(|severity| self.snapshot.range(severity)) {
            if range.contains(&in_snapshot) {
                return Some(before.saturating_add(in_snapshot.saturating_sub(range.start)));
            }
            before = before.saturating_add(range.len());
        }
        None
    }

    fn can_be_selected(&self, key: ErrorRowKey) -> bool {
        match key {
            ErrorRowKey::Entry(_) | ErrorRowKey::Group(_) => true,
            ErrorRowKey::Detail { .. } => false,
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
