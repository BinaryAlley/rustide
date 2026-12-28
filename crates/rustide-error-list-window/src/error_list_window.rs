//! The [`ErrorListWindow`] type and its registration (specs/build/error-list.md).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Window, div, point, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, CommandDispatcher, DefaultPlace, DockingService, ERROR_LIST_KEY_CONTEXT, ErrorListRows, ErrorListService,
    GroupPlace, ListScope, MenuChoice, MenuPopup, MenuPopupEvent, NavigationService, OPEN_ENTRY, RegistrationError, SELECT_ALL_ENTRIES, SELECT_ENTRY,
    SELECT_ENTRY_SOURCES, SET_ERROR_SCOPE, SelectionChange, SettingsRegistry, SolutionService, StateRegistry, ToolWindowEntry, ToolWindowId,
    ToolWindowNavigation, ToolbarButtonBounds, follow_column_setting, menu_rows_state, register_column_commands, register_tool_window, to_color, tool_window,
    tool_window_toolbar, toolbar_state,
};
use rustide_workspace::{EntrySources, ErrorListEntryId};
use serde_json::{Value, json};

use crate::{
    error_list_columns::{ARRANGED_COLUMNS, COLUMNS_SETTING, DESCRIPTION, SEVERITY, error_list_content},
    error_list_toolbar::{notice, toolbar_items},
    window_commands::{context_menu, placeholder_commands, show_command},
};

/// The Error List's tool window identifier.
pub const ERROR_LIST_WINDOW: ToolWindowId = ToolWindowId::new("error-list");

/// What the window and its tab are called. The title in the window's title bar names the scope too (ERRORLIST-019).
const WINDOW_TITLE: &str = "Error List";

/// Where the Error List's tab stands below the documents: before that of the Output (BUILDBASE-002).
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(100));

/// The rows of the Edit menu that act on the entries while the list is in use (MENUBAR-030).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[(CommandId::new("edit.select-all"), SELECT_ALL_ENTRIES)];

/// The state of the window.
const WINDOW_STATE: &str = "error-list.window";

/// Adds the Error List's window to `app`: the tool window in `docking`, which View > Error List shows, the state `error-list.window`, and the commands of its
/// toolbar and context menu that the list itself does not have. The setting `error-list.columns` keeps how the user arranged the columns, and two commands
/// arrange them as the mouse does. What the window shows while nothing was built depends on whether a solution is open in
/// `solution`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_error_list_window(app: &mut App, solution: &Entity<SolutionService>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    for command in placeholder_commands() {
        CommandDispatcher::register(app, command, None)?;
    }
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    register_column_commands(app, ARRANGED_COLUMNS, |_| {})?;
    let service = ErrorListService::global(app);
    let window = app.new(|context| ErrorListWindow::new(service, solution, docking, context));
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The Error List's window: its title, its toolbar, its columns in the order shown, their widths in pixels (columnWidths, null for the one that takes the rest), the rows on the screen with the text of each column, the text in place of rows, the line that says that entries were left out, and the context menu of an entry or a heading. isScopeListOpen says whether the list of the scopes is open. The state error-list.entries holds all entries.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new(WINDOW_TITLE, &window, app);
    let registered = tool_window(entry, PLACE).with_navigation(navigation(&window)).with_edit_commands(EDIT_COMMANDS);
    register_tool_window(app, docking, ERROR_LIST_WINDOW, registered, show_command())?;
    Ok(())
}

/// Returns how `window` takes part in the navigation history: with the entry selected last, by its id (BUILDBASE-005).
fn navigation(window: &Entity<ErrorListWindow>) -> ToolWindowNavigation {
    let (selected, selecting) = (window.clone(), window.clone());
    ToolWindowNavigation {
        selected_item: Rc::new(move |reader_app| selected.read(reader_app).selected_entry(reader_app).map(|id| id.to_string())),
        select_item: Rc::new(move |item, select_app| {
            let id = item.parse().map(ErrorListEntryId::new).map_err(|_| format!("{item} is not the id of an entry"))?;
            run_on_entry(SELECT_ENTRY, id, SelectionChange::Only, select_app);
            let list = selecting.read(select_app).list.clone();
            list.update(select_app, |shown, context| shown.scroll_to(id, context));
            Ok(())
        }),
    }
}

