//! The [`PermissionDescription`] and [`ArgumentValues`] types.

use serde::{Deserialize, Serialize};

/// A permission that agents need to run a command, as automation shows it. Nothing that automation offers turns it on; only the user can.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PermissionDescription {
    /// The permission's name, such as `Run Programs`.
    pub name: String,
    /// What agents may do with it and what the risk is, in sentences.
    pub description: String,
    /// Whether the user has turned it on.
    pub is_on: bool,
    /// The argument values that need the permission, or `None` when the command always needs it.
    pub for_argument: Option<ArgumentValues>,
}

/// The values of one argument that need a permission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArgumentValues {
    /// The name of the parameter.
    pub parameter: String,
    /// The values.
    pub values: Vec<String>,
}

#[cfg(test)]
#[path = "../tests/unit/permission_description.rs"]
mod tests;
