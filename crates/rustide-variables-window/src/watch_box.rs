//! The text box in a row of Watch 1 to Watch 4, in which an expression is typed or changed (VARIABLES-080, VARIABLES-083, VARIABLES-131).

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, Subscription};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, ReadingNeeds};
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, SelectionChange, TextField, TextFieldEvent, agent_refusal, dialog_text_field_style};

use crate::{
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
pub(crate) struct WatchBox {
    /// The row that it is in: the empty one, or that of a watch.
    pub(crate) key: VariableRowKey,
    /// The text.
    pub(crate) field: Entity<TextField>,
    /// Who works with it.
    used_by: BoxUse,
    /// The subscription to its keys.
    _subscription: Subscription,
}

impl VariablesService {
    /// Returns the open text box of the window `number`.
    pub(crate) const fn watch_box(&self, number: WatchNumber) -> Option<&WatchBox> {
        self.watches.boxes.of(number).as_ref()
    }

    /// Opens the text box of the row that a command calls `row` in the window `number`, or of the selected one, with `text` in it, or with the whole expression
    /// selected.
    ///
    /// # Errors
    ///
    /// Returns why none opens: the program runs, there is no such row or it is no watch, or an agent asks while a person types in this window.
    pub(crate) fn edit_watch(&mut self, number: WatchNumber, row: Option<&str>, text: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        check_lists_can_change(context)?;
        self.check_box_of_person(number, context)?;
        let kind = VariablesWindowKind::Watch(number);
        let view = self.view(kind);
        let key = match row {
            Some(name) => view.row_called(name)?.key,
            None => view.selection.current_selected(&view.rows).ok_or("No watch is selected.")?,
        };
        if let Some(open) = self.watches.boxes.of_mut(number).as_mut().filter(|open| open.key == key && open.used_by != BoxUse::Agent && text.is_none()) {
            open.used_by = BoxUse::WantsFocus;
            context.notify();
            return Ok(());
        }
        let expression = match key {
            VariableRowKey::Empty => "",
            VariableRowKey::Variable(_) | VariableRowKey::More(_) | VariableRowKey::Note(_) | VariableRowKey::FrameNote => {
                let index = self.index_of_key(number, key).ok_or(ONLY_A_WATCH)?;
                self.watches.lists.of(number).get(index).map_or("", |watch| watch.expression.as_str())
            }
        };
        let (shown, is_typed) = (text.unwrap_or(expression).to_owned(), text.is_some());
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| {
            let mut field = TextField::new(&shown, style, field_context).keeping_focus();
            field.set_reading_needs(&ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT)));
            if !is_typed {
                field.select_all(field_context);
            }
            field
        });
        let subscription = context.subscribe(&field, move |_, _, event: &TextFieldEvent, event_context| match event {
            TextFieldEvent::Submitted(_) => run_in_window(APPLY_EDIT, number, event_context),
            TextFieldEvent::Cancelled => run_in_window(CANCEL_EDIT, number, event_context),
            TextFieldEvent::Changed => {}
        });
        let used_by = if is_agent(context) { BoxUse::Agent } else { BoxUse::WantsFocus };
        *self.watches.boxes.of_mut(number) = Some(WatchBox { key, field, used_by, _subscription: subscription });
        self.select_key(kind, key, SelectionChange::Only, context);
        Ok(())
    }

    /// Does what Enter does in the open box of the window `number`: adds or changes the watch. The box stays open when that is refused.
    ///
    /// # Errors
    ///
    /// Returns why nothing was done: there is no box, the program runs, the expression is too long, or an agent asks for the box of a person.
    pub(crate) fn apply_edit(&mut self, number: WatchNumber, context: &mut Context<'_, Self>) -> Result<(), String> {
        let open = self.watch_box(number).ok_or(NONE_OPEN)?;
        self.check_box_of_person(number, context)?;
        let (key, text) = (open.key, open.field.read(context).text().to_owned());
        let is_blank = text.chars().all(char::is_whitespace);
        if key == VariableRowKey::Empty {
            if !is_blank {
                self.add_watch(number, &text, None, context)?;
            }
            self.close_box(number, context);
            self.select_key(VariablesWindowKind::Watch(number), VariableRowKey::Empty, SelectionChange::Only, context);
            return Ok(());
        }
        let known = self.index_of_key(number, key).and_then(|index| self.watches.lists.of(number).get(index)).map(|watch| watch.expression.as_str());
        if known != Some(text.trim()) {
            self.change_watch(number, &key.to_text(), &text, context)?;
        }
        self.close_box(number, context);
        Ok(())
    }

    /// Closes the open box of the window `number`, and leaves the watches as they are.
    ///
    /// # Errors
    ///
    /// Returns that there is none, or that an agent asks for the box of a person.
    pub(crate) fn cancel_edit(&mut self, number: WatchNumber, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.watch_box(number).ok_or(NONE_OPEN)?;
        self.check_box_of_person(number, context)?;
        self.close_box(number, context);
        Ok(())
    }

    /// Takes the open box of the window `number` away, if there is one.
    pub(crate) fn close_box(&mut self, number: WatchNumber, context: &mut Context<'_, Self>) {
        if self.watches.boxes.of_mut(number).take().is_some() {
            context.notify();
        }
    }

    /// Takes in whether the lists can be changed now: while the program runs there is no empty row, and no box stays open (VARIABLES-089).
    pub(crate) fn follow_phase(&mut self, context: &mut Context<'_, Self>) {
        let is_locked = check_lists_can_change(context).is_err();
        if self.watches.is_locked == is_locked {
            return;
        }
        self.watches.is_locked = is_locked;
        if is_locked {
            for number in WatchNumber::ALL {
                self.close_box(number, context);
            }
        }
        self.show_watches(context);
    }

    /// Returns the focus of the box that a person has just opened in the window `number`, once: the window gives it to the box then.
    pub(crate) fn take_wanted_focus(&mut self, number: WatchNumber, app: &App) -> Option<FocusHandle> {
        let open = self.watches.boxes.of_mut(number).as_mut().filter(|open| open.used_by == BoxUse::WantsFocus)?;
        open.used_by = BoxUse::Person;
        Some(open.field.focus_handle(app))
    }

    /// Checks that whoever asks now does not reach into the box of a person in the window `number`.
    fn check_box_of_person(&self, number: WatchNumber, app: &App) -> Result<(), String> {
        let is_of_person = self.watch_box(number).is_some_and(|open| open.used_by != BoxUse::Agent);
        if is_of_person && is_agent(app) { Err(agent_refusal(BOX_OF_PERSON)) } else { Ok(()) }
    }
}

/// Returns whether an agent runs the command that is run now.
fn is_agent(app: &App) -> bool {
    matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_))
}

/// Runs `command` for the window `number` after the current update, as the keys in its box do (AGENTS.md rule 22).
fn run_in_window(command: CommandId, number: WatchNumber, context: &mut Context<'_, VariablesService>) {
    context.defer(move |app| {
        let outcome = CommandDispatcher::run(command, &CommandArguments::default().with("window", number.name()), app);
        tracing::debug!(%command, ?outcome, "the text box of a watch");
    });
}
