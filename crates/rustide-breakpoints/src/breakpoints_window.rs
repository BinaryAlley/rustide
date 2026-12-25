//! The [`BreakpointsWindow`] type and its registration (BREAKPOINT-040 to BREAKPOINT-042, BREAKPOINT-060 to BREAKPOINT-064, BREAKPOINT-070, BREAKPOINT-075).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{
    ActiveTheme, CheckState, ColumnList, ColumnListEvent, ColumnSorting, CommandDispatcher, DefaultPlace, DockingService, GroupPlace, ListRows as _, MenuPopup,
    MenuPopupEvent, RegistrationError, StateRegistry, TextField, TextFieldEvent, ToolWindowEntry, ToolWindowId, dialog_text_field_style, follow_column_setting,
    is_context_menu_key, menu_rows_state, register_tool_window, tool_window, tool_window_toolbar, toolbar_state,
};
use serde_json::{Map, Value, json};

use crate::{
    breakpoint_column::{BreakpointColumn, COLUMNS_SETTING, HIDDEN_AT_FIRST},
    breakpoint_rows::{BreakpointRow, BreakpointRowKey, BreakpointRows},
    breakpoints_columns::breakpoints_content,
    breakpoints_toolbar::{MenuButtons, toolbar_items},
    breakpoints_view::BreakpointsView,
    open_menu::OpenMenu,
    row_argument::RowArgument,
    window_commands::{BREAKPOINTS_KEY_CONTEXT, GO_TO_SOURCE, SEARCH, SELECT_ROW, SET_ENABLED, SORT, TOGGLE_GROUP, show_command},
    window_menus::row_menu,
    words_form::WordsForm,
};

/// The tool window identifier of Breakpoints.
pub(crate) const BREAKPOINTS_WINDOW: ToolWindowId = ToolWindowId::new("breakpoints");

/// What the tab and the title bar say.
const TITLE: &str = "Breakpoints";

/// Where the tab stands below the documents: after that of the Task List.
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(155));

/// The state of the window.
const WINDOW_STATE: &str = "breakpoints.window";

/// The most rows that the state gives.
const MOST_ROWS_GIVEN: usize = 200;

/// Adds the window that shows `view` to `docking`, with its state `breakpoints.window`. Debug > Windows > Breakpoints shows it.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_breakpoints_window(app: &mut App, view: &Entity<BreakpointsView>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let window = app.new(|context| BreakpointsWindow::new(view, context));
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The Breakpoints window: its toolbar, the text of the search box, the columns in the order shown with their widths in pixels, what the list is sorted by, the first 200 rows and the number of all of them, the text in place of rows, the menu of a row, and the open dialog. An agent reads only the breakpoints in files that it may use, and only the groups that hold such a one or none.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new(TITLE, &window, app);
    register_tool_window(app, docking, BREAKPOINTS_WINDOW, tool_window(entry, PLACE).closed_at_first(), show_command())?;
    Ok(())
}

/// The window: the toolbar and the tree. What is shown and selected belongs to the [`BreakpointsView`].
#[derive(Debug)]
struct BreakpointsWindow {
    /// What is shown.
    view: Entity<BreakpointsView>,
    /// The list control.
    list: Entity<ColumnList<BreakpointRows>>,
    /// The row that the keys went on from when the list was drawn last, to show it once another is.
    current: Option<BreakpointRowKey>,
    /// The search box.
    search_field: Entity<TextField>,
    /// Where the buttons are that open menus.
    buttons: MenuButtons,
    /// The menu of a button that is drawn, and the subscription to its events.
    drawn_menu: Option<(OpenMenu, Entity<MenuPopup>, Subscription)>,
    /// The open menu of a row and the subscription to its events.
    row_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where a menu was asked for by a right click or a key. It is opened at the next render, where a window is at hand.
    pending_row_menu: Option<Point<Pixels>>,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The subscriptions to the view, the list control and the search box.
    _subscriptions: [Subscription; 3],
    /// The subscriptions that keep the columns as the setting says.
    _column_subscriptions: [Subscription; 2],
}

