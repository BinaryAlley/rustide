//! The [`QuickWatch`] type: what the dialog Quick Watch has while it is open, and what is done with it (VARIABLES-123, VARIABLES-136).

use std::mem;

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use rustide_commands::{CommandOrigin, ReadingNeeds};
use rustide_user_interface::{
    CommandDispatcher, DebugPhase, DebugService, ModalDialog, READ_PROGRAM_OUTPUT, StatusMessage, TextField, TextFieldEvent, agent_refusal,
    dialog_text_field_style, drop_in_background,
};
use rustide_workspace::characters_in_one_line;

use crate::{
    quick_watch_dialog::QuickWatchDialog, variable_row::VariableRowKey, variables_service::VariablesService, variables_window::VariablesWindow,
    variables_window_kind::VariablesWindowKind, watch::WatchNeed, watch_changes::expression_of, watch_holder::WatchHolder, watch_lists::WatchPlace,
    watch_number::WatchNumber,
};

/// Why a command for the dialog does nothing without it.
const NOT_OPEN: &str = "Quick Watch is not open.";

/// Why an agent leaves the dialog of a person alone.
const DIALOG_OF_PERSON: &str = "The user is working in Quick Watch.";

/// What the step is called that puts an earlier expression into the box.
const CHOOSING: &str = "Choose Expression";

/// The open dialog. Its watch is among the others in [`crate::watch_lists::WatchLists`].
#[derive(Debug)]
pub(crate) struct QuickWatch {
    /// The box with the expression.
    pub(crate) field: Entity<TextField>,
    /// Its window, when there is a main window that it opens over.
    window: Option<ModalDialog>,
    /// Whether a person works with it, and not only the agent that opened it.
    is_of_person: bool,
    /// The text that was put into the box last without typing.
    given_text: String,
    /// The window that was used last before it.
    used_before: VariablesWindowKind,
    /// The subscription to what is typed.
    _subscription: Subscription,
}

impl VariablesService {
    /// Checks whether whoever runs the present command can open the dialog.
    ///
    /// # Errors
    ///
    /// Returns why not: the program is not paused, the dialog is open already, or an agent asks while the options window is open.
    pub(crate) fn check_can_open_quick_watch(&self, app: &App) -> Result<(), String> {
        if DebugService::phase(app) != DebugPhase::Paused {
            return Err("Quick Watch can be opened only while the program is paused.".to_owned());
        }
        if self.quick_watch.is_some() {
            return Err("Quick Watch is open already.".to_owned());
        }
        ModalDialog::check_can_open(app).map_err(|error| error.to_string())
    }

