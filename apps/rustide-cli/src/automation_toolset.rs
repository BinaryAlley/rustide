//! The [`AutomationToolset`] type.

use std::{
    collections::BTreeMap,
    fmt,
    path::{Path, PathBuf},
};

use rustide_automation::{AutomationClient, AutomationRequest, AutomationResponse, CommandDescription, ParameterType, StateDescription};
use rustide_user_interface::{GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL, WorkGuard};
use serde_json::{Map, Value};

use crate::{
    error::JsonRpcError,
    path_policy::PathPolicy,
    tool_definition::{COUNT_ARGUMENT, START_ARGUMENT, ToolDefinition},
    tool_name::ToolName,
    tool_result::ToolResult,
};

/// The state whose value tells which solution is open, and so which folder agents may access besides the allowed
/// folders.
const SOLUTION_STATE_ID: &str = "workspace.solution";

/// The MCP tools of a running Rustide: generated from its registered commands and states each time they are listed,
/// and run through its automation interface (AGENTS.md rule 62).
pub(crate) struct AutomationToolset<'client> {
    /// The connection to the running Rustide.
    client: &'client dyn AutomationClient,
    /// Which paths agents may pass to commands.
    path_policy: PathPolicy,
}

impl<'client> AutomationToolset<'client> {
    /// Creates the tools of the Rustide behind `client`, allowing paths inside `allowed_folders` and the open
    /// solution's folder.
    pub(crate) fn new(client: &'client dyn AutomationClient, allowed_folders: &[PathBuf]) -> Self {
        Self { client, path_policy: PathPolicy::new(allowed_folders) }
    }

    /// Returns what keeps the Rustide behind the tools from ending until the answer to the message being handled is written (EXITING-020).
    pub(crate) fn begin_exchange(&self) -> Option<WorkGuard> {
        self.client.begin_exchange()
    }

    /// Returns one tool per registered command, then one per registered state.
    ///
    /// # Errors
    ///
    /// Returns [`JsonRpcError::InternalError`] when the running Rustide cannot be reached or does not list its
    /// commands and states.
    pub(crate) fn list(&self) -> Result<Vec<ToolDefinition>, JsonRpcError> {
        let commands = self.commands().map_err(|reason| JsonRpcError::InternalError { reason })?;
        let states = self.states().map_err(|reason| JsonRpcError::InternalError { reason })?;
        let command_tools = commands.iter().filter_map(|command| {
            let tool = ToolDefinition::from_command(command);
            if tool.is_none() {
                tracing::warn!(command_id = %command.id, "command left out of the MCP tools because its identifier cannot be a tool name");
            }
            tool
        });
        let state_tools = states.iter().filter_map(|state| {
            let tool = ToolDefinition::from_state(state);
            if tool.is_none() {
                tracing::warn!(state_id = %state.id, "state left out of the MCP tools because its identifier cannot be a tool name");
            }
            tool
        });
        Ok(command_tools.chain(state_tools).collect())
    }

    /// Calls the tool named `name` with `arguments`.
    ///
    /// Failures of the tool itself, such as a command that failed, a refused path or a Rustide that cannot be
    /// reached, are results with `isError` set, so the agent can read them.
    ///
    /// # Errors
    ///
    /// Returns [`JsonRpcError::InvalidParams`] when no tool has this name, or the arguments do not match the tool's
    /// input schema.
    pub(crate) fn call(&self, name: &str, arguments: &Map<String, Value>) -> Result<ToolResult, JsonRpcError> {
        let tool = ToolName::parse(name).ok_or_else(|| JsonRpcError::InvalidParams { reason: format!("unknown tool {name}") })?;
        match tool {
            ToolName::Command { command_id } => self.run_command(name, command_id, string_arguments(arguments)?),
            ToolName::State { state_id } => {
                if let Some(unknown) = arguments.keys().find(|argument| ![START_ARGUMENT, COUNT_ARGUMENT].contains(&argument.as_str())) {
                    return Err(JsonRpcError::InvalidParams { reason: format!("the state tool {name} has no argument {unknown}") });
                }
                Ok(self.read_state(state_id, whole_number(arguments, START_ARGUMENT)?, whole_number(arguments, COUNT_ARGUMENT)?))
            }
        }
    }

