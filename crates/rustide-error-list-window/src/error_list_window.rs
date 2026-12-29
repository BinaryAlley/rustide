//! The [`ErrorListWindow`] type and its registration (specs/build/error-list.md).

use std::{mem, rc::Rc};

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Window, div, point, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{
    ActiveTheme, CLEAR_ERROR_SEARCH, ColumnList, ColumnListEvent, ColumnListPointerEvent, ColumnSorting, CommandDispatcher, DefaultPlace, DockingService,
    ERROR_COLUMNS_SETTING, ERROR_LIST_KEY_CONTEXT, ErrorColumn, ErrorGroup, ErrorListRows, ErrorListService, ErrorRowKey, GroupPlace, ListRows as _, ListScope,
    MenuChoice, MenuPopup, MenuPopupEvent, NavigationService, OPEN_ENTRY, RegistrationError, RowExpansion, SEARCH_ERRORS, SELECT_ALL_ENTRIES, SELECT_ENTRY,
    SELECT_ENTRY_SOURCES, SET_ERROR_SCOPE, SHOW_ENTRY_HELP, SORT_ERRORS, SelectionChange, SettingsRegistry, SolutionService, StatePart, StateRegistry,
    TOGGLE_ENTRY_DETAILS, TOGGLE_ERROR_GROUP, TextField, TextFieldEvent, TextFieldStyle, ToolWindowEntry, ToolWindowId, ToolWindowNavigation,
    ToolbarButtonBounds, UNSORTED_ERRORS, follow_column_setting, menu_rows_state, register_column_commands, register_tool_window, to_color, to_pixels,
    tool_window, tool_window_toolbar, toolbar_state,
};
use rustide_workspace::{EntrySources, ErrorListEntryId, Severity};
use serde_json::{Value, json};

use crate::{
    column_filter_list::ColumnFilterList,
    error_list_columns::{ARRANGED_COLUMNS, error_list_content},
    error_list_toolbar::{ToolbarBoxes, notice, toolbar_items},
    window_commands::{context_menu, register_choosing_commands, show_command},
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

/// Adds the Error List's window to `app`: the tool window in `docking`, which View > Error List shows, and the state `error-list.window`. The setting
/// `error-list.columns` keeps how the user arranged the columns, and commands arrange and choose them as the mouse does. What the window shows while nothing
/// was built depends on whether a solution is open in `solution`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_error_list_window(app: &mut App, solution: &Entity<SolutionService>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &ERROR_COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    register_column_commands(app, ARRANGED_COLUMNS, |_| {})?;
    register_choosing_commands(app)?;
    let service = ErrorListService::global(app);
    let window = app.new(|context| ErrorListWindow::new(service, solution, docking, context));
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The Error List's window: its title, its toolbar, the text of its search box, the columns that the rows are sorted by, its columns in the order shown, their widths in pixels (columnWidths, null for the one that takes the rest), the rows on the screen with the text of each column (the row of a group has its text as group, and a line of the details below an entry has it as details, which is null with the reason as withheld where it is not told), the first groups that the entries stand in (groups), each with what commands call it, its name, its number of entries and whether it is expanded, the text in place of rows, the line that says that entries were left out, and the context menu of an entry or a heading. isScopeListOpen says whether the list of the scopes is open, and columnFilter is the open list of the values of a column with its rows on the screen, or null. The state error-list.entries holds all entries.",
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
            run_on_row(SELECT_ENTRY, ErrorRowKey::Entry(id), SelectionChange::Only, select_app);
            let list = selecting.read(select_app).list.clone();
            list.update(select_app, |shown, context| shown.scroll_to(ErrorRowKey::Entry(id), context));
            Ok(())
        }),
    }
}

