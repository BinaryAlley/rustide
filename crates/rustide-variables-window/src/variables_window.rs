//! The [`VariablesWindow`] type and the registration of the windows (specs/debugger/variables.md).

use std::{mem, rc::Rc};

use gpui::{
    App, AppContext as _, Context, ElementInputHandler, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, ParentElement as _,
    Pixels, Point, Render, SharedString, Styled as _, Subscription, Window, canvas, div, prelude::FluentBuilder as _,
};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin};
use rustide_editor_view::CompletedInput as _;
use rustide_user_interface::{
    ActiveTheme, AgentPermissions, ColumnList, ColumnListEvent, ColumnListPointerEvent, CommandDispatcher, DefaultPlace, DockingService, DocumentWell,
    GroupPlace, ListRows as _, MenuPopup, MenuPopupEvent, QuestionService, READ_PROGRAM_OUTPUT, RegistrationError, SettingsRegistry, StatePart, StateRegistry,
    ToolWindowEntry, TypingReceiver, dim_headings_while_running, follow_column_setting, menu_rows_state, register_tool_window, text_drop_area, tool_window,
    tool_window_toolbar, toolbar_state,
};
use serde_json::{Map, Value, json};

use crate::{
    editor_watch::register_editor_rows,
    pointed_variable::{KEEP_EXPANDED_OPEN, register_values},
    quick_watch_commands::register_quick_watch_commands,
    row_box::RowBox,
    value_box::register_value_state,
    value_editing::VALUE_NOT_SET,
    variable_column::{COLUMNS_SETTING, VariableColumn},
    variable_row::{ADD_ITEM, VariableRow, VariableRowKey},
    variable_rows::VariableRows,
    variables_columns::variables_content,
    variables_service::{HEXADECIMAL, VariablesService},
    variables_toolbar::toolbar_items,
    variables_view::VariablesView,
    variables_window_kind::VariablesWindowKind,
    watch_changes::check_lists_can_change,
    watch_commands::{ADD_TEXT, EDIT, EDIT_MENU_COMMANDS, EVALUATE, MOVE, register_watch_commands},
    watch_number::WatchNumber,
    watching::begin_watching,
    window_commands::{EDIT_VALUE, SELECT_ROW, TOGGLE_ROW, VARIABLES_KEY_CONTEXT, context_menu, register_commands},
};

/// The key contexts of the windows with watches: the one of all windows with variables, and [`WATCH_KEY_CONTEXT`].
const KEY_CONTEXTS_OF_WATCH: &str = "Variables Watch";

/// Adds Locals, Autos and Watch 1 to Watch 4 to `app`: their settings, their commands, their states, such as `debug.locals` and `debug.watch-1`, and the tool
/// windows in `docking`, which Debug > Windows shows; what keeps the watches with the open solution; the dialog Quick Watch with its commands and its state
/// `debug.quick-watch`; and the box with the value at the pointer, with its state `debug.value-at-pointer`, which every text editor shows. From then on the
/// variables of a paused program are fetched at each pause. The text of a statement comes from `documents`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_variables_windows(app: &mut App, documents: &Entity<DocumentWell>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    SettingsRegistry::register(app, &HEXADECIMAL).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let service = app.new(|context| VariablesService::new(documents, context));
    SettingsRegistry::register(app, &KEEP_EXPANDED_OPEN).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    QuestionService::register(app, VALUE_NOT_SET)?;
    register_commands(app, &service)?;
    register_watch_commands(app, &service)?;
    register_editor_rows(app)?;
    register_values(app, &service)?;
    register_value_state(app, &service)?;
    for kind in VariablesWindowKind::ALL {
        let window = app.new(|context| VariablesWindow::new(kind, &service, docking, context));
        let shown = window.clone();
        let (state, description) = kind.state();
        StateRegistry::register_long(app, state, description, Rc::new(move |reader_app, part| shown.read(reader_app).state(part, reader_app)))
            .map_err(|id| RegistrationError::DuplicateState { id })?;
        let Some(docked) = kind.docked() else {
            register_quick_watch_commands(app, &service, &window)?;
            continue;
        };
        let entry = tool_window(ToolWindowEntry::new(kind.title(), &window, app), DefaultPlace::BelowDocuments(GroupPlace::new(docked.place)));
        let entry = if kind.watch().is_some() { entry.with_edit_commands(EDIT_MENU_COMMANDS) } else { entry };
        register_tool_window(app, docking, docked.id, entry.closed_at_first(), docked.show_command)?;
    }
    begin_watching(app, &service, docking)
}

