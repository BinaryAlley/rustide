//! The [`EntryOrder`] type.

use std::{path::Path, sync::Arc};

use crate::{ErrorListEntry, ErrorListEntryId, Severity};

/// Where an entry is in the order of ERRORLIST-015. What an entry does not have comes first.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EntryOrder {
    /// The severity.
    pub(crate) severity: Severity,
    /// The name of the project, in lower case.
    pub(crate) project: Option<Arc<str>>,
    /// The name of the file and then its path, in lower case.
    pub(crate) file: Option<Arc<str>>,
    /// The line.
    pub(crate) line: Option<u32>,
    /// The column.
    pub(crate) column: Option<u32>,
    /// The id: what is equal so far is in the order it came.
    pub(crate) id: ErrorListEntryId,
}

impl EntryOrder {
    /// Creates the one of `entry` with the id `id`, whose file is ordered by `file`, as [`file_order`] returns it.
    pub(crate) fn new(entry: &ErrorListEntry, id: ErrorListEntryId, file: Option<Arc<str>>) -> Self {
        let project = entry.project.as_ref().map(|project| project.name.to_lowercase().into());
        let mut order = Self { severity: entry.severity, project, file, line: None, column: None, id };
        order.follow(entry);
        order
    }

    /// Takes over the line and the column that `entry` has now.
    pub(crate) fn follow(&mut self, entry: &ErrorListEntry) {
        let start = entry.place.as_ref().and_then(|place| place.start);
        self.line = start.map(|position| position.line);
        self.column = start.and_then(|position| position.column);
    }
}

/// Returns what the file at `path` is ordered by: its name, as the list shows it, and then the whole path, which tells files with the same name apart.
pub(crate) fn file_order(path: &Path) -> Arc<str> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    format!("{name}\0{}", path.to_string_lossy()).to_lowercase().into()
}
