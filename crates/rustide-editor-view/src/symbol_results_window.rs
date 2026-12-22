//! The [`SymbolResultsWindow`] view: the Find Symbol Results tool window (GODEF-004, GODEF-014).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, CommandDispatcher, DefaultPlace, DockingService, GroupPlace, RegistrationError, StateRegistry, ToolWindowEntry,
    ToolWindowId, ToolbarButton, ToolbarDropDownBox, ToolbarItem, ToolbarSearchBox, add_tool_window, show_tool_window, tool_window, tool_window_toolbar,
    toolbar_state,
};
use serde_json::{Value, json};

use crate::{
    symbol_results::{GROUP_BY, KEEP_RESULTS, LIST_VIEW, OPEN_RESULT, SCOPE, SEARCH, SELECT_RESULT, SymbolResults, TOGGLE_GROUP},
    symbol_results_columns::symbol_results_content,
    symbol_results_rows::{SymbolResultKey, SymbolResultsRows},
};

/// The Find Symbol Results window's tool window identifier.
pub(crate) const SYMBOL_RESULTS_WINDOW: ToolWindowId = ToolWindowId::new("find-symbol-results");

/// Where the tab of the Find Symbol Results window stands below the documents: after the Error List and before the Output window (MAINWIN-031).
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(200));

/// The state of the Find Symbol Results window (GODEF-014).
const WINDOW_STATE: &str = "symbol-results.window";

/// The application's docking service, for commands that show the results window.
struct MainSymbolResultsPlace {
    /// Where the tool windows are.
    docking: Entity<DockingService>,
}

impl gpui::Global for MainSymbolResultsPlace {}

/// Adds the Find Symbol Results window to `app`: the tool window in `docking`, closed until Go To Implementation opens it, and the state
/// `symbol-results.window`.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when `symbol-results.window` is registered already.
pub fn register_symbol_results_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let results = app.new(|_| SymbolResults::default());
    let window = app.new(|context| SymbolResultsWindow::new(&results, docking, context));
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The Find Symbol Results window: its title, the symbol the results are for, whether it is shown, its groups with their counts and whether each is collapsed, all places in order, the columns, the rows on the screen, its toolbar and the selected place. The state shell.docking says where the window is.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    SymbolResults::set_global(app, &results);
    app.set_global(MainSymbolResultsPlace { docking: docking.clone() });
    let entry = ToolWindowEntry::new("Find Symbol Results", &window, app);
    add_tool_window(app, docking, SYMBOL_RESULTS_WINDOW, tool_window(entry, PLACE).closed_at_first());
    Ok(())
}

/// Sets the title bar of the results window to `title` and shows it, or says why it cannot (GODEF-004).
///
/// # Errors
///
/// Returns why the window could not be shown.
pub(crate) fn show_with_title(app: &mut App, title: String) -> Result<(), String> {
    let Some(place) = app.try_global::<MainSymbolResultsPlace>() else {
        return Err("The Find Symbol Results window is not available.".to_owned());
    };
    let docking = place.docking.clone();
    docking.update(app, |service, context| {
        if let Err(error) = service.set_title(SYMBOL_RESULTS_WINDOW, title, context) {
            tracing::warn!(?error, "the results window has no title to set");
        }
    });
    show_tool_window(&docking, SYMBOL_RESULTS_WINDOW, app)
}

/// The Find Symbol Results window: its toolbar and the list of places, grouped by project.
pub(crate) struct SymbolResultsWindow {
    /// The results shown.
    results: Entity<SymbolResults>,
    /// Where the tool windows are, which know whether this window can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<SymbolResultsRows>>,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The generation of the results the list showed last, so that new results scroll to the top.
    last_generation: u64,
    /// The subscriptions to the results and the list control.
    _subscriptions: Vec<Subscription>,
}

