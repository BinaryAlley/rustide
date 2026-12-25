//! The [`ValueBox`] type and the state of the box (VARIABLES-104, VARIABLES-107).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, EntityId, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Size, Styled as _, Subscription,
    Window, div, px, size,
};
use rustide_commands::CommandArguments;
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, AgentPermissions, ColumnList, ColumnListEvent, ColumnListLook, CommandDispatcher, ListRows as _, ListScrollBar, READ_PROGRAM_OUTPUT,
    RegistrationError, StatePart, StateRegistry, text_width,
};
use serde_json::{Map, Value, json};

use crate::{
    variable_column::VariableColumn,
    variable_row::{VariableRow, VariableRowKey},
    variable_rows::VariableRows,
    variables_columns::value_content,
    variables_list::VariablesList,
    variables_service::VariablesService,
    variables_window::insert_rows,
    window_commands::TOGGLE_ROW,
};

/// What the list is called in element ids.
const LIST_NAME: &str = "value-at-pointer";

/// How many rows are measured for the width of the box. Wider ones below them are cut off, with a tooltip.
const MEASURED_ROWS: usize = 200;

/// How many characters of a text are measured: more than the widest box has room for.
const MEASURED_CHARACTERS: usize = 400;

/// How wide what the box shows is, measured once for the same rows.
#[derive(Debug, Clone)]
struct MeasuredRows {
    /// The rows.
    rows: VariableRows,
    /// The width of the column with the names.
    name: Pixels,
    /// The width of the column with the values.
    value: Pixels,
}

/// The view with the value at the pointer: its row with those of its members below it, or a sentence. What it shows belongs to the [`VariablesService`].
#[derive(Debug)]
pub(crate) struct ValueBox {
    /// What tells the box apart from others.
    id: EntityId,
    /// The variables.
    service: Entity<VariablesService>,
    /// The list control.
    list: Entity<ColumnList<VariableRows>>,
    /// How wide the rows are.
    measured: Option<MeasuredRows>,
    /// The subscriptions to the variables and to the list control.
    _subscriptions: [Subscription; 2],
}

