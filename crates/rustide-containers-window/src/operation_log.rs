//! The [`OperationLog`] type.

use std::collections::VecDeque;

use rustide_commands::CommandId;
use serde_json::{Value, json};

/// How many actions the log keeps (CONTAINERS-070).
const KEPT_OPERATIONS: usize = 20;

/// How an action of the log stands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum OperationState {
    /// The client runs.
    Running,
    /// The client ended well.
    Done,
    /// The action failed, with why.
    Failed(String),
}

/// An action of the log.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Operation {
    /// Its number, which its command returned.
    number: u64,
    /// The command that asked for it.
    action: CommandId,
    /// The name of what it acts on, empty for all.
    target: String,
    /// How it stands.
    state: OperationState,
}

/// The actions on the container engine that Rustide ran last, the newest first, each with its number and how it ended, so that whoever started one can read
/// how it went (CONTAINERS-070).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OperationLog {
    /// The actions, the newest first, at most [`KEPT_OPERATIONS`].
    operations: VecDeque<Operation>,
    /// The number of the action that was begun last.
    last_number: u64,
}

impl OperationLog {
    /// Notes that the action that `action` asked for begins on `target`, and returns its number. The oldest action goes when the log is full.
    pub(crate) fn begin(&mut self, action: CommandId, target: &str) -> u64 {
        self.last_number = self.last_number.saturating_add(1);
        self.operations.push_front(Operation { number: self.last_number, action, target: target.to_owned(), state: OperationState::Running });
        self.operations.truncate(KEPT_OPERATIONS);
        self.last_number
    }

    /// Notes that the action `number` has ended: well, or with the reason `failure`.
    pub(crate) fn end(&mut self, number: u64, failure: Option<String>) {
        if let Some(operation) = self.operations.iter_mut().find(|operation| operation.number == number) {
            operation.state = failure.map_or(OperationState::Done, OperationState::Failed);
        }
    }

    /// Returns whether an action runs (CONTAINERS-070).
    pub(crate) fn is_running(&self) -> bool {
        self.operations.iter().any(|operation| operation.state == OperationState::Running)
    }

    /// Returns the actions as state, the newest first.
    pub(crate) fn to_json(&self) -> Value {
        let operations = self.operations.iter().map(|operation| {
            let (state, message) = match &operation.state {
                OperationState::Running => ("running", None),
                OperationState::Done => ("done", None),
                OperationState::Failed(message) => ("failed", Some(message.as_str())),
            };
            json!({ "number": operation.number, "action": operation.action.as_str(), "target": operation.target, "state": state, "message": message })
        });
        Value::Array(operations.collect())
    }
}

#[cfg(test)]
#[path = "../tests/unit/operation_log.rs"]
mod tests;
