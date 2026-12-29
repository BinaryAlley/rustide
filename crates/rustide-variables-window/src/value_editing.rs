//! Changing the value of a variable, a watch or a member in the paused program (VARIABLES-030, VARIABLES-091 to VARIABLES-093, VARIABLES-133).
//!
//! It goes step by step, and nothing waits for a step: whether the expression of the row can be set is found out first, then the box opens. Enter has the value
//! set. When the program seems to have kept the old value, it is found out whether it has taken the new one.

use std::{collections::HashSet, sync::Arc};

use gpui::{App, Context, Entity};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_debug_adapter::{DebuggedVariable, EvaluatedValue};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, EffectsRule, EvaluatedExpression, ExpressionEnd, ExpressionRequest, ExpressionService, PausedCall, PreparedQuestion,
    Question, QuestionAnswer, QuestionId, QuestionKind, QuestionService, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, SelectionChange, StatusMessage,
};

use crate::{
    row_box::BoxStart,
    variable_column::VariableColumn,
    variable_row::{RowContent, VariableRowKey},
    variables_service::VariablesService,
    variables_window_kind::VariablesWindowKind,
};

/// Opens the text box again after a value was not set.
const EDIT_AGAIN: QuestionAnswer =
    QuestionAnswer { id: "edit-again", permissions: &[&READ_PROGRAM_OUTPUT, &RUN_PROGRAMS], is_default: true, is_way_out: false };

/// Leaves the old value.
const KEEP: QuestionAnswer = QuestionAnswer { id: "keep", permissions: &[], is_default: false, is_way_out: true };

/// What is done after a value was not set, with the reason why it was not.
pub(crate) const VALUE_NOT_SET: QuestionKind = QuestionKind {
    id: "variables.value-not-set",
    description: "Whether a value that could not be set is typed again.",
    answers: &[EDIT_AGAIN, KEEP],
    user_only: None,
};

/// The longest value that can be typed, in UTF-16 units (EXPREAD-010).
const LONGEST_VALUE: usize = 4_096;

/// Why no value is changed without a pause.
const ONLY_WHILE_PAUSED: &str = "A value can be changed only while the program is paused.";

/// Why a row that does not show a value opens no box.
const NO_VALUE: &str = "This row has no value that could be changed.";

/// Why the row of an earlier moment opens no box.
const OF_AN_EARLIER_MOMENT: &str = "This value is of an earlier moment, so it cannot be changed.";

/// Why a row that the debugger only shows opens no box.
const NO_EXPRESSION: &str = "The debugger names no expression for this row, so its value cannot be changed.";

/// Why something without a place for a value opens no box.
const CANNOT_BE_SET: &str = "This cannot be set to another value.";

/// Why a second value has to wait.
const BEING_SET: &str = "A value is being set already.";

/// The row whose value is changed.
#[derive(Debug, Clone)]
struct EditedRow {
    /// The window.
    kind: VariablesWindowKind,
    /// The row.
    key: VariableRowKey,
    /// The value with its expression, as the debugger told it before.
    variable: Arc<DebuggedVariable>,
    /// Who changes it.
    origin: CommandOrigin,
}

/// How far the change of a value is.
#[derive(Debug)]
enum EditStep {
    /// It is being found out whether the expression can be set, to open the box with this text then, or with the whole value.
    Opening(Option<String>),
    /// This text is being set as the value.
    Setting(String),
    /// The value is read again after this text was set, because setting it told none.
    Reading(String),
    /// The program has this value, which looks like the old one. What the text means by itself is evaluated, to find out whether it was taken.
    Comparing(EvaluatedValue),
}

/// A step for whose end the change of a value waits.
#[derive(Debug)]
struct RunningEdit {
    /// The number of the expression that is read or evaluated.
    number: u64,
    /// The call that it belongs to.
    call: PausedCall,
    /// The row.
    row: EditedRow,
    /// The step.
    step: EditStep,
}

/// What is with the changing of values. One is set at a time, while a box can be about to open in each window (VARIABLES-139).
#[derive(Debug, Default)]
pub(crate) struct ValueEditing {
    /// The steps that have not ended yet.
    running: Vec<RunningEdit>,
    /// The expressions that were set in the present call. Their rows count as changed.
    pub(crate) set_expressions: HashSet<String>,
    /// The open question about a value that was not set, and the window with that.
    question: Option<(QuestionId, VariablesWindowKind)>,
}

impl ValueEditing {
    /// Returns whether a value is being set.
    fn is_setting(&self) -> bool {
        self.running.iter().any(|running| !matches!(running.step, EditStep::Opening(_)))
    }
}

