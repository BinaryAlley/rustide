//! The [`LaunchRequest`] type.

use std::collections::BTreeMap;

/// Asks the debugger to start a program and debug it. The program runs once the configuration is said to be done.
///
/// A program whose path ends in `.dll` is run with `dotnet`; any other is run as it is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchRequest {
    /// The path of the program to start.
    pub program: String,
    /// The arguments the program gets.
    #[serde(rename = "args")]
    pub arguments: Vec<String>,
    /// The folder the program runs in.
    #[serde(rename = "cwd")]
    pub working_directory: String,
    /// The environment variables the program gets besides the debugger's own.
    #[serde(rename = "env")]
    pub environment: BTreeMap<String, String>,
    /// Whether the program pauses at its first statement.
    #[serde(rename = "stopAtEntry")]
    pub should_stop_at_entry: bool,
    /// Whether the debugger shows and steps through the user's code only.
    #[serde(rename = "justMyCode")]
    pub is_limited_to_user_code: bool,
    /// Whether steps go over properties and operators instead of into them.
    #[serde(rename = "enableStepFiltering")]
    pub should_step_over_properties: bool,
}

#[cfg(test)]
#[path = "../tests/unit/launch_request.rs"]
mod tests;
