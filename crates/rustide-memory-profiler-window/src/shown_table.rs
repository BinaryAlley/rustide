//! The [`ShownTable`] type.

use std::{mem, sync::Arc};

use gpui::App;
use rustide_heap_snapshot::AnalysisProgress;
use rustide_user_interface::{ColumnSorting, ListRows as _, ListSelection, SelectionChange, drop_in_background};
use rustide_workspace::{KeptHeap, MemoryQueryError};
use serde_json::{Value, json};

use crate::{
    background_work::BackgroundWork,
    dominator_rows::DominatorChange,
    name_filter::NameFilter,
    profiled_session::sentence,
    row_filter::{KindMode, RowFilter, TypeKind},
    table_content::TableContent,
    table_kind::TableKind,
    table_rows::{RowKey, TableRows},
    type_groups::TypeGrouping,
};

/// What is said when nothing was found and the texts were not looked through, because of MEMPROF-144.
const TEXTS_LEFT_OUT: &str =
    "Nothing matches the filter. An AI agent that may not read the texts of strings has set it, so these were not looked through. Type it again to do that.";

/// One of the tables of a document, with what the user has set in it. Its rows are worked out in the background; until then the old ones stay (MEMPROF-130).
#[derive(Debug)]
pub(crate) struct ShownTable {
    /// What it is about.
    content: TableContent,
    /// The filter.
    filter: RowFilter,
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
    work: Option<BackgroundWork>,
    /// Why the rows could not be worked out, if they could not.
    problem: Option<String>,
}

/// Rows to work out in the background.
#[derive(Debug)]
pub(crate) struct ArrangementRequest {
    /// What the table is about.
    content: TableContent,
    /// The filter.
    filter: RowFilter,
    /// What the rows are sorted by.
    sorting: ColumnSorting,
    /// The way to cancel it.
    progress: Arc<AnalysisProgress>,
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
        Self { content, filter: RowFilter::default(), sorting, rows: TableRows::none(), has_rows: false, selection, revision: 0, work: None, problem: None }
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
        self.filter.text.text()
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

    /// Filters it by `text`. The texts of strings are looked through too when it has any and whoever does this `may_read` them (MEMPROF-144).
    pub(crate) fn set_filter(&mut self, text: &str, may_read: bool) {
        self.filter.text = NameFilter::new(text);
        self.filter.texts.looks_in_texts = may_read && self.has_texts();
    }

    /// Returns whether its rows are objects among which can be strings with their texts, so that the filter finds these too (MEMPROF-062).
    pub(crate) fn has_texts(&self) -> bool {
        // The steps of a path are all shown whatever the filter is.
        let is_of_objects = matches!(self.kind(), TableKind::Objects | TableKind::RefersTo | TableKind::ReferredToBy | TableKind::MergedPaths);
        is_of_objects && self.content.heap().is_some_and(KeptHeap::has_contents)
    }

    /// Returns whether the filter is a regular expression.
    pub(crate) const fn is_expression(&self) -> bool {
        self.filter.texts.is_expression
    }

    /// Makes the filter a regular expression or takes that back, for somebody who `may_read` the texts of strings.
    ///
    /// # Errors
    ///
    /// Returns that it has no texts.
    pub(crate) fn toggle_expression(&mut self, may_read: bool) -> Result<(), String> {
        self.check_has_texts()?;
        self.filter.texts.is_expression = !self.filter.texts.is_expression;
        self.filter.texts.looks_in_texts = may_read;
        Ok(())
    }

    /// Checks that a regular expression can be used in it.
    ///
    /// # Errors
    ///
    /// Returns that it has no texts.
    pub(crate) fn check_has_texts(&self) -> Result<(), String> {
        let missing = "Regular expressions are only for tables of objects in a snapshot with contents.";
        if self.has_texts() { Ok(()) } else { Err(missing.to_owned()) }
    }

    /// Returns whether what is known of its rows tells something of the texts of strings (MEMPROF-144). The rows can still be those of the filter before.
    pub(crate) fn tells_texts(&self) -> bool {
        self.filter.tells_texts() || self.rows.tells_texts()
    }

    /// Returns what the menu beside the filter does with `kind`.
    pub(crate) fn kind_mode(&self, kind: TypeKind) -> Option<KindMode> {
        self.filter.kinds.mode_of(kind)
    }

    /// Lists only the types of `kind` or leaves them out, as `mode` says, or takes that back.
    pub(crate) fn toggle_kind(&mut self, kind: TypeKind, mode: KindMode) {
        self.filter.kinds = self.filter.kinds.with_toggled(kind, mode);
    }

    /// Returns how its types are grouped.
    pub(crate) const fn grouping(&self) -> Option<TypeGrouping> {
        if let TableContent::Types(list) = &self.content { Some(list.grouping) } else { None }
    }