/// One of the windows: the toolbar and the tree, or in the dialog Quick Watch only the tree. What is shown, open and selected belongs to the
/// [`VariablesService`].
#[derive(Debug)]
pub(crate) struct VariablesWindow {
    /// Which window it is.
    kind: VariablesWindowKind,
    /// The variables.
    service: Entity<VariablesService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<VariableRows>>,
    /// The row that was selected last when the list was refreshed, to show it once another is.
    selected: Option<VariableRowKey>,
    /// Takes the first character that is typed in the empty row, in a window with watches.
    typing_receiver: Option<Entity<TypingReceiver>>,
    /// The focus of the text box that was open when the window was drawn last.
    box_focus: Option<FocusHandle>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where a context menu was asked for by a right-click or a key. It is opened at the next render, where a window is at hand.
    pending_context_menu: Option<Point<Pixels>>,
    /// The focus handle of the window.
    focus_handle: FocusHandle,
    /// The subscriptions to the variables, the list control and what dims its headings.
    _subscriptions: [Subscription; 4],
    /// The subscriptions that keep the columns as the setting says, which those of the dialog do not follow (VARIABLES-136).
    _column_subscriptions: Option<[Subscription; 2]>,
}

impl VariablesWindow {
    /// Creates the window `kind` that shows the variables of `service`.
    fn new(kind: VariablesWindowKind, service: &Entity<VariablesService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let columns = variables_content(kind, &ActiveTheme::of(context).metrics);
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let list = context.new(|_| {
            ColumnList::new(kind.name(), columns, VariableRows::default(), move |app| &selecting.read(app).view(kind).selection, list_focus).with_opened_cells()
        });
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<VariableRowKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&list, |this, _, event: &ColumnListPointerEvent<VariableRowKey>, list_context| match event {
                ColumnListPointerEvent::ButtonClicked { key, .. } => this.run_on_row(EVALUATE, *key, &[], list_context),
                ColumnListPointerEvent::CellOpened { key, column } => {
                    if *column == VariableColumn::Name.id() && this.can_be_edited(*key, list_context) {
                        this.run_on_row(EDIT, *key, &[], list_context);
                    } else if *column == VariableColumn::Value.id() && this.can_edit_value(*key, list_context) {
                        this.run_on_row(EDIT_VALUE, *key, &[], list_context);
                    } else {
                        this.toggle(*key, list_context);
                    }
                }
                ColumnListPointerEvent::RowDropped { key, before } => {
                    let place = before.map(|other| ("before", other.to_text()));
                    this.run_on_row(MOVE, *key, place.as_slice(), list_context);
                }
                // There are no groups and no links, and the list was not asked to tell the rest.
                ColumnListPointerEvent::ExpanderClicked(_)
                | ColumnListPointerEvent::LinkClicked { .. }
                | ColumnListPointerEvent::SortingAdded(_)
                | ColumnListPointerEvent::RowHovered(_) => {}
            }),
            dim_headings_while_running(&list, context),
        ];
        let column_subscriptions = kind.tool_window().map(|_| follow_column_setting(&list, COLUMNS_SETTING, context));
        let typing_receiver = kind.watch().map(|number| {
            let typed_into = service.clone();
            context.new(|_| TypingReceiver::new(move |text, app| type_into(&typed_into, number, text, app)))
        });
        Self {
            kind,
            service: service.clone(),
            docking: docking.clone(),
            list,
            selected: None,
            typing_receiver,
            box_focus: None,
            context_menu: None,
            pending_context_menu: None,
            focus_handle,
            _subscriptions: subscriptions,
            _column_subscriptions: column_subscriptions,
        }
    }

    /// Shows the variables as they are now, and the row selected last if that is another one than before.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let view = self.service.read(context).view(self.kind);
        let (rows, message) = (view.rows.clone(), view.message.clone().map(SharedString::from));
        let selected = view.selection.current(&rows);
        let text_box = self.service.read(context).text_box(self.kind).map(|open| (open.key, open.column.id(), open.field.clone()));
        // The empty row moves down with each watch that is added, and the user goes on typing there.
        let shown = self.list.read(context);
        let place = shown.rows().position(VariableRowKey::Empty).filter(|_| selected == Some(VariableRowKey::Empty));
        let is_pushed_down =
            place.is_some_and(|before| rows.position(VariableRowKey::Empty) != Some(before) && shown.rows_on_screen(context).contains(&before));
        let is_moved = selected != self.selected || is_pushed_down;
        self.selected = selected;
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, message, list_context);
            list.set_text_box(text_box, list_context);
            if let Some(key) = selected.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<VariableRowKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => self.run_on_row(SELECT_ROW, key, &[("selection", change.name().to_owned())], context),
            ColumnListEvent::Activated(key) => self.toggle(key, context),
            ColumnListEvent::ContextMenuRequested { key, position } => {
                // A click on one of several selected rows keeps them all.
                if let Some(row) = key.filter(|clicked| !self.service.read(context).view(self.kind).selection.contains(*clicked)) {
                    self.run_on_row(SELECT_ROW, row, &[], context);
                }
                self.pending_context_menu = Some(position);
                context.notify();
            }
            // There are no check boxes, and the headings neither sort nor filter. What the user does with the columns goes into their setting.
            ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Runs `command` on the row `key` of this window with `more` arguments, after the current update.
    fn run_on_row(&self, command: CommandId, key: VariableRowKey, more: &[(&'static str, String)], context: &mut Context<'_, Self>) {
        let of_row = CommandArguments::default().with("row", key.to_text()).with("window", self.kind.name());
        let arguments = more.iter().fold(of_row, |arguments, (name, value)| arguments.with(*name, value.as_str()));
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(command, &arguments, app);
            tracing::debug!(%command, ?outcome, "variables window");
        });
    }

    /// Opens or closes the row `key`, or fetches further members, when there is something to do.
    fn toggle(&self, key: VariableRowKey, context: &mut Context<'_, Self>) {
        let can_open = self.view(context).rows.row_of(key).is_some_and(VariableRow::can_be_opened);
        if can_open {
            self.run_on_row(TOGGLE_ROW, key, &[], context);
        }
    }

    /// Returns whether the name in the row `key` can be typed: in the empty row and in that of a watch. In the dialog it is typed in the box above the list.
    fn can_be_edited(&self, key: VariableRowKey, app: &App) -> bool {
        self.kind.watch().is_some() && (key == VariableRowKey::Empty || self.view(app).rows.row_of(key).is_some_and(|row| row.watch.is_some()))
    }

    /// Returns whether a double click on the value in the row `key` edits it: when it can be set as far as the syntax tells. Otherwise it opens the row.
    fn can_edit_value(&self, key: VariableRowKey, app: &App) -> bool {
        self.service.read(app).can_edit_value(self.kind, key, app).unwrap_or(false)
    }

    /// Gives the focus to the text box that a person has just opened, and back to the list when the box that had it is gone. A box that a person has given the
    /// focus is theirs. This runs while the window is drawn.
    fn follow_box_focus(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        let kind = self.kind;
        let (wanted, drawn) = self.service.update(context, |service, service_context| {
            let wanted = service.take_wanted_focus(kind, service_context);
            let drawn = service.text_box(kind).map(|open| open.field.focus_handle(service_context));
            if drawn.as_ref().is_some_and(|field| field.is_focused(window)) {
                service.give_box_to_person(kind, false);
                service.use_window(kind);
            }
            (wanted, drawn)
        });
        let left = mem::replace(&mut self.box_focus, drawn).filter(|before| self.box_focus.as_ref() != Some(before));
        let has_lost_it = left.is_some_and(|before| window.focused(context) == Some(before));
        if let Some(handle) = wanted.or_else(|| has_lost_it.then(|| self.focus_handle.clone())) {
            window.defer(context, move |later_window, app| later_window.focus(&handle, app));
        }
    }

    /// Returns whether the row with the open text box is on the screen.
    fn is_box_in_view(&self, app: &App) -> bool {
        let list = self.list.read(app);
        let position = self.service.read(app).text_box(self.kind).and_then(|open| list.rows().position(open.key));
        position.is_some_and(|row| list.rows_on_screen(app).contains(&row))
    }

    /// Returns what the window shows.
    fn view<'app>(&self, app: &'app App) -> &'app VariablesView {
        self.service.read(app).view(self.kind)
    }

    /// Opens the context menu at `position` in the window.
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let items = context_menu(self.service.read(context), self.kind, context);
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

    /// Handles a key pressed in the window: Right and Left open and close the row that was selected last, and the list has the others.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let view = self.view(context);
        let selected = view.selection.current_selected(&view.rows).and_then(|key| view.rows.row_of(key));
        let is_plain_enter = event.keystroke.key == "enter" && !event.keystroke.modifiers.modified();
        if let Some(key) = selected.map(|row| row.key).filter(|key| is_plain_enter && self.can_be_edited(*key, context)) {
            self.run_on_row(EDIT, key, &[], context);
            context.stop_propagation();
            return;
        }
        let turned = match (event.keystroke.key.as_str(), selected.and_then(|row| row.is_expanded)) {
            ("right", Some(false)) | ("left", Some(true)) if !event.keystroke.modifiers.modified() => selected.map(|row| row.key),
            (_, _) => None,
        };
        if let Some(key) = turned {
            self.toggle(key, context);
        } else if !self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            return;
        }
        context.stop_propagation();
    }

    /// Returns what a person sees of the window, with the rows of `part` (VARIABLES-070). What the program holds is withheld from an agent that may not read
    /// what a program writes.
    fn state(&self, part: StatePart, app: &App) -> Value {
        let list = self.list.read(app);
        let service = self.service.read(app);
        let mut state = Map::new();
        if let Some(tool_window) = self.kind.tool_window() {
            state.insert("isShown".to_owned(), json!(self.docking.read(app).is_shown(tool_window)));
            state.insert("toolbar".to_owned(), toolbar_state(&toolbar_items(&ActiveTheme::of(app).metrics, tool_window), app));
        } else if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
            // Whether the dialog is open tells what the program does.
            state.insert("withheld".to_owned(), json!(withheld));
            return Value::Object(state);
        } else {
            let expression = service.quick_watch.as_ref().map(|open| open.field.read(app).text());
            state.insert("isOpen".to_owned(), json!(expression.is_some()));
            state.insert("expression".to_owned(), json!(expression));
            state.insert("earlierExpressions".to_owned(), json!(service.earlier_expressions.texts()));
        }
        state.insert("columns".to_owned(), list.columns_state());
        state.insert("columnWidths".to_owned(), list.column_widths_state(app));
        state.insert("areHeadingsDimmed".to_owned(), json!(list.are_headings_dimmed()));
        state.insert("isHexadecimal".to_owned(), json!(service.is_hexadecimal()));
        if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
            state.insert("withheld".to_owned(), json!(withheld));
            return Value::Object(state);
        }
        let view = self.view(app);
        insert_rows(&mut state, view, part);
        // An agent is not even told that there is no list (VARIABLES-137).
        if self.kind.holder().is_some() && !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            let open = service.expression_box(self.kind).map(|open| open.read(app));
            state.insert("completionList".to_owned(), open.map_or(Value::Null, |open| open.completion_state(app)));
        }
        if self.kind.watch().is_some() {
            let empty_row = view.rows.has_empty_row().then(|| {
                let key = VariableRowKey::Empty;
                json!({ "id": key.to_text(), "name": ADD_ITEM, "isSelected": view.selection.contains(key) })
            });
            state.insert("emptyRow".to_owned(), json!(empty_row));
        }
        state.insert("textBox".to_owned(), json!(service.text_box(self.kind).map(|open| box_state(open, app))));
        state.insert("isFetching".to_owned(), json!(service.is_window_fetching(self.kind)));
        state.insert("contextMenu".to_owned(), menu_rows_state(&context_menu(service, self.kind, app), app));
        state.insert("isContextMenuOpen".to_owned(), json!(self.context_menu.is_some()));
        Value::Object(state)
    }
}