    /// Runs the command `command_id`, the tool named `name`, after checking `arguments` against its parameters and
    /// the path policy.
    fn run_command(&self, name: &str, command_id: String, arguments: BTreeMap<String, String>) -> Result<ToolResult, JsonRpcError> {
        let commands = match self.commands() {
            Ok(commands) => commands,
            Err(reason) => return Ok(ToolResult::failure(reason)),
        };
        let command = commands
            .into_iter()
            .find(|command| command.id == command_id)
            .ok_or_else(|| JsonRpcError::InvalidParams { reason: format!("unknown tool {name}") })?;
        check_arguments(&command, &arguments)?;
        if let Some(refusal) = self.refuse_paths(&command, &arguments) {
            return Ok(refusal);
        }
        match self.client.send(AutomationRequest::RunCommand { command: command_id, arguments }) {
            Ok(AutomationResponse::CommandRun { outcome }) => Ok(ToolResult::from_run_outcome(&outcome)),
            Ok(response) => Ok(ToolResult::failure(unexpected_response_reason(&response))),
            Err(error) => Ok(ToolResult::failure(error.to_string())),
        }
    }

    /// Reads the state `state_id`, or the part of it that `start` and `count` ask for. The running Rustide refuses them when the state is not long.
    fn read_state(&self, state_id: String, start: Option<usize>, count: Option<usize>) -> ToolResult {
        match self.client.send(AutomationRequest::ReadState { state: state_id, start, count }) {
            Ok(AutomationResponse::State { value, .. }) => ToolResult::success(value.to_string()),
            Ok(response) => ToolResult::failure(unexpected_response_reason(&response)),
            Err(error) => ToolResult::failure(error.to_string()),
        }
    }

    /// Returns a failed result for the first path argument of `command` that the path policy refuses, which says why, or `None`
    /// when it allows them all. The open solution's folder is read only when an argument lies outside the allowed
    /// folders. Every place outside gets the one sentence that the running Rustide has for it too (MCPOPTIONS-059, MCPOPTIONS-062).
    fn refuse_paths(&self, command: &CommandDescription, arguments: &BTreeMap<String, String>) -> Option<ToolResult> {
        let mut solution_folder: Option<Option<PathBuf>> = None;
        for parameter in &command.parameters {
            let is_path = match parameter.parameter_type {
                ParameterType::Path => true,
                ParameterType::Text => false,
            };
            let Some(argument) = arguments.get(&parameter.name).filter(|_| is_path) else {
                continue;
            };
            let path = Path::new(argument);
            if !path.is_absolute() {
                return Some(ToolResult::failure(format!("This did not run. {} has to be an absolute path.", parameter.name)));
            }
            if self.path_policy.allows(path, None) {
                continue;
            }
            let folder =
                if self.path_policy.leads_inside(path, None) { None } else { solution_folder.get_or_insert_with(|| self.solution_folder()).as_deref() };
            if !self.path_policy.leads_inside(path, folder) {
                return Some(ToolResult::failure(OUTSIDE_REFUSAL.to_owned()));
            }
            if PathPolicy::is_in_git_folder(path) {
                return Some(ToolResult::failure(GIT_FOLDER_REFUSAL.to_owned()));
            }
        }
        None
    }

    /// Returns the folder of the open solution, or `None` when no solution is open or the running Rustide does not
    /// say which one is.
    fn solution_folder(&self) -> Option<PathBuf> {
        match self.client.send(AutomationRequest::ReadState { state: SOLUTION_STATE_ID.to_owned(), start: None, count: None }) {
            Ok(AutomationResponse::State { value: Value::Null, .. }) => None,
            Ok(AutomationResponse::State { value, .. }) => {
                let folder = value.get("folder").and_then(Value::as_str).map(PathBuf::from);
                if folder.is_none() {
                    tracing::warn!(%value, "the solution state has no folder, so only the allowed folders are accessible");
                }
                folder
            }
            Ok(response) => {
                tracing::warn!(reason = %unexpected_response_reason(&response), "cannot read the solution's folder, so only the allowed folders are accessible");
                None
            }
            Err(error) => {
                tracing::warn!(%error, "cannot read the solution's folder, so only the allowed folders are accessible");
                None
            }
        }
    }

