//! What is shown of the results: the files, the text and the groups that the user chose (FINDFILES-072).

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui::{AppContext as _, Context, Task};
use rustide_user_interface::{SettingsRegistry, drop_in_background};

use crate::{
    file_filter::FileFilter,
    grouping::{GROUP_BY_SETTING, Grouping},
    result_filters::ResultFilters,
    result_rows::ResultRows,
    result_set::ResultSet,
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

    /// Returns whether any result may be hidden.
    pub(crate) fn has_filters(&self) -> bool {
        self.filters.is_active()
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

    /// Follows the setting with the groups.
    pub(crate) fn follow_grouping(&mut self, context: &mut Context<'_, Self>) {
        let grouping = SettingsRegistry::get(context, &GROUP_BY_SETTING);
        if self.grouping != grouping {
            self.grouping = grouping;
            self.show_anew(context);
        }
    }

    /// Returns which groups the results stand in.
    pub(crate) const fn grouping(&self) -> Grouping {
        self.grouping
    }

    /// Shows those of the results that fit the filters, in the groups that the user chose. What is shown stays until that is known.
    fn show_anew(&mut self, context: &mut Context<'_, Self>) {
        self.showing = None;
        self.show(self.results.rows().with_nothing_shown(self.grouping), context);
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