impl Focusable for VariablesWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for VariablesWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        if self.focus_handle.is_focused(window) {
            // The shortcuts of the rows act on the window that has the focus.
            self.service.update(context, |service, service_context| {
                service.use_window(self.kind);
                service.select_empty_row(self.kind, service_context);
            });
        }
        self.follow_box_focus(window, context);
        // While somebody types, the shortcuts of the rows are keys of the text box.
        let is_typing = self.box_focus.as_ref().is_some_and(|field| field.is_focused(window));
        let key_context = match (is_typing, self.kind.watch()) {
            (true, _) => "",
            (false, Some(_)) => KEY_CONTEXTS_OF_WATCH,
            (false, None) => VARIABLES_KEY_CONTEXT,
        };
        let expression = self.service.read(context).text_box(self.kind).and_then(|open| open.expression.clone()).filter(|_| self.is_box_in_view(context));
        let box_context = expression.as_ref().filter(|_| is_typing).map(|open| open.read(context).key_contexts());
        let typing = self.typing_receiver.clone().map(|receiver| {
            let typed_in = self.focus_handle.clone();
            let take = move |bounds, (), text_window: &mut Window, app: &mut App| {
                text_window.handle_input(&typed_in, ElementInputHandler::new(bounds, receiver), app);
            };
            canvas(|_, _, _| {}, take).absolute().size_full()
        });
        // What is dropped on the rows or below them is watched (VARIABLES-114).
        let drop_area = self
            .kind
            .watch()
            .map(|number| text_drop_area(number.name(), |app| check_lists_can_change(app).is_ok(), move |text, app| add_dropped(number, text, app)));
        let toolbar = self.kind.tool_window().map(|id| tool_window_toolbar(toolbar_items(&ActiveTheme::of(context).metrics, id), context));
        div()
            .id(self.kind.name())
            .track_focus(&self.focus_handle)
            .when(!is_typing, |area| area.key_context(key_context))
            .when_some(box_context, InteractiveElement::key_context)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .children(toolbar)
            .child(div().relative().flex_1().min_h_0().children(typing).child(self.list.clone()).children(drop_area))
            .children(expression)
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Takes `text`, which was typed in the window `number` of `service` while the list had the focus: in the empty row it opens the text box (VARIABLES-080), and
/// what comes before the box has the focus goes there too.
fn type_into(service: &Entity<VariablesService>, number: WatchNumber, text: &str, app: &mut App) {
    let (this, kind) = (service.read(app), VariablesWindowKind::Watch(number));
    if let Some(open) = this.text_box(kind).filter(|open| open.key == VariableRowKey::Empty) {
        let Some(expression) = open.expression.clone() else { return };
        service.update(app, |typed_in, context| {
            typed_in.give_box_to_person(kind, true);
            context.notify();
        });
        let outcome = expression.update(app, |typed_into, box_context| typed_into.type_text(text, box_context));
        tracing::trace!(?outcome, "typed in a box that has not the focus yet");
        return;
    }
    let view = this.view(kind);
    if view.selection.current_selected(&view.rows) == Some(VariableRowKey::Empty) {
        let arguments = CommandArguments::default().with("row", VariableRowKey::Empty.to_text()).with("text", text).with("window", number.name());
        let outcome = CommandDispatcher::run(EDIT, &arguments, app);
        tracing::debug!(?outcome, "typed in the empty row of a watch window");
        let mut characters = text.chars();
        let typed = characters.next().filter(|_| characters.next().is_none());
        if let (Some(character), Some(expression)) = (typed, service.read(app).expression_box(kind).cloned()) {
            expression.update(app, |opened, box_context| opened.after_typing(character, box_context));
        }
    }
}

