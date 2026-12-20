//! What is shown of the results: the files, the text and the groups that the user chose (FINDFILES-072).

use std::{
    mem,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{AppContext as _, Context, Task};
use rustide_user_interface::{ColumnSorting, SettingsRegistry, drop_in_background};

use crate::{
    background_outcome::BackgroundOutcome,
    column_filters::{ColumnFilters, FilteredColumn},
    file_filter::FileFilter,
    grouping::{GROUP_BY_SETTING, Grouping, LIST_VIEW_SETTING},
    result_columns::{COLUMN, LINE},
    result_rows::{MOST_FILES_AT_ONCE, ResultRows},
    result_set::ResultSet,
    row_order::RowOrder,
};

/// How long the rows rest, after they were all made anew in the background for results that came, before that happens again while the search runs. It leaves
/// the processors to the search, and the user something that stands still.
const REST: Duration = Duration::from_millis(100);

/// The work that finds out which results are shown, while it goes on in the background. It ends when this is dropped.
#[derive(Debug)]
pub(crate) struct ShowingResults {
    /// Whether the outcome is there, and only the pause after it goes on.
    is_resting: bool,
    /// Set when nobody needs the outcome any more.
    is_stopped: Arc<AtomicBool>,
    /// The outcome.
    found: BackgroundOutcome<ResultRows>,
    /// Takes the outcome over.
    _going: Task<()>,
}

/// Hiding all values of a column while that goes on in the background. It ends when this is dropped.
#[derive(Debug)]
pub(crate) struct HidingResults {
    /// The column.
    column: FilteredColumn,
    /// The outcome.
    filtered: BackgroundOutcome<ColumnFilters>,
    /// Takes the outcome over.
    _going: Task<()>,
}

impl Drop for ShowingResults {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

impl ResultSet {
    /// Shows only the results in the files that `filter` names.
    pub(crate) fn filter_files(&mut self, filter: FileFilter, context: &mut Context<'_, Self>) {
        let files = filter.files(self.places.documents().read(context), context);
        if self.filters.set_files(filter, files) {
            self.show_anew(context);
        }
        context.notify();
    }

    /// Shows only the results with `text` in their line or path, or all when it is empty.
    ///
    /// # Errors
    ///
    /// Returns that the text is too long.
    pub(crate) fn filter_by_text(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.filters.text() != text {
            self.filters.set_text(text)?;
            self.show_anew(context);
        }
        Ok(())
    }

    /// Shows all results again. The groups stay.
    pub(crate) fn clear_filters(&mut self, context: &mut Context<'_, Self>) {
        if self.stop_hiding(context).is_some() || self.filters.is_active() {
            drop_in_background(mem::take(&mut self.filters), context);
            self.show_anew(context);
        }
    }

    /// Shows or hides the results whose `column` has the value `value`, or all of them without one (FINDFILES-089). Hiding all of very many files goes on in
    /// the background, and they stay until that is done.
    ///
    /// # Errors
    ///
    /// Returns that no result has the value.
    pub(crate) fn filter_column(&mut self, column: FilteredColumn, value: Option<&str>, is_shown: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let was_hiding = self.finish_hiding(context);
        let rows = self.results.rows();
        let is_changed = match (value, is_shown) {
            (Some(name), _) => self.filters.columns_mut().set_shown(column, name, is_shown, rows),
            (None, true) => {
                // Very many hidden values take a while to be given back.
                let before = self.filters.columns().clone();
                let is_changed = self.filters.columns_mut().show_all(column);
                drop_in_background(before, context);
                Ok(is_changed)
            }
            (None, false) if rows.file_count() > MOST_FILES_AT_ONCE => {
                self.hide_later(column, context);
                Ok(false)
            }
            (None, false) => {
                self.filters.columns_mut().hide_all(column, rows);
                Ok(true)
            }
        };
        if was_hiding || is_changed == Ok(true) {
            self.show_anew(context);
        }
        is_changed.map(|_| ())
    }

    /// Hides all results by `column` once their values were gone through in the background.
    fn hide_later(&mut self, column: FilteredColumn, context: &mut Context<'_, Self>) {
        let (mut columns, rows) = (self.filters.columns().clone(), self.results.rows().clone());
        let filtered = BackgroundOutcome::new();
        let (outcome, taken) = (filtered.clone(), filtered.clone());
        let going_through = context.background_spawn(async move {
            columns.hide_all(column, &rows);
            outcome.set(columns);
        });
        let going = context.spawn(async move |set, task_context| {
            going_through.await;
            let hidden = set.update(task_context, |this, update_context| {
                this.hiding = None;
                if let Some(hidden_columns) = taken.take() {
                    *this.filters.columns_mut() = hidden_columns;
                    this.show_anew(update_context);
                }
            });
            if hidden.is_err() {
                tracing::debug!("the results were gone before they were hidden");
            }
        });
        self.hiding = Some(HidingResults { column, filtered, _going: going });
    }

    /// Hides at once what [`Self::hide_later`] still goes through, because something else builds on it. Returns whether there was anything.
    pub(crate) fn finish_hiding(&mut self, context: &mut Context<'_, Self>) -> bool {
        let Some(column) = self.stop_hiding(context) else { return false };
        self.filters.columns_mut().hide_all(column, self.results.rows());
        true
    }

    /// Ends what [`Self::hide_later`] began, and returns the column if it has not ended before.
    pub(crate) fn stop_hiding(&mut self, context: &mut Context<'_, Self>) -> Option<FilteredColumn> {
        let hiding = self.hiding.take()?;
        drop_in_background(hiding.filtered.take(), context);
        Some(hiding.column)
    }

    /// Ends finding out which results are shown, if that goes on.
    pub(crate) fn stop_showing(&mut self, context: &mut Context<'_, Self>) {
        if let Some(showing) = self.showing.take() {
            drop_in_background(showing.found.take(), context);
        }
    }

    /// Returns whether there is something for Clear All Filters: a text in the search box alone is not (FINDFILES-072).
    pub(crate) fn has_filters_to_clear(&self) -> bool {
        self.hiding.is_some() || self.filters.has_more_than_text()
    }

    /// Returns whether a selected result is shown.
    pub(crate) fn has_selected_result(&self) -> bool {
        let rows = self.results.rows();
        if rows.shown_count() < self.selection.count() {
            rows.shown_keys().any(|key| self.selection.contains(key))
        } else {
            self.selection.keys().any(|key| rows.is_shown_result(key))
        }
    }

    /// Follows the documents while results are filtered by them: another one became the active one, or one was opened, closed, changed or saved.
    pub(crate) fn follow_documents(&mut self, context: &mut Context<'_, Self>) {
        let filter = self.filters.files();
        if filter != FileFilter::AllFiles {
            let files = filter.files(self.places.documents().read(context), context);
            if self.filters.set_files(filter, files) {
                self.show_anew(context);
            }
        }
    }

    /// Follows the settings with the groups and with List View.
    pub(crate) fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let before = (self.grouping, self.is_list_view, self.order());
        self.grouping = SettingsRegistry::get(context, &GROUP_BY_SETTING);
        self.is_list_view = SettingsRegistry::get(context, &LIST_VIEW_SETTING);
        for grouping in [before.0, self.grouping] {
            if self.is_open && !self.offered_groupings().contains(&grouping) {
                self.used_groupings.push(grouping);
            }
        }
        if before.2 != self.order() {
            self.show_anew(context);
        } else if before != (self.grouping, self.is_list_view, before.2) {
            context.notify();
        }
    }

    /// Sorts the results inside of their groups by `sorting`, or puts them back into the order of the search (FINDFILES-090).
    pub(crate) fn sort(&mut self, sorting: Option<ColumnSorting>, context: &mut Context<'_, Self>) {
        self.sorting = sorting;
        self.follow_places(context);
        context.notify();
    }

    /// Sorts the results again after edits gave them other places, if they are sorted by these.
    pub(crate) fn follow_moved_places(&mut self, context: &mut Context<'_, Self>) {
        if self.order().sorting.is_some_and(|sorting| [LINE, COLUMN].contains(&sorting.column)) {
            self.show_anew(context);
        }
    }

    /// Returns which groups the user chose for the results.
    pub(crate) const fn grouping(&self) -> Grouping {
        self.grouping
    }

    /// Returns the groupings that the box in the toolbar offers: those that are always there, and the others that were used in this window, once each
    /// (FINDFILES-088).
    pub(crate) fn offered_groupings(&self) -> Vec<Grouping> {
        Grouping::ALWAYS_OFFERED.into_iter().chain(self.used_groupings.iter().copied()).collect()
    }

    /// Puts the results in the order that is right for the places that are searched now and for what the user chose.
    pub(crate) fn follow_places(&mut self, context: &mut Context<'_, Self>) {
        if self.results.rows().order() != self.order() {
            self.show_anew(context);
        }
    }

    /// Returns how the rows are to be put together: as text in List View (FINDFILES-036), without groups while some results are from a tool window, which lie
    /// in no file (QUICKFIND-036), and otherwise in the groups that the user chose.
    pub(crate) fn order(&self) -> RowOrder {
        if self.is_list_view {
            RowOrder::TEXT
        } else if self.searched_tool_windows().next().is_some() {
            RowOrder::table(Grouping::NONE).sorted_by(self.sorting)
        } else {
            RowOrder::table(self.grouping).sorted_by(self.sorting)
        }
    }

    /// Returns whether the rows that are shown are plain text. While very many results are taken out of their groups, the list stays as it was.
    pub(crate) const fn is_shown_as_text(&self) -> bool {
        self.results.rows().order().is_text
    }

    /// Shows those of the results that fit the filters, in the groups that the user chose. What is shown stays until that is known.
    fn show_anew(&mut self, context: &mut Context<'_, Self>) {
        self.stop_showing(context);
        self.show(self.results.rows().with_nothing_shown(self.order()), context);
        context.notify();
    }

    /// Shows those of the results that came since the last time, too. Call it after results were added.
    pub(crate) fn show_added(&mut self, context: &mut Context<'_, Self>) {
        let is_free = self.showing.as_ref().is_none_or(|showing| showing.is_resting && !self.is_running());
        if is_free && self.results.rows().has_rest() {
            self.showing = None;
            self.show(self.results.rows().clone(), context);
        }
    }

    /// Looks at those results that `rows` do not show yet, at once or in the background when they are many, and shows `rows` then.
    fn show(&mut self, mut rows: ResultRows, context: &mut Context<'_, Self>) {
        let is_stopped = Arc::new(AtomicBool::new(false));
        if rows.is_rest_small(&self.filters) {
            rows.show_rest(&self.filters, &is_stopped);
            drop_in_background(self.results.show_as(rows), context);
            return;
        }
        let (filters, stop) = (self.filters.clone(), Arc::clone(&is_stopped));
        let found = BackgroundOutcome::new();
        let (outcome, taken) = (found.clone(), found.clone());
        let looking = context.background_spawn(async move {
            rows.show_rest(&filters, &stop);
            outcome.set(rows);
        });
        let going = context.spawn(async move |service, task_context| {
            looking.await;
            let shown = service.update(task_context, |this, update_context| {
                if let Some(shown_rows) = taken.take() {
                    drop_in_background(this.results.show_as(shown_rows), update_context);
                    update_context.notify();
                }
                let rests = this.is_running() && !this.results.rows().order().is_of_the_search();
                if let Some(showing) = &mut this.showing {
                    showing.is_resting = rests;
                }
                rests
            });
            if matches!(shown, Ok(true)) {
                task_context.background_executor().timer(REST).await;
            }
            let goes_on = service.update(task_context, |this, update_context| {
                this.showing = None;
                this.show_added(update_context);
                // The line that says that something goes on may have to go now.
                update_context.notify();
            });
            if goes_on.is_err() {
                tracing::debug!("the results were gone before they were filtered");
            }
        });
        self.showing = Some(ShowingResults { is_resting: false, is_stopped, found, _going: going });
    }
}