    /// Returns every registered command, or why they cannot be listed.
    fn commands(&self) -> Result<Vec<CommandDescription>, String> {
        match self.client.send(AutomationRequest::ListCommands) {
            Ok(AutomationResponse::Commands { commands }) => Ok(commands),
            Ok(response) => Err(unexpected_response_reason(&response)),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Returns every registered state, or why they cannot be listed.
    fn states(&self) -> Result<Vec<StateDescription>, String> {
        match self.client.send(AutomationRequest::ListStates) {
            Ok(AutomationResponse::States { states }) => Ok(states),
            Ok(response) => Err(unexpected_response_reason(&response)),
            Err(error) => Err(error.to_string()),
        }
    }
}

impl fmt::Debug for AutomationToolset<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("AutomationToolset").field("path_policy", &self.path_policy).finish_non_exhaustive()
    }
}

/// Returns `arguments` as text by name.
///
/// # Errors
///
/// Returns [`JsonRpcError::InvalidParams`] when an argument is not a string, since every parameter takes text.
fn string_arguments(arguments: &Map<String, Value>) -> Result<BTreeMap<String, String>, JsonRpcError> {
    arguments
        .iter()
        .map(|(name, value)| match value {
            Value::String(text) => Ok((name.clone(), text.clone())),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_) => {
                Err(JsonRpcError::InvalidParams { reason: format!("the argument {name} must be a string") })
            }
        })
        .collect()
}

/// Returns the argument `name` of `arguments` as a number, or `None` when it was left out. It can be given as a JSON number without a fraction, such as `5` or
/// `5.0`, or as text that holds only digits (LONGSTATE-041).
///
/// # Errors
///
/// Returns [`JsonRpcError::InvalidParams`] naming the argument when it is anything else or too large (LONGSTATE-014).
fn whole_number(arguments: &Map<String, Value>, name: &str) -> Result<Option<usize>, JsonRpcError> {
    let Some(value) = arguments.get(name) else { return Ok(None) };
    let digits = match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) if number.is_f64() => number.as_f64().map(|float| float.to_string()),
        Value::Number(number) => Some(number.to_string()),
        Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => None,
    };
    let digits = digits
        .filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .ok_or_else(|| JsonRpcError::InvalidParams { reason: format!("the argument {name} must be a whole number of 0 or more") })?;
    digits.parse().map(Some).map_err(|_| JsonRpcError::InvalidParams { reason: format!("the argument {name} must not be larger than {}", usize::MAX) })
}

/// Checks that `arguments` names only parameters of `command` and gives every required one.
///
/// # Errors
///
/// Returns [`JsonRpcError::InvalidParams`] naming the first unknown or missing argument.
fn check_arguments(command: &CommandDescription, arguments: &BTreeMap<String, String>) -> Result<(), JsonRpcError> {
    if let Some(unknown) = arguments.keys().find(|name| !command.parameters.iter().any(|parameter| &parameter.name == *name)) {
        return Err(JsonRpcError::InvalidParams { reason: format!("the command {} has no parameter {unknown}", command.id) });
    }
    if let Some(missing) = command.parameters.iter().find(|parameter| parameter.is_required && !arguments.contains_key(&parameter.name)) {
        return Err(JsonRpcError::InvalidParams { reason: format!("the command {} needs the argument {}", command.id, missing.name) });
    }
    Ok(())
}

/// Returns why `response` cannot be used: the running Rustide's own error message, or a note that it answered with
/// the wrong kind of response.
fn unexpected_response_reason(response: &AutomationResponse) -> String {
    match response {
        AutomationResponse::Error { message } => message.clone(),
        AutomationResponse::Commands { .. } | AutomationResponse::CommandRun { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } => {
            "Rustide answered with a response of the wrong kind".to_owned()
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/automation_toolset.rs"]
mod tests;
