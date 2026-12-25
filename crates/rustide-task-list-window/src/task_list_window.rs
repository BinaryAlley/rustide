//! The [`TaskListWindow`] type and its registration (specs/task-list/task-list.md).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Window, div, point,
};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, ColumnSorting, CommandDispatcher, DefaultPlace, DockingService, DocumentWell, GroupPlace, ListRows as _,
    MenuChoice, MenuPopup, MenuPopupEvent, NavigationService, RegistrationError, SelectionChange, SettingsRegistry, SolutionService, StateRegistry, TextField,
    TextFieldEvent, TextFieldStyle, ToolWindowEntry, ToolWindowId, ToolWindowNavigation, ToolbarButtonBounds, menu_rows_state, register_tool_window, to_color,
    to_pixels, tool_window, tool_window_toolbar, toolbar_state,
};
use serde_json::{Map, Value, json};

use crate::{
    task_column::{COLUMNS_SETTING, HIDDEN_AT_FIRST, TaskColumn},
    task_grouping::GROUPING_SETTING,
    task_list_columns::task_list_content,
    task_list_service::TaskListService,
    task_list_toolbar::toolbar_items,
    task_rows::{TaskRow, TaskRowKey, TaskRows},
    task_token::TOKENS_SETTING,
    task_view::{TaskScope, WINDOW_TITLE},
    window_commands::{
        COPY, OPEN_ENTRY, SEARCH, SELECT_ENTRY, SET_SCOPE, SORT, TASK_LIST_KEY_CONTEXT, TOGGLE_GROUP, UNSORTED, context_menu, given_context_menu,
        register_commands, show_command,
    },
};

/// The Task List's tool window identifier.
pub const TASK_LIST_WINDOW: ToolWindowId = ToolWindowId::new("task-list");

/// Where the Task List's tab stands below the documents: after that of the Error List (TASKLIST-001).
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(150));

/// The rows of the Edit menu that act on the tasks while the list is in use (MENUBAR-030).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[(CommandId::new("edit.copy"), COPY)];

/// The state with every task (TASKLIST-060).
const ENTRIES_STATE: &str = "task-list.entries";

/// The state of the window (TASKLIST-062).
const WINDOW_STATE: &str = "task-list.window";

