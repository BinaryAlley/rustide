//! The [`ListDeclarationsRequest`] type.

use crate::RequestId;

/// Asks the host for the types and members that the source files of the open solution declare, also in files that are not open (GOTOALL-022).
///
/// The host goes by the texts it has when the request comes. It tells what it finds in [`crate::DeclarationsFoundNotification`]s while it reads the files,
/// and holds back while the frontend has not said with [`crate::DeclarationsTakenNotification`]s that it took the ones before. Its last message is one
/// [`crate::ListDeclarationsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListDeclarationsRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The revision of the list that the frontend has, from [`crate::ListDeclarationsOutcome::Completed`]. The host tells only what changed since when it
    /// still knows that revision, and everything otherwise. `None` asks for everything.
    pub known_revision: Option<u64>,
}

#[cfg(test)]
#[path = "../tests/unit/list_declarations_request.rs"]
mod tests;