impl SymbolResultsWindow {
    /// Creates the window that shows the results of `results`.
    fn new(results: &Entity<SymbolResults>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let rows = results.read(context).rows();
        let columns = symbol_results_content(&ActiveTheme::of(context).metrics);
        let reading = results.clone();
        let list_focus = focus_handle.clone();
        let list = context.new(|_| ColumnList::new("symbol-results", columns, rows, move |app| reading.read(app).selection(), list_focus));
        let subscriptions = vec![
            context.observe(results, |this, _, context| this.refresh(context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<SymbolResultKey>, context| this.handle_list_event(*event, context)),
        ];
        Self {
            results: results.clone(),
            docking: docking.clone(),
            list,
            focus_handle,
            last_generation: results.read(context).generation(),
            _subscriptions: subscriptions,
        }
    }

    /// Shows the rows of the results as they are now, and scrolls to the top when new results came.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let (rows, generation) = {
            let results = self.results.read(context);
            (results.rows(), results.generation())
        };
        let is_new = generation != self.last_generation;
        if is_new {
            self.last_generation = generation;
        }
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, None, list_context);
            if is_new {
                list.scroll_to_top(list_context);
            }
        });
        context.notify();
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<SymbolResultKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => {
                let arguments = match key {
                    SymbolResultKey::Location(row) => CommandArguments::default().with("row", row.to_string()).with("selection", change.name()),
                    SymbolResultKey::Group(index) => match self.results.read(context).groups().get(index) {
                        Some(group) => CommandArguments::default().with("group", group.project.clone()).with("selection", change.name()),
                        None => return,
                    },
                };
                context.defer(move |app| run_command(SELECT_RESULT, &arguments, app));
            }
            ColumnListEvent::Activated(key) => match key {
                SymbolResultKey::Location(row) => {
                    let arguments = CommandArguments::default().with("row", row.to_string());
                    context.defer(move |app| run_command(OPEN_RESULT, &arguments, app));
                }
                SymbolResultKey::Group(index) => {
                    let Some(project) = self.results.read(context).groups().get(index).map(|group| group.project.clone()) else { return };
                    let arguments = CommandArguments::default().with("project", project);
                    context.defer(move |app| run_command(TOGGLE_GROUP, &arguments, app));
                }
            },
            ColumnListEvent::ContextMenuRequested { .. }
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged => {}
        }
    }

    /// Passes a key pressed in the window on to the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window) && self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Returns what a person sees of the window, as the state `symbol-results.window` shows it (GODEF-014).
    fn state(&self, app: &App) -> Value {
        let results = self.results.read(app);
        let list = self.list.read(app);
        let is_shown = self.docking.read(app).is_shown(SYMBOL_RESULTS_WINDOW);
        let rows = if is_shown { list.rows_state(app) } else { json!([]) };
        json!({
            "title": results.title(),
            "symbol": results.symbol(),
            "isShown": is_shown,
            "groups": results
                .groups()
                .iter()
                .map(|group| json!({ "project": group.project, "count": group.count, "isCollapsed": results.is_collapsed(&group.project) }))
                .collect::<Vec<Value>>(),
            "locations": results
                .entries()
                .iter()
                .map(|entry| {
                    json!({
                        "code": entry.code,
                        "file": entry.file_name,
                        "line": entry.start_line,
                        "column": entry.start_column,
                        "project": entry.project,
                        "path": entry.path_text,
                    })
                })
                .collect::<Vec<Value>>(),
            "columns": list.columns_state(),
            "rows": rows,
            "toolbar": toolbar_state(&toolbar_items(&ActiveTheme::of(app).metrics), app),
            "selectedRow": results.selected_location(),
        })
    }
}

impl Focusable for SymbolResultsWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SymbolResultsWindow {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let items = toolbar_items(&ActiveTheme::of(context).metrics);
        div()
            .id("symbol-results-window")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(tool_window_toolbar(items, context))
            .child(div().flex_1().min_h_0().child(self.list.clone()))
    }
}

/// Returns the toolbar's controls, left to right. The controls from the capture are placeholders until their own stage (GODEF-004).
fn toolbar_items(metrics: &ThemeMetrics) -> Vec<ToolbarItem> {
    let items = [
        ToolbarItem::DropDownBox(ToolbarDropDownBox::new(SCOPE, "Entire solution", "Scope of the results", metrics.find_results_filter_box_width)),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(KEEP_RESULTS, "status-padlock", "Keep Results").with_text("Keep Results")),
        ToolbarItem::Button(ToolbarButton::new(LIST_VIEW, "list-view", "List View").with_text("List View")),
        ToolbarItem::Separator,
        ToolbarItem::DropDownBox(
            ToolbarDropDownBox::new(GROUP_BY, "Project only", "Group by", metrics.find_results_group_box_width)
                .with_label("Group by:", "symbol-results-group-by"),
        ),
        ToolbarItem::SearchBox(ToolbarSearchBox::new(SEARCH, "Search Find All References", metrics.find_results_search_box_width)),
    ];
    items.into_iter().map(|item| item.of_tool_window(SYMBOL_RESULTS_WINDOW)).collect()
}

/// Runs `command` with `arguments`, as a click or a key in the list does.
fn run_command(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "Find Symbol Results window");
}
