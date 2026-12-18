//! The [`WorkspaceClosedNotification`] type.

/// Tells the host that the frontend closed the solution it opened with [`crate::OpenWorkspaceRequest`]: from now on the
/// host's language services treat every document as a loose file.
#[expect(
    clippy::empty_structs_with_brackets,
    reason = "a struct with braces serializes as the empty object `{}` the body must be; a unit struct would be `null`"
)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceClosedNotification {}

#[cfg(test)]
#[path = "../tests/unit/workspace_closed_notification.rs"]
mod tests;
