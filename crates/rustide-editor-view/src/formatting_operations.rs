//! What became of the last runs of the commands that format code or sort using directives, as the state `editor.formatting` tells it (FORMAT-016,
//! FORMAT-017, USINGS-034).

use std::{collections::VecDeque, rc::Rc};

use gpui::{App, Global};
use rustide_language::{ImportsLeftUndone, ImportsReport};
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

/// The state that has the last operations.
const FORMATTING_STATE: &str = "editor.formatting";

/// How many operations the state keeps.
const KEPT_OPERATIONS: usize = 10;

/// How far an operation has come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FormattingStatus {
    /// The language works out the edits.
    Running,
    /// The code is in style now, and so many lines are not as they were.
    Finished(usize),
    /// The using directives are in order as far as the report says, and so many lines are not as they were.
    Organized(usize, ImportsReport),
    /// The text changed meanwhile, another command took its place, or the document was closed. It changed nothing.
    Cancelled,
    /// It changed nothing, for the reason in the message.
    Failed(String),
}

/// One run of a command.
#[derive(Debug)]
struct FormattingOperation {
    /// Its number, which the command returned.
    number: u64,
    /// How far it is.
    status: FormattingStatus,
}

/// The last operations of the application, oldest first.
#[derive(Debug, Default)]
pub(crate) struct FormattingOperations {
    /// The number of the last one.
    last_number: u64,
    /// The last ones.
    kept: VecDeque<FormattingOperation>,
}

impl Global for FormattingOperations {}

impl FormattingOperations {
    /// Registers the state.
    ///
    /// # Errors
    ///
    /// Returns the identifier of the state when it is already registered.
    pub(crate) fn register(app: &mut App) -> Result<(), &'static str> {
        StateRegistry::register(
            app,
            FORMATTING_STATE,
            "The last runs of Format Document, Format Selection, Sort Usings and Remove and Sort Usings, oldest first: the number that the command returned as its operation, its status (running, finished, cancelled or failed), how many lines changed when it is finished, and why nothing changed when it failed. A finished run of the last two also has how many using directives were removed (removedCount) and what was not done and why (leftUndone: noProject, missingReferences, errors and otherProjects kept it from removing any, preprocessorDirectives from sorting some). A change of the text while it runs cancels it.",
            Rc::new(Self::state),
        )
    }

    /// Adds an operation that runs now, and returns its number.
    pub(crate) fn start(app: &mut App) -> u64 {
        let operations = app.default_global::<Self>();
        operations.last_number = operations.last_number.saturating_add(1);
        if operations.kept.len() >= KEPT_OPERATIONS {
            operations.kept.pop_front();
        }
        operations.kept.push_back(FormattingOperation { number: operations.last_number, status: FormattingStatus::Running });
        operations.last_number
    }

    /// Records that the operation `number` has come to `status`.
    pub(crate) fn set_status(app: &mut App, number: u64, status: FormattingStatus) {
        if let Some(found) = app.default_global::<Self>().kept.iter_mut().find(|operation| operation.number == number) {
            found.status = status;
        }
    }

    /// Returns the state.
    fn state(app: &App) -> Value {
        let entry = |operation: &FormattingOperation| {
            let (status, changed_line_count, message) = match &operation.status {
                FormattingStatus::Running => ("running", None, None),
                FormattingStatus::Finished(count) => ("finished", Some(*count), None),
                FormattingStatus::Organized(count, report) => {
                    let left_undone: Vec<&str> = report.left_undone.iter().copied().map(name_of).collect();
                    return json!({
                        "operation": operation.number,
                        "status": "finished",
                        "changedLineCount": count,
                        "message": null,
                        "removedCount": report.removed_count,
                        "leftUndone": left_undone,
                    });
                }
                FormattingStatus::Cancelled => ("cancelled", None, None),
                FormattingStatus::Failed(message) => ("failed", None, Some(message.as_str())),
            };
            json!({ "operation": operation.number, "status": status, "changedLineCount": changed_line_count, "message": message })
        };
        let entries: Vec<Value> = app.try_global::<Self>().map_or_default(|operations| operations.kept.iter().map(entry).collect());
        json!({ "operations": entries })
    }
}

/// Returns the name of `left_undone` in the state (USINGS-042).
const fn name_of(left_undone: ImportsLeftUndone) -> &'static str {
    match left_undone {
        ImportsLeftUndone::NoProject => "noProject",
        ImportsLeftUndone::MissingReferences => "missingReferences",
        ImportsLeftUndone::Errors => "errors",
        ImportsLeftUndone::OtherProjects => "otherProjects",
        ImportsLeftUndone::PreprocessorDirectives => "preprocessorDirectives",
    }
}

#[cfg(test)]
#[path = "../tests/unit/formatting_operations.rs"]
mod tests;