/// Adds the Task List to `app`: its settings, its commands, the states `task-list.entries` and `task-list.window`, and the tool window in `docking`, which
/// View > Task List shows. The tasks are those of the files of `solution` and of the open `documents`, and nothing is read before somebody asks for them.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_task_list_window(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
    docking: &Entity<DockingService>,
) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &TOKENS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    SettingsRegistry::register(app, &GROUPING_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let service = app.new(|context| TaskListService::new(solution, documents, context));
    TaskListService::follow_edits(&service, app);
    register_commands(app, &service, documents)?;
    let listed = service.clone();
    StateRegistry::register_long(
        app,
        ENTRIES_STATE,
        "The tasks that the Task List found in the files that every AI agent may use, whatever its window shows of them: each with its id, priority, token, description, project, file, line and column, and whether it is selected. It also says whether looking has begun and still goes on, the tokens, how many of these files could not be read, how many files are left out because not every agent may use them, and whether tasks were left out for their number.",
        Rc::new(move |reader_app, part| listed.read(reader_app).entries_state(part)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let window = app.new(|context| TaskListWindow::new(&service, docking, context));
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The Task List's window: its title, its toolbar, the scope, the text of the search box, the columns in the order shown, their widths in pixels (columnWidths, null for the one that takes the rest), the sorting, the grouping (the names of its columns from the outermost on, joined by -then-), up to 200 rows with the text of each column and for a group its level, the number of rows (rowCount) and the position of the first one given (firstRow), the text in place of rows, and the context menu of a task or a heading. The rows are the first ones, or those that end with the row of them that was selected last, wherever the window is scrolled to. Tasks of files that not every AI agent may use are left out. The state task-list.entries holds all the others.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new(WINDOW_TITLE, &window, app);
    // Each time the command shows the window, the files that changed on the disk are read again (TASKLIST-022).
    let preparation = Rc::new(move |prepared_app: &mut App| {
        let origin = CommandDispatcher::origin(prepared_app);
        service.update(prepared_app, |tasks, context| tasks.ask_afresh(origin, context));
    });
    let registered = tool_window(entry, PLACE).closed_at_first().with_navigation(navigation(&window)).with_edit_commands(EDIT_COMMANDS);
    register_tool_window(app, docking, TASK_LIST_WINDOW, registered.with_preparation(preparation), show_command())?;
    Ok(())
}

/// Returns how `window` takes part in the navigation history: with the task selected last, by its id (NAVHIST-024), among the tasks that automation
/// gives (TASKLIST-074).
fn navigation(window: &Entity<TaskListWindow>) -> ToolWindowNavigation {
    let (selected, selecting) = (window.clone(), window.clone());
    ToolWindowNavigation {
        selected_item: Rc::new(move |reader_app| {
            let service = selected.read(reader_app).service.read(reader_app);
            service.given_task_selected_last().map(|id| id.to_string())
        }),
        select_item: Rc::new(move |item, select_app| {
            let id: u64 = item.parse().map_err(|_| format!("{item} is not the id of a task"))?;
            run_on_row(SELECT_ENTRY, ("entry", item.to_owned()), Some(SelectionChange::Only), select_app);
            let list = selecting.read(select_app).list.clone();
            list.update(select_app, |shown, context| shown.scroll_to(TaskRowKey::Task(id), context));
            Ok(())
        }),
    }
}

/// The window of the Task List: the toolbar and the tasks. The tasks, what is selected and what is shown of them belong to the [`TaskListService`].
#[derive(Debug)]
struct TaskListWindow {
    /// The tasks.
    service: Entity<TaskListService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<TaskRows>>,
    /// The row that was selected last when the list was refreshed, to show it once another is.
    current: Option<TaskRowKey>,
    /// The box with the text that the shown tasks have.
    search_field: Entity<TextField>,
    /// The title that the window was given last (TASKLIST-006).
    given_title: String,
    /// The text that was searched for when the box was filled last.
    filled_text: String,
    /// Where the box of the scope is drawn, so that its list can hang from it.
    scope_box: ToolbarButtonBounds,
    /// The open list of the scopes and the subscription to its events.
    scope_list: Option<(Entity<MenuPopup>, Subscription)>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where a context menu was asked for by a right-click. It is opened at the next render, where a window is at hand.
    pending_context_menu: Option<Point<Pixels>>,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The subscriptions to the tasks, the settings, the list control and the search box.
    _subscriptions: [Subscription; 4],
}

impl TaskListWindow {
    /// Creates the window that shows the tasks of `service`.
    fn new(service: &Entity<TaskListService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let theme = ActiveTheme::of(context);
        let columns = task_list_content(&theme.metrics);
        let rows = service.read(context).rows().clone();
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let list = context.new(|_| {
            ColumnList::new("task-list", columns, rows, move |app| selecting.read(app).selection(), list_focus)
                .with_hidden_at_first(&HIDDEN_AT_FIRST)
                .with_sortable_headings()
        });
        let style = TextFieldStyle {
            caret: to_color(theme.colors.search_box_caret),
            caret_width: to_pixels(theme.metrics.editor_caret_width),
            selection: to_color(theme.colors.search_box_selection_fill),
        };
        let search_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.observe_global::<SettingsRegistry>(Self::refresh),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<TaskRowKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&search_field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.search(field.read(field_context).text().to_owned(), field_context),
                // What is typed is searched for at once, and the window handles Esc itself.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
        ];
        let mut window = Self {
            service: service.clone(),
            docking: docking.clone(),
            list,
            current: None,
            search_field,
            given_title: WINDOW_TITLE.to_owned(),
            filled_text: String::new(),
            scope_box: ToolbarButtonBounds::default(),
            scope_list: None,
            context_menu: None,
            pending_context_menu: None,
            focus_handle,
            _subscriptions: subscriptions,
        };
        window.refresh(context);
        window
    }

    /// Shows the tasks as they are now, and the row selected last if that is another one than before (TASKLIST-042).
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let service = self.service.read(context);
        let rows = service.rows().clone();
        let message = service.message(context).map(SharedString::from);
        let sorting = service.sorting();
        let current = service.selection().current(&rows).filter(|key| rows.position(*key).is_some());
        let is_moved = current != self.current;
        self.current = current;
        let (search, title) = (service.search().to_owned(), service.title().to_owned());
        self.show_title(title, context);
        if self.filled_text != search {
            self.search_field.update(context, |field, field_context| {
                if field.text() != search {
                    field.set_text(&search, field_context);
                }
            });
            self.filled_text = search;
        }
        let (arrangement, group_levels) = (SettingsRegistry::get(context, &COLUMNS_SETTING), rows.group_levels());
        self.list.update(context, |list, list_context| {
            list.set_arrangement(arrangement, list_context);
            list.set_sorting(sorting, list_context);
            list.set_group_levels(group_levels, list_context);
            list.set_rows(rows, message, list_context);
            if let Some(key) = current.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Makes `title` the one in the title bar, if it is another one than before (TASKLIST-006). The tab keeps its own.
    fn show_title(&mut self, title: String, context: &mut Context<'_, Self>) {
        if self.given_title == title {
            return;
        }
        let titled = self.docking.update(context, |docking, docking_context| docking.set_title(TASK_LIST_WINDOW, title.clone(), docking_context));
        if let Err(error) = titled {
            tracing::debug!(%error, "the window of the Task List has no title bar");
        }
        self.given_title = title;
    }

    /// Shows only the tasks with `text`, by the command for it. It runs after the current update.
    fn search(&self, text: String, context: &mut Context<'_, Self>) {
        // The box is filled with what a command searched for, and that needs no command of the user.
        if self.service.read(context).search() == text {
            return;
        }
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(SEARCH, &CommandArguments::default().with("text", text), app);
            tracing::debug!(?outcome, "searching the tasks");
        });
    }

    /// Returns the argument that names the row `key` to the commands: the id of a task, or what the group is called. It is `None` for a row that is gone.
    fn row_argument(&self, key: TaskRowKey, app: &App) -> Option<(&'static str, String)> {
        match key {
            TaskRowKey::Task(id) => Some(("entry", id.to_string())),
            TaskRowKey::Group(_) => {
                let rows = self.service.read(app).rows();
                match rows.row(rows.position(key)?)? {
                    TaskRow::Group(group) => Some(("group", group.identity.clone())),
                    TaskRow::Task { .. } => None,
                }
            }
        }
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<TaskRowKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => {
                if let Some(row) = self.row_argument(key, context) {
                    context.defer(move |app| run_on_row(SELECT_ENTRY, row, Some(change), app));
                }
            }
            ColumnListEvent::Activated(key) => {
                let Some(row) = self.row_argument(key, context) else { return };
                context.defer(move |app| {
                    run_on_row(SELECT_ENTRY, row.clone(), Some(SelectionChange::Only), app);
                    if matches!(key, TaskRowKey::Group(_)) {
                        // The row of a group opens nothing (TASKLIST-041).
                        run_on_row(TOGGLE_GROUP, row, None, app);
                    } else {
                        // The place that the user leaves is the window with this task selected (NAVHIST-024).
                        NavigationService::record_tool_window_activation(app, TASK_LIST_WINDOW);
                        run_on_row(OPEN_ENTRY, row, None, app);
                    }
                });
            }
            ColumnListEvent::ContextMenuRequested { key, position } => {
                // Several selected rows stay selected when the pointer is on one of them.
                let unselected = key.filter(|row| !self.service.read(context).selection().contains(*row));
                if let Some(row) = unselected.and_then(|row| self.row_argument(row, context)) {
                    context.defer(move |app| run_on_row(SELECT_ENTRY, row, Some(SelectionChange::Only), app));
                }
                self.pending_context_menu = Some(position);
                context.notify();
            }
            ColumnListEvent::HeadingClicked(column) => {
                let sorting = ColumnSorting::after_click(self.service.read(context).sorting(), column);
                context.defer(move |app| {
                    let direction = sorting.map_or(UNSORTED, |next| next.direction.name());
                    let outcome = CommandDispatcher::run(SORT, &CommandArguments::default().with("column", column).with("direction", direction), app);
                    tracing::debug!(column, ?outcome, "a heading of the Task List was clicked");
                });
            }
            ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved => {
                if let Some(arrangement) = self.list.read(context).arrangement().cloned() {
                    context.defer(move |app| SettingsRegistry::set(app, &COLUMNS_SETTING, arrangement));
                }
            }
            // Its columns have no filters.
            ColumnListEvent::CheckClicked(_) | ColumnListEvent::FilterRequested(_) => {}
        }
    }

    /// Opens the context menu at `position` in the window (TASKLIST-044).
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let popup = context.new(|popup_context| MenuPopup::new(context_menu(popup_context), position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.context_menu = None;
                this.list.update(popup_context, |list, list_context| list.set_context_menu_open(false, list_context));
                popup_context.notify();
            }
        });
        self.context_menu = Some((popup, subscription));
        self.list.update(context, |list, list_context| list.set_context_menu_open(true, list_context));
    }

    /// Opens the list of the scopes below their box. No row has a check mark: the box itself says which one is chosen (TASKLIST-035).
    fn open_scope_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let choice = |scope: TaskScope| MenuChoice {
            label: scope.label().into(),
            is_checked: false,
            command: SET_SCOPE,
            arguments: CommandArguments::default().with("scope", scope.name()),
        };
        let choices = TaskScope::ALL.map(choice).to_vec();
        let border = to_pixels(ActiveTheme::of(context).metrics.toolbar_box_border);
        let origin = self.scope_box.get().map_or_else(Point::default, |drawn| point(drawn.left() + border, drawn.bottom() - border));
        let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.scope_list = None;
                popup_context.notify();
            }
        });
        self.scope_list = Some((popup, subscription));
        context.notify();
    }

    /// Passes a key pressed in the window, but not in a control of its toolbar, on to the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window) && self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Handles Esc in the search box before the box gets it: it empties the box, and goes on to the active document when that is empty (TASKLIST-036).
    fn toolbar_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
        if !is_escape || !self.search_field.focus_handle(context).is_focused(window) || self.search_field.read(context).text().is_empty() {
            return;
        }
        self.search(String::new(), context);
        context.stop_propagation();
    }

    /// Returns the toolbar, whose box opens the list of the scopes and whose search box searches the tasks.
    fn render_toolbar(&self, context: &mut Context<'_, Self>) -> Div {
        let theme = ActiveTheme::of(context);
        let this = context.entity();
        let open = move |window: &mut Window, app: &mut App| this.update(app, |shown, list_context| shown.open_scope_list(window, list_context));
        let items = toolbar_items(self.service.read(context), &theme.metrics, |scope_box, search_box| {
            let opening = scope_box.opening(Rc::clone(&self.scope_box), open).open_when(self.scope_list.is_some());
            (opening, search_box.with_field(self.search_field.clone()))
        });
        div().flex_none().capture_key_down(context.listener(Self::toolbar_key_down)).child(tool_window_toolbar(items, context))
    }

    /// Returns what a person sees of the window, without the tasks that automation does not give (TASKLIST-062, TASKLIST-064). Rows are given only
    /// while the window is shown.
    fn state(&self, app: &App) -> Value {
        let (list, service, docking) = (self.list.read(app), self.service.read(app), self.docking.read(app));
        let is_scope_list_open = self.scope_list.is_some();
        let items = toolbar_items(service, &ActiveTheme::of(app).metrics, |scope_box, search_box| (scope_box.open_when(is_scope_list_open), search_box));
        let shown_columns = TaskColumn::shown(&SettingsRegistry::get(app, &COLUMNS_SETTING));
        // The rows are those of the window as it would be without the tasks that automation does not give. Which rows a person has on the screen would
        // tell of those tasks, so it does not count (TASKLIST-072).
        let given = service.given_rows();
        let in_state = given.rows_in_state(service.current_position(CommandOrigin::Agent(None)));
        let given_now = if docking.is_shown(TASK_LIST_WINDOW) { in_state.clone() } else { 0..0 };
        let rows: Vec<Value> = given_now.filter_map(|position| row_state(service, (given, position), &shown_columns)).collect();
        json!({
            // It is read where it is drawn from.
            "title": docking.tool_window(TASK_LIST_WINDOW).map(|registered| registered.entry.title().as_ref()),
            "toolbar": toolbar_state(&items, app),
            "scope": service.scope().name(),
            "search": service.search(),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "sorting": service.sorting().map(|sorting| json!({ "column": sorting.column, "direction": sorting.direction.name() })),
            "grouping": SettingsRegistry::get(app, &GROUPING_SETTING).name(),
            "rows": rows,
            "rowCount": given.row_count(),
            "firstRow": in_state.start,
            "message": service.given_message(app),
            "contextMenu": menu_rows_state(&given_context_menu(service, app), app),
            "isContextMenuOpen": self.context_menu.is_some(),
            "isScopeListOpen": is_scope_list_open,
        })
    }
}

