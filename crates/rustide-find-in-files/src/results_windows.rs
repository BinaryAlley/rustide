//! The [`ResultsWindows`] type: the windows with results, of which there are several while the user keeps some (FINDFILES-030, FINDFILES-073).

use std::{mem, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use rustide_commands::{CommandId, CommandOrigin, MenuCommandRow, MenuItem};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, CommandHandler, DefaultPlace, DockingEvent, DockingService, GroupPlace, RegistrationError, SettingsRegistry,
    StateRegistry, ToolWindowEntry, ToolWindowId, ToolWindowInUse, add_tool_window, register_submenu_rows, show_tool_window, tool_window,
};
use serde_json::{Value, json};

use crate::{
    FIND_RESULTS_WINDOW, FindInFiles,
    column_filters::FilteredColumn,
    result_columns::{COLUMNS_SETTING, is_hidden},
    result_set::{ColumnFilterRequested, ResultSet},
    results_toolbar::title,
    results_window::ResultsWindow,
    window_commands::{COPY, SHOW_RESULTS},
};

/// The tool windows with results, in the order of their numbers: one more than can keep their results, so that there is always one for the next search.
const TOOL_WINDOWS: [ToolWindowId; 6] = [
    FIND_RESULTS_WINDOW,
    ToolWindowId::new("find-results-2"),
    ToolWindowId::new("find-results-3"),
    ToolWindowId::new("find-results-4"),
    ToolWindowId::new("find-results-5"),
    ToolWindowId::new("find-results-6"),
];

/// Where the tabs of the results stand below the documents: after those of the Error List and the Output window.
const RESULTS_PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(400));

/// The rows of the Edit menu that act on the results while their window is in use (MENUBAR-030).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[(CommandId::new("edit.copy"), COPY)];

/// The submenu of the View menu that lists the windows with results (MENUBAR-055).
const FIND_RESULTS_MENU: &str = "Find Results";

/// The state of the window with results that was used last.
const RESULTS_WINDOW_STATE: &str = "find-in-files.results-window";

/// The state of all windows with results.
const RESULTS_WINDOWS_STATE: &str = "find-in-files.results-windows";

/// The windows with results. A tool window is added when a search needs it for the first time, with the title of each search, and comes forward then.
#[derive(Debug)]
struct ResultsWindows {
    /// Find in Files.
    service: Entity<FindInFiles>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The windows that were added, in the order of their numbers.
    windows: Vec<AddedWindow>,
    /// The tool window that the user worked in when that changed last.
    in_use: Option<ToolWindowId>,
    /// The subscriptions to the searches, to the closing of tool windows, and to where the user works.
    _subscriptions: [Subscription; 3],
}

/// A window with results.
#[derive(Debug)]
struct AddedWindow {
    /// The tool window.
    tool_window: ToolWindowId,
    /// The results.
    set: Entity<ResultSet>,
    /// What is in the window.
    view: Entity<ResultsWindow>,
    /// The search that its title names.
    operation: Option<u64>,
}

