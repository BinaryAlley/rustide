//! The [`FindReferencesRequest`] type.

use crate::{RequestId, Utf16Offset};

/// Asks the host for every place in the solution that uses the symbol at a position of an open document (FINDREF-024).
///
/// The host searches the texts it has when the request comes, whatever changes afterwards. It tells what it finds in
/// [`crate::ReferencesFoundNotification`]s while it searches, and holds back while the frontend has not said with
/// [`crate::ReferencesTakenNotification`]s that it took the ones before. Its last message is one [`crate::FindReferencesResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindReferencesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the open document.
    pub path: String,
    /// The version of the document's text the position refers to.
    pub version: u64,
    /// A place in the name or directly behind it.
    pub position: Utf16Offset,
}

#[cfg(test)]
#[path = "../tests/unit/find_references_request.rs"]
mod tests;