/// Has the lines of `text`, which was dropped on the window `number`, watched there.
fn add_dropped(number: WatchNumber, text: &str, app: &mut App) {
    let arguments = CommandArguments::default().with("text", text).with("window", number.name());
    let outcome = CommandDispatcher::run(ADD_TEXT, &arguments, app);
    tracing::debug!(?outcome, "text was dropped on a watch window");
}

/// Returns the text box `open` as state. That of a name is told as it always was, and that of a value says so (VARIABLES-133).
fn box_state(open: &RowBox, app: &App) -> Value {
    let mut state = json!({ "row": open.key.to_text(), "text": open.field.read(app).text() });
    if let Some(fields) = state.as_object_mut().filter(|_| open.column == VariableColumn::Value) {
        fields.insert("column".to_owned(), json!(open.column.id()));
    }
    state
}

/// Adds the rows of `view` that are in `part` to `state`, with how many there are and what stands in their place.
pub(crate) fn insert_rows(state: &mut Map<String, Value>, view: &VariablesView, part: StatePart) {
    let count = view.rows.filled_count();
    state.insert("rows".to_owned(), Value::Array(part.read_items((part.start()..count).map_while(|position| row_state(view, position)))));
    state.insert("rowCount".to_owned(), json!(count));
    state.insert("firstRow".to_owned(), json!(part.start()));
    state.insert("message".to_owned(), json!(view.message));
}

/// Returns the row of `view` at `position` as state: what commands call it, what it says in each column, and how it is drawn.
fn row_state(view: &VariablesView, position: usize) -> Option<Value> {
    let row = view.rows.row(position)?;
    let mut state = Map::new();
    state.insert("id".to_owned(), json!(row.key.to_text()));
    state.insert("level".to_owned(), json!(row.level));
    for column in VariableColumn::ALL {
        state.insert(column.id().to_owned(), Value::String(row.shown_text(column, view.rows.is_hexadecimal(), usize::MAX)));
    }
    state.insert("isChanged".to_owned(), json!(row.is_changed));
    state.insert("isDimmed".to_owned(), json!(row.is_dimmed));
    state.insert("isSelected".to_owned(), json!(view.selection.contains(row.key)));
    if let Some(mark) = row.watch {
        state.insert("isError".to_owned(), json!(mark.is_error));
        state.insert("isOutOfDate".to_owned(), json!(mark.is_out_of_date));
        state.insert("hasEffects".to_owned(), json!(mark.has_effects));
    }
    state.extend(row.is_expanded.map(|is_expanded| ("isExpanded".to_owned(), json!(is_expanded))));
    Some(Value::Object(state))
}
