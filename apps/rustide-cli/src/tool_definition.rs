//! The [`ToolDefinition`] type.

use rustide_automation::{AgentAccessDescription, CommandDescription, ParameterType, PermissionDescription, StateDescription};
use rustide_user_interface::StatePart;
use serde_json::{Map, Value, json};

use crate::tool_name::ToolName;

/// The argument of a long state's tool that gives the position of the first item to return (LONGSTATE-010).
pub(crate) const START_ARGUMENT: &str = "start";

/// The argument of a long state's tool that gives the most items to return (LONGSTATE-010).
pub(crate) const COUNT_ARGUMENT: &str = "count";

/// One tool as `tools/list` shows it, generated from a registered command or state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolDefinition {
    /// The tool's name, which maps back to the command or state.
    name: String,
    /// What the tool does, in sentences.
    description: String,
    /// The JSON Schema of the tool's arguments.
    input_schema: Value,
}

impl ToolDefinition {
    /// Creates the tool that runs `command`, or returns `None` when the command's identifier cannot be a tool name.
    ///
    /// The tool takes one string argument per parameter of the command.
    pub(crate) fn from_command(command: &CommandDescription) -> Option<Self> {
        let name = ToolName::for_command(&command.id)?.to_name();
        let shortcut_sentence = command.shortcut.as_ref().map_or_default(|shortcut| format!(" Its keyboard shortcut is {shortcut}."));
        let implementation_sentence =
            if command.is_implemented { "" } else { " This command does nothing yet: running it reports that it is not implemented." };
        let access_sentences = match &command.agent_access {
            AgentAccessDescription::Harmless => String::new(),
            AgentAccessDescription::NeedsPermissions { permissions } => permissions.iter().map(permission_sentences).collect(),
            AgentAccessDescription::DependsOnState { explanation } => format!(" {explanation}"),
            AgentAccessDescription::UserOnly { reason } => format!(" It never runs for an AI agent. {reason}"),
        };
        let result_sentences = command.result_note.as_ref().map_or_default(|note| format!(" {note}"));
        let description = format!("Runs the command \"{}\".{shortcut_sentence}{implementation_sentence}{access_sentences}{result_sentences}", command.label);
        let mut properties = Map::new();
        for parameter in &command.parameters {
            let parameter_description = match parameter.parameter_type {
                ParameterType::Text => parameter.description.clone(),
                ParameterType::Path => {
                    format!("{} An absolute path inside the open solution's folder or a folder this server was given.", parameter.description)
                }
            };
            properties.insert(parameter.name.clone(), json!({ "type": "string", "description": parameter_description }));
        }
        let required: Vec<&str> = command.parameters.iter().filter(|parameter| parameter.is_required).map(|parameter| parameter.name.as_str()).collect();
        let mut input_schema = json!({ "type": "object", "properties": properties, "additionalProperties": false });
        if !required.is_empty()
            && let Some(schema) = input_schema.as_object_mut()
        {
            schema.insert("required".to_owned(), json!(required));
        }
        Some(Self { name, description, input_schema })
    }

    /// Creates the tool that reads `state`, or returns `None` when the state's identifier cannot be a tool name.
    ///
    /// The tool takes no arguments, except that of a long state, which takes the part of its list to return (LONGSTATE-040).
    pub(crate) fn from_state(state: &StateDescription) -> Option<Self> {
        let name = ToolName::for_state(&state.id)?.to_name();
        let part_sentence = if state.is_long {
            format!(
                " Its list can be long: an answer holds {} items of it when count is left out, and never more than {}.",
                StatePart::DEFAULT_COUNT,
                StatePart::MAXIMUM_COUNT
            )
        } else {
            String::new()
        };
        let description = format!("Returns the state \"{}\" as JSON: {}{part_sentence}", state.id, state.description);
        let properties = if state.is_long { part_properties() } else { json!({}) };
        let input_schema = json!({ "type": "object", "properties": properties, "additionalProperties": false });
        Some(Self { name, description, input_schema })
    }

    /// Returns the tool object `tools/list` sends.
    pub(crate) fn to_json(&self) -> Value {
        json!({ "name": self.name, "description": self.description, "inputSchema": self.input_schema })
    }
}

/// Returns the sentences that say that a command needs `permission`, for which argument values, and whether it is on.
fn permission_sentences(permission: &PermissionDescription) -> String {
    let subject = match &permission.for_argument {
        Some(argument) => format!("With {} set to {}, it", argument.parameter, argument.values.join(" or ")),
        None => "It".to_owned(),
    };
    let state = if permission.is_on { "on." } else { "off for AI agents. Only the user can turn it on." };
    format!(" {subject} needs the permission {}, which is {state}", permission.name)
}

/// Returns the JSON Schema of the arguments that ask for a part of a long state.
fn part_properties() -> Value {
    let argument = |description: String| json!({ "type": ["integer", "string"], "minimum": 0, "description": description });
    json!({
        START_ARGUMENT: argument("The position of the first item to return, counted from 0; 0 when left out.".to_owned()),
        COUNT_ARGUMENT: argument(format!("The most items to return, up to {}; {} when left out.", StatePart::MAXIMUM_COUNT, StatePart::DEFAULT_COUNT)),
    })
}

#[cfg(test)]
#[path = "../tests/unit/tool_definition.rs"]
mod tests;
