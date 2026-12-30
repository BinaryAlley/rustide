//! The [`OrganizeUsingsRequest`] type.

use crate::RequestId;

/// Asks the host for the edits that put the using directives of an open document in order (USINGS-040).
///
/// The host answers with one [`crate::OrganizeUsingsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrganizeUsingsRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text that the edits are for.
    pub version: u64,
    /// What is done with the directives.
    pub action: OrganizeUsingsAction,
    /// Whether `System` and the names below it come first, as far as no `.editorconfig` file says it.
    pub system_first: bool,
    /// Whether groups of directives have an empty line between them, as far as no `.editorconfig` file says it.
    pub separate_groups: bool,
}

/// What an [`OrganizeUsingsRequest`] asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OrganizeUsingsAction {
    /// The directives are sorted.
    Sort,
    /// Those that nothing needs are removed, and the rest is sorted.
    RemoveAndSort,
}

#[cfg(test)]
#[path = "../tests/unit/organize_usings_request.rs"]
mod tests;
