//! The [`BookmarksWindow`] type and its registration (BOOKMARK-040 to BOOKMARK-046, BOOKMARK-060).

use std::{mem, rc::Rc};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId, MenuItem};
use rustide_user_interface::{
    ActiveTheme, CheckState, ColumnList, ColumnListEvent, ColumnListPointerEvent, CommandDispatcher, DefaultPlace, DockingService, GroupPlace, ListRows as _,
    MenuPopup, MenuPopupEvent, RegistrationError, StateRegistry, ToolWindowEntry, ToolWindowId, ToolbarButton, ToolbarItem, command_tooltip,
    follow_column_setting, menu_rows_state, register_tool_window, tool_window, tool_window_toolbar, toolbar_state,
};
use serde_json::{Map, Value, json};

use crate::{
    bookmark_column::{BookmarkColumn, COLUMNS_SETTING, bookmarks_content},
    bookmark_commands::{NEXT, NEXT_IN_FOLDER, PREVIOUS, PREVIOUS_IN_FOLDER, SWITCH_ALL, TOGGLE},
    bookmark_rows::{BookmarkRow, BookmarkRowKey, BookmarkRows},
    bookmarks_view::BookmarksView,
    row_argument::RowArgument,
    window_commands::{
        AFTER_FILE, AFTER_LINE, BEFORE_FOLDER, BOOKMARKS_KEY_CONTEXT, DELETE, GO_TO, INTO, MOVE, NEW_FOLDER, RENAME, SELECT_ROW, SET_ENABLED, SWITCH_SELECTED,
        TOGGLE_FOLDER, show_command,
    },
};

/// The tool window identifier of Bookmarks.
const BOOKMARKS_WINDOW: ToolWindowId = ToolWindowId::new("bookmarks");

/// What the tab and the title bar say.
const TITLE: &str = "Bookmarks";

/// Where the tab stands below the documents: after that of Breakpoints.
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(157));

/// The state of the window.
const WINDOW_STATE: &str = "bookmarks.window";

/// The most rows that the state gives.
const MOST_ROWS_GIVEN: usize = 200;

/// Adds the window that shows `view` to `docking`, with its state `bookmarks.window`. View > Bookmark Window shows it.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_bookmarks_window(app: &mut App, view: &Entity<BookmarksView>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let window = app.new(|context| BookmarksWindow::new(view, context));
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The Bookmarks window: its toolbar, the columns in the order shown with their widths in pixels, the first 200 rows and the number of all of them, the text in place of rows, the menu of a row, and whether a name is being typed. An agent reads only the bookmarks in files that it may use, and only the folders that hold such a one or none.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new(TITLE, &window, app);
    register_tool_window(app, docking, BOOKMARKS_WINDOW, tool_window(entry, PLACE).closed_at_first(), show_command())?;
    Ok(())
}

/// The window: the toolbar and the tree. What is shown and selected belongs to the [`BookmarksView`].
#[derive(Debug)]
struct BookmarksWindow {
    /// What is shown.
    view: Entity<BookmarksView>,
    /// The list control.
    list: Entity<ColumnList<BookmarkRows>>,
    /// The row that the keys went on from when the list was drawn last, to show it once another is.
    current: Option<BookmarkRowKey>,
    /// The text box that had the focus when the window was drawn last.
    focused_box: Option<FocusHandle>,
    /// The open menu of a row and the subscription to its events.
    row_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where a menu was asked for by a right click or a key. It is opened at the next render, where a window is at hand.
    pending_row_menu: Option<Point<Pixels>>,
    /// The focus handle of the window.
    focus_handle: FocusHandle,
    /// The subscriptions to the view and the list control.
    _subscriptions: [Subscription; 3],
    /// The subscriptions that keep the columns as the setting says.
    _column_subscriptions: [Subscription; 2],
}