/// The window of the Error List: the toolbar, the line about entries that were left out, and the entries. The entries, what is selected and what is shown of
/// them belong to the [`ErrorListService`].
#[derive(Debug)]
pub(crate) struct ErrorListWindow {
    /// The entries.
    pub(crate) service: Entity<ErrorListService>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    pub(crate) list: Entity<ColumnList<ErrorListRows>>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The open list of one of the boxes in the toolbar, with the command of that box and the subscription to the events of the list.
    box_list: Option<(CommandId, Entity<MenuPopup>, Subscription)>,
    /// The open list of the values of a column (ERRORLIST-020).
    pub(crate) column_filter: Option<ColumnFilterList>,
    /// Where the box with the sources was drawn last.
    source_box: ToolbarButtonBounds,
    /// Where the box with the scope was drawn last.
    scope_box: ToolbarButtonBounds,
    /// The field in the search box.
    search_field: Entity<TextField>,
    /// The text that was searched for when the box was filled last.
    filled_text: String,
    /// The entry selected last when the list was drawn last, which is scrolled into view when it is another one (ERRORLIST-027).
    current: Option<ErrorRowKey>,
    /// The title that the window was given last.
    given_title: String,
    /// Where a context menu was asked for by a right-click. It is opened at the next render, where a window is at hand.
    pending_context_menu: Option<Point<Pixels>>,
    /// The focus handle of the whole window.
    pub(crate) focus_handle: FocusHandle,
    /// The subscriptions to the entries, the solution and the list control.
    _subscriptions: Vec<Subscription>,
}