impl VariablesService {
    /// Opens the text box of the value in the row that a command calls `row` in the window `kind`, or in the selected one, with `text` in it, or with the whole
    /// value selected. The row is selected at once, and the box is there when it is known that the value can be set.
    ///
    /// # Errors
    ///
    /// Returns why none opens: the program is not paused, there is no such row or it shows no value that could be set, or an agent asks while a person types in
    /// this window.
    pub(crate) fn edit_value(
        &mut self,
        kind: VariablesWindowKind,
        row: Option<&str>,
        text: Option<&str>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        if !self.is_paused {
            return Err(ONLY_WHILE_PAUSED.to_owned());
        }
        if kind == VariablesWindowKind::QuickWatch {
            self.use_quick_watch(context)?;
        }
        let origin = CommandDispatcher::origin(context);
        self.check_box_of_person(kind, origin)?;
        let view = self.view(kind);
        let key = match row {
            Some(name) => view.row_called(name)?.key,
            None => view.selection.current_selected(&view.rows).ok_or("No variable is selected.")?,
        };
        if text.is_none() && self.wants_box_again((kind, key), VariableColumn::Value, context) {
            return Ok(());
        }
        self.select_key(kind, key, SelectionChange::Only, context);
        if !self.can_edit_value(kind, key, context)? {
            return Err(CANNOT_BE_SET.to_owned());
        }
        if text.is_none() {
            self.whole_value(kind, key)?;
        }
        if self.value_editing.is_setting() {
            return Err(BEING_SET.to_owned());
        }
        self.give_up_opening(kind, context);
        let edited = EditedRow { kind, key, variable: self.settable_variable(kind, key)?, origin };
        let request = ExpressionRequest { expression: edited.variable.evaluate_name.clone(), value: None, effects: EffectsRule::OnlyRead, origin };
        let call = self.debug.read(context).current_call().map_err(|error| error.to_string())?;
        self.begin_step((edited, call), EditStep::Opening(text.map(str::to_owned)), request, context)
    }

    /// Returns whether the value in the row `key` of the window `kind` can be set as far as the syntax of its expression tells (VARIABLES-118).
    ///
    /// # Errors
    ///
    /// Returns why the row has no value that could be set, whatever its expression is.
    pub(crate) fn can_edit_value(&self, kind: VariablesWindowKind, key: VariableRowKey, app: &App) -> Result<bool, String> {
        let variable = self.settable_variable(kind, key)?;
        let call = self.debug.read(app).current_call().map_err(|error| error.to_string())?;
        Ok(self.expressions().is_some_and(|expressions| expressions.read(app).looks_settable(call, &variable.evaluate_name, app)))
    }

    /// Returns what evaluates the expressions, once the windows are registered.
    pub(crate) fn expressions(&self) -> Option<Entity<ExpressionService>> {
        self.watches.services.as_ref().map(|services| services.expressions.clone())
    }

    /// Returns the variable in the row `key` of the window `kind`, if it is a value of the present moment with an expression.
    fn settable_variable(&self, kind: VariablesWindowKind, key: VariableRowKey) -> Result<Arc<DebuggedVariable>, String> {
        let row = self.view(kind).rows.row_of(key).ok_or(NO_VALUE)?;
        let watch = kind.holder().and_then(|holder| self.watches.lists.of(holder).get(self.index_of_key(holder, key)?));
        if watch.is_some_and(|known| !known.has_value()) {
            return Err(NO_VALUE.to_owned());
        }
        let RowContent::Variable(variable) = &row.content else { return Err(NO_EXPRESSION.to_owned()) };
        if !self.is_paused {
            return Err(ONLY_WHILE_PAUSED.to_owned());
        }
        if row.is_dimmed {
            return Err(OF_AN_EARLIER_MOMENT.to_owned());
        }
        if variable.evaluate_name.is_empty() { Err(NO_EXPRESSION.to_owned()) } else { Ok(Arc::clone(variable)) }
    }

    /// Returns the whole value in the row `key` of the window `kind`, as it is shown.
    ///
    /// # Errors
    ///
    /// Returns why it cannot stand in a text box, which would change it: it is too long, or has characters that no line of text has (VARIABLES-133).
    fn whole_value(&self, kind: VariablesWindowKind, key: VariableRowKey) -> Result<String, String> {
        let rows = &self.view(kind).rows;
        let value = rows.row_of(key).ok_or(NO_VALUE)?.text(VariableColumn::Value, rows.is_hexadecimal());
        if is_too_long(&value) {
            return Err("This value has more than 4,096 characters, so it cannot be changed here.".to_owned());
        }
        if value.chars().any(char::is_control) {
            return Err("This value has control characters in it, so it cannot be changed here.".to_owned());
        }
        Ok(value.into_owned())
    }

