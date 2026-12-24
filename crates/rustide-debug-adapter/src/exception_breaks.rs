//! The [`ExceptionBreaks`] type.

use crate::ExceptionSelection;

/// At which exceptions the debugger pauses the program, beside those that nothing handles, at which it always does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExceptionBreaks {
    /// The types at which it pauses where they are thrown, whatever handles them.
    pub thrown: ExceptionSelection,
    /// The types at which it pauses when they leave the code of the user and only other code handles them. This holds only while the debugger is limited to
    /// the code of the user.
    pub unhandled_by_user: ExceptionSelection,
}