impl ErrorListWindow {
    /// Creates the window that shows the entries of `service`.
    fn new(service: Entity<ErrorListService>, solution: &Entity<SolutionService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let theme = ActiveTheme::of(context);
        let (columns, severity_width) = (error_list_content(&theme.metrics), theme.metrics.error_list_severity_width);
        let style = TextFieldStyle {
            caret: to_color(theme.colors.search_box_caret),
            caret_width: to_pixels(theme.metrics.editor_caret_width),
            selection: to_color(theme.colors.search_box_selection_fill),
        };
        let search_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let rows = service.read(context).rows(context);
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let list = context.new(|_| {
            let list = ColumnList::new("error-list", columns, rows, move |app| selecting.read(app).selection(), list_focus);
            // The column of the glyph is narrower than a column can be dragged elsewhere (ERRORLIST-017).
            list.with_minimum_width(ErrorColumn::Severity.id(), severity_width)
                .with_added_sortings()
                .with_filters(ErrorColumn::FILTERED_IDS)
                .with_hidden_at_first(ErrorColumn::HIDDEN_AT_FIRST)
                // A row that is activated opens its file.
                .with_fold_clicks()
        });
        let mut subscriptions = vec![
            context.observe(&service, |this, _, context| this.refresh(context)),
            context.observe(solution, |this, _, context| this.refresh(context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<ErrorRowKey>, context| this.handle_list_event(*event, context)),
            context.subscribe(&list, |this, _, event: &ColumnListPointerEvent<ErrorRowKey>, list_context| this.handle_pointer_event(event, list_context)),
            context.subscribe(&search_field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.search(field.read(field_context).text().to_owned(), field_context),
                // What is typed is searched for at once, and the window handles Esc itself.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
        ];
        subscriptions.extend(follow_column_setting(&list, ERROR_COLUMNS_SETTING, context));
        let mut window = Self {
            service,
            solution: solution.clone(),
            docking: docking.clone(),
            list,
            context_menu: None,
            box_list: None,
            column_filter: None,
            source_box: ToolbarButtonBounds::default(),
            scope_box: ToolbarButtonBounds::default(),
            search_field,
            filled_text: String::new(),
            current: None,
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
        let service = self.service.read(context);
        let (title, search) = (service.title().to_owned(), service.search().to_owned());
        self.show_title(title, context);
        if self.filled_text != search {
            self.search_field.update(context, |field, field_context| {
                if field.text() != search {
                    field.set_text(&search, field_context);
                }
            });
            self.filled_text = search;
        }
        let rows = self.service.read(context).rows(context);
        let message = self.message(&rows, context).map(SharedString::from);
        let sortings = self.service.read(context).sortings();
        let mut filtered = self.service.read(context).filtered_columns();
        // The buttons in the toolbar are the filter of the glyphs (ERRORLIST-020).
        if [Severity::Error, Severity::Warning, Severity::Message].into_iter().any(|severity| !rows.shows(severity)) {
            filtered.push(ErrorColumn::Severity.id());
        }
        self.update_filter_values(context);
        let current = self.service.read(context).selection().current(&rows).filter(|key| rows.position(*key).is_some());
        let is_moved = current != mem::replace(&mut self.current, current);
        self.list.update(context, |list, list_context| {
            list.set_sortings(sortings, list_context);
            list.set_filtered_columns(filtered, list_context);
            list.set_group_levels(usize::from(!rows.groups().is_empty()), list_context);
            list.set_rows(rows, message, list_context);
            if let Some(key) = current.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Shows only the entries with `text`, by the command for it. It runs after the current update.
    fn search(&self, text: String, context: &mut Context<'_, Self>) {
        // The box is filled with what a command searched for, and that needs no command of the user.
        if self.service.read(context).search() == text {
            return;
        }
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(SEARCH_ERRORS, &CommandArguments::default().with("text", text), app);
            tracing::debug!(?outcome, "searching the Error List");
        });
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
        self.service.read(app).selection().current_selected(self.list.read(app).rows())?.entry()
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<ErrorRowKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => context.defer(move |app| run_on_row(SELECT_ENTRY, key, change, app)),
            ColumnListEvent::Activated(key) => context.defer(move |app| {
                // The place that the user leaves is the window with this entry selected (BUILDBASE-005).
                run_on_row(SELECT_ENTRY, key, SelectionChange::Only, app);
                if key.entry().is_none() {
                    // The row of a group opens nothing (ERRORLIST-021).
                    run_on_row(TOGGLE_ERROR_GROUP, key, SelectionChange::Only, app);
                    return;
                }
                NavigationService::record_tool_window_activation(app, ERROR_LIST_WINDOW);
                run_on_row(OPEN_ENTRY, key, SelectionChange::Only, app);
            }),
            ColumnListEvent::ContextMenuRequested { key, position } => {
                if let Some(entry) = key.filter(|entry| !self.service.read(context).selection().contains(*entry)) {
                    context.defer(move |app| run_on_row(SELECT_ENTRY, entry, SelectionChange::Only, app));
                }
                self.pending_context_menu = Some(position);
                context.notify();
            }
            ColumnListEvent::HeadingClicked(column) => {
                // A click ends the sorting by several columns, and begins anew with this one.
                let sortings = self.service.read(context).sortings();
                let current = sortings.first().copied().filter(|_| sortings.len() == 1);
                Self::sort(column, ColumnSorting::after_click(current, column), false, context);
            }
            ColumnListEvent::FilterRequested(column) => self.open_column_filter(column, context),
            // What the user does with the columns goes into their setting.
            ColumnListEvent::CheckClicked(_) | ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Reacts to what only the mouse does in the list, by the commands for it. They run after the current update.
    fn handle_pointer_event(&self, event: &ColumnListPointerEvent<ErrorRowKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListPointerEvent::SortingAdded(column) => {
                let current = self.service.read(context).sortings().into_iter().find(|sorting| sorting.column == *column);
                Self::sort(column, ColumnSorting::after_click(current, column), true, context);
            }
            // Only the codes are links.
            ColumnListPointerEvent::LinkClicked { key, .. } => {
                let entry = *key;
                context.defer(move |app| run_on_row(SHOW_ENTRY_HELP, entry, SelectionChange::Only, app));
            }
            ColumnListPointerEvent::ExpanderClicked(key) => {
                let row = *key;
                let command = if row.entry().is_some() { TOGGLE_ENTRY_DETAILS } else { TOGGLE_ERROR_GROUP };
                context.defer(move |app| run_on_row(command, row, SelectionChange::Only, app));
            }
            ColumnListPointerEvent::ButtonClicked { .. }
            | ColumnListPointerEvent::RowHovered(_)
            | ColumnListPointerEvent::CellOpened { .. }
            | ColumnListPointerEvent::RowDropped { .. } => {}
        }
    }

    /// Sorts by `column` as `sorting` says, or no longer by it, by the command for it. `is_added` keeps the columns before it. It runs after the current
    /// update.
    fn sort(column: &'static str, sorting: Option<ColumnSorting>, is_added: bool, context: &mut Context<'_, Self>) {
        context.defer(move |app| {
            let direction = sorting.map_or(UNSORTED_ERRORS, |next| next.direction.name());
            let arguments = CommandArguments::default().with("column", column).with("direction", direction).with("isAdded", is_added.to_string());
            let outcome = CommandDispatcher::run(SORT_ERRORS, &arguments, app);
            tracing::debug!(column, ?outcome, "a heading of the Error List was clicked");
        });
    }

    /// Opens the context menu at `position` in the window (ERRORLIST-046).
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let items = context_menu(context);
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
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
        let service = (self.service.read(context), &**context);
        let items = toolbar_items(service, self.list.read(context).rows(), &theme.metrics, |boxes| ToolbarBoxes {
            scope: boxes.scope.opening(Rc::clone(&self.scope_box), open(SET_ERROR_SCOPE)).open_when(self.is_box_list_open(SET_ERROR_SCOPE)),
            sources: boxes.sources.opening(Rc::clone(&self.source_box), open(SELECT_ENTRY_SOURCES)).open_when(self.is_box_list_open(SELECT_ENTRY_SOURCES)),
            search: boxes.search.with_field(self.search_field.clone()).with_cross(),
        });
        div().flex_none().capture_key_down(context.listener(Self::toolbar_key_down)).child(tool_window_toolbar(items, context))
    }

    /// Passes a key pressed in the window, but not in a control of its toolbar, on to the list. Esc, when the list has no use for it, clears the search
    /// (ERRORLIST-022).
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window)
            && (self.turn_details_by(event, context)
                || self.list.update(context, |list, list_context| list.key_down(event, list_context))
                || self.clear_search_by(event, context))
        {
            context.stop_propagation();
        }
    }

    /// Shows the details of the entry selected last when `event` is Right, and hides them when it is Left, by the command for it (ERRORLIST-029). Returns
    /// whether it does. It runs after the current update.
    fn turn_details_by(&self, event: &KeyDownEvent, context: &mut Context<'_, Self>) -> bool {
        let turned = match event.keystroke.key.as_str() {
            "right" => RowExpansion::Collapsed,
            "left" => RowExpansion::Expanded,
            _ => return false,
        };
        let Some(id) = self.selected_entry(context).filter(|_| !event.keystroke.modifiers.modified()) else { return false };
        let rows = self.list.read(context).rows();
        if rows.snapshot().entry(id).map(|listed| rows.details_of(listed)) != Some(turned) {
            return false;
        }
        context.defer(move |app| run_on_row(TOGGLE_ENTRY_DETAILS, ErrorRowKey::Entry(id), SelectionChange::Only, app));
        true
    }

    /// Handles Esc in the search box before the box gets it: it empties the box, and goes on to the active document when that is empty (ERRORLIST-022).
    fn toolbar_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.search_field.focus_handle(context).is_focused(window) && self.clear_search_by(event, context) {
            context.stop_propagation();
        }
    }

