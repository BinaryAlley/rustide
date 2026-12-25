//! The [`ExceptionSettingsWindow`] type and its registration (specs/debugger/running-and-stepping.md, DEBUGRUN-064 to DEBUGRUN-069).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, CommandDispatcher, DefaultPlace, DockingService, GroupPlace, ListRows as _, MenuPopup, MenuPopupEvent,
    RegistrationError, SettingsRegistry, StateRegistry, TextField, TextFieldEvent, ToolWindowEntry, ToolWindowId, dialog_text_box, dialog_text_field_style,
    follow_column_setting, menu_rows_state, register_tool_window, to_color, to_pixels, tool_window, tool_window_toolbar, toolbar_state,
};
use serde_json::{Map, Value, json};

use crate::{
    exception_choices::EXCEPTIONS_SETTING,
    exception_column::{COLUMNS_SETTING, ExceptionColumn, HIDDEN_AT_FIRST},
    exception_rows::{ExceptionRowKey, ExceptionRows},
    exception_settings_columns::{exception_settings_content, text},
    exception_settings_service::{ExceptionSettingsService, breaks_name},
    exception_settings_toolbar::toolbar_items,
    exception_window::register_exception_window,
    window_commands::{
        ADD, ADD_EXCEPTION, EXCEPTION_SETTINGS_KEY_CONTEXT, SEARCH, SELECT_ROW, SET_BREAK, TOGGLE_GROUP, context_menu, register_commands, show_command,
    },
};

/// The tool window identifier of Exception Settings.
pub const EXCEPTION_SETTINGS_WINDOW: ToolWindowId = ToolWindowId::new("exception-settings");

/// What the tab and the title bar say.
const TITLE: &str = "Exception Settings";

/// Where the tab stands below the documents: after that of the Task List.
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(160));

/// The state with the groups and their types (DEBUGRUN-069).
const EXCEPTIONS_STATE: &str = "debug.exception-settings";

/// The state of the window (DEBUGRUN-069).
const WINDOW_STATE: &str = "exception-settings.window";

/// Adds Exception Settings to `app`: its settings, its commands, the states `debug.exception-settings` and `exception-settings.window`, and the tool window in
/// `docking`, which Debug > Windows > Exception Settings shows. From then on the debugger pauses at what the user chose there. With it comes the window that
/// shows the exception of a pause at its statement, with the state `debug.exception` (DEBUGRUN-061).
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_exception_settings_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &EXCEPTIONS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let service = app.new(ExceptionSettingsService::new);
    register_commands(app, &service)?;
    register_exception_window(app, &service)?;
    let listed = service.clone();
    StateRegistry::register(
        app,
        EXCEPTIONS_STATE,
        "The exceptions at which a debugged program pauses, in groups: for each group whether it breaks at all, some or none of its types, and its types, each with whether the program breaks where one is thrown, whether it continues when only other code than the user's handles one, and whether the user added it. The type * stands for all that are not in the list.",
        Rc::new(move |reader_app| listed.read(reader_app).state()),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let window = app.new(|context| ExceptionSettingsWindow::new(&service, docking, context));
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The window Exception Settings: its toolbar, the text of the search box, whether only what is checked is shown, whether the line for the name of a new type is open, the columns in the order shown with their widths in pixels, the rows on the screen, the text in place of rows, and the context menu.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new(TITLE, &window, app);
    register_tool_window(app, docking, EXCEPTION_SETTINGS_WINDOW, tool_window(entry, PLACE).closed_at_first(), show_command())?;
    Ok(())
}

/// The window: the toolbar, the line for the name of a new type while it is open, and the tree. What is shown and selected belongs to the
/// [`ExceptionSettingsService`].
#[derive(Debug)]
struct ExceptionSettingsWindow {
    /// The exceptions.
    service: Entity<ExceptionSettingsService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<ExceptionRows>>,
    /// The row that was selected when the list was refreshed, to show it once another is.
    selected: Option<ExceptionRowKey>,
    /// The search box.
    search_field: Entity<TextField>,
    /// The text that was searched for when the box was filled last.
    filled_text: String,
    /// The text box for the name of a new type.
    name_field: Entity<TextField>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where a context menu was asked for by a right-click. It is opened at the next render, where a window is at hand.
    pending_context_menu: Option<Point<Pixels>>,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The subscriptions to the exceptions, the list control and the text boxes.
    _subscriptions: [Subscription; 4],
    /// The subscriptions that keep the columns as the setting says.
    _column_subscriptions: [Subscription; 2],
}