impl BreakpointsWindow {
    /// Creates the window that shows `view`.
    fn new(view: &Entity<BreakpointsView>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let columns = breakpoints_content(&ActiveTheme::of(context).metrics);
        let (selecting, list_focus) = (view.clone(), focus_handle.clone());
        let list = context.new(|_| {
            let empty = BreakpointRows::default();
            let list = ColumnList::new("breakpoints", columns, empty, move |app| selecting.read(app).selection(), list_focus);
            list.with_hidden_at_first(&HIDDEN_AT_FIRST).with_sortable_headings()
        });
        let style = dialog_text_field_style(context);
        let search_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let subscriptions = [
            context.observe(view, |this, _, observer_context| this.follow_search(observer_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<BreakpointRowKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&search_field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.search(field.read(field_context).text().to_owned(), field_context),
                // What is typed is searched for at once, and the window handles Esc itself.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
        ];
        let column_subscriptions = follow_column_setting(&list, COLUMNS_SETTING, context);
        Self {
            view: view.clone(),
            list,
            current: None,
            search_field,
            buttons: MenuButtons::default(),
            drawn_menu: None,
            row_menu: None,
            pending_row_menu: None,
            focus_handle,
            _subscriptions: subscriptions,
            _column_subscriptions: column_subscriptions,
        }
    }

    /// Shows in the search box what is searched for, when a command changed it.
    fn follow_search(&self, context: &mut Context<'_, Self>) {
        let search = self.view.read(context).view().search.clone();
        self.search_field.update(context, |field, field_context| {
            if field.text() != search {
                field.set_text(&search, field_context);
            }
        });
        context.notify();
    }

    /// Gives the list the rows as they are now. This runs when the window is drawn, so that a window that nobody sees costs nothing when breakpoints move
    /// with the text that the user types.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let view = self.view.read(context);
        let (rows, sorting) = (view.rows(context), view.view().sorting);
        let message = message_of(&rows, &view.view().search).map(SharedString::from);
        let current = view.selection().current(&rows);
        let is_moved = current != self.current;
        self.current = current;
        self.list.update(context, |list, list_context| {
            if !list.rows().is_same(&rows) {
                list.set_rows(rows, message, list_context);
            }
            list.set_sorting(sorting, list_context);
            if let Some(key) = current.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
    }

    /// Searches for `text` by the command for it.
    fn search(&self, text: String, context: &mut Context<'_, Self>) {
        // The box is filled with what a command searched for, and that needs no command of the user.
        if self.view.read(context).view().search != text {
            run_later(SEARCH, CommandArguments::default().with("text", text), context);
        }
    }

    /// Returns the row `key` as it is now.
    fn row(&self, key: BreakpointRowKey, app: &App) -> Option<BreakpointRow> {
        self.view.read(app).rows(app).row_of(key).cloned()
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<BreakpointRowKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => {
                if let Some(row) = self.row(key, context) {
                    run_later(SELECT_ROW, RowArgument::arguments_for(&row).with("selection", change.name()), context);
                }
            }
            ColumnListEvent::Activated(key) => {
                let Some(row) = self.row(key, context) else { return };
                let command = if matches!(row, BreakpointRow::Group { .. }) { TOGGLE_GROUP } else { GO_TO_SOURCE };
                run_later(command, RowArgument::arguments_for(&row), context);
            }
            ColumnListEvent::CheckClicked(key) => {
                let Some(row) = self.row(key, context) else { return };
                let is_on = row.check() != CheckState::Checked;
                run_later(SET_ENABLED, RowArgument::arguments_for(&row).with("on", is_on.to_string()), context);
            }
            ColumnListEvent::ContextMenuRequested { key, position } => {
                // A row that is selected already keeps the others selected (BREAKPOINT-062).
                if let Some(row) = key.filter(|key| !self.view.read(context).selection().contains(*key)).and_then(|key| self.row(key, context)) {
                    run_later(SELECT_ROW, RowArgument::arguments_for(&row), context);
                }
                self.pending_row_menu = key.map(|_| position);
                context.notify();
            }
            ColumnListEvent::HeadingClicked(column) => {
                let sorting = ColumnSorting::after_click(self.view.read(context).view().sorting, column);
                let arguments = sorting.map_or_else(
                    || CommandArguments::default().with("direction", "none"),
                    |sorting| CommandArguments::default().with("column", sorting.column).with("direction", sorting.direction.name()),
                );
                run_later(SORT, arguments, context);
            }
            // Its headings have no filters, and what the user does with the columns goes into their setting.
            ColumnListEvent::FilterRequested(_) | ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Opens the menu of a row at `position` in the window.
    fn open_row_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let items = row_menu(self.view.read(context), context);
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.row_menu = None;
                this.list.update(popup_context, |list, list_context| list.set_context_menu_open(false, list_context));
                popup_context.notify();
            }
        });
        self.row_menu = Some((popup, subscription));
        self.list.update(context, |list, list_context| list.set_context_menu_open(true, list_context));
    }