    /// Opens the box for `row` with `typed` in it, or with the whole value selected.
    fn open_value_box(&mut self, row: &EditedRow, typed: Option<String>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (kind, key, origin) = (row.kind, row.key, row.origin);
        self.check_box_of_person(kind, origin)?;
        let before = if typed.is_none() { self.whole_value(kind, key)? } else { row.variable.value.clone() };
        self.open_box(kind, BoxStart { key, column: VariableColumn::Value, before, typed, origin }, context);
        Ok(())
    }

    /// Has `text`, which is in the box of the value in the row `key` of the window `kind`, set. The box stays until that has happened. Nothing is set when it
    /// is the value as it was.
    ///
    /// # Errors
    ///
    /// Returns why nothing is set: `text` is empty or too long, a value is being set already, or the row is not of the present moment any more.
    pub(crate) fn apply_value(&mut self, kind: VariablesWindowKind, key: VariableRowKey, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let typed = text.trim();
        if self.value_editing.is_setting() {
            return Err(BEING_SET.to_owned());
        }
        if self.text_box(kind).is_some_and(|open| open.before.trim() == typed) {
            self.close_box(kind, context);
            return Ok(());
        }
        if typed.is_empty() {
            return Err("Type the new value first.".to_owned());
        }
        if is_too_long(typed) {
            return Err("A value can have at most 4,096 characters.".to_owned());
        }
        let row = EditedRow { kind, key, variable: self.settable_variable(kind, key)?, origin: CommandDispatcher::origin(context) };
        let call = self.debug.read(context).current_call().map_err(|error| error.to_string())?;
        let request =
            ExpressionRequest { expression: row.variable.evaluate_name.clone(), value: Some(typed.to_owned()), effects: EffectsRule::Run, origin: row.origin };
        // The box stays until the value is set, so no other one takes its place in this window.
        self.give_up_opening(kind, context);
        self.begin_step((row, call), EditStep::Setting(typed.to_owned()), request, context)
    }

    /// Begins `step` of the change of a row in a call, which waits for what comes of `request`.
    fn begin_step(
        &mut self,
        (row, call): (EditedRow, PausedCall),
        step: EditStep,
        request: ExpressionRequest,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let expressions = self.expressions().ok_or(CANNOT_BE_SET)?;
        let begun = expressions.update(context, |service, expression_context| service.evaluate(call, request, expression_context));
        let number = begun.map_err(|error| error.to_string())?;
        self.value_editing.running.push(RunningEdit { number, call, row, step });
        Ok(())
    }

    /// Takes `answer` when it is the end of the step that the change of a value waits for, and goes on with the next one.
    pub(crate) fn take_edit_step(&mut self, answer: &EvaluatedExpression, context: &mut Context<'_, Self>) {
        let Some(index) = self.value_editing.running.iter().position(|running| running.number == answer.number) else { return };
        let RunningEdit { call, row, step, .. } = self.value_editing.running.remove(index);
        match step {
            EditStep::Opening(typed) => self.take_opening(&row, typed, answer, context),
            EditStep::Setting(typed) => self.take_setting((row, call), typed, &answer.end, context),
            EditStep::Reading(typed) => self.take_reading((row, call), typed, &answer.end, context),
            EditStep::Comparing(now) => {
                if value_of(&answer.end).is_some_and(|wanted| is_other_value(wanted, &now)) {
                    let reason = format!("The value was not set: {} still has the old one.", row.variable.evaluate_name);
                    self.fail_setting(&row, call, reason, context);
                } else {
                    self.finish_setting(&row, call, context);
                }
            }
        }
    }

    /// Opens the box for `row` when `answer` says that its expression can be set, and otherwise says why not.
    fn take_opening(&mut self, row: &EditedRow, typed: Option<String>, answer: &EvaluatedExpression, context: &mut Context<'_, Self>) {
        let can_be_set = answer.facts.as_ref().is_some_and(|facts| facts.can_be_set);
        if answer.end == ExpressionEnd::OnlyRead
            && let Err(refusal) = check_opening(row, context)
        {
            // It says nothing of the program, so nothing is kept from the agent.
            return StatusMessage::set(context, refusal);
        }
        let opened = match (&answer.end, can_be_set) {
            (ExpressionEnd::OnlyRead, true) => self.open_value_box(row, typed, context),
            (ExpressionEnd::OnlyRead, false) => Err(CANNOT_BE_SET.to_owned()),
            (end, _) => reason_of(end).map_or(Ok(()), Err),
        };
        if let Err(reason) = opened {
            say(reason, context);
        }
    }

