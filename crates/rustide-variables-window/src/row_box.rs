//! The text box in a row of a window with variables: that of the name, in which an expression is typed or changed, and that of the value (VARIABLES-080,
//! VARIABLES-083, VARIABLES-131, VARIABLES-133).

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, Subscription};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, ReadingNeeds};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, SelectionChange, TextField, TextFieldEvent, agent_refusal, dialog_text_field_style};

use crate::{
    expression_box::{ExpressionBox, give_up_awaited_list},
    variable_column::VariableColumn,
    variable_row::VariableRowKey,
    variables_service::VariablesService,
    variables_window_kind::VariablesWindowKind,
    watch_changes::{ONLY_A_WATCH, check_lists_can_change},
    watch_commands::{APPLY_EDIT, CANCEL_EDIT},
    watch_number::WatchNumber,
};

/// Why a command for the open box does nothing without one.
const NONE_OPEN: &str = "No text box is open in this window.";

/// Why an agent leaves the box of a person alone.
const BOX_OF_PERSON: &str = "The user is typing in a text box of this window.";

/// Who works with an open box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoxUse {
    /// A person who has just opened it: it gets the focus with the next drawing.
    WantsFocus,
    /// A person.
    Person,
    /// An agent, which takes the focus from nobody.
    Agent,
}

/// The open text box of a window.
#[derive(Debug)]
pub(crate) struct RowBox {
    /// The row that it is in.
    pub(crate) key: VariableRowKey,
    /// The column: that of the name or that of the value.
    pub(crate) column: VariableColumn,
    /// The text.
    pub(crate) field: Entity<TextField>,
    /// The box as one of an expression, with its completion list: that of a name (VARIABLES-137).
    pub(crate) expression: Option<Entity<ExpressionBox>>,
    /// What the row says there.
    pub(crate) before: String,
    /// Who works with it.
    used_by: BoxUse,
    /// The subscription to its keys.
    _subscription: Subscription,
}

/// What a box is opened with.
#[derive(Debug)]
pub(crate) struct BoxStart {
    /// The row.
    pub(crate) key: VariableRowKey,
    /// The column.
    pub(crate) column: VariableColumn,
    /// What the row says there.
    pub(crate) before: String,
    /// What stands in the box, with the caret behind it; `None` for what the row says, selected.
    pub(crate) typed: Option<String>,
    /// Who opens it.
    pub(crate) origin: CommandOrigin,
}

impl VariablesService {
    /// Returns the open text box of the window `kind`.
    pub(crate) fn text_box(&self, kind: VariablesWindowKind) -> Option<&RowBox> {
        self.view(kind).text_box.as_ref()
    }

    /// Opens the text box of the row that a command calls `row` in the window `number`, or of the selected one, with `text` in it, or with the whole expression
    /// selected. Of a member below a watch that is the box of the value (VARIABLES-112).
    ///
    /// # Errors
    ///
    /// Returns why none opens: the program runs, there is no such row or it is no watch, or an agent asks while a person types in this window.
    pub(crate) fn edit_watch(&mut self, number: WatchNumber, row: Option<&str>, text: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        check_lists_can_change(context)?;
        let (kind, origin) = (VariablesWindowKind::Watch(number), CommandDispatcher::origin(context));
        self.check_box_of_person(kind, origin)?;
        let view = self.view(kind);
        let key = match row {
            Some(name) => view.row_called(name)?.key,
            None => view.selection.current_selected(&view.rows).ok_or("No watch is selected.")?,
        };
        let index = self.index_of_key(number, key);
        if index.is_none() && matches!(key, VariableRowKey::Variable(_)) {
            return self.edit_value(kind, row, text, context);
        }
        if text.is_none() && self.wants_box_again((kind, key), VariableColumn::Name, context) {
            return Ok(());
        }
        let expression = match key {
            VariableRowKey::Empty => "",
            VariableRowKey::Variable(_) | VariableRowKey::More(_) | VariableRowKey::Note(_) | VariableRowKey::FrameNote => {
                self.watches.lists.of(number).get(index.ok_or(ONLY_A_WATCH)?).map_or("", |watch| watch.expression.as_str())
            }
        };
        let start = BoxStart { key, column: VariableColumn::Name, before: expression.to_owned(), typed: text.map(str::to_owned), origin };
        self.open_box(kind, start, context);
        Ok(())
    }

