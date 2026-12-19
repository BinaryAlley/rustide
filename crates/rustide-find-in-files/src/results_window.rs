//! The [`ResultsWindow`] type: the window with the results (FINDFILES-030 to FINDFILES-035).

use std::{ops::Range, rc::Rc};

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, uniform_list,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, CommandDispatcher, DockingService, ListRows as _, NavigationService, SelectionChange, ToolWindowNavigation,
    to_color, to_pixels, tool_window_toolbar, toolbar_state,
};
use serde_json::{Value, json};

use crate::{
    FIND_RESULTS_WINDOW, FindInFiles,
    find_commands::{FIND_KEY_CONTEXT, GO_TO_RESULT},
    replaced_files::{ReplacedFiles, UnwrittenFile},
    result_columns::{group_text, result_content, shown_code},
    result_row_key::ResultRowKey,
    result_rows::{ResultRowContent, ResultRows},
    results_toolbar::{description, summary, toolbar_items},
    window_commands::RESULTS_KEY_CONTEXT,
};

/// The most files that a replacement could not change that show at once. One scrolls to the others.
const MOST_UNWRITTEN_ROWS: usize = 5;

/// The window with the results: the toolbar, a line that repeats the search, the list, and a line with the numbers. The results and what is selected among them
/// belong to [`FindInFiles`].
#[derive(Debug)]
pub(crate) struct ResultsWindow {
    /// Find in Files.
    service: Entity<FindInFiles>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<ResultRows>>,
    /// The row that was selected last when the list was refreshed, to show it once another is.
    current: Option<ResultRowKey>,
    /// The search whose results the list shows.
    operation: Option<u64>,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The subscriptions to the results and the list control.
    _subscriptions: [Subscription; 2],
}

impl ResultsWindow {
    /// Creates the window that shows the results of `service`.
    pub(crate) fn new(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let theme = ActiveTheme::of(context);
        let (columns, row_height) = (result_content(&theme.metrics), theme.metrics.find_results_row_height);
        let rows = service.read(context).results.rows().clone();
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let list =
            context.new(|_| ColumnList::new("find-results", columns, rows, move |app| &selecting.read(app).selection, list_focus).with_row_height(row_height));
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&list, |_, _, event: &ColumnListEvent<ResultRowKey>, list_context| handle_list_event(*event, list_context)),
        ];
        Self { service: service.clone(), docking: docking.clone(), list, current: None, operation: None, focus_handle, _subscriptions: subscriptions }
    }

    /// Returns how the window `window` takes part in the navigation history: with the row selected last (NAVHIST-024).
    pub(crate) fn navigation(window: &Entity<Self>) -> ToolWindowNavigation {
        let (selected, selecting) = (window.clone(), window.clone());
        ToolWindowNavigation {
            selected_item: Rc::new(move |reader_app| {
                let service = selected.read(reader_app).service.read(reader_app);
                service.selection.current_selected(service.results.rows()).map(|key| key.to_string())
            }),
            select_item: Rc::new(move |item, select_app| {
                let key = ResultRowKey::from_text(item).ok_or_else(|| format!("{item} is not a row of the results"))?;
                let service = selecting.read(select_app).service.clone();
                if service.read(select_app).results.rows().position(key).is_some() {
                    FindInFiles::select(&service, key, SelectionChange::Only, select_app);
                }
                Ok(())
            }),
        }
    }

    /// Shows the results as they are now, those of a new search from the top (FINDFILES-020), and the row selected last if that is another one than before
    /// (FINDFILES-035).
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let service = self.service.read(context);
        let rows = service.results.rows().clone();
        let current = service.selection.current(&rows);
        let is_moved = current != self.current;
        self.current = current;
        let operation = service.search.as_ref().map(|search| search.operation);
        let is_new_search = operation != self.operation;
        self.operation = operation;
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, None, list_context);
            if is_new_search {
                list.scroll_to_top(list_context);
            }
            if let Some(key) = current.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Passes a key pressed in the window, but not in a control of its toolbar, on to the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window) && self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Returns the list of the files that a replacement could not change, each with the reason, or `None` when there is none (FINDFILES-055).
    fn render_unwritten_files(&self, theme: &Theme, context: &Context<'_, Self>) -> Option<impl IntoElement + use<>> {
        let files = &self.service.read(context).results.replaced()?.unwritten_files;
        let (row_height, inset) = (to_pixels(theme.metrics.list_row_height), to_pixels(theme.metrics.list_cell_inset));
        let color = to_color(theme.colors.text_primary);
        let service = self.service.clone();
        let rows = move |range: Range<usize>, _: &mut Window, app: &mut App| -> Vec<Div> {
            let replaced = service.read(app).results.replaced();
            let shown = replaced.and_then(|known| known.unwritten_files.get(range)).unwrap_or_default();
            let text = |file: &UnwrittenFile| format!("Not changed: {}: {}", file.path.display(), file.reason);
            shown.iter().map(|file| div().h(row_height).px(inset).truncate().text_color(color).child(text(file))).collect()
        };
        let height = row_height * files.len().min(MOST_UNWRITTEN_ROWS);
        (!files.is_empty()).then(|| uniform_list("find-results-unwritten-files", files.len(), rows).flex_none().h(height))
    }

    /// Returns what a person sees of the window (FINDFILES-062): the toolbar, the line that repeats the search, the columns, the rows on the screen, and the
    /// last line, with the files above it that a replacement could not change. Rows are on the screen only while the window is.
    pub(crate) fn state(&self, app: &App) -> Value {
        let (list, service) = (self.list.read(app), self.service.read(app));
        let in_view = if self.docking.read(app).is_shown(FIND_RESULTS_WINDOW) { list.rows_on_screen(app) } else { 0..0 };
        let rows: Vec<Value> = in_view.filter_map(|position| row_state(service, list.rows(), position)).collect();
        json!({
            "toolbar": toolbar_state(&toolbar_items(&ActiveTheme::of(app).metrics), app),
            "description": service.search.as_ref().map(description),
            "columns": list.columns_state(),
            "rows": rows,
            "unwrittenFiles": service.results.replaced().map(ReplacedFiles::unwritten_to_json),
            "summary": service.search.as_ref().map(|search| summary(search, &service.results)),
        })
    }
}

