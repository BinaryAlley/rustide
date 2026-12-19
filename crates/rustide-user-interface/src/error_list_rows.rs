//! The [`ErrorListRows`] type.

use rustide_workspace::{ErrorListEntryId, ErrorListSnapshot, ListedEntry, Severity};

use crate::ListRows;

/// The entries that the Error List shows at one moment: those of a snapshot whose severities are not hidden (ERRORLIST-010). Nothing it answers takes longer
/// the more entries there are, because hiding a severity leaves out one range of the snapshot.
#[derive(Debug, Clone)]
pub struct ErrorListRows {
    /// All entries.
    snapshot: ErrorListSnapshot,
    /// The severities shown, in the order their entries have.
    shown: [Option<Severity>; 3],
}

impl ErrorListRows {
    /// Creates the rows of `snapshot` with the severities for which `is_shown` returns `true`.
    pub(crate) fn new(snapshot: ErrorListSnapshot, is_shown: impl Fn(Severity) -> bool) -> Self {
        let shown = [Severity::Error, Severity::Warning, Severity::Message].map(|severity| is_shown(severity).then_some(severity));
        Self { snapshot, shown }
    }

    /// Returns all entries, the hidden ones included.
    pub const fn snapshot(&self) -> &ErrorListSnapshot {
        &self.snapshot
    }

    /// Returns whether entries of `severity` are shown.
    pub fn shows(&self, severity: Severity) -> bool {
        self.shown.contains(&Some(severity))
    }

    /// Returns how many entries of `severity` are shown, those that were left out because there are too many included (ERRORLIST-041).
    pub fn shown_count(&self, severity: Severity) -> usize {
        if self.shows(severity) { self.snapshot.count(severity) } else { 0 }
    }

    /// Returns the entry of the row at `position`.
    pub fn entry_at(&self, position: usize) -> Option<&ListedEntry> {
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
    type Key = ErrorListEntryId;

    fn row_count(&self) -> usize {
        self.shown.into_iter().flatten().map(|severity| self.snapshot.range(severity).len()).sum()
    }

    fn key_at(&self, position: usize) -> Option<ErrorListEntryId> {
        self.entry_at(position).map(|listed| listed.id)
    }

    fn position(&self, key: ErrorListEntryId) -> Option<usize> {
        let in_snapshot = self.snapshot.position(key)?;
        let mut before = 0_usize;
        for range in self.shown.into_iter().flatten().map(|severity| self.snapshot.range(severity)) {
            if range.contains(&in_snapshot) {
                return Some(before.saturating_add(in_snapshot.saturating_sub(range.start)));
            }
            before = before.saturating_add(range.len());
        }
        None
    }
}

#[cfg(test)]
#[path = "../tests/unit/error_list_rows.rs"]
mod tests;