impl BookmarksWindow {
    /// Creates the window that shows `view`.
    fn new(view: &Entity<BookmarksView>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let columns = bookmarks_content(&ActiveTheme::of(context).metrics);
        let (selecting, list_focus) = (view.clone(), focus_handle.clone());
        let list = context.new(|_| ColumnList::new("bookmarks", columns, BookmarkRows::default(), move |app| selecting.read(app).selection(), list_focus));
        let subscriptions = [
            context.observe(view, |_, _, observer_context| observer_context.notify()),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<BookmarkRowKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&list, |this, _, event: &ColumnListPointerEvent<BookmarkRowKey>, list_context| match event {
                ColumnListPointerEvent::RowDropped { key, before } => this.drop_row(*key, *before, list_context),
                // There are no groups, links and buttons, and the list was not asked to tell the rest.
                ColumnListPointerEvent::ExpanderClicked(_)
                | ColumnListPointerEvent::LinkClicked { .. }
                | ColumnListPointerEvent::ButtonClicked { .. }
                | ColumnListPointerEvent::SortingAdded(_)
                | ColumnListPointerEvent::RowHovered(_)
                | ColumnListPointerEvent::CellOpened { .. } => {}
            }),
        ];
        let column_subscriptions = follow_column_setting(&list, COLUMNS_SETTING, context);
        Self {
            view: view.clone(),
            list,
            current: None,
            focused_box: None,
            row_menu: None,
            pending_row_menu: None,
            focus_handle,
            _subscriptions: subscriptions,
            _column_subscriptions: column_subscriptions,
        }
    }

    /// Gives the list the rows as they are now. This runs when the window is drawn, so that a window that nobody sees costs nothing when bookmarks move with
    /// the text that the user types (BOOKMARK-052).
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let view = self.view.read(context);
        let rows = view.rows(context);
        let message = message_of(&rows).map(SharedString::from);
        let text_box = view.name_box().map(|(key, field)| (key, BookmarkColumn::Name.id(), field.clone()));
        let current = view.selection().current(&rows);
        let is_moved = current != self.current;
        self.current = current;
        self.list.update(context, |list, list_context| {
            if !list.rows().is_same(&rows) {
                list.set_rows(rows, message, list_context);
            }
            list.set_text_box(text_box, list_context);
            if let Some(key) = current.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
    }

    /// Returns the row `key` as it is now.
    fn row(&self, key: BookmarkRowKey, app: &App) -> Option<BookmarkRow> {
        self.view.read(app).rows(app).row_of(key).cloned()
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<BookmarkRowKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => {
                if let Some(row) = self.row(key, context) {
                    run_later(SELECT_ROW, RowArgument::arguments_for(&row).with("selection", change.name()), context);
                }
            }
            ColumnListEvent::Activated(key) => {
                let Some(row) = self.row(key, context) else { return };
                let command = if matches!(row, BookmarkRow::Folder { .. }) { TOGGLE_FOLDER } else { GO_TO };
                run_later(command, RowArgument::arguments_for(&row), context);
            }
            ColumnListEvent::CheckClicked(key) => {
                let Some(row) = self.row(key, context) else { return };
                let is_on = row.check() != CheckState::Checked;
                run_later(SET_ENABLED, RowArgument::arguments_for(&row).with("on", is_on.to_string()), context);
            }
            ColumnListEvent::ContextMenuRequested { key, position } => {
                // A row that is selected already keeps the others selected.
                if let Some(row) = key.filter(|key| !self.view.read(context).selection().contains(*key)).and_then(|key| self.row(key, context)) {
                    run_later(SELECT_ROW, RowArgument::arguments_for(&row), context);
                }
                self.pending_row_menu = key.map(|_| position);
                context.notify();
            }
            // The headings neither sort nor filter, and what the user does with the columns goes into their setting.
            ColumnListEvent::HeadingClicked(_) | ColumnListEvent::FilterRequested(_) | ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Moves the row `key`, which the user has dropped before the row `before` or behind the last one (BOOKMARK-045). A bookmark goes behind the row above that
    /// place, and into the folder that this row is or is in; a folder goes before the next folder below it.
    fn drop_row(&self, key: BookmarkRowKey, before: Option<BookmarkRowKey>, context: &mut Context<'_, Self>) {
        let rows = self.view.read(context).rows(context);
        let Some(row) = rows.row_of(key) else { return };
        let end = before.and_then(|other| rows.position(other)).unwrap_or_else(|| rows.row_count());
        let arguments = RowArgument::arguments_for(row);
        let arguments = match row {
            BookmarkRow::Folder { .. } => {
                let mut below = (end..rows.row_count()).filter_map(|position| rows.row(position));
                match below.find_map(|other| folder_name(other).filter(|_| other.key() != key)) {
                    Some(name) => arguments.with(BEFORE_FOLDER, name),
                    None => arguments,
                }
            }
            BookmarkRow::Bookmark { .. } => match end.checked_sub(1).and_then(|above| rows.row(above)) {
                None => arguments,
                Some(BookmarkRow::Folder { folder, .. }) => arguments.with(INTO, &*folder.name),
                Some(BookmarkRow::Bookmark { bookmark, .. }) => {
                    let folder = bookmark.folder.and_then(|id| rows.row_of(BookmarkRowKey::Folder(id))).and_then(folder_name);
                    let placed = arguments.with(AFTER_FILE, bookmark.path.to_string_lossy()).with(AFTER_LINE, bookmark.place.line.to_string());
                    placed.with(INTO, folder.unwrap_or_default())
                }
            },
        };
        run_later(MOVE, arguments, context);
    }

    /// Opens the menu of a row at `position` in the window.
    fn open_row_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let popup = context.new(|popup_context| MenuPopup::new(row_menu(), position, window, popup_context));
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

    /// Gives the focus to the text box that the user has just opened, takes the name when they leave the box, and gives the focus back to the list when the box
    /// that had it is gone. This runs while the window is drawn.
    fn follow_box_focus(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        let (wanted, open) = self.view.update(context, |view, view_context| {
            let wanted = view.take_wanted_focus(view_context);
            (wanted, view.name_box().map(|(_, field)| field.focus_handle(view_context)))
        });
        let focused = open.clone().filter(|field| field.is_focused(window));
        let before = mem::replace(&mut self.focused_box, focused.clone());
        if let Some(left) = before.filter(|_| focused.is_none()) {
            if open.as_ref() == Some(&left) {
                self.view.update(context, |view, view_context| view.apply_renaming(view_context));
            } else if window.focused(context) == Some(left) {
                let list_focus = self.focus_handle.clone();
                window.defer(context, move |later_window, app| later_window.focus(&list_focus, app));
            }
        }
        if let Some(handle) = wanted {
            window.defer(context, move |later_window, app| later_window.focus(&handle, app));
        }
    }

    /// Handles a key pressed in the window, but not in its text box: Right and Left open and close a folder, and the list has the others that are no shortcut.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let is_handled = !event.keystroke.modifiers.modified() && self.fold_key_down(&event.keystroke.key, context);
        if is_handled || self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Opens or closes the folder whose row was selected last when `key` does that, and returns whether it does.
    fn fold_key_down(&self, key: &str, context: &mut Context<'_, Self>) -> bool {
        let Some(row) = self.current.and_then(|current| self.row(current, context)) else { return false };
        let BookmarkRow::Folder { is_open, .. } = row else { return false };
        let is_fold = matches!((key, is_open), ("right", false) | ("left", true));
        if is_fold {
            run_later(TOGGLE_FOLDER, RowArgument::arguments_for(&row), context);
        }
        is_fold
    }

    /// Returns what a person sees of the window, as far as whoever reads it now is given it (BOOKMARK-060, BOOKMARK-061).
    fn state(&self, app: &App) -> Value {
        let (view, list) = (self.view.read(app), self.list.read(app));
        let rows = view.rows(app);
        let given = (0..rows.row_count().min(MOST_ROWS_GIVEN)).filter_map(|position| rows.row(position)).map(|row| row_state(view, row));
        json!({
            "toolbar": toolbar_state(&toolbar_items(app), app),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "rows": given.collect::<Vec<_>>(),
            "rowCount": rows.row_count(),
            "message": message_of(&rows),
            "contextMenu": menu_rows_state(&row_menu(), app),
            "isContextMenuOpen": self.row_menu.is_some(),
            "isRenaming": view.name_box().is_some(),
        })
    }
}

impl Focusable for BookmarksWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BookmarksWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.refresh(context);
        self.follow_box_focus(window, context);
        if let Some(position) = self.pending_row_menu.take() {
            self.open_row_menu(position, window, context);
        }
        let whole = div()
            .id("bookmarks-window")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(tool_window_toolbar(toolbar_items(context), context))
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.row_menu.as_ref().map(|(popup, _)| popup.clone()));
        // In the text box the keys of the list belong to its text.
        if self.focused_box.is_some() { whole } else { whole.key_context(BOOKMARKS_KEY_CONTEXT) }
    }
}