/// Adds the windows with results of `service` to `app`: the first tool window in `docking`, the rows of View > Find Results, and the states
/// `find-in-files.results-window` and `find-in-files.results-windows`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when the rows or one of the states is registered already.
pub(crate) fn register_results_windows(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, app: &mut App) -> Result<(), RegistrationError> {
    let windows = app.new(|context| ResultsWindows::new(service, docking, context));
    let (listed, shown) = (windows.clone(), windows.clone());
    register_submenu_rows(app, FIND_RESULTS_MENU, Rc::new(move |rows_app| shown.read(rows_app).menu_rows(rows_app)))?;
    StateRegistry::register(
        app,
        RESULTS_WINDOW_STATE,
        "The window with results of Find in Files that was used last, as the user sees it: its toolbar, the line that repeats the search, the columns in the order shown, their widths in pixels (columnWidths, null for the one that takes the rest), the rows on the screen, the files that a replacement could not change, each with the reason, the last line with the numbers, and whether a line moves because a search, a replacement or the making of the rows still goes on. sorting is the column that the rows are sorted by with its direction, up or down, or null. columnFilters are the columns of which some values are hidden, and columnFilter is the open list of the values of one, with its rows on the screen, or null. A row is a group, which is a folder or a file with its number of matching lines, or a result. The state find-in-files.results holds all results. Of results that are kept from AI agents it has only withheld, which says so and names the permission that the user can switch on.",
        Rc::new(move |reader_app| windows.read(reader_app).used_last_state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    StateRegistry::register(
        app,
        RESULTS_WINDOWS_STATE,
        "The windows with results of Find in Files, in the order of their numbers: each with its number, its tool window, its title, whether its results are kept when something else is searched for, whether it was used last, and its toolbar, where isEnabled says what can be done in that window. The commands of Find in Files act on that one, and the other states of the results show it. The toolbar is null while the results are kept from AI agents, and a title that names a text which is kept from them says so instead.",
        Rc::new(move |reader_app| listed.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Returns what the command does that shows a window with results (FINDFILES-078): for an agent it comes forward without the focus.
pub(crate) fn show_results(service: &Entity<FindInFiles>, docking: &Entity<DockingService>) -> CommandHandler {
    let (found_in, shown_in) = (service.clone(), docking.clone());
    Rc::new(move |arguments, app| {
        let set = found_in.read(app).open_set_named(arguments.get("window").unwrap_or_default(), app)?;
        let id = tool_window_of(&set, app).ok_or_else(|| "The window cannot be shown.".to_owned())?;
        found_in.update(app, |find, context| find.use_window(&set, context));
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            shown_in.update(app, |docking_service, context| docking_service.bring_forward(id, context)).map_err(|error| error.to_string())
        } else {
            show_tool_window(&shown_in, id, app)
        }
    })
}

/// Returns what the command does that opens the list with the values of a column in the window that was used last (FINDFILES-086).
pub(crate) fn show_column_filter(service: &Entity<FindInFiles>, docking: &Entity<DockingService>) -> CommandHandler {
    let (found_in, shown_in) = (service.clone(), docking.clone());
    Rc::new(move |arguments, app| {
        let column = FilteredColumn::from_arguments(arguments)?;
        if is_hidden(&SettingsRegistry::get(app, &COLUMNS_SETTING), column.id()) {
            return Err(format!("The column \"{}\" is hidden.", column.id()));
        }
        let set = found_in.read(app).used_last().clone();
        let id = tool_window_of(&set, app).filter(|_| set.read(app).is_open).ok_or_else(|| "There is no window with results.".to_owned())?;
        show_tool_window(&shown_in, id, app)?;
        set.update(app, |_, context| context.emit(ColumnFilterRequested(column)));
        Ok(())
    })
}

impl ResultsWindows {
    /// Creates the windows of `service` in `docking`: the first one, and the others as they are needed.
    fn new(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.observe(service, |this: &mut Self, _, observer_context| this.follow_searches(observer_context)),
            context.subscribe(docking, |this, _, event: &DockingEvent, docking_context| match event {
                DockingEvent::Closed(id) => this.give_up(*id, docking_context),
                DockingEvent::FocusRequested(_)
                | DockingEvent::PositionMenuRequested(_)
                | DockingEvent::WorkGoesOnInMainWindow
                | DockingEvent::FloatingWindowMoved(_) => {}
            }),
            context.observe_global::<ToolWindowInUse>(Self::follow_use),
        ];
        let mut windows = Self {
            service: service.clone(),
            docking: docking.clone(),
            windows: Vec::new(),
            in_use: ToolWindowInUse::current(context),
            _subscriptions: subscriptions,
        };
        windows.add_windows(context);
        windows
    }

    /// Adds a tool window for each of the results that have none yet.
    fn add_windows(&mut self, context: &mut Context<'_, Self>) {
        let sets = self.service.read(context).sets().to_vec();
        for set in sets.into_iter().skip(self.windows.len()) {
            let Some(id) = tool_window_of(&set, context) else { continue };
            let number = set.read(context).number;
            let view = context.new(|view_context| ResultsWindow::new(&self.service, &set, (&self.docking, id), view_context));
            // The tabs stand beside each other, so they have to differ.
            let tab_title = if number == 1 { "Find Results".to_owned() } else { format!("Find Results {number}") };
            let registered = tool_window(ToolWindowEntry::new(tab_title, &view, context), RESULTS_PLACE)
                .with_navigation(ResultsWindow::navigation(&view))
                .with_edit_commands(EDIT_COMMANDS)
                .closed_at_first();
            add_tool_window(context, &self.docking, id, registered);
            self.windows.push(AddedWindow { tool_window: id, set, view, operation: None });
        }
    }

    /// Gives each window the title of its search when that begins, and brings it forward (FINDFILES-030). The list gets the focus when the user searches, but
    /// not when an agent does or when something is replaced (FINDFILES-077).
    fn follow_searches(&mut self, context: &mut Context<'_, Self>) {
        self.add_windows(context);
        for window in &mut self.windows {
            let search = window.set.read(context).search.as_ref();
            let operation = search.map(|shown| shown.operation);
            if mem::replace(&mut window.operation, operation) == operation {
                continue;
            }
            let (id, new_title) = (window.tool_window, title(search));
            let takes_focus = search.is_some_and(|shown| shown.is_of_the_user && shown.new_text.is_none());
            let shown = self.docking.update(context, |docking_service, docking_context| {
                docking_service.set_guarded_title(id, new_title.map(Into::into), docking_context)?;
                if operation.is_some() && !takes_focus { docking_service.bring_forward(id, docking_context) } else { Ok(()) }
            });
            let focused = if takes_focus { show_tool_window(&self.docking, id, context) } else { Ok(()) };
            if let Err(error) = shown.map_err(|error| error.to_string()).and(focused) {
                tracing::warn!(%error, "the results of a search cannot be shown");
            }
        }
    }

    /// Gives the results in the tool window `id` up, because it was closed (FINDFILES-073).
    fn give_up(&self, id: ToolWindowId, context: &mut Context<'_, Self>) {
        if let Some(window) = self.windows.iter().find(|window| window.tool_window == id) {
            self.service.update(context, |find, find_context| find.give_up(&window.set, find_context));
        }
    }

    /// Makes the commands act on the window that the user went to (FINDFILES-073).
    fn follow_use(&mut self, context: &mut Context<'_, Self>) {
        let in_use = ToolWindowInUse::current(context);
        if mem::replace(&mut self.in_use, in_use) == in_use {
            return;
        }
        if let Some(window) = self.windows.iter().find(|window| Some(window.tool_window) == in_use) {
            self.service.update(context, |find, find_context| find.use_window(&window.set, find_context));
        }
    }

    /// Returns what the user sees of the window that was used last (FINDFILES-062).
    fn used_last_state(&self, app: &App) -> Value {
        let used_last = self.service.read(app).used_last();
        self.windows.iter().find(|window| window.set == *used_last).map_or(Value::Null, |window| window.view.read(app).state(app))
    }

    /// Returns the rows of View > Find Results: one for each window that is there, called like it, which shows it (MENUBAR-055).
    fn menu_rows(&self, app: &App) -> Vec<MenuItem> {
        let open = self.windows.iter().map(|window| window.set.read(app)).filter(|set| set.is_open);
        open.map(|set| {
            let row = MenuCommandRow::new(SHOW_RESULTS).with_argument("window", &set.number.to_string());
            // The rows are asked for each time somebody reads them, so an agent gets the title only when it may (DEBUGRUN-082).
            let shown_title = title(set.search.as_ref());
            MenuItem::CommandRow(row.with_own_label(AgentPermissions::read(app, &shown_title).cloned().unwrap_or_else(|withheld| withheld)))
        })
        .collect()
    }

    /// Returns the windows that are there (FINDFILES-073).
    fn state(&self, app: &App) -> Value {
        let used_last = self.service.read(app).used_last();
        let of_window = |window: &AddedWindow| {
            let set = window.set.read(app);
            let shown_title = title(set.search.as_ref());
            json!({
                "window": set.number,
                "toolWindow": window.tool_window.as_str(),
                "title": AgentPermissions::read(app, &shown_title).cloned().unwrap_or_else(|withheld| withheld),
                "isKept": set.is_kept,
                "isUsedLast": window.set == *used_last,
                // What is enabled there tells whether something was found.
                "toolbar": set.check_reading(app).is_ok().then(|| window.view.read(app).toolbar_state(app)),
            })
        };
        json!({ "windows": self.windows.iter().filter(|window| window.set.read(app).is_open).map(of_window).collect::<Vec<_>>() })
    }
}

/// Returns the results in `tool_window`, or those of the window that was used last when that is `None` or shows something else.
pub(crate) fn results_in(find: &FindInFiles, tool_window: Option<ToolWindowId>) -> &Entity<ResultSet> {
    let index = tool_window.and_then(|id| TOOL_WINDOWS.iter().position(|known| *known == id));
    index.and_then(|position| find.sets().get(position)).unwrap_or_else(|| find.used_last())
}

/// Returns the tool window that shows `set`.
fn tool_window_of(set: &Entity<ResultSet>, app: &App) -> Option<ToolWindowId> {
    TOOL_WINDOWS.get(set.read(app).number.checked_sub(1)?).copied()
}