impl Focusable for ResultsWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ResultsWindow {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let service = self.service.read(context);
        let line = |name: &'static str, text: Option<String>| -> Div {
            div()
                .debug_selector(move || name.to_owned())
                .h(to_pixels(metrics.list_row_height))
                .flex_none()
                .px(to_pixels(metrics.list_cell_inset))
                .truncate()
                .text_color(to_color(theme.colors.text_secondary))
                .children(text)
        };
        let repeated = line("find-results-description", service.search.as_ref().map(description));
        let numbers = line("find-results-summary", service.search.as_ref().map(|search| summary(search, &service.results)));
        div()
            .id("find-results-window")
            // The window is one of Find in Files, and has shortcuts of its own.
            .key_context(format!("{FIND_KEY_CONTEXT} {RESULTS_KEY_CONTEXT}").as_str())
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(tool_window_toolbar(toolbar_items(metrics), context))
            .child(repeated)
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.render_unwritten_files(&theme, context))
            .child(numbers)
    }
}

/// Reacts to the mouse and the keys in the list by running the command that these stand for (AGENTS.md rule 22). It runs after the current update.
fn handle_list_event(event: ColumnListEvent<ResultRowKey>, context: &mut Context<'_, ResultsWindow>) {
    let (key, change, moves_focus) = match event {
        ColumnListEvent::Selected { key, change } => (key, change, false),
        ColumnListEvent::Activated(key) => (key, SelectionChange::Only, true),
        // The context menu comes in a later stage (FINDFILES-040).
        ColumnListEvent::ContextMenuRequested { .. } => return,
    };
    context.defer(move |app| {
        if moves_focus {
            // The place that the user leaves is the window with this row selected.
            NavigationService::record_tool_window_activation(app, FIND_RESULTS_WINDOW);
        }
        let arguments = CommandArguments::default().with("result", key.to_string()).with("selection", change.name()).with("moveFocus", moves_focus.to_string());
        let outcome = CommandDispatcher::run(GO_TO_RESULT, &arguments, app);
        tracing::debug!(%key, ?outcome, "Find Results");
    });
}

/// Returns the row at `position` of `rows` as state: what the list shows of it, its id, and whether it is selected.
fn row_state(service: &FindInFiles, rows: &ResultRows, position: usize) -> Option<Value> {
    let (key, row) = (rows.key_at(position)?, rows.row(position)?);
    let is_selected = service.selection.contains(key);
    Some(match row.content {
        ResultRowContent::Group { name, count } => json!({
            "kind": "group",
            "id": key.to_string(),
            "level": row.level,
            "text": group_text(&name, count),
            "count": count,
            "isSelected": is_selected,
        }),
        ResultRowContent::Result { file, result, position: place } => json!({
            "kind": "result",
            "id": key.to_string(),
            "level": row.level,
            "code": shown_code(result).0,
            "file": file.name(),
            "line": place.line.to_string(),
            "column": place.column.map(|column| column.to_string()),
            "isSelected": is_selected,
        }),
    })
}