/// Runs `command` with `arguments` after the current update.
fn run_later(command: CommandId, arguments: CommandArguments, app: &mut App) {
    app.defer(move |deferred_app| {
        let outcome = CommandDispatcher::run(command, &arguments, deferred_app);
        tracing::debug!(%command, ?outcome, "the Bookmarks window");
    });
}

/// Returns the controls of the toolbar, left to right (BOOKMARK-041).
fn toolbar_items(app: &App) -> Vec<ToolbarItem> {
    let button = |command: CommandId, icon: &'static str| ToolbarItem::Button(ToolbarButton::new(command, icon, command_tooltip(command, app)));
    vec![
        button(TOGGLE, "bookmark"),
        ToolbarItem::Separator,
        button(NEW_FOLDER, "new-folder"),
        ToolbarItem::Separator,
        button(PREVIOUS, "previous-bookmark"),
        button(NEXT, "next-bookmark"),
        ToolbarItem::Separator,
        button(PREVIOUS_IN_FOLDER, "previous-bookmark-in-folder"),
        button(NEXT_IN_FOLDER, "next-bookmark-in-folder"),
        ToolbarItem::Separator,
        button(SWITCH_ALL, "switch-bookmarks"),
        ToolbarItem::Separator,
        button(DELETE, "remove"),
    ]
}