impl ExceptionSettingsWindow {
    /// Creates the window that shows the exceptions of `service`.
    fn new(service: &Entity<ExceptionSettingsService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let columns = exception_settings_content(&ActiveTheme::of(context).metrics);
        let rows = service.read(context).rows().clone();
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let list = context.new(|_| {
            ColumnList::new("exception-settings", columns, rows, move |app| selecting.read(app).selection(), list_focus).with_hidden_at_first(&HIDDEN_AT_FIRST)
        });
        let style = dialog_text_field_style(context);
        let [search_field, name_field] = [(); 2].map(|()| context.new(|field_context| TextField::new("", style, field_context).keeping_focus()));
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<ExceptionRowKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&search_field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.search(field.read(field_context).text().to_owned(), field_context),
                // What is typed is searched for at once, and the window handles Esc itself.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.subscribe(&name_field, |_, _, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Submitted(name) => {
                    let arguments = CommandArguments::default().with("type", name.clone());
                    field_context.defer(move |app| {
                        // The status bar says why a name was refused, and the line stays open with it.
                        if CommandDispatcher::run(ADD_EXCEPTION, &arguments, app) == CommandOutcome::Completed {
                            run(ADD, &CommandArguments::default(), app);
                        }
                    });
                }
                TextFieldEvent::Changed | TextFieldEvent::Cancelled => {}
            }),
        ];
        let column_subscriptions = follow_column_setting(&list, COLUMNS_SETTING, context);
        Self {
            service: service.clone(),
            docking: docking.clone(),
            list,
            selected: None,
            search_field,
            filled_text: String::new(),
            name_field,
            context_menu: None,
            pending_context_menu: None,
            focus_handle,
            _subscriptions: subscriptions,
            _column_subscriptions: column_subscriptions,
        }
    }

    /// Shows the exceptions as they are now, and the selected row if that is another one than before.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let service = self.service.read(context);
        let (rows, message, selected) = (service.rows().clone(), service.message().map(SharedString::from), service.selected());
        let search = service.filter().search.clone();
        if self.filled_text != search {
            self.search_field.update(context, |field, field_context| {
                if field.text() != search {
                    field.set_text(&search, field_context);
                }
            });
            self.filled_text = search;
        }
        let is_moved = selected != self.selected;
        self.selected = selected;
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, message, list_context);
            if let Some(key) = selected.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Shows only the types with `text`, by the command for it.
    fn search(&self, text: String, context: &mut Context<'_, Self>) {
        // The box is filled with what a command searched for, and that needs no command of the user.
        if self.service.read(context).filter().search != text {
            context.defer(move |app| run(SEARCH, &CommandArguments::default().with("text", text), app));
        }
    }

    /// Returns the arguments that name the row `key` to the commands, or `None` for a row that is gone.
    fn row_arguments(&self, key: ExceptionRowKey, app: &App) -> Option<CommandArguments> {
        let (name, value) = self.service.read(app).rows().row_of(key)?.target.argument();
        Some(CommandArguments::default().with(name, value))
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<ExceptionRowKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, .. } => self.run_on_row(SELECT_ROW, key, context),
            ColumnListEvent::Activated(key) => {
                self.run_on_row(SELECT_ROW, key, context);
                if matches!(key, ExceptionRowKey::Group(_)) {
                    self.run_on_row(TOGGLE_GROUP, key, context);
                }
            }
            ColumnListEvent::CheckClicked(key) => self.toggle_check(key, context),
            ColumnListEvent::ContextMenuRequested { key, position } => {
                if let Some(row) = key {
                    self.run_on_row(SELECT_ROW, row, context);
                }
                self.pending_context_menu = Some(position);
                context.notify();
            }
            // Its headings do not sort and have no filters. What the user does with the columns goes into their setting.
            ColumnListEvent::HeadingClicked(_) | ColumnListEvent::FilterRequested(_) | ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Runs `command` on the row `key`, after the current update.
    fn run_on_row(&self, command: CommandId, key: ExceptionRowKey, context: &mut Context<'_, Self>) {
        if let Some(arguments) = self.row_arguments(key, context) {
            context.defer(move |app| run(command, &arguments, app));
        }
    }

    /// Selects the row `key` and turns its check box around. That of a group with some of its types checked is checked then (DEBUGRUN-065).
    fn toggle_check(&self, key: ExceptionRowKey, context: &mut Context<'_, Self>) {
        self.run_on_row(SELECT_ROW, key, context);
        let service = self.service.read(context);
        let is_on = service.rows().row_of(key).and_then(|row| service.flags_of(&row.target)).is_some_and(|flags| flags.breaks);
        if let Some(arguments) = self.row_arguments(key, context) {
            context.defer(move |app| run(SET_BREAK, &arguments.with("on", (!is_on).to_string()), app));
        }
    }

    /// Opens the context menu at `position` in the window.
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let items = context_menu(self.service.read(context), context);
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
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

    /// Handles a key pressed in the window, but not in one of its text boxes: Space turns the check box of the selected row around, Right and Left expand and
    /// collapse a group, and the list has the others.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let is_handled = !event.keystroke.modifiers.modified() && self.row_key_down(&event.keystroke.key, context);
        if is_handled || self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Does what `key` does with the selected row, and returns whether it does anything.
    fn row_key_down(&self, key: &str, context: &mut Context<'_, Self>) -> bool {
        let service = self.service.read(context);
        let Some(selected) = service.selected() else { return false };
        let is_expanded = service.rows().row_of(selected).and_then(|row| row.is_expanded);
        match (key, is_expanded) {
            ("space", _) => self.toggle_check(selected, context),
            ("right", Some(false)) | ("left", Some(true)) => self.run_on_row(TOGGLE_GROUP, selected, context),
            (_, _) => return false,
        }
        true
    }

    /// Handles Esc in a text box before the box gets it. In the search box it empties the box, and goes on to the active document when that is empty. In the
    /// one for a name it closes the line, and the list has the focus again.
    fn text_box_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if event.keystroke.key != "escape" || event.keystroke.modifiers.modified() {
            return;
        }
        if self.name_field.focus_handle(context).is_focused(window) {
            context.defer(|app| run(ADD, &CommandArguments::default(), app));
        } else if self.search_field.focus_handle(context).is_focused(window) && !self.search_field.read(context).text().is_empty() {
            self.search(String::new(), context);
        } else {
            return;
        }
        context.stop_propagation();
    }

    /// Gives the line for a name the focus when the user has just opened it, empty, and the list when the line is gone that had it.
    fn move_focus(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        let name_focus = self.name_field.focus_handle(context);
        if self.service.update(context, |service, _| service.take_focus_wish()) {
            self.name_field.update(context, |field, field_context| field.set_text("", field_context));
            window.focus(&name_focus, context);
        } else if name_focus.is_focused(window) && !self.service.read(context).is_name_line_open() {
            window.focus(&self.focus_handle, context);
        }
    }

    /// Returns the line for the name of a new type while it is open (DEBUGRUN-066, THEMEDARK-642).
    fn render_name_line(&self, window: &Window, context: &Context<'_, Self>) -> Option<Div> {
        if !self.service.read(context).is_name_line_open() {
            return None;
        }
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let text_box = dialog_text_box(&self.name_field, "Namespace.TypeName".into(), window, context).w(to_pixels(metrics.exception_settings_name_box_width));
        let line = div().debug_selector(|| "exception-settings-name-line".to_owned()).flex_none().h(to_pixels(metrics.tool_window_toolbar_height));
        let label = div().flex_none().text_color(to_color(theme.colors.text_secondary)).child("Full name of the exception type:");
        let gap = to_pixels(metrics.list_cell_inset);
        Some(line.flex().items_center().px(gap).gap(gap).overflow_hidden().child(label).child(text_box))
    }

    /// Returns what a person sees of the window (DEBUGRUN-069). Rows are on the screen only while the window is.
    fn state(&self, app: &App) -> Value {
        let (list, service) = (self.list.read(app), self.service.read(app));
        let positions = if self.docking.read(app).is_shown(EXCEPTION_SETTINGS_WINDOW) { list.rows_on_screen(app) } else { 0..0 };
        let filter = service.filter();
        json!({
            "toolbar": toolbar_state(&toolbar_items(filter.shows_only_enabled, &ActiveTheme::of(app).metrics, |search_box| search_box), app),
            "search": filter.search,
            "showsOnlyEnabled": filter.shows_only_enabled,
            "isNameLineOpen": service.is_name_line_open(),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "rows": positions.filter_map(|position| row_state(service, position)).collect::<Vec<_>>(),
            "rowCount": service.rows().row_count(),
            "message": service.message(),
            "contextMenu": menu_rows_state(&context_menu(service, app), app),
            "isContextMenuOpen": self.context_menu.is_some(),
        })
    }
}

