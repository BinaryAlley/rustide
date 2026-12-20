//! What is shown of the results: the files, the text and the groups that the user chose (FINDFILES-072).

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui::{AppContext as _, Context, Task};
use rustide_user_interface::{SettingsRegistry, drop_in_background};

use crate::{
    column_filters::FilteredColumn,
    file_filter::FileFilter,
    grouping::{GROUP_BY_SETTING, Grouping, LIST_VIEW_SETTING},
    result_filters::ResultFilters,
    result_rows::ResultRows,
    result_set::ResultSet,
    row_order::RowOrder,
};

/// The work that finds out which results are shown, while it goes on in the background. It ends when this is dropped.
#[derive(Debug)]
pub(crate) struct ShowingResults {
    /// Set when nobody needs the outcome any more.
    is_stopped: Arc<AtomicBool>,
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
        if self.filters.is_active() {
            self.filters = ResultFilters::default();
            self.show_anew(context);
        }
    }

    /// Shows or hides the results whose `column` has the value `value`, or all of them without one (FINDFILES-089).
    ///
    /// # Errors
    ///
    /// Returns that no result has the value.
    pub(crate) fn filter_column(&mut self, column: FilteredColumn, value: Option<&str>, is_shown: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.filters.columns_mut().set_shown(column, value, is_shown, self.results.rows())? {
            self.show_anew(context);
        }
        Ok(())
    }

    /// Returns whether there is something for Clear All Filters: a text in the search box alone is not (FINDFILES-072).
    pub(crate) fn has_filters_to_clear(&self) -> bool {
        self.filters.has_more_than_text()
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

    /// Returns which groups the user chose for the results.
    pub(crate) const fn grouping(&self) -> Grouping {
        self.grouping
    }

    /// Returns the groupings that the box in the toolbar offers: those that are always there, and the others that were used in this window, once each
    /// (FINDFILES-088).
    pub(crate) fn offered_groupings(&self) -> Vec<Grouping> {
        Grouping::ALWAYS_OFFERED.into_iter().chain(self.used_groupings.iter().copied()).collect()
    }

    /// Puts the results in the groups that are right for the places that are searched now.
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
            RowOrder::table(Grouping::NONE)
        } else {
            RowOrder::table(self.grouping)
        }
    }

    /// Returns whether the rows that are shown are plain text. While very many results are taken out of their groups, the list stays as it was.
    pub(crate) const fn is_shown_as_text(&self) -> bool {
        self.results.rows().order().is_text
    }

    /// Shows those of the results that fit the filters, in the groups that the user chose. What is shown stays until that is known.
    fn show_anew(&mut self, context: &mut Context<'_, Self>) {
        self.showing = None;
        self.show(self.results.rows().with_nothing_shown(self.order()), context);
        context.notify();
    }

    /// Shows those of the results that came since the last time, too. Call it after results were added.
    pub(crate) fn show_added(&mut self, context: &mut Context<'_, Self>) {
        if self.showing.is_none() && self.results.rows().has_rest() {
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
        let looking = context.background_spawn(async move {
            rows.show_rest(&filters, &stop);
            rows
        });
        let going = context.spawn(async move |service, task_context| {
            let found = looking.await;
            let shown = service.update(task_context, |this, update_context| {
                drop_in_background(this.results.show_as(found), update_context);
                this.showing = None;
                this.show_added(update_context);
                update_context.notify();
            });
            if shown.is_err() {
                tracing::debug!("the results were gone before they were filtered");
            }
        });
        self.showing = Some(ShowingResults { is_stopped, _going: going });
    }
}