    /// Draws the menu of the button that a command opened, and takes away the one that is drawn when it is not open any more.
    fn follow_open_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let open = self.view.read(context).open_menu();
        if self.drawn_menu.as_ref().map(|(drawn, _, _)| *drawn) == open {
            return;
        }
        if let Some((_, popup, _)) = self.drawn_menu.take() {
            // The subscription is gone, so that the menu that takes its place stays open.
            popup.update(context, |menu, menu_context| menu.dismiss(window, menu_context));
        }
        let Some(menu) = open else { return };
        // Before the button was drawn its menu has no place. It is drawn with the next frame then.
        let Some(origin) = self.buttons.origin(menu) else { return };
        let items = menu.rows(context);
        let popup = context.new(|popup_context| MenuPopup::new(items, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.drawn_menu = None;
                this.view.update(popup_context, |view, view_context| view.set_open_menu(None, view_context));
                popup_context.notify();
            }
        });
        self.drawn_menu = Some((menu, popup, subscription));
    }

    /// Handles a key pressed in the window, but not in its search box: Right and Left open and close a group, Shift+F10 and the menu key open the menu of what
    /// is selected, and the list has the others that are no shortcut.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        if is_context_menu_key(&event.keystroke) {
            let view = self.view.read(context);
            let selected = view.selection().current_selected(&view.rows(context));
            self.pending_row_menu = selected.map(|key| self.list.read(context).menu_place(Some(key), context));
            context.notify();
            context.stop_propagation();
            return;
        }
        let is_handled = !event.keystroke.modifiers.modified() && self.fold_key_down(&event.keystroke.key, context);
        if is_handled || self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Opens or closes the group whose row was selected last when `key` does that, and returns whether it does.
    fn fold_key_down(&self, key: &str, context: &mut Context<'_, Self>) -> bool {
        let Some(row) = self.current.and_then(|current| self.row(current, context)) else { return false };
        let BreakpointRow::Group { is_open, .. } = row else { return false };
        let is_fold = matches!((key, is_open), ("right", false) | ("left", true));
        if is_fold {
            run_later(TOGGLE_GROUP, RowArgument::arguments_for(&row), context);
        }
        is_fold
    }

    /// Handles Esc in the search box before the box gets it: it empties the box, and goes back to the list when that is empty (BREAKPOINT-064).
    fn search_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_in_box = self.search_field.focus_handle(context).is_focused(window);
        if !is_in_box || event.keystroke.key != "escape" || event.keystroke.modifiers.modified() {
            return;
        }
        if self.search_field.read(context).text().is_empty() {
            window.focus(&self.focus_handle, context);
        } else {
            self.search(String::new(), context);
        }
        context.stop_propagation();
    }

    /// Returns what a person sees of the window, as far as whoever reads it now is given it (BREAKPOINT-075, BREAKPOINT-076).
    fn state(&self, app: &App) -> Value {
        let (view, list) = (self.view.read(app), self.list.read(app));
        let rows = view.rows(app);
        let given = (0..rows.row_count().min(MOST_ROWS_GIVEN)).filter_map(|position| row_state(view, &rows, position));
        json!({
            "toolbar": toolbar_state(&toolbar_items(view, &self.buttons, |search_box| search_box, app), app),
            "search": view.view().search,
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "sorting": view.view().sorting.map(|sorting| json!({ "column": sorting.column, "direction": sorting.direction.name() })),
            "rows": given.collect::<Vec<_>>(),
            "rowCount": rows.row_count(),
            "message": message_of(&rows, &view.view().search),
            "contextMenu": menu_rows_state(&row_menu(view, app), app),
            "isContextMenuOpen": self.row_menu.is_some(),
            "dialog": view.form(app).map(WordsForm::state),
        })
    }
}

