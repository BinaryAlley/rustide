//! The [`ColumnFilterList`] type: the open list of the values of a column (FINDFILES-086, FINDFILES-089).

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task, Window, point, px};
use rustide_commands::CommandArguments;
use rustide_user_interface::{CommandDispatcher, FilterValue, ValueFilterEvent, ValueFilterList};
use serde_json::{Value, json};

use crate::{
    column_filters::{ColumnFilters, FilteredColumn},
    result_rows::MOST_FILES_AT_ONCE,
    results_window::ResultsWindow,
    window_commands::FILTER_COLUMN,
};

/// What the rows of the list are called in debug selectors.
const ROWS: &str = "find-results-filter-row";

/// The list with the values of a column in a window with results, from when the user asks for it until it closes.
#[derive(Debug)]
pub(crate) struct ColumnFilterList {
    /// The column.
    column: FilteredColumn,
    /// What the values were worked out from last, or `None` before that.
    seen: Option<SeenResults>,
    /// The values, once they are known.
    values: Option<Rc<[FilterValue]>>,
    /// Works the values out while that takes long.
    looking: Option<Task<()>>,
    /// The list, once it was drawn, and what it tells.
    popup: Option<(Entity<ValueFilterList>, Subscription)>,
}

/// The results and filters that the values of a column follow from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SeenResults {
    /// The search that found the results.
    operation: Option<u64>,
    /// How many files with results there were. A search only adds to them.
    file_count: usize,
    /// What was not shown.
    filters: ColumnFilters,
}

impl ColumnFilterList {
    /// Creates the list for `column`, which has no values yet.
    const fn new(column: FilteredColumn) -> Self {
        Self { column, seen: None, values: None, looking: None, popup: None }
    }

    /// Returns whether the user sees the list.
    pub(crate) const fn is_open(&self) -> bool {
        self.popup.is_some()
    }

    /// Returns the list to draw it.
    pub(crate) fn popup(&self) -> Option<Entity<ValueFilterList>> {
        self.popup.as_ref().map(|(popup, _)| popup.clone())
    }

    /// Returns the list as state: its column, and its rows on the screen.
    pub(crate) fn state(&self, app: &App) -> Option<Value> {
        let (popup, _) = self.popup.as_ref()?;
        Some(json!({ "column": self.column.id(), "rows": popup.read(app).rows_state(app) }))
    }
}

impl ResultsWindow {
    /// Opens the list with the values of `column` in place of one that is open, as soon as they are known.
    pub(crate) fn open_column_filter(&mut self, column: FilteredColumn, context: &mut Context<'_, Self>) {
        self.column_filter = Some(ColumnFilterList::new(column));
        self.update_filter_values(context);
        context.notify();
    }

    /// Makes the open list follow the results and the filters. The values of many files are worked out in the background.
    pub(crate) fn update_filter_values(&mut self, context: &mut Context<'_, Self>) {
        let set = self.set.read(context);
        let rows = set.results.rows();
        let seen = SeenResults {
            operation: set.search.as_ref().map(|search| search.operation),
            file_count: rows.file_count(),
            filters: set.filters.columns().clone(),
        };
        let Some(list) = self.column_filter.as_mut().filter(|list| list.looking.is_none() && list.seen.as_ref() != Some(&seen)) else { return };
        let (column, filters) = (list.column, seen.filters.clone());
        list.seen = Some(seen);
        if rows.file_count() <= MOST_FILES_AT_ONCE {
            let values = filters.values(column, rows);
            self.take_filter_values(values, context);
            return;
        }
        let rows = rows.clone();
        let looked_up = context.background_spawn(async move { filters.values(column, &rows) });
        list.looking = Some(context.spawn(async move |window, task_context| {
            let values = looked_up.await;
            let taken = window.update(task_context, |this, update_context| {
                if let Some(open) = &mut this.column_filter {
                    open.looking = None;
                }
                this.take_filter_values(values, update_context);
                // The results may have gone on meanwhile.
                this.update_filter_values(update_context);
            });
            if taken.is_err() {
                tracing::debug!("the window with results was gone before the values of a column were known");
            }
        }));
    }

    /// Shows `values` in the list.
    fn take_filter_values(&mut self, values: Vec<FilterValue>, context: &mut Context<'_, Self>) {
        let Some(list) = &mut self.column_filter else { return };
        let is_filtered = list.seen.as_ref().is_some_and(|seen| seen.filters.is_filtered(list.column));
        let shown: Rc<[FilterValue]> = values.into();
        list.values = Some(Rc::clone(&shown));
        if let Some((popup, _)) = &list.popup {
            popup.update(context, |open, popup_context| open.set_values((shown, is_filtered), popup_context));
        }
        context.notify();
    }

    /// Puts the list below the heading of its column once its values are known. Call it when the window is drawn.
    pub(crate) fn place_column_filter(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(list) = self.column_filter.as_mut().filter(|list| list.popup.is_none()) else { return };
        let (Some(values), Some(seen)) = (list.values.clone(), list.seen.as_ref()) else { return };
        let heading = self.list.read(context).heading_bounds(list.column.id()).unwrap_or_default();
        let is_filtered = seen.filters.is_filtered(list.column);
        let popup = context
            .new(|popup_context| ValueFilterList::new(ROWS, (values, is_filtered), heading.bottom_left() - point(px(0.0), px(1.0)), window, popup_context));
        let subscription = context.subscribe_in(&popup, window, |this, _, event: &ValueFilterEvent, popup_window, popup_context| {
            this.handle_filter_event(event, popup_window, popup_context);
        });
        list.popup = Some((popup, subscription));
    }

    /// Does what the user did in the list, by the command for it. When the list closes, the heading of its column gets the focus.
    fn handle_filter_event(&mut self, event: &ValueFilterEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(column) = self.column_filter.as_ref().map(|list| list.column) else { return };
        let (value, is_shown) = match event {
            ValueFilterEvent::Cleared => (None, Some(true)),
            ValueFilterEvent::AllSwitched { is_shown } => (None, Some(*is_shown)),
            ValueFilterEvent::ValueSwitched { value, is_shown } => (Some(value.to_string()), Some(*is_shown)),
            ValueFilterEvent::Dismissed => (None, None),
        };
        if matches!(event, ValueFilterEvent::Cleared | ValueFilterEvent::Dismissed) {
            self.column_filter = None;
            window.focus(&self.focus_handle, context);
            self.list.update(context, |list, list_context| list.focus_heading(Some(column.id()), list_context));
            context.notify();
        }
        let Some(is_wanted) = is_shown else { return };
        self.become_used(context);
        context.defer(move |app| {
            let arguments = CommandArguments::default().with("column", column.id()).with("isShown", is_wanted.to_string());
            let arguments = match value {
                Some(text) => arguments.with("value", text),
                None => arguments,
            };
            let outcome = CommandDispatcher::run(FILTER_COLUMN, &arguments, app);
            tracing::debug!(?outcome, "filtering the results by a column");
        });
    }
}