    /// Clears the search when `event` is Esc and there is one, by the command for it. Returns whether it does. It runs after the current update.
    fn clear_search_by(&self, event: &KeyDownEvent, context: &mut Context<'_, Self>) -> bool {
        let is_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
        if !is_escape || self.search_field.read(context).text().is_empty() {
            return false;
        }
        context.defer(|app| {
            let outcome = CommandDispatcher::run(CLEAR_ERROR_SEARCH, &CommandArguments::default(), app);
            tracing::debug!(?outcome, "clearing the search of the Error List");
        });
        true
    }

    /// Returns the rows on the screen as state. An agent is not told the descriptions of entries about files in closed folders, nor the details below them
    /// (MCPOPTIONS-054).
    fn rows_state(&self, app: &App) -> Value {
        let list = self.list.read(app);
        let rows = list.rows();
        let withheld = |told: &ErrorListRows, position: usize| ErrorListService::withheld_description(told.entry_line_at(position)?.0, app);
        let mut state = list.rows_state_without(ErrorColumn::Description.id(), withheld, app);
        // A text across all columns is in none of them, and a further line of a description looks like an entry without anything else.
        for (position, row) in list.rows_on_screen(app).zip(state.as_array_mut().into_iter().flatten()) {
            if let Some((listed, line)) = rows.detail_at(position) {
                *row = match ErrorListService::withheld_description(listed, app) {
                    Some(reason) => json!({ "details": null, "withheld": reason }),
                    None => json!({ "details": line }),
                };
            } else if let Some((group, fields)) = rows.group_at(position).zip(row.as_object_mut()) {
                fields.insert("group".to_owned(), group.text().into());
            } else if let Some((_, fields)) = rows.entry_line_at(position).filter(|(_, line)| *line > 0).zip(row.as_object_mut()) {
                fields.insert("isFurtherLine".to_owned(), true.into());
            }
        }
        state
    }

