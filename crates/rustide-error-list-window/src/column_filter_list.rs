//! The [`ColumnFilterList`] type: the open list of the values of a column (ERRORLIST-020).

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task, Window, point, px};
use rustide_user_interface::{CommandDispatcher, ErrorColumn, FilterValue, SET_ERROR_COLUMN_FILTER, ValueFilterEvent, ValueFilterList};
use serde_json::{Value, json};

use crate::error_list_window::ErrorListWindow;

/// What the rows of the list are called in debug selectors.
const ROWS: &str = "error-list-filter-row";

/// The list with the values of a column, from when the user asks for it until it closes.
#[derive(Debug)]
pub(crate) struct ColumnFilterList {
    /// The column.
    column: ErrorColumn,
    /// The values, once they are known.
    values: Option<Rc<[FilterValue]>>,
    /// Works the values out.
    looking: Option<Task<()>>,
    /// The list, once it was drawn, and what it tells.
    popup: Option<(Entity<ValueFilterList>, Subscription)>,
}

impl ColumnFilterList {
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

impl ErrorListWindow {
    /// Opens the list with the values of the column `id` in place of one that is open, as soon as they are known.
    pub(crate) fn open_column_filter(&mut self, id: &str, context: &mut Context<'_, Self>) {
        let Some(column) = ErrorColumn::from_id(id) else { return };
        self.column_filter = Some(ColumnFilterList { column, values: None, looking: None, popup: None });
        self.update_filter_values(context);
    }

    /// Makes the open list follow the entries and the filters. The values are worked out in the background (ERRORLIST-040).
    pub(crate) fn update_filter_values(&mut self, context: &mut Context<'_, Self>) {
        let Some(list) = &mut self.column_filter else { return };
        let looked_up = self.service.read(context).filter_values(list.column, context);
        list.looking = Some(context.spawn(async move |window, task_context| {
            let values = looked_up.await;
            if window.update(task_context, |this, update_context| this.take_filter_values(values, update_context)).is_err() {
                tracing::debug!("the window of the Error List was gone before the values of a column were known");
            }
        }));
    }

    /// Shows `values` in the list.
    fn take_filter_values(&mut self, values: Vec<FilterValue>, context: &mut Context<'_, Self>) {
        let Some(list) = &mut self.column_filter else { return };
        list.looking = None;
        let shown: Rc<[FilterValue]> = values.into();
        list.values = Some(Rc::clone(&shown));
        let is_filtered = self.service.read(context).is_filtered(list.column);
        if let Some((popup, _)) = &list.popup {
            popup.update(context, |open, popup_context| open.set_values((shown, is_filtered), popup_context));
        }
        context.notify();
    }

    /// Puts the list below the heading of its column once its values are known. Call it when the window is drawn.
    pub(crate) fn place_column_filter(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(list) = self.column_filter.as_mut().filter(|list| list.popup.is_none()) else { return };
        let Some(values) = list.values.clone() else { return };
        let origin = self.list.read(context).heading_bounds(list.column.id()).unwrap_or_default().bottom_left() - point(px(0.0), px(1.0));
        let is_filtered = self.service.read(context).is_filtered(list.column);
        let popup = context.new(|popup_context| ValueFilterList::new(ROWS, (values, is_filtered), origin, window, popup_context));
        let subscription = context.subscribe_in(&popup, window, |this, _, event: &ValueFilterEvent, popup_window, popup_context| {
            this.handle_filter_event(event, popup_window, popup_context);
        });
        list.popup = Some((popup, subscription));
    }

    /// Does what the user did in the list, by the command for it. When the list closes, the heading of its column gets the focus.
    fn handle_filter_event(&mut self, event: &ValueFilterEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(column) = self.column_filter.as_ref().map(|list| list.column) else { return };
        if event.is_closing() {
            self.column_filter = None;
            window.focus(&self.focus_handle, context);
            self.list.update(context, |list, list_context| list.focus_heading(Some(column.id()), list_context));
            context.notify();
        }
        let Some(arguments) = event.arguments(column.id()) else { return };
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(SET_ERROR_COLUMN_FILTER, &arguments, app);
            tracing::debug!(?outcome, "filtering the Error List by a column");
        });
    }
}