impl Focusable for BreakpointsWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BreakpointsWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.refresh(context);
        if self.view.update(context, |view, _| view.take_search_focus_wish()) {
            window.focus(&self.search_field.focus_handle(context), context);
        }
        if let Some(position) = self.pending_row_menu.take() {
            self.open_row_menu(position, window, context);
        }
        self.follow_open_menu(window, context);
        let field = self.search_field.clone();
        let items = toolbar_items(self.view.read(context), &self.buttons, |search_box| search_box.with_field(field), context);
        let whole = div()
            .id("breakpoints-window")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .capture_key_down(context.listener(Self::search_key_down))
            .on_key_down(context.listener(Self::key_down))
            .child(tool_window_toolbar(items, context))
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.drawn_menu.as_ref().map(|(_, popup, _)| popup.clone()))
            .children(self.row_menu.as_ref().map(|(popup, _)| popup.clone()));
        // In the search box the keys of the list belong to its text.
        if self.search_field.focus_handle(context).is_focused(window) { whole } else { whole.key_context(BREAKPOINTS_KEY_CONTEXT) }
    }
}

/// Runs `command` with `arguments` after the current update.
fn run_later(command: CommandId, arguments: CommandArguments, app: &mut App) {
    app.defer(move |deferred_app| {
        let outcome = CommandDispatcher::run(command, &arguments, deferred_app);
        tracing::debug!(%command, ?outcome, "the Breakpoints window");
    });
}

/// Returns what stands in place of `rows` when there are none while `search` is searched for.
fn message_of(rows: &BreakpointRows, search: &str) -> Option<&'static str> {
    match (rows.row_count(), search.is_empty()) {
        (0, true) => Some("There are no breakpoints."),
        (0, false) => Some("No breakpoint matches the search."),
        _ => None,
    }
}

/// Returns the row at `position` of `rows` as state: what commands call it, what it says in each column, and what is so of it.
fn row_state(view: &BreakpointsView, rows: &BreakpointRows, position: usize) -> Option<Value> {
    let ((row, is_member), key) = (rows.row(position)?, rows.key_at(position)?);
    let mut state = Map::new();
    match row {
        BreakpointRow::Breakpoint { listed, .. } => {
            let breakpoint = &listed.breakpoint;
            state.insert("file".to_owned(), json!(breakpoint.path.to_string_lossy()));
            state.insert("line".to_owned(), json!(breakpoint.line()));
            state.insert("character".to_owned(), json!(breakpoint.column()));
            state.insert("isEnabled".to_owned(), json!(breakpoint.is_enabled));
        }
        BreakpointRow::Group { name, check, is_open } => {
            let enabled = match check {
                CheckState::Checked => "all",
                CheckState::Mixed => "some",
                CheckState::Unchecked => "none",
            };
            state.insert("group".to_owned(), json!(name));
            state.insert("enabled".to_owned(), json!(enabled));
            state.insert("isExpanded".to_owned(), json!(is_open));
        }
    }
    let texts: Map<String, Value> = BreakpointColumn::ALL.into_iter().map(|column| (column.id().to_owned(), json!(row.text(column)))).collect();
    state.insert("texts".to_owned(), Value::Object(texts));
    state.insert("level".to_owned(), json!(usize::from(is_member)));
    state.insert("isSelected".to_owned(), json!(view.selection().contains(key)));
    Some(Value::Object(state))
}
