//! The [`ToolDefinition`] type.

use rustide_automation::{CommandDescription, ParameterType, StateDescription};
use serde_json::{Map, Value, json};

use crate::tool_name::ToolName;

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
        let description = format!("Runs the command \"{}\".{shortcut_sentence}{implementation_sentence}", command.label);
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
    /// The tool takes no arguments.
    pub(crate) fn from_state(state: &StateDescription) -> Option<Self> {
        let name = ToolName::for_state(&state.id)?.to_name();
        let description = format!("Returns the state \"{}\" as JSON: {}", state.id, state.description);
        let input_schema = json!({ "type": "object", "properties": {}, "additionalProperties": false });
        Some(Self { name, description, input_schema })
    }

    /// Returns the tool object `tools/list` sends.
    pub(crate) fn to_json(&self) -> Value {
        json!({ "name": self.name, "description": self.description, "inputSchema": self.input_schema })
    }
}

#[cfg(test)]
#[path = "../tests/unit/tool_definition.rs"]
mod tests;
