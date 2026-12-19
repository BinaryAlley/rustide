//! The [`LastStep`] type.

use serde_json::{Value, json};

/// How the last Find Next or Find Previous in a document went (QUICKFIND-044).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LastStep {
    /// The number of the operation.
    pub(crate) operation: u64,
    /// How far it is.
    pub(crate) status: LastStepStatus,
}

/// How far a step is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LastStepStatus {
    /// It looks for the match.
    Running,
    /// The match is selected.
    Found,
    /// There was nothing to select, with the reason in a sentence.
    NotFound(String),
}

impl LastStep {
    /// Returns the step as automation shows it.
    pub(crate) fn to_json(&self) -> Value {
        let (status, message) = match &self.status {
            LastStepStatus::Running => ("running", None),
            LastStepStatus::Found => ("found", None),
            LastStepStatus::NotFound(message) => ("not-found", Some(message)),
        };
        json!({ "operation": self.operation, "status": status, "message": message })
    }
}
