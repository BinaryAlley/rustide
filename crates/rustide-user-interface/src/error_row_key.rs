//! The [`ErrorRowKey`] type.

use rustide_workspace::ErrorListEntryId;

/// What tells a row of the Error List apart from every other one, now and later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorRowKey {
    /// The entry with this id.
    Entry(ErrorListEntryId),
    /// The group with this key, which its column and what its entries have there make (ERRORLIST-021).
    Group(u64),
    /// A line of the details below an entry (ERRORLIST-029), which cannot be selected.
    Detail {
        /// The entry.
        entry: ErrorListEntryId,
        /// Which line it is, counted from 0.
        line: usize,
    },
}

impl ErrorRowKey {
    /// Returns the id of the entry, or `None` for the row of a group and for a line of details.
    pub const fn entry(self) -> Option<ErrorListEntryId> {
        match self {
            Self::Entry(id) => Some(id),
            Self::Group(_) | Self::Detail { .. } => None,
        }
    }
}