    /// Gives the box of a person in `column` of a row its focus again, and returns whether it is open.
    pub(crate) fn wants_box_again(
        &mut self,
        (kind, key): (VariablesWindowKind, VariableRowKey),
        column: VariableColumn,
        context: &mut Context<'_, Self>,
    ) -> bool {
        let open = self.view_mut(kind).text_box.as_mut().filter(|open| open.key == key && open.column == column && open.used_by != BoxUse::Agent);
        let Some(open) = open else { return false };
        open.used_by = BoxUse::WantsFocus;
        context.notify();
        true
    }

    /// Opens a box in the window `kind` in place of the one that is open there, and selects its row.
    pub(crate) fn open_box(&mut self, kind: VariablesWindowKind, start: BoxStart, context: &mut Context<'_, Self>) {
        self.give_up_opening(kind, context);
        let BoxStart { key, column, before, typed, origin } = start;
        let (text, service) = (typed.as_deref().unwrap_or(&before), context.weak_entity());
        let expression =
            (column == VariableColumn::Name).then(|| context.new(|box_context| ExpressionBox::new(kind, service, text, typed.is_none(), box_context)));
        let field = match &expression {
            Some(open) => open.read(context).field().clone(),
            None => new_value_field(text, typed.is_none(), context),
        };
        let subscription = context.subscribe(&field, move |this, _, event: &TextFieldEvent, event_context| match event {
            TextFieldEvent::Submitted(_) => event_context.defer(move |app| run_in_window(APPLY_EDIT, kind, app)),
            TextFieldEvent::Cancelled => {
                let completed = this.expression_box(kind).cloned();
                if !completed.is_some_and(|open| give_up_awaited_list(&open, event_context)) {
                    event_context.defer(move |app| run_in_window(CANCEL_EDIT, kind, app));
                }
            }
            // Only a person types.
            TextFieldEvent::Changed => this.give_box_to_person(kind, false),
        });
        let used_by = if matches!(origin, CommandOrigin::Agent(_)) { BoxUse::Agent } else { BoxUse::WantsFocus };
        self.view_mut(kind).text_box = Some(RowBox { key, column, field, expression, before, used_by, _subscription: subscription });
        self.select_key(kind, key, SelectionChange::Only, context);
    }

    /// Makes the box that an agent opened in the window `kind` that of a person, who types in it or has given it the focus. It gets the focus with the next
    /// drawing if it `wants_focus` (VARIABLES-131).
    pub(crate) fn give_box_to_person(&mut self, kind: VariablesWindowKind, wants_focus: bool) {
        if let Some(open) = self.view_mut(kind).text_box.as_mut().filter(|open| open.used_by == BoxUse::Agent) {
            open.used_by = if wants_focus { BoxUse::WantsFocus } else { BoxUse::Person };
        }
    }

    /// Does what Enter does in the open box of the window `kind`: adds or changes the watch, or sets the value. The box stays open when that is refused.
    ///
    /// # Errors
    ///
    /// Returns why nothing was done: there is no box, the program runs, what was typed is too long, a value is being set already, or an agent asks for the box
    /// of a person.
    pub(crate) fn apply_edit(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) -> Result<(), String> {
        let open = self.text_box(kind).ok_or(NONE_OPEN)?;
        self.check_box_of_person(kind, CommandDispatcher::origin(context))?;
        let (key, text) = (open.key, open.field.read(context).text().to_owned());
        match (open.column, kind) {
            (VariableColumn::Name, VariablesWindowKind::Watch(number)) => self.apply_expression(number, key, &text, context),
            (VariableColumn::Name | VariableColumn::Value | VariableColumn::Type, _) => self.apply_value(kind, key, &text, context),
        }
    }

    /// Adds or changes the watch in the row `key` of the window `number`, in whose box `text` is, and closes the box.
    fn apply_expression(&mut self, number: WatchNumber, key: VariableRowKey, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (kind, is_blank) = (VariablesWindowKind::Watch(number), text.chars().all(char::is_whitespace));
        if key == VariableRowKey::Empty {
            if !is_blank {
                self.add_watch(number, text, None, context)?;
            }
            self.close_box(kind, context);
            self.select_key(kind, VariableRowKey::Empty, SelectionChange::Only, context);
            return Ok(());
        }
        let known = self.index_of_key(number, key).and_then(|index| self.watches.lists.of(number).get(index)).map(|watch| watch.expression.as_str());
        if known != Some(text.trim()) {
            self.change_watch(number, &key.to_text(), text, context)?;
        }
        self.close_box(kind, context);
        Ok(())
    }

