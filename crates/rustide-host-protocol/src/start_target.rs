//! The [`StartTarget`] type.

/// How the program that a project builds is started, in the configuration and platform the project was evaluated for.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartTarget {
    /// The program to start: the built program itself, or the .NET host that runs it.
    pub command: String,
    /// The arguments of the command in order, each a single argument.
    pub arguments: Vec<String>,
    /// The folder the program starts in.
    pub working_directory: String,
    /// Whether the program wants a console window, and is not one with windows of its own.
    pub is_console_program: bool,
}

#[cfg(test)]
#[path = "../tests/unit/start_target.rs"]
mod tests;
