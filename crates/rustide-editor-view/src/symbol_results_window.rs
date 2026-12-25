//! The [`SymbolResultsWindow`] view: the Find Symbol Results tool window (GODEF-004, GODEF-014, GODEF-016 to GODEF-018).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_syntax::Classification;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, CommandDispatcher, DefaultPlace, DockingService, FileAccess, GroupPlace, RegistrationError, StatePart,
    StateRegistry, ToolWindowEntry, ToolWindowId, ToolbarButton, ToolbarDropDownBox, ToolbarItem, ToolbarSearchBox, add_tool_window, follow_column_setting,
    show_tool_window, tool_window, tool_window_toolbar, toolbar_state,
};
use serde_json::{Value, json};

use crate::{
    symbol_results::{
        CLEAR_ALL_FILTERS, COPY, GROUP_BY, KEEP_RESULTS, LIST_VIEW, NEXT_LOCATION, OPEN_RESULT, PREVIOUS_LOCATION, SCOPE, SEARCH, SELECT_RESULT, SymbolResults,
        TOGGLE_GROUP,
    },
    symbol_results_columns::{CODE, COLUMNS_SETTING, symbol_results_content},
    symbol_results_rows::{SymbolResultEntry, SymbolResultKey, SymbolResultsRows},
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
    StateRegistry::register_long(
        app,
        WINDOW_STATE,
        "The Find Symbol Results window: the text of its title bar and the text of its tab, the symbol the results are for, whether it is shown, its groups with their counts, whether each is collapsed and whether its heading is selected, a part of all places in order with their code as text and in its colored parts and whether each is selected, how many places there are in all and the position of the first one given, whether new results are being grouped, which show only once they are ready, the columns in the order shown, their widths in pixels (columnWidths, null for the one that takes the rest), the rows on the screen, its toolbar and the place that was selected last, which symbol-results.open opens when it is given no row. The state shell.docking says where the window is. Its list is `locations`.",
        Rc::new(move |reader_app, part| shown.read(reader_app).state(part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    SymbolResults::set_global(app, &results);
    app.set_global(MainSymbolResultsPlace { docking: docking.clone() });
    let entry = ToolWindowEntry::new("Find Symbol Results", &window, app);
    add_tool_window(app, docking, SYMBOL_RESULTS_WINDOW, tool_window(entry, PLACE).closed_at_first());
    Ok(())
}

/// Names the tab of the results window `tab_title` and its title bar `title`, and shows it, or says why it cannot (GODEF-004, DOCK-047).
///
/// # Errors
///
/// Returns why the window could not be shown.
pub(crate) fn show_with_titles(app: &mut App, tab_title: String, title: String) -> Result<(), String> {
    let Some(place) = app.try_global::<MainSymbolResultsPlace>() else {
        return Err("The Find Symbol Results window is not available.".to_owned());
    };
    let docking = place.docking.clone();
    docking.update(app, |service, context| {
        let named = service.set_tab_title(SYMBOL_RESULTS_WINDOW, tab_title, context).and_then(|()| service.set_title(SYMBOL_RESULTS_WINDOW, title, context));
        if let Err(error) = named {
            tracing::warn!(?error, "the results window has no titles to set");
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
        let metrics = &ActiveTheme::of(context).metrics;
        let (columns, row_height) = (symbol_results_content(metrics), metrics.find_results_row_height);
        let reading = results.clone();
        let list_focus = focus_handle.clone();
        let list = context.new(|_| {
            let list = ColumnList::new("symbol-results", columns, rows, move |app| reading.read(app).selection(), list_focus);
            list.with_row_height(row_height).with_groups()
        });
        let mut subscriptions = vec![
            context.observe(results, |this, _, context| this.refresh(context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<SymbolResultKey>, context| this.handle_list_event(*event, context)),
        ];
        subscriptions.extend(follow_column_setting(&list, COLUMNS_SETTING, context));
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
            // What the user does with the columns goes into their setting.
            ColumnListEvent::ContextMenuRequested { .. }
            | ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Passes a key pressed in the window on to the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window) && self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Returns what a person sees of the window, as the state `symbol-results.window` shows it, with the places of `part` (GODEF-014).
    fn state(&self, part: StatePart, app: &App) -> Value {
        let results = self.results.read(app);
        let list = self.list.read(app);
        let docking = self.docking.read(app);
        let is_shown = docking.is_shown(SYMBOL_RESULTS_WINDOW);
        let withheld = |rows: &SymbolResultsRows, position: usize| withheld_code(rows.entry_at(position)?, app);
        let rows = if is_shown { list.rows_state_without(CODE, withheld, app) } else { json!([]) };
        // The titles are read where they are drawn from, so that the state says what the title bar and the tab show.
        let titled = docking.tool_window(SYMBOL_RESULTS_WINDOW).map(|registered| &registered.entry);
        json!({
            "title": titled.map(|shown| shown.title().as_ref()),
            "tabTitle": titled.map(|shown| shown.tab_title().as_ref()),
            "symbol": results.symbol(),
            "isShown": is_shown,
            "status": if results.is_grouping() { "grouping" } else { "ready" },
            "groups": results
                .groups()
                .iter()
                .enumerate()
                .map(|(index, group)| {
                    json!({
                        "project": group.project,
                        "count": group.count,
                        "isCollapsed": results.is_collapsed(&group.project),
                        "isSelected": results.is_selected(SymbolResultKey::Group(index)),
                    })
                })
                .collect::<Vec<Value>>(),
            "locations": locations_state(results, part, app),
            "locationCount": results.entries().len(),
            "firstLocation": part.start(),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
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

/// Returns why whoever reads the state is not told the code of the place `entry`: its file is in a closed folder (MCPOPTIONS-054). `None` means that it is
/// told.
fn withheld_code(entry: &SymbolResultEntry, app: &App) -> Option<String> {
    FileAccess::now(app).check_listed_text(app, &entry.path).err()
}

/// Returns the places of `part` as the state shows them. Only these are looked at, however many places there are (GODEF-014).
fn locations_state(results: &SymbolResults, part: StatePart, app: &App) -> Vec<Value> {
    let places = results.entries().iter().enumerate().skip(part.start());
    part.read_items(places.map(|(index, entry)| {
        let withheld = withheld_code(entry, app);
        let code_parts = entry.code_parts.iter().map(|code| json!({ "text": code.text, "classification": code.classification.map(Classification::name) }));
        let mut state = json!({
            "code": withheld.is_none().then_some(&entry.code),
            "codeParts": withheld.is_none().then(|| code_parts.collect::<Vec<Value>>()),
            "file": entry.file_name,
            "line": entry.start_line,
            "column": entry.start_column,
            "project": entry.project,
            "path": entry.path_text,
            "isSelected": results.is_selected(SymbolResultKey::Location(index)),
        });
        if let Some((fields, words)) = state.as_object_mut().zip(withheld) {
            fields.insert("withheld".to_owned(), words.into());
        }
        state
    }))
}

/// Returns the toolbar's controls, left to right, in the order and the places of the capture. All of them are placeholders until their own stage, and
/// Clear All Filters is drawn pressed as the capture has it (GODEF-016).
fn toolbar_items(metrics: &ThemeMetrics) -> Vec<ToolbarItem> {
    let items = [
        ToolbarItem::DropDownBox(ToolbarDropDownBox::new(SCOPE, "Entire solution", "Scope of the results", metrics.find_results_filter_box_width)),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(COPY, "copy", "Copy")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(PREVIOUS_LOCATION, "previous-message", "Previous Location")),
        ToolbarItem::Button(ToolbarButton::new(NEXT_LOCATION, "next-message", "Next Location")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(CLEAR_ALL_FILTERS, "clear-all-filters", "Clear All Filters").checked(true)),
        ToolbarItem::Separator,
        ToolbarItem::DropDownBox(
            ToolbarDropDownBox::new(GROUP_BY, "Project only", "Group by", metrics.find_results_group_box_width)
                .with_label("Group by:", "symbol-results-group-by"),
        ),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(KEEP_RESULTS, "status-padlock", "Keep Results").with_text("Keep Results")),
        ToolbarItem::Button(ToolbarButton::new(LIST_VIEW, "list-view", "List View").with_text("List View")),
        ToolbarItem::SearchBox(ToolbarSearchBox::new(SEARCH, "Search Find All References", metrics.symbol_results_search_box_width)),
    ];
    items.into_iter().map(|item| item.of_tool_window(SYMBOL_RESULTS_WINDOW)).collect()
}

/// Runs `command` with `arguments`, as a click or a key in the list does.
fn run_command(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "Find Symbol Results window");
}