impl Focusable for TaskListWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TaskListWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if !self.service.read(context).reads_everything() {
            // A window shows the list, so every file is read from now on, for the person (TASKLIST-020, TASKLIST-064).
            let service = self.service.clone();
            context.defer(move |app| service.update(app, |tasks, service_context| tasks.ask(CommandOrigin::User, service_context)));
        }
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        let whole = div()
            .id("task-list-window")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(self.render_toolbar(context))
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.scope_list.as_ref().map(|(popup, _)| popup.clone()))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()));
        // In the search box the keys of the list belong to its text.
        if self.search_field.focus_handle(context).is_focused(window) { whole } else { whole.key_context(TASK_LIST_KEY_CONTEXT) }
    }
}

/// Runs `command` on the row that `row` names. `change` says what selecting it does with the others, for the command that selects.
fn run_on_row(command: CommandId, (name, value): (&'static str, String), change: Option<SelectionChange>, app: &mut App) {
    let mut arguments = CommandArguments::default().with(name, value);
    if let Some(selection) = change {
        arguments = arguments.with("selection", selection.name());
    }
    let outcome = CommandDispatcher::run(command, &arguments, app);
    tracing::debug!(%command, ?outcome, "Task List");
}

/// Returns the row at `position` of `rows` as state: what the list shows of it in the columns `shown`, what the commands call it, and whether it is
/// selected.
fn row_state(service: &TaskListService, (rows, position): (&TaskRows, usize), shown: &[TaskColumn]) -> Option<Value> {
    let is_selected = service.is_selected(rows.key_at(position)?);
    Some(match rows.row(position)? {
        TaskRow::Group(group) => json!({
            "kind": "group",
            "group": group.identity,
            "text": group.text(),
            "level": group.level,
            "count": group.count,
            "isExpanded": group.is_expanded,
            "isSelected": is_selected,
        }),
        TaskRow::Task { task, place } => {
            let mut row = Map::new();
            row.insert("kind".to_owned(), json!("task"));
            row.insert("id".to_owned(), json!(task.id));
            row.insert("isSelected".to_owned(), json!(is_selected));
            row.insert("priority".to_owned(), json!(task.found.priority.label()));
            for column in shown {
                row.insert(column.id().to_owned(), json!(task.text(*column, place)));
            }
            Value::Object(row)
        }
    })
}