    /// Goes on after `typed` was set as the value of a row, which ended with `end`.
    fn take_setting(&mut self, (row, call): (EditedRow, PausedCall), typed: String, end: &ExpressionEnd, context: &mut Context<'_, Self>) {
        if value_of(end).is_some() {
            self.take_reading((row, call), typed, end, context);
        } else if *end == ExpressionEnd::NoValue {
            let request = ExpressionRequest { expression: row.variable.evaluate_name.clone(), value: None, effects: EffectsRule::Skip, origin: row.origin };
            self.go_on((row, call), EditStep::Reading(typed), request, context);
        } else if let ExpressionEnd::Forbidden { reason } = end {
            if self.has_box_of(&row) {
                self.close_box(row.kind, context);
            }
            StatusMessage::set(context, reason.clone());
        } else if let Some(reason) = reason_of(end) {
            self.fail_setting(&row, call, reason, context);
        }
    }

    /// Goes on with `end`, what the program has in a row after `typed` was set. When that looks like the old value, it is found out whether `typed` is another.
    fn take_reading(&mut self, (row, call): (EditedRow, PausedCall), typed: String, end: &ExpressionEnd, context: &mut Context<'_, Self>) {
        if let Some(now) = value_of(end).filter(|now| now.text == row.variable.value) {
            let request = ExpressionRequest { expression: typed, value: None, effects: EffectsRule::Skip, origin: row.origin };
            self.go_on((row, call), EditStep::Comparing(now.clone()), request, context);
        } else {
            self.finish_setting(&row, call, context);
        }
    }

    /// Begins `step` after the value of a row was set, or leaves it at that when the pause is over.
    fn go_on(&mut self, (row, call): (EditedRow, PausedCall), step: EditStep, request: ExpressionRequest, context: &mut Context<'_, Self>) {
        if let Err(error) = self.begin_step((row, call), step, request, context) {
            tracing::debug!(error, "the program ran on before a value that was set was read again");
        }
    }

    /// Returns whether `call` is still the current one.
    fn is_present(&self, call: PausedCall, app: &App) -> bool {
        self.debug.read(app).current_call().is_ok_and(|current| current == call)
    }

    /// Returns whether the box of the value of `row` is open.
    fn has_box_of(&self, row: &EditedRow) -> bool {
        self.text_box(row.kind).is_some_and(|open| open.column == VariableColumn::Value && open.key == row.key)
    }

    /// Marks `row` as changed, whose value was set in `call`, and closes its box.
    fn finish_setting(&mut self, row: &EditedRow, call: PausedCall, context: &mut Context<'_, Self>) {
        if !self.is_present(call, context) {
            return;
        }
        self.value_editing.set_expressions.insert(row.variable.evaluate_name.clone());
        if self.has_box_of(row) {
            self.close_box(row.kind, context);
        }
        self.rebuild(context);
    }

    /// Says why the value of `row` was not set in `call`: in a question that can open the box again, or in the status bar when nobody has it open any more or
    /// another question is open (VARIABLES-092).
    fn fail_setting(&mut self, row: &EditedRow, call: PausedCall, reason: String, context: &mut Context<'_, Self>) {
        if !self.is_present(call, context) || !self.has_box_of(row) {
            say(reason, context);
            return;
        }
        self.close_box(row.kind, context);
        let question = Question {
            kind: VALUE_NOT_SET.id,
            origin: row.origin,
            title: "Edit Value".into(),
            text: reason.clone().into(),
            items: Vec::new(),
            note: None,
            labels: vec![(EDIT_AGAIN.id, "Edit Again".into()), (KEEP.id, "Keep Old Value".into())],
        };
        let (service, edited, told) = (context.weak_entity(), row.clone(), reason.clone());
        let prepared = PreparedQuestion::new(question, move |answer, app| {
            if answer != EDIT_AGAIN.id {
                // An agent may have gone before the question could be asked, and then nobody has read it.
                if matches!(edited.origin, CommandOrigin::Agent(_)) {
                    say(told, app);
                }
            } else if service.update(app, |this, answer_context| this.edit_again(&edited, answer_context)).is_err() {
                tracing::debug!("a value was to be typed again after Rustide had let go of the windows");
            }
        });
        match QuestionService::ask_prepared(context, prepared.with_text_needs(Some(&READ_PROGRAM_OUTPUT).into())) {
            Ok(id) => self.value_editing.question = Some((id, row.kind)),
            Err(error) => {
                tracing::debug!(%error, "why a value was not set is told without a question");
                if check_opening(row, context).is_ok() {
                    self.edit_again(row, context);
                }
                say(reason, context);
            }
        }
    }

