//! The [`ConditionForm`] type, and what a session does with a condition (MEMPROF-026).

use gpui::{App, Context};
use rustide_commands::CommandArguments;
use rustide_user_interface::ModalDialog;
use serde_json::{Value, json};

use crate::{
    memory_analysis::MemoryAnalysis,
    session_graph::graph_time,
    snapshot_condition::{ActiveCondition, ConditionKind, ConditionValues},
};

/// Why nothing can be done with the dialog.
const NOT_ASKED: &str = "The dialog Snapshot on Condition is not open.";

/// What the dialog Snapshot on Condition holds while it is open.
#[derive(Debug)]
pub(crate) struct ConditionForm {
    /// Whether each condition is wanted and what its box says, in the order of [`ConditionKind::ALL`].
    rows: [(bool, String); 5],
    /// The window, unless there is no main window.
    window: Option<ModalDialog>,
}

impl ConditionForm {
    /// Creates what the dialog in `window` holds at first.
    pub(crate) fn new(window: Option<ModalDialog>) -> Self {
        let rows = [(true, "100"), (false, "50"), (false, "1000"), (false, "5"), (true, "10")];
        Self { rows: rows.map(|(is_wanted, text)| (is_wanted, text.to_owned())), window }
    }

    /// Returns the rows: each condition, whether it is wanted, and what its box says.
    pub(crate) fn rows(&self) -> impl Iterator<Item = (ConditionKind, bool, &str)> {
        ConditionKind::ALL.into_iter().zip(&self.rows).map(|(kind, (is_wanted, text))| (kind, *is_wanted, text.as_str()))
    }

    /// Changes the row `name` to `text`, and whether it is wanted, as far as they are given.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row.
    pub(crate) fn set(&mut self, name: &str, text: Option<&str>, is_wanted: Option<bool>) -> Result<(), String> {
        let row = ConditionKind::ALL.into_iter().zip(&mut self.rows).find(|(kind, _)| kind.name() == name).map(|(_, row)| row);
        let row = row.ok_or_else(|| format!("There is no condition {name}."))?;
        if let Some(written) = text {
            written.clone_into(&mut row.1);
        }
        row.0 = is_wanted.unwrap_or(row.0);
        Ok(())
    }

    /// Returns the condition that the form says.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with it.
    pub(crate) fn values(&self) -> Result<ConditionValues, String> {
        let mut numbers = [None; 5];
        for (number, (kind, is_wanted, text)) in numbers.iter_mut().zip(self.rows()) {
            *number = is_wanted.then(|| kind.parse(text)).transpose()?;
        }
        ConditionValues::new(numbers)
    }

    /// Returns the form as state.
    pub(crate) fn state(&self) -> Value {
        let rows = self.rows().map(|(kind, is_wanted, text)| json!({ "name": kind.name(), "isWanted": is_wanted, "text": text }));
        json!({ "rows": rows.collect::<Value>(), "problem": self.values().err() })
    }

    /// Closes the window.
    pub(crate) fn close(self, app: &mut App) {
        if let Some(window) = self.window {
            window.close(app);
        }
    }
}

/// The condition of the session.
impl MemoryAnalysis {
    /// Returns the condition that is active.
    pub(crate) fn condition(&self) -> Option<&ActiveCondition> {
        self.session.as_ref()?.condition.as_ref()
    }

    /// Checks that a condition can be started now.
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_can_start_condition(&self) -> Result<(), String> {
        let graph = self.graph()?;
        if self.condition().is_some() {
            Err("A condition is active already.".to_owned())
        } else if !graph.is_running() {
            Err("The memory of the program is not measured any more.".to_owned())
        } else if !graph.timeline().has_numbers() {
            Err("The memory of the program is not known yet.".to_owned())
        } else {
            Ok(())
        }
    }

    /// Starts the condition that `arguments` give, or that of the open dialog without any. The dialog closes.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be started, or what is wrong with it.
    pub(crate) fn start_condition(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_start_condition()?;
        let given = ConditionValues::from_arguments(arguments)?;
        let values = given.map_or_else(|| self.condition_form.as_ref().ok_or("The numbers of the condition have to be given.")?.values(), Ok)?;
        let last_snapshot = self.snapshots().iter().rev().find_map(graph_time);
        let graph = self.graph()?;
        let condition = ActiveCondition::start(values, graph.now(), graph.timeline().private_bytes(), last_snapshot);
        if let Some(session) = &mut self.session {
            session.condition = Some(condition);
        }
        self.close_condition_form(context);
        context.notify();
        Ok(())
    }

    /// Checks that a condition is active.
    ///
    /// # Errors
    ///
    /// Returns that none is.
    pub(crate) fn check_can_stop_condition(&self) -> Result<(), String> {
        self.condition().map(drop).ok_or_else(|| "No condition is active.".to_owned())
    }

    /// Ends the condition. Its snapshots stay.
    ///
    /// # Errors
    ///
    /// Returns that none is active.
    pub(crate) fn stop_condition(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_can_stop_condition()?;
        if let Some(session) = &mut self.session {
            session.condition = None;
        }
        context.notify();
        Ok(())
    }

    /// Changes a row of the open dialog.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open, or that it has no such row.
    pub(crate) fn set_condition_row(
        &mut self,
        name: &str,
        (text, is_wanted): (Option<&str>, Option<bool>),
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        self.condition_form.as_mut().ok_or(NOT_ASKED)?.set(name, text, is_wanted)?;
        context.notify();
        Ok(())
    }

    /// Checks that the dialog is open.
    ///
    /// # Errors
    ///
    /// Returns that it is not.
    pub(crate) fn check_condition_form(&self) -> Result<(), String> {
        self.condition_form.as_ref().map(drop).ok_or_else(|| NOT_ASKED.to_owned())
    }

    /// Closes the dialog without a condition.
    ///
    /// # Errors
    ///
    /// Returns that it is not open.
    pub(crate) fn cancel_condition(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_condition_form()?;
        self.close_condition_form(context);
        context.notify();
        Ok(())
    }

    /// Closes the dialog if it is open.
    pub(crate) fn close_condition_form(&mut self, app: &mut App) {
        if let Some(form) = self.condition_form.take() {
            form.close(app);
        }
    }

    /// Takes a snapshot when the condition says so and one can be taken now. After the last one that it may take the condition ends.
    pub(crate) fn follow_condition(&mut self, context: &mut Context<'_, Self>) {
        let Ok(graph) = self.graph() else { return };
        let (now, bytes) = (graph.now(), graph.timeline().private_bytes());
        let is_due = self.session.as_mut().and_then(|session| session.condition.as_mut()).is_some_and(|condition| condition.look(now, bytes));
        if !is_due || self.check_can_take().is_err() {
            return;
        }
        if let Err(problem) = self.take_snapshot(context) {
            tracing::debug!(%problem, "a condition could not take its snapshot");
            return;
        }
        if let Some(session) = &mut self.session {
            session.condition.take_if(ActiveCondition::count);
        }
    }

    /// Lets the condition count from the snapshot that is being taken now.
    pub(crate) fn note_snapshot_for_condition(&mut self) {
        let Ok(graph) = self.graph() else { return };
        let (now, bytes) = (graph.now(), graph.timeline().private_bytes());
        if let Some(condition) = self.session.as_mut().and_then(|session| session.condition.as_mut()) {
            condition.note_snapshot(now, bytes);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/condition_form.rs"]
mod tests;
