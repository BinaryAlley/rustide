//! The [`ExceptionBreakMode`] type.

/// When the debugger pauses the program for an exception, as the protocol names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExceptionBreakMode {
    /// Never.
    Never,
    /// Whenever it is thrown.
    Always,
    /// When nothing in the program handles it.
    Unhandled,
    /// When no code of the user handles it.
    UserUnhandled,
}