/// Returns the menu of the selected rows (BOOKMARK-046).
fn row_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::Command(GO_TO),
        MenuItem::Separator,
        MenuItem::Command(RENAME),
        MenuItem::Command(SWITCH_SELECTED),
        MenuItem::Separator,
        MenuItem::Command(DELETE),
    ]
}

/// Returns what stands in place of `rows` when there are none.
fn message_of(rows: &BookmarkRows) -> Option<&'static str> {
    (rows.row_count() == 0).then_some("There are no bookmarks.")
}

/// Returns the name of the folder that `row` stands for, or `None` for a bookmark.
fn folder_name(row: &BookmarkRow) -> Option<&str> {
    match row {
        BookmarkRow::Folder { folder, .. } => Some(&folder.name),
        BookmarkRow::Bookmark { .. } => None,
    }
}

/// Returns `row` of `view` as state: what commands call it, what it says in each column, and what is so of it.
fn row_state(view: &BookmarksView, row: &BookmarkRow) -> Value {
    let mut state = Map::new();
    match row {
        BookmarkRow::Bookmark { bookmark, .. } => {
            state.insert("file".to_owned(), json!(bookmark.path.to_string_lossy()));
            state.insert("line".to_owned(), json!(bookmark.place.line));
            state.insert("isEnabled".to_owned(), json!(bookmark.is_enabled));
        }
        BookmarkRow::Folder { folder, check, is_open } => {
            let enabled = match check {
                CheckState::Checked => "all",
                CheckState::Mixed => "some",
                CheckState::Unchecked => "none",
            };
            state.insert("folder".to_owned(), json!(&*folder.name));
            state.insert("enabled".to_owned(), json!(enabled));
            state.insert("isExpanded".to_owned(), json!(is_open));
        }
    }
    let texts: Map<String, Value> = BookmarkColumn::ALL.into_iter().map(|column| (column.id().to_owned(), json!(row.text(column)))).collect();
    state.insert("texts".to_owned(), Value::Object(texts));
    state.insert("level".to_owned(), json!(row.level()));
    state.insert("isSelected".to_owned(), json!(view.selection().contains(row.key())));
    Value::Object(state)
}