    /// Opens the dialog, whose rows `list` shows, with `text` selected in its box, and looks at that expression. A text that is none leaves the box empty, and
    /// the status bar says why.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::check_can_open_quick_watch`] returns. Nothing has changed then.
    pub(crate) fn open_quick_watch(&mut self, text: &str, list: &Entity<VariablesWindow>, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_open_quick_watch(context)?;
        let expression = if is_blank(text) { None } else { expression_of(text).map_err(|reason| StatusMessage::set(context, reason)).ok() };
        let given_text = expression.clone().unwrap_or_default();
        let field = new_field(&given_text, context);
        let window = QuickWatchDialog::open(&context.entity(), &field, list, context).map_err(|error| error.to_string())?;
        let subscription = context.subscribe(&field, |this, typed_in, event: &TextFieldEvent, event_context| match event {
            TextFieldEvent::Changed => {
                if let Some(open) = this.quick_watch.as_mut().filter(|open| open.given_text != typed_in.read(event_context).text()) {
                    open.is_of_person = true;
                }
                event_context.notify();
            }
            // The dialog has these keys, because they mean the same in all of it.
            TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
        });
        let is_of_person = !matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_));
        self.quick_watch = Some(QuickWatch { field, window, is_of_person, given_text, used_before: self.last_used(), _subscription: subscription });
        self.follow_docking(context);
        if let Some(started) = expression {
            self.remember_expression(&started);
            self.watch_quickly(started, WatchNeed::Look, context);
        }
        context.notify();
        Ok(())
    }

    /// Checks that the dialog is open when `kind` is its list.
    ///
    /// # Errors
    ///
    /// Returns that it is not.
    pub(crate) fn check_is_there(&self, kind: VariablesWindowKind) -> Result<(), String> {
        if kind == VariablesWindowKind::QuickWatch && self.quick_watch.is_none() { Err(NOT_OPEN.to_owned()) } else { Ok(()) }
    }

    /// Makes the dialog that of the person who works in it now.
    pub(crate) const fn give_quick_watch_to_person(&mut self) {
        if let Some(open) = &mut self.quick_watch {
            open.is_of_person = true;
        }
    }

    /// Lets whoever runs the present command change something in the dialog. A person has it from then on. Returns the box with the expression.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open, or that an agent asks while a person has it.
    pub(crate) fn use_quick_watch(&mut self, app: &App) -> Result<Entity<TextField>, String> {
        let open = self.quick_watch.as_mut().ok_or(NOT_OPEN)?;
        if !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            open.is_of_person = true;
        } else if open.is_of_person {
            return Err(agent_refusal(DIALOG_OF_PERSON));
        }
        Ok(open.field.clone())
    }

    /// Puts `text` into the box as a step that can be taken back, and evaluates nothing.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::use_quick_watch`] returns, or that `text` is too long.
    pub(crate) fn set_quick_expression(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let field = self.use_quick_watch(context)?;
        let line = if is_blank(text) { String::new() } else { expression_of(text)? };
        if let Some(open) = &mut self.quick_watch {
            open.given_text.clone_from(&line);
        }
        if field.read(context).text() != line {
            field.update(context, |given_to, field_context| given_to.replace_text(&line, CHOOSING, field_context));
        }
        context.notify();
        Ok(())
    }

    /// Evaluates what is in the box, whatever that does.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::use_quick_watch`] returns, or why it is not evaluated: it is empty or too long, or is being evaluated on request already.
    pub(crate) fn evaluate_quickly(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let expression = expression_of(self.use_quick_watch(context)?.read(context).text())?;
        let shown = self.watches.lists.of(WatchHolder::QuickWatch).first().filter(|watch| watch.expression == expression).map(|watch| watch.id);
        self.remember_expression(&expression);
        if let Some(id) = shown {
            return self.request_watch(WatchHolder::QuickWatch, &VariableRowKey::Variable(id).to_text(), context);
        }
        self.watch_quickly(expression, WatchNeed::Run, context);
        Ok(())
    }

    /// Adds what is in the box to Watch 1, where it is evaluated only if that changes nothing (VARIABLES-123).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::use_quick_watch`] returns, or why nothing was added.
    pub(crate) fn add_quick_watch(&mut self, context: &mut Context<'_, Self>) -> Result<WatchNumber, String> {
        let field = self.use_quick_watch(context)?;
        let number = WatchNumber::default();
        let text = field.read(context).text().to_owned();
        self.add_watch_with((number, None), &text, WatchNeed::Look, context)?;
        Ok(number)
    }

    /// Closes the dialog, if it is open, with everything that is only in it. The window used before is the one used last again.
    pub(crate) fn close_quick_watch(&mut self, context: &mut Context<'_, Self>) {
        let Some(closed) = self.quick_watch.take() else { return };
        self.leave_values_of(VariablesWindowKind::QuickWatch, context);
        self.clear_quick_list(context);
        if self.last_used() == VariablesWindowKind::QuickWatch {
            self.use_window(closed.used_before);
        }
        if let Some(window) = closed.window {
            window.close(context);
        }
        self.follow_docking(context);
        self.evaluate_next(context);
        self.show_watch_windows([WatchHolder::QuickWatch], context);
    }

    /// Makes a watch of `expression` the only one of the dialog, which has to be evaluated as `need` says.
    fn watch_quickly(&mut self, expression: String, need: WatchNeed, context: &mut Context<'_, Self>) {
        self.clear_quick_list(context);
        let mut watch = self.watches.create(expression, need);
        watch.asked_by = CommandDispatcher::origin(context);
        self.watches.lists.of_mut(WatchHolder::QuickWatch).push(watch);
        self.evaluate_next(context);
        self.show_watch_windows([WatchHolder::QuickWatch], context);
    }

    /// Takes the watch of the dialog away with what was open below it.
    fn clear_quick_list(&mut self, context: &mut Context<'_, Self>) {
        self.close_box(VariablesWindowKind::QuickWatch, context);
        for watch in mem::take(self.watches.lists.of_mut(WatchHolder::QuickWatch)) {
            self.let_go_of_watch(WatchPlace { holder: WatchHolder::QuickWatch, id: watch.id }, context);
        }
        let view = self.view_mut(VariablesWindowKind::QuickWatch);
        view.expanded.clear();
        let released = view.selection.clear();
        drop_in_background(released, context);
    }

    /// Puts `expression` before the earlier ones of the session.
    fn remember_expression(&mut self, expression: &str) {
        self.earlier_expressions = self.earlier_expressions.with_latest(expression);
    }
}

/// Returns the box of the dialog with `text` in it, selected.
fn new_field(text: &str, context: &mut Context<'_, VariablesService>) -> Entity<TextField> {
    let style = dialog_text_field_style(context);
    context.new(|field_context| {
        let mut field = TextField::new(text, style, field_context).keeping_focus();
        field.set_reading_needs(&ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT)));
        field.select_all(field_context);
        field
    })
}

/// Returns whether there is nothing in `text` that could be an expression.
fn is_blank(text: &str) -> bool {
    characters_in_one_line(text).all(char::is_whitespace)
}