    /// Opens the box of `row` again with its old value selected.
    fn edit_again(&mut self, row: &EditedRow, context: &mut Context<'_, Self>) {
        self.value_editing.question = None;
        if !self.is_paused {
            return;
        }
        if let Err(reason) = self.open_value_box(row, None, context) {
            say(reason, context);
        }
    }

    /// Lets go of a box that was to open in the window `kind`.
    pub(crate) fn give_up_opening(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) {
        self.give_up(|running| running.row.kind == kind && matches!(running.step, EditStep::Opening(_)), context);
    }

    /// Lets go of setting the value whose box is open in the window `kind`, as far as nothing of it has run.
    pub(crate) fn give_up_setting(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) {
        let running = self.value_editing.running.iter().find(|running| running.row.kind == kind && matches!(running.step, EditStep::Setting(_)));
        if let Some((number, expressions)) = running.map(|running| running.number).zip(self.expressions()) {
            expressions.update(context, |service, expression_context| service.withdraw(number, expression_context));
        }
    }

    /// Lets go of the steps that wait and of which `is_given_up` says so.
    fn give_up(&mut self, is_given_up: impl Fn(&RunningEdit) -> bool, context: &mut Context<'_, Self>) {
        let given_up: Vec<RunningEdit> = self.value_editing.running.extract_if(.., |running| is_given_up(running)).collect();
        let Some(expressions) = self.expressions() else { return };
        for running in given_up {
            expressions.update(context, |service, expression_context| service.withdraw(running.number, expression_context));
        }
    }

    /// Closes the boxes of all values and the question about one, and lets go of a box that was to open, because the call that they belong to is not the
    /// current one any more (VARIABLES-133). A value that is being set stays so, and it is still said when that fails.
    pub(crate) fn leave_value_editing(&mut self, context: &mut Context<'_, Self>) {
        self.close_value_boxes(|_, _, _| true, context);
        self.give_up(|running| matches!(running.step, EditStep::Opening(_)), context);
        if let Some((question, _)) = self.value_editing.question.take() {
            QuestionService::withdraw(context, question);
        }
    }

    /// Lets go of a box that was to open in the window `kind`, closes the one that is open there, and withdraws the question about a value in it. A value that
    /// is being set stays so.
    pub(crate) fn leave_values_of(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) {
        self.give_up_opening(kind, context);
        self.close_box(kind, context);
        if let Some((question, _)) = self.value_editing.question.take_if(|(_, asked_for)| *asked_for == kind) {
            QuestionService::withdraw(context, question);
        }
    }
}

/// Checks whether whoever changes `row` may still have its box opened, after something has waited (MCPOPTIONS-041).
///
/// # Errors
///
/// Returns what an agent is told that may not.
fn check_opening(row: &EditedRow, app: &App) -> Result<(), String> {
    AgentPermissions::check_going_on_for(app, row.origin, EDIT_AGAIN.permissions)
}

/// Returns the value that `end` has, if it is one.
const fn value_of(end: &ExpressionEnd) -> Option<&EvaluatedValue> {
    if let ExpressionEnd::Value(value) = end { Some(value) } else { None }
}

/// Returns whether `text` has more characters than a value may have.
fn is_too_long(text: &str) -> bool {
    text.encode_utf16().nth(LONGEST_VALUE).is_some()
}

/// Returns whether `wanted` is surely another value than `now`: both are of the same type or are numbers, and look different. What was converted on the way,
/// such as a character to a number, can look different and be the same.
fn is_other_value(wanted: &EvaluatedValue, now: &EvaluatedValue) -> bool {
    let is_number = |value: &EvaluatedValue| value.text.parse::<f64>().is_ok();
    wanted.text != now.text && ((wanted.type_name.is_some() && wanted.type_name == now.type_name) || (is_number(wanted) && is_number(now)))
}

/// Returns why `end` is no success, with the number of the compiler's message; `None` when the pause was over or nobody wants it any more.
fn reason_of(end: &ExpressionEnd) -> Option<String> {
    if let ExpressionEnd::Wrong { message, code, .. } = end { Some(format!("error {code}: {message}")) } else { end.sentence() }
}

/// Shows `reason` in the status bar. It can repeat what the program holds, so an agent needs the permission to read that.
fn say(reason: String, app: &mut App) {
    StatusMessage::set_guarded(app, Guarded::new(reason, Some(&READ_PROGRAM_OUTPUT)));
}

#[cfg(test)]
#[path = "../tests/unit/value_editing.rs"]
mod tests;