/// The window of the Error List: the toolbar, the line about entries that were left out, and the entries. The entries, what is selected and what is shown of
/// them belong to the [`ErrorListService`].
#[derive(Debug)]
struct ErrorListWindow {
    /// The entries.
    service: Entity<ErrorListService>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<ErrorListRows>>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The open list of one of the boxes in the toolbar, with the command of that box and the subscription to the events of the list.
    box_list: Option<(CommandId, Entity<MenuPopup>, Subscription)>,
    /// Where the box with the sources was drawn last.
    source_box: ToolbarButtonBounds,
    /// Where the box with the scope was drawn last.
    scope_box: ToolbarButtonBounds,
    /// The title that the window was given last.
    given_title: String,
    /// Where a context menu was asked for by a right-click. It is opened at the next render, where a window is at hand.
    pending_context_menu: Option<Point<Pixels>>,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The subscriptions to the entries, the solution and the list control.
    _subscriptions: Vec<Subscription>,
}

impl ErrorListWindow {
    /// Creates the window that shows the entries of `service`.
    fn new(service: Entity<ErrorListService>, solution: &Entity<SolutionService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let metrics = &ActiveTheme::of(context).metrics;
        let (columns, severity_width) = (error_list_content(metrics), metrics.error_list_severity_width);
        let rows = service.read(context).rows(context);
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let list = context.new(|_| {
            let list = ColumnList::new("error-list", columns, rows, move |app| selecting.read(app).selection(), list_focus);
            // The column of the glyph is narrower than a column can be dragged elsewhere (ERRORLIST-017).
            list.with_minimum_width(SEVERITY, severity_width)
        });
        let mut subscriptions = vec![
            context.observe(&service, |this, _, context| this.refresh(context)),
            context.observe(solution, |this, _, context| this.refresh(context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<ErrorListEntryId>, context| this.handle_list_event(*event, context)),
        ];
        subscriptions.extend(follow_column_setting(&list, COLUMNS_SETTING, context));
        let mut window = Self {
            service,
            solution: solution.clone(),
            docking: docking.clone(),
            list,
            context_menu: None,
            box_list: None,
            source_box: ToolbarButtonBounds::default(),
            scope_box: ToolbarButtonBounds::default(),
            given_title: WINDOW_TITLE.to_owned(),
            pending_context_menu: None,
            focus_handle,
            _subscriptions: subscriptions,
        };
        window.refresh(context);
        window
    }

    /// Shows the entries as they are now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let title = self.service.read(context).title().to_owned();
        self.show_title(title, context);
        let rows = self.service.read(context).rows(context);
        let message = self.message(&rows, context).map(SharedString::from);
        self.list.update(context, |list, list_context| list.set_rows(rows, message, list_context));
        context.notify();
    }

    /// Makes `title` the one in the title bar, if it is another one than before (ERRORLIST-019). The tab keeps its own.
    fn show_title(&mut self, title: String, context: &mut Context<'_, Self>) {
        if self.given_title == title {
            return;
        }
        let titled = self.docking.update(context, |docking, docking_context| docking.set_title(ERROR_LIST_WINDOW, title.clone(), docking_context));
        if let Err(error) = titled {
            tracing::debug!(%error, "the window of the Error List has no title bar");
        }
        self.given_title = title;
    }

