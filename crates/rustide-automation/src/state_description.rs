//! The [`StateDescription`] type.

use serde::{Deserialize, Serialize};

/// A registered state, as automation shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StateDescription {
    /// The stable identifier, such as `solution-explorer.tree`.
    pub id: String,
    /// What the state shows, in a sentence.
    pub description: String,
}
