//! The [`ExceptionDetails`] type.

/// What the debugger knows of an exception object: its type, its message, where it was thrown, and the exception inside it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExceptionDetails {
    /// The name of the exception's type without its namespace.
    pub type_name: String,
    /// The name of the exception's type with its namespace.
    pub full_type_name: String,
    /// The exception's message; `None` when it has none.
    #[serde(default)]
    pub message: Option<String>,
    /// The frames the exception passed, as the runtime writes them, one line each.
    pub stack_trace: String,
    /// The name of the module that threw it.
    pub source: String,
    /// The type and the message as one line of marked-up text.
    pub formatted_description: String,
    /// The expression that names the exception object while the program is paused at it.
    pub evaluate_name: String,
    /// The exceptions inside this one: mostly none or one, and several in one that gathers what several tasks threw.
    #[serde(rename = "innerException", default)]
    pub inner: Vec<Self>,
}
