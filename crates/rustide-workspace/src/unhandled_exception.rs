//! The [`UnhandledException`] type.

use rustide_debug_adapter::{ExceptionBreakMode, ThrownException};

use crate::debugger_words::in_one_line;

/// An exception that nothing in the debugged program handles, so the program ends by it once it runs on (DEBUGRUN-063).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UnhandledException {
    /// The name of the exception's type with its namespace, in one short line; `None` when the debugger did not tell it.
    pub type_name: Option<String>,
}

impl UnhandledException {
    /// Returns what `thrown`, at which the program is paused, is when nothing handles it; `None` when the debugger paused the program for another reason, so
    /// that something may still handle it.
    pub(crate) fn of(thrown: &ThrownException) -> Option<Self> {
        match thrown.break_mode {
            ExceptionBreakMode::Unhandled => Some(Self { type_name: Some(in_one_line(&thrown.details.full_type_name)) }),
            ExceptionBreakMode::Never | ExceptionBreakMode::Always | ExceptionBreakMode::UserUnhandled => None,
        }
    }
}