    /// Closes the open box of the window `kind`, and leaves everything as it is.
    ///
    /// # Errors
    ///
    /// Returns that there is none, or that an agent asks for the box of a person.
    pub(crate) fn cancel_edit(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) -> Result<(), String> {
        let column = self.text_box(kind).ok_or(NONE_OPEN)?.column;
        self.check_box_of_person(kind, CommandDispatcher::origin(context))?;
        if column == VariableColumn::Value {
            self.give_up_setting(kind, context);
        }
        self.close_box(kind, context);
        Ok(())
    }

    /// Takes the open box of the window `kind` away, if there is one.
    pub(crate) fn close_box(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) {
        if self.view_mut(kind).text_box.take().is_some() {
            context.notify();
        }
    }

    /// Takes away each open box of a value for which `is_over` says so.
    pub(crate) fn close_value_boxes(&mut self, is_over: impl Fn(&Self, VariablesWindowKind, &RowBox) -> bool, context: &mut Context<'_, Self>) {
        for kind in VariablesWindowKind::ALL {
            if self.text_box(kind).is_some_and(|open| open.column == VariableColumn::Value && is_over(self, kind, open)) {
                self.close_box(kind, context);
            }
        }
    }

    /// Takes away the boxes of values whose row is not there any more (VARIABLES-133).
    pub(crate) fn close_lost_boxes(&mut self, context: &mut Context<'_, Self>) {
        self.close_value_boxes(|this, kind, open| this.view(kind).rows.row_of(open.key).is_none(), context);
    }

    /// Takes in whether the lists can be changed now: while the program runs there is no empty row, and no box stays open (VARIABLES-089).
    pub(crate) fn follow_phase(&mut self, context: &mut Context<'_, Self>) {
        let is_locked = check_lists_can_change(context).is_err();
        if self.watches.is_locked == is_locked {
            return;
        }
        self.watches.is_locked = is_locked;
        if is_locked {
            for kind in VariablesWindowKind::ALL {
                self.close_box(kind, context);
            }
            self.leave_value_editing(context);
        }
        self.show_watches(context);
    }

    /// Returns the focus of the box that a person has just opened in the window `kind`, once: the window gives it to the box then.
    pub(crate) fn take_wanted_focus(&mut self, kind: VariablesWindowKind, app: &App) -> Option<FocusHandle> {
        let open = self.view_mut(kind).text_box.as_mut().filter(|open| open.used_by == BoxUse::WantsFocus)?;
        open.used_by = BoxUse::Person;
        Some(open.field.focus_handle(app))
    }

    /// Checks that `origin`, who asks now, does not reach into the box of a person in the window `kind`.
    ///
    /// # Errors
    ///
    /// Returns that a person types there.
    pub(crate) fn check_box_of_person(&self, kind: VariablesWindowKind, origin: CommandOrigin) -> Result<(), String> {
        let is_of_person = self.text_box(kind).is_some_and(|open| open.used_by != BoxUse::Agent);
        if is_of_person && matches!(origin, CommandOrigin::Agent(_)) { Err(agent_refusal(BOX_OF_PERSON)) } else { Ok(()) }
    }
}

/// Runs `command` for the window `kind`, as the keys in its box do (AGENTS.md rule 22).
pub(crate) fn run_in_window(command: CommandId, kind: VariablesWindowKind, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default().with("window", kind.name()), app);
    tracing::debug!(%command, ?outcome, "the text box of a row");
}

/// Returns the field for a value with `text` in it, selected if `is_selected` says so.
fn new_value_field(text: &str, is_selected: bool, context: &mut Context<'_, VariablesService>) -> Entity<TextField> {
    let style = dialog_text_field_style(context);
    context.new(|field_context| {
        let mut field = TextField::new(text, style, field_context).keeping_focus();
        field.set_reading_needs(&ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT)));
        if is_selected {
            field.select_all(field_context);
        }
        field
    })
}
