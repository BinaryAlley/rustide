//! The [`LastStep`] type.

use serde_json::{Value, json};

/// How the last step in a document that looks for something went: Find Next, Find Previous, Replace Next or Replace All (QUICKFIND-025, QUICKFIND-044).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LastStep {
    /// The number of the operation.
    pub(crate) operation: u64,
    /// How far it is.
    pub(crate) status: LastStepStatus,
    /// How many matches it has replaced, or `None` for a step that replaces none, such as Find Next.
    pub(crate) replacement_count: Option<usize>,
}

/// How far a step is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LastStepStatus {
    /// It looks for the match.
    Running,
    /// The match is selected, or matches were replaced.
    Found,
    /// There was nothing to select or to replace, with the reason in a sentence.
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
        let mut step = json!({ "operation": self.operation, "status": status, "message": message });
        if let (Some(count), Some(fields)) = (self.replacement_count, step.as_object_mut()) {
            fields.insert("replacements".to_owned(), json!(count));
        }
        step
    }
}

#[cfg(test)]
#[path = "../tests/unit/last_step.rs"]
mod tests;