    /// Returns the text that stands in place of `rows` when there are none (ERRORLIST-005), or `None` without a solution.
    fn message(&self, rows: &ErrorListRows, app: &App) -> Option<&'static str> {
        self.solution.read(app).session()?;
        let snapshot = rows.snapshot();
        Some(match (snapshot.entries().is_empty(), snapshot.has_reports()) {
            (false, _) => "No entry matches the filters.",
            (true, true) => "No errors, warnings or messages.",
            (true, false) => "Build the solution to see its errors and warnings here.",
        })
    }

    /// Returns the entry that was selected last, when it still is and is shown.
    fn selected_entry(&self, app: &App) -> Option<ErrorListEntryId> {
        self.service.read(app).selection().current_selected(self.list.read(app).rows())
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<ErrorListEntryId>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => context.defer(move |app| run_on_entry(SELECT_ENTRY, key, change, app)),
            ColumnListEvent::Activated(key) => context.defer(move |app| {
                // The place that the user leaves is the window with this entry selected (BUILDBASE-005).
                run_on_entry(SELECT_ENTRY, key, SelectionChange::Only, app);
                NavigationService::record_tool_window_activation(app, ERROR_LIST_WINDOW);
                run_on_entry(OPEN_ENTRY, key, SelectionChange::Only, app);
            }),
            ColumnListEvent::ContextMenuRequested { key, position } => {
                if let Some(entry) = key.filter(|entry| !self.service.read(context).selection().contains(*entry)) {
                    context.defer(move |app| run_on_entry(SELECT_ENTRY, entry, SelectionChange::Only, app));
                }
                self.pending_context_menu = Some(position);
                context.notify();
            }
            // Its headings cannot be clicked, and its columns have no filters. What the user does with the columns goes into their setting.
            ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Opens the context menu at `position` in the window (ERRORLIST-046).
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let popup = context.new(|popup_context| MenuPopup::new(context_menu(), position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => {
                this.context_menu = None;
                this.list.update(context, |list, list_context| list.set_context_menu_open(false, list_context));
                context.notify();
            }
        });
        self.context_menu = Some((popup, subscription));
        self.list.update(context, |list, list_context| list.set_context_menu_open(true, list_context));
    }

    /// Returns the rows of the list of the sources (DIAG-055).
    fn source_choices(&self, app: &App) -> Vec<MenuChoice> {
        let shown = self.service.read(app).shown_sources();
        let choice = |sources: EntrySources| MenuChoice {
            label: sources.name().into(),
            is_checked: sources == shown,
            command: SELECT_ENTRY_SOURCES,
            arguments: CommandArguments::default().with("name", sources.name()),
        };
        EntrySources::ALL.map(choice).to_vec()
    }

    /// Returns the rows of the list of the scopes. None has a check mark: the box itself says which one is chosen, as in the Task List (ERRORLIST-019).
    fn scope_choices() -> Vec<MenuChoice> {
        let choice = |scope: ListScope| MenuChoice {
            label: scope.label().into(),
            is_checked: false,
            command: SET_ERROR_SCOPE,
            arguments: CommandArguments::default().with("scope", scope.name()),
        };
        ListScope::ALL.map(choice).to_vec()
    }

    /// Opens the list of the box that runs `command` below it.
    fn open_box_list(&mut self, command: CommandId, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_scope = command == SET_ERROR_SCOPE;
        let choices = if is_scope { Self::scope_choices() } else { self.source_choices(context) };
        let drawn = if is_scope { self.scope_box.get() } else { self.source_box.get() };
        let origin = drawn.map_or_else(Point::default, |bounds| point(bounds.left() + px(1.0), bounds.bottom() - px(1.0)));
        let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.box_list = None;
                popup_context.notify();
            }
        });
        self.box_list = Some((command, popup, subscription));
        context.notify();
    }

    /// Returns whether the list of the box that runs `command` is open.
    fn is_box_list_open(&self, command: CommandId) -> bool {
        self.box_list.as_ref().is_some_and(|(shown, ..)| *shown == command)
    }

    /// Returns the toolbar, whose boxes open their lists.
    fn render_toolbar(&self, context: &mut Context<'_, Self>) -> Div {
        let theme = ActiveTheme::of(context);
        let opening = context.weak_entity();
        let open = |command: CommandId| {
            let opened = opening.clone();
            move |click_window: &mut Window, click_app: &mut App| {
                if let Some(shown) = opened.upgrade() {
                    shown.update(click_app, |this, click_context| this.open_box_list(command, click_window, click_context));
                }
            }
        };
        let items = toolbar_items(self.service.read(context), self.list.read(context).rows(), &theme.metrics, |scope_box, source_box| {
            let opening_scopes = scope_box.opening(Rc::clone(&self.scope_box), open(SET_ERROR_SCOPE)).open_when(self.is_box_list_open(SET_ERROR_SCOPE));
            let opening_sources =
                source_box.opening(Rc::clone(&self.source_box), open(SELECT_ENTRY_SOURCES)).open_when(self.is_box_list_open(SELECT_ENTRY_SOURCES));
            (opening_scopes, opening_sources)
        });
        div().flex_none().child(tool_window_toolbar(items, context))
    }

    /// Passes a key pressed in the window, but not in a control of its toolbar, on to the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window) && self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Returns what a person sees of the window (ERRORLIST-064). Rows are on the screen only while the window is. An agent is not told the descriptions of
    /// entries about files in closed folders (MCPOPTIONS-054).
    fn state(&self, app: &App) -> Value {
        let (list, docking) = (self.list.read(app), self.docking.read(app));
        let is_scope_list_open = self.is_box_list_open(SET_ERROR_SCOPE);
        let items = toolbar_items(self.service.read(app), list.rows(), &ActiveTheme::of(app).metrics, |scope_box, source_box| {
            (scope_box.open_when(is_scope_list_open), source_box)
        });
        let withheld = |rows: &ErrorListRows, position: usize| ErrorListService::withheld_description(rows.entry_at(position)?, app);
        let is_shown = docking.is_shown(ERROR_LIST_WINDOW);
        let rows = if is_shown { list.rows_state_without(DESCRIPTION, withheld, app) } else { json!([]) };
        json!({
            // It is read where it is drawn from.
            "title": docking.tool_window(ERROR_LIST_WINDOW).map(|registered| registered.entry.title().as_ref()),
            "toolbar": toolbar_state(&items, app),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "rows": rows,
            "message": list.message().map(SharedString::as_ref),
            "notice": notice(list.rows()),
            "contextMenu": menu_rows_state(&context_menu(), app),
            "isContextMenuOpen": self.context_menu.is_some(),
            "isScopeListOpen": is_scope_list_open,
        })
    }
}

impl Focusable for ErrorListWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ErrorListWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        let theme = ActiveTheme::of(context);
        let rows = self.list.read(context).rows();

        let left_out = notice(rows).map(|text| {
            div()
                .debug_selector(|| "error-list-notice".to_owned())
                .h(px(theme.metrics.list_row_height.get()))
                .flex_none()
                .px(px(theme.metrics.list_cell_inset.get()))
                .truncate()
                .text_color(to_color(theme.colors.text_secondary))
                .child(text)
        });
        div()
            .id("error-list-window")
            .key_context(ERROR_LIST_KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(self.render_toolbar(context))
            .children(left_out)
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(self.box_list.as_ref().map(|(_, popup, _)| popup.clone()))
    }
}

/// Runs `command` on the entry `id`. `change` says what selecting it does with the others.
fn run_on_entry(command: CommandId, id: ErrorListEntryId, change: SelectionChange, app: &mut App) {
    let mut arguments = CommandArguments::default().with("entry", id.to_string());
    if command == SELECT_ENTRY {
        arguments = arguments.with("selection", change.name());
    }
    let outcome = CommandDispatcher::run(command, &arguments, app);
    tracing::debug!(%command, %id, ?outcome, "Error List");
}