impl Focusable for ExceptionSettingsWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ExceptionSettingsWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.move_focus(window, context);
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        let shows_only_enabled = self.service.read(context).filter().shows_only_enabled;
        let items = toolbar_items(shows_only_enabled, &ActiveTheme::of(context).metrics, |search_box| search_box.with_field(self.search_field.clone()));
        let whole = div()
            .id("exception-settings-window")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .capture_key_down(context.listener(Self::text_box_key_down))
            .on_key_down(context.listener(Self::key_down))
            .child(tool_window_toolbar(items, context))
            .children(self.render_name_line(window, context))
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()));
        // In a text box the keys of the list belong to its text.
        let is_typing = [&self.search_field, &self.name_field].into_iter().any(|field| field.focus_handle(context).is_focused(window));
        if is_typing { whole } else { whole.key_context(EXCEPTION_SETTINGS_KEY_CONTEXT) }
    }
}

/// Runs `command` with `arguments`.
fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "Exception Settings");
}

/// Returns the row at `position` as state: what commands call it, what it says in each column, and what its check box says.
fn row_state(service: &ExceptionSettingsService, position: usize) -> Option<Value> {
    let row = service.rows().row(position)?;
    let (name, value) = row.target.argument();
    let mut state = Map::new();
    state.insert(name.to_owned(), json!(value));
    for column in ExceptionColumn::ALL {
        state.insert(column.id().to_owned(), json!(text(row, column)));
    }
    state.insert("breaks".to_owned(), json!(breaks_name(row.check)));
    state.insert("isSelected".to_owned(), json!(service.selected() == service.rows().key_at(position)));
    state.extend(row.is_expanded.map(|is_expanded| ("isExpanded".to_owned(), json!(is_expanded))));
    Some(Value::Object(state))
}
