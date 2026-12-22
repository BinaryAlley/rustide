//! The [`ThrownException`] type.

use crate::{ExceptionBreakMode, ExceptionDetails};

/// The exception that a thread of the debugged program is paused at, as the debugger describes it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThrownException {
    /// The debugger's name for the kind of exception, such as `CLR/System.InvalidOperationException`.
    #[serde(rename = "exceptionId")]
    pub id: String,
    /// What happened, as a sentence in the debugger's words.
    pub description: String,
    /// Why the debugger paused the program for it.
    pub break_mode: ExceptionBreakMode,
    /// The exception object.
    pub details: ExceptionDetails,
}

#[cfg(test)]
#[path = "../tests/unit/thrown_exception.rs"]
mod tests;