/// Registers the state of the box, whose variables `service` has.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when it is registered already.
pub(crate) fn register_value_state(app: &mut App, service: &Entity<VariablesService>) -> Result<(), RegistrationError> {
    let described = service.clone();
    let description = "The box with the value of the name at the pointer or at the caret of the paused program: whether it is there, its rows with the same fields as those of debug.locals, the number of all rows, a message in place of rows, and whether something is being fetched. All of it is kept from AI agents without a permission: withheld says so instead and names it.";
    StateRegistry::register_long(
        app,
        "debug.value-at-pointer",
        description,
        Rc::new(move |reader_app, part| state(described.read(reader_app), part, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Returns what a person sees of the box of `service`, with the rows of `part`. Whether a name has a value is something that the program holds, so an agent
/// that may not read what a program writes is told nothing at all.
fn state(service: &VariablesService, part: StatePart, app: &App) -> Value {
    let mut state = Map::new();
    if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
        state.insert("withheld".to_owned(), json!(withheld));
        return Value::Object(state);
    }
    state.insert("isShown".to_owned(), json!(service.has_value_box()));
    insert_rows(&mut state, service.view(VariablesList::Value), part);
    state.insert("isFetching".to_owned(), json!(service.has_value_box() && service.is_fetching()));
    Value::Object(state)
}

impl ValueBox {
    /// Creates the view of what `service` has for the box.
    pub(crate) fn new(service: &Entity<VariablesService>, context: &mut Context<'_, Self>) -> Self {
        let (selecting, metrics) = (service.clone(), ActiveTheme::of(context).metrics);
        // Clicks select nothing, so the list never has the focus.
        let focus_handle = context.focus_handle();
        let list = context.new(|list_context| {
            let columns = || value_content(metrics.variables_name_width);
            let rows = VariableRows::default();
            let mut list = ColumnList::new(LIST_NAME, columns(), rows, move |app| &selecting.read(app).view(VariablesList::Value).selection, focus_handle);
            list.set_content(columns(), ColumnListLook::Rows, list_context);
            list
        });
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<VariableRowKey>, list_context| this.handle_list_event(*event, list_context)),
        ];
        Self { id: context.entity_id(), service: service.clone(), list, measured: None, _subscriptions: subscriptions }
    }

    /// Returns what tells the box apart from others.
    pub(crate) const fn id(&self) -> EntityId {
        self.id
    }

    /// Shows the value as it is now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let rows = self.service.read(context).view(VariablesList::Value).rows.clone();
        self.list.update(context, |list, list_context| list.set_rows(rows, None, list_context));
        context.notify();
    }

    /// Opens or closes a row by running the command that a click on its triangle stands for (AGENTS.md rule 22), after the current update.
    fn handle_list_event(&self, event: ColumnListEvent<VariableRowKey>, context: &mut Context<'_, Self>) {
        let key = match event {
            ColumnListEvent::Activated(key) => key,
            // There is nothing to select, no context menu, no check box and no heading.
            ColumnListEvent::Selected { .. }
            | ColumnListEvent::ContextMenuRequested { .. }
            | ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => return,
        };
        let row = self.service.read(context).view(VariablesList::Value).rows.row_of(key);
        if row.is_some_and(VariableRow::can_be_opened) {
            let arguments = CommandArguments::default().with("row", key.to_text()).with("window", VariablesList::Value.name());
            context.defer(move |app| {
                let outcome = CommandDispatcher::run(TOGGLE_ROW, &arguments, app);
                tracing::debug!(?outcome, "box with a value");
            });
        }
    }

    /// Returns how large the box is with what it shows now when there is `room`, and gives the names as much of the width as they need.
    pub(crate) fn size(&mut self, room: Size<Pixels>, window: &Window, context: &mut Context<'_, Self>) -> Size<Pixels> {
        let theme = ActiveTheme::of(context);
        let view = self.service.read(context).view(VariablesList::Value);
        let (rows, message) = (view.rows.clone(), view.message.clone().unwrap_or_default());
        let row_height = px(theme.metrics.list_row_height.get());
        let count = rows.row_count();
        if count == 0 {
            let insets = px(theme.metrics.list_cell_inset.get() * 2.0);
            let width = widened(text_width(window, &theme, &message));
            let line_room = (room.width - insets).max(px(1.0));
            // Words that do not fit go to the next line, so that a line can stay emptier than another.
            let lines = if width <= line_room { 1 } else { usize::from(px((width / line_room).ceil())).saturating_add(1) };
            return size((width + insets).min(room.width), (row_height * lines).min(room.height));
        }
        let height = row_height * count;
        let scroll_bar = if height > room.height { px(ListScrollBar::WIDTH) } else { px(0.0) };
        let MeasuredRows { name, value, .. } = self.measure(rows, &theme, window);
        let columns_room = (room.width - scroll_bar).max(px(0.0));
        // Where both do not fit, neither column takes more than half of the room unless the other one leaves it.
        let name = name.min((columns_room / 2.0).max(columns_room - value));
        self.list.update(context, |list, list_context| {
            list.set_content(value_content(LogicalPixels::new(name.into())), ColumnListLook::Rows, list_context);
        });
        size((name + value + scroll_bar).min(room.width), height.min(room.height))
    }

    /// Returns how wide the columns of `rows` have to be, which is worked out once for the same rows.
    fn measure(&mut self, rows: VariableRows, theme: &Theme, window: &Window) -> MeasuredRows {
        if let Some(measured) = self.measured.as_ref().filter(|measured| measured.rows.is_same(&rows)) {
            return measured.clone();
        }
        let metrics = &theme.metrics;
        let insets = metrics.list_cell_inset.get() * 2.0;
        let before_name = insets + metrics.list_fold_slot_width.get() + metrics.icon_size.get() + metrics.list_leading_icon_gap.get();
        let text = |row: &VariableRow, column| widened(text_width(window, theme, &row.shown_text(column, rows.is_hexadecimal(), MEASURED_CHARACTERS)));
        let (mut name, mut value) = (px(0.0), px(0.0));
        for row in (0..rows.row_count().min(MEASURED_ROWS)).filter_map(|position| rows.row(position)) {
            let indent = px(metrics.list_level_indent.get()) * row.level;
            name = name.max(indent + px(before_name) + text(row, VariableColumn::Name));
            value = value.max(px(insets) + text(row, VariableColumn::Value));
        }
        let measured = MeasuredRows { rows, name, value };
        self.measured = Some(measured.clone());
        measured
    }
}

/// Returns `width` with a pixel more, so that rounding cuts nothing off that fits.
fn widened(width: Pixels) -> Pixels {
    width.ceil() + px(1.0)
}

impl Render for ValueBox {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let view = self.service.read(context).view(VariablesList::Value);
        let is_empty = view.rows.row_count() == 0;
        let sentence = view.message.clone().filter(|_| is_empty).map(|message| {
            let text = div().debug_selector(|| "value-at-pointer-message".to_owned()).size_full().px(px(theme.metrics.list_cell_inset.get()));
            text.line_height(px(theme.metrics.list_row_height.get())).child(message)
        });
        div().size_full().children(sentence).children((!is_empty).then(|| self.list.clone()))
    }
}
