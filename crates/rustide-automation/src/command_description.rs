//! The [`CommandDescription`] type.

use serde::{Deserialize, Serialize};

use crate::{AgentAccessDescription, ParameterDescription};

/// A registered command, as automation shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommandDescription {
    /// The stable identifier, such as `file.open-project-solution`.
    pub id: String,
    /// The label menus show.
    pub label: String,
    /// The keyboard shortcut, if any, as menus show it.
    pub shortcut: Option<String>,
    /// Whether the command does something yet, be it only with a certain argument, which the description of that parameter says then; running one that does
    /// not returns [`crate::RunOutcome::NotImplemented`].
    pub is_implemented: bool,
    /// The inputs the command takes.
    pub parameters: Vec<ParameterDescription>,
    /// Whether agents may run the command.
    pub agent_access: AgentAccessDescription,
    /// Sentences that tell where to read how the command's work ended, when that goes on after the command has returned; left out when there are none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_note: Option<String>,
}
