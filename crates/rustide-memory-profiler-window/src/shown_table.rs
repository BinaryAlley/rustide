//! The [`ShownTable`] type.

use std::{mem, sync::Arc};

use gpui::{App, Task};
use rustide_heap_snapshot::AnalysisProgress;
use rustide_user_interface::{ColumnSorting, ListRows as _, ListSelection, SelectionChange, drop_in_background};
use rustide_workspace::MemoryQueryError;
use serde_json::{Value, json};

use crate::{
    name_filter::NameFilter,
    profiled_session::sentence,
    table_kind::TableKind,
    table_rows::{RowKey, TableContent, TableRows},
};

/// One of the tables of a document, with what the user has set in it. Its rows are worked out in the background; until then the old ones stay (MEMPROF-130).
#[derive(Debug)]
pub(crate) struct ShownTable {
    /// What it is about.
    content: TableContent,
    /// The filter.
    filter: NameFilter,
    /// What it is sorted by.
    sorting: ColumnSorting,
    /// The rows as they were worked out last, or `None` at first.
    rows: TableRows,
    /// Whether any were worked out yet.
    has_rows: bool,
    /// The selected row.
    selection: ListSelection<TableRows>,
    /// A number that differs each time the rows do, also from those of other tables. It is zero before the first ones.
    revision: u64,
    /// The work on new rows.
    work: Option<Arranging>,
    /// Why the rows could not be worked out, if they could not.
    problem: Option<String>,
}

/// The work on the rows of a table. Dropping it cancels the work.
#[derive(Debug)]
struct Arranging {
    /// The way to cancel it.
    progress: Arc<AnalysisProgress>,
    /// The task that waits for it.
    _task: Task<()>,
}

/// Rows to work out in the background.
#[derive(Debug)]
pub(crate) struct ArrangementRequest {
    /// What the table is about.
    content: TableContent,
    /// The filter.
    filter: NameFilter,
    /// What the rows are sorted by.
    sorting: ColumnSorting,
    /// The way to cancel it.
    progress: Arc<AnalysisProgress>,
}

impl Drop for Arranging {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}

impl ArrangementRequest {
    /// Works the rows out. This takes long.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when that was canceled or there is too little memory.
    pub(crate) fn arrange(self) -> Result<TableRows, MemoryQueryError> {
        self.content.arrange(self.filter, self.sorting, &self.progress)
    }
}

impl ShownTable {
    /// Creates the table of `content` as the user finds it first. It has no rows until they are worked out.
    pub(crate) fn new(content: TableContent) -> Self {
        let sorting = content.kind().first_sorting();
        let selection = ListSelection::default();
        Self { content, filter: NameFilter::default(), sorting, rows: TableRows::none(), has_rows: false, selection, revision: 0, work: None, problem: None }
    }

    /// Lets go of the table, whose rows can be millions, off the UI thread, and cancels the work on it.
    pub(crate) fn release(self, app: &mut App) {
        let Self { content, rows, selection, .. } = self;
        drop_in_background((content, rows, selection), app);
    }

    /// Returns what the rows are.
    pub(crate) const fn kind(&self) -> TableKind {
        self.content.kind()
    }

    /// Returns what it is about.
    pub(crate) const fn content(&self) -> &TableContent {
        &self.content
    }

    /// Returns the rows as they were worked out last.
    pub(crate) const fn rows(&self) -> &TableRows {
        &self.rows
    }

    /// Returns the number that differs each time the rows do.
    pub(crate) const fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns the text of the filter.
    pub(crate) fn filter(&self) -> &str {
        self.filter.text()
    }

    /// Returns what it is sorted by.
    pub(crate) const fn sorting(&self) -> ColumnSorting {
        self.sorting
    }

    /// Returns the selected row.
    pub(crate) const fn selection(&self) -> &ListSelection<TableRows> {
        &self.selection
    }

    /// Returns the selected row, if it is among the rows.
    pub(crate) fn selected(&self) -> Option<RowKey> {
        self.selection.current_selected(&self.rows)
    }

    /// Gives it other content of the same kind.
    pub(crate) fn set_content(&mut self, content: TableContent) {
        self.content = content;
    }

    /// Filters it by `text`.
    pub(crate) fn set_filter(&mut self, text: &str) {
        self.filter = NameFilter::new(text);
    }

    /// Sorts it by `sorting`.
    pub(crate) const fn set_sorting(&mut self, sorting: ColumnSorting) {
        self.sorting = sorting;
    }

    /// Selects the row `key`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row.
    pub(crate) fn select(&mut self, key: RowKey, app: &mut App) -> Result<(), String> {
        if self.rows.position(key).is_none() {
            return Err(format!("The table has no row {}.", key.text()));
        }
        drop_in_background(self.selection.select(&self.rows, key, SelectionChange::Only), app);
        Ok(())
    }

    /// Cancels the work on other rows and returns what is to be worked out now.
    pub(crate) fn request(&mut self) -> ArrangementRequest {
        self.work = None;
        ArrangementRequest { content: self.content.clone(), filter: self.filter.clone(), sorting: self.sorting, progress: Arc::default() }
    }

    /// Takes note of the `task` that waits for the rows of `request`.
    pub(crate) fn begin(&mut self, progress: Arc<AnalysisProgress>, task: Task<()>) {
        (self.work, self.problem) = (Some(Arranging { progress, _task: task }), None);
    }

    /// Takes note that the rows could not be worked out because of `error`. Those from before are of something else, so they go.
    pub(crate) fn fail(&mut self, error: &MemoryQueryError, revision: u64, app: &mut App) {
        self.finish(TableRows::none(), revision, app);
        self.problem = Some(sentence(error));
    }

    /// Takes the rows that were worked out, as those with the number `revision`, which no table of the document had before.
    pub(crate) fn finish(&mut self, rows: TableRows, revision: u64, app: &mut App) {
        let old = mem::replace(&mut self.rows, rows);
        self.has_rows = true;
        self.revision = revision;
        self.work = None;
        drop_in_background(old, app);
    }

    /// Returns whether other rows are being worked out.
    pub(crate) const fn is_arranging(&self) -> bool {
        self.work.is_some()
    }

    /// Returns the text in place of rows when there are none.
    pub(crate) fn message(&self) -> Option<&str> {
        if self.rows.found_count() > 0 {
            return None;
        }
        if self.problem.is_some() {
            return self.problem.as_deref();
        }
        if !self.has_rows {
            return Some("The rows are being worked out...");
        }
        Some(match (self.filter.is_empty(), self.kind()) {
            (false, _) => "Nothing matches the filter.",
            (true, TableKind::Programs) => "No .NET program was found that Rustide can attach to.",
            (true, TableKind::Types | TableKind::Comparison) => "There are no objects.",
            (true, TableKind::Objects) => "There are no objects of this type.",
        })
    }

    /// Returns what a person sees of it without its rows (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        json!({
            "kind": self.kind().name(),
            "columns": self.kind().columns().iter().map(|column| column.id()).collect::<Vec<_>>(),
            "filter": self.filter.text(),
            "sorting": { "column": self.sorting.column, "direction": self.sorting.direction.name() },
            "isArranging": self.is_arranging(),
            "message": self.message(),
        })
    }
}

impl ArrangementRequest {
    /// Returns the way to cancel it.
    pub(crate) fn progress(&self) -> Arc<AnalysisProgress> {
        Arc::clone(&self.progress)
    }
}

#[cfg(test)]
#[path = "../tests/unit/shown_table.rs"]
mod tests;
