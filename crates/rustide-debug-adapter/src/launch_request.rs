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

impl LaunchRequest {
    /// Returns the name of the file that holds the program's own code, such as `Shop.App.dll` for the program `Shop.App.exe`, or for `dotnet` with that file as
    /// an argument. It is `None` when `dotnet` gets no such file.
    pub fn module_name(&self) -> Option<String> {
        let file_name = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        let without = |name: &str, extension: &str| {
            let (stem, end) = name.split_at_checked(name.len().checked_sub(extension.len())?)?;
            end.eq_ignore_ascii_case(extension).then(|| stem.to_owned())
        };
        let is_module = |name: &String| without(name, ".dll").is_some();
        let program = file_name(&self.program);
        if is_module(&program) {
            return Some(program);
        }
        let program = without(&program, ".exe").unwrap_or(program);
        if program.eq_ignore_ascii_case("dotnet") {
            return self.arguments.iter().map(|argument| file_name(argument)).find(is_module);
        }
        Some(format!("{program}.dll"))
    }
}

#[cfg(test)]
#[path = "../tests/unit/launch_request.rs"]
mod tests;
