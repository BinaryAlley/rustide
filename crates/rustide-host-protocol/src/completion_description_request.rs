//! The [`CompletionDescriptionRequest`] type.

use crate::RequestId;

/// Asks the host for the description of an entry of a document's latest completion list.
///
/// The host answers with one [`crate::CompletionDescriptionResponse`], cancelled when the entry is no longer in the
/// document's latest list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompletionDescriptionRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The entry's identifier.
    pub entry_id: u32,
}

#[cfg(test)]
#[path = "../tests/unit/completion_description_request.rs"]
mod tests;