    /// Groups its types by `grouping`.
    ///
    /// # Errors
    ///
    /// Returns that it has none.
    pub(crate) fn set_grouping(&mut self, grouping: TypeGrouping) -> Result<(), String> {
        let TableContent::Types(list) = &mut self.content else { return Err("The table in view has no types that can be grouped.".to_owned()) };
        list.grouping = grouping;
        list.groups = None;
        Ok(())
    }

    /// Opens or closes the row `key` of a tree when the rows are worked out next.
    ///
    /// # Errors
    ///
    /// Returns that it has no rows below it.
    pub(crate) fn toggle_row(&mut self, key: RowKey) -> Result<(), String> {
        self.content.toggle(key)
    }

    /// Changes the dominators by `change` when the rows are worked out next.
    ///
    /// # Errors
    ///
    /// Returns that it has none.
    pub(crate) fn change_dominators(&mut self, change: DominatorChange) -> Result<(), String> {
        let TableContent::Dominators(rows) = &mut self.content else { return Err("Dominators is not in view.".to_owned()) };
        rows.change(change);
        Ok(())
    }

    /// Returns whether its rows were worked out.
    pub(crate) const fn has_rows(&self) -> bool {
        self.has_rows
    }

    /// Goes on to the next path when the rows are worked out next, or back to the one before.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn move_path(&mut self, is_forward: bool) -> Result<(), String> {
        let TableContent::Path(steps) = &mut self.content else { return Err("No path is in view.".to_owned()) };
        let place = if is_forward { steps.place.checked_add(1) } else { steps.place.checked_sub(1) };
        let found = place.filter(|other| steps.path_count().is_some_and(|count| *other < count));
        steps.place = found.ok_or("There is no other path in this direction.")?;
        Ok(())
    }

    /// Returns whether rows have to be worked out before it can be shown.
    pub(crate) const fn needs_rows(&self) -> bool {
        !self.has_rows && self.work.is_none()
    }

    /// Lets go of its rows while it is not to be seen, because they can be millions.
    pub(crate) fn forget_rows(&mut self, app: &mut App) {
        self.work = None;
        self.has_rows = false;
        drop_in_background(mem::replace(&mut self.rows, TableRows::none()), app);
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

    /// Takes note of the `work` on the rows of [`Self::request`].
    pub(crate) fn begin(&mut self, work: BackgroundWork) {
        (self.work, self.problem) = (Some(work), None);
    }

    /// Takes note that the rows could not be worked out because of `error`. Those from before are of something else, so they go.
    pub(crate) fn fail(&mut self, error: &MemoryQueryError, revision: u64, app: &mut App) {
        self.replace_rows(TableRows::none(), revision, app);
        self.problem = Some(sentence(error));
    }

    /// Takes the rows that were worked out, as those with the number `revision`, which no table of the document had before.
    pub(crate) fn finish(&mut self, rows: TableRows, revision: u64, app: &mut App) {
        // What was worked out for them is not worked out again when they are only sorted.
        self.content = rows.content().clone();
        self.replace_rows(rows, revision, app);
        let wanted = if let TableContent::Dominators(tree) = &mut self.content { tree.take_wanted() } else { None };
        if let Some(Err(reason)) = wanted.map(|number| self.select(RowKey::Node(number), app)) {
            // The filter leaves it out.
            tracing::debug!(%reason, "a row of the dominators could not be selected");
        }
    }

    /// Puts `rows` with the number `revision` in the place of those before.
    fn replace_rows(&mut self, rows: TableRows, revision: u64, app: &mut App) {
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
        if let Some(problem) = self.rows.problem() {
            return Some(problem);
        }
        if self.has_texts() && !self.filter.text.is_empty() && !self.filter.texts.looks_in_texts {
            return Some(TEXTS_LEFT_OUT);
        }
        Some(match (self.filter.is_empty(), self.kind()) {
            (false, _) => "Nothing matches the filter.",
            (true, TableKind::Programs) => "No .NET program was found that Rustide can attach to.",
            (true, TableKind::Dominators) => "No root holds any of these objects.",
            (true, TableKind::Types | TableKind::Comparison | TableKind::ComparedObjects | TableKind::Similar) => "There are no objects.",
            (true, TableKind::Objects) => "There are no objects of this type.",
            (true, TableKind::Generations) => "The runtime did not tell the parts of the heap.",
            (true, TableKind::RefersTo) => "The object refers to no other.",
            (true, TableKind::ReferredToBy) => "No other object refers to this one.",
            (true, TableKind::PathSteps | TableKind::MergedPaths) => "No root holds the object.",
        })
    }

    /// Returns what a person sees of it without its rows and its columns, which the list knows (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        json!({
            "kind": self.kind().name(),
            "filter": self.filter.text.text(),
            "isExpression": self.has_texts().then_some(self.is_expression()),
            "looksInTexts": self.has_texts().then_some(self.filter.texts.looks_in_texts),
            "kinds": self.filter.kinds.state(),
            "grouping": self.grouping().map(TypeGrouping::name),
            "sorting": self.kind().is_sortable().then(|| json!({ "column": self.sorting.column, "direction": self.sorting.direction.name() })),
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