    /// Returns what a person sees of the window (ERRORLIST-064). Rows are on the screen only while the window is.
    fn state(&self, app: &App) -> Value {
        let (list, docking) = (self.list.read(app), self.docking.read(app));
        let is_scope_list_open = self.is_box_list_open(SET_ERROR_SCOPE);
        let service = self.service.read(app);
        let items = toolbar_items((service, app), list.rows(), &ActiveTheme::of(app).metrics, |boxes| ToolbarBoxes {
            scope: boxes.scope.open_when(is_scope_list_open),
            ..boxes
        });
        let is_shown = docking.is_shown(ERROR_LIST_WINDOW);
        let group = |group: &ErrorGroup| json!({ "group": group.identity, "name": group.name, "count": group.count, "isExpanded": group.is_expanded });
        let groups: Value = list.rows().groups().iter().take(StatePart::DEFAULT_COUNT).map(group).collect();
        let rows = if is_shown { self.rows_state(app) } else { json!([]) };
        json!({
            // It is read where it is drawn from.
            "title": docking.tool_window(ERROR_LIST_WINDOW).map(|registered| registered.entry.title().as_ref()),
            "toolbar": toolbar_state(&items, app),
            "search": service.search(),
            "sorting": service.sorting_state(),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "rows": rows,
            "groups": groups,
            "message": list.message().map(SharedString::as_ref),
            "notice": notice(list.rows()),
            "contextMenu": menu_rows_state(&context_menu(app), app),
            "isContextMenuOpen": self.context_menu.is_some(),
            "isScopeListOpen": is_scope_list_open,
            "columnFilter": self.column_filter.as_ref().and_then(|filter| filter.state(app)),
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
        self.place_column_filter(window, context);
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
        let whole = div()
            .id("error-list-window")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(self.render_toolbar(context))
            .children(left_out)
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(self.column_filter.as_ref().and_then(ColumnFilterList::popup))
            .children(self.box_list.as_ref().map(|(_, popup, _)| popup.clone()));
        // In the search box the keys of the list belong to its text.
        if self.search_field.focus_handle(context).is_focused(window) { whole } else { whole.key_context(ERROR_LIST_KEY_CONTEXT) }
    }
}

/// Runs `command` on the row `key`. `change` says what selecting it does with the others.
fn run_on_row(command: CommandId, key: ErrorRowKey, change: SelectionChange, app: &mut App) {
    let mut arguments = CommandArguments::default();
    match key {
        ErrorRowKey::Entry(id) => arguments = arguments.with("entry", id.to_string()),
        ErrorRowKey::Group(_) => {
            let rows = ErrorListService::global(app).read(app).rows(app);
            let Some(group) = rows.position(key).and_then(|position| rows.group_at(position)) else { return };
            arguments = arguments.with("group", group.identity.clone());
        }
        // The list tells of these as the entry that they are a part of.
        ErrorRowKey::Line { .. } | ErrorRowKey::Detail { .. } => return,
    }
    if command == SELECT_ENTRY {
        arguments = arguments.with("selection", change.name());
    }
    let outcome = CommandDispatcher::run(command, &arguments, app);
    tracing::debug!(%command, ?key, ?outcome, "Error List");
}
