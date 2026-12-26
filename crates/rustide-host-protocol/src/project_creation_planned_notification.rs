//! The [`ProjectCreationPlannedNotification`] type.

use crate::RequestId;

/// Names everything that a [`crate::CreateProjectRequest`] will make, before the first file or folder is made (NEWPROJ-084). None of it exists yet.
///
/// It comes once, and never when the request is refused. By it the frontend takes away what is left of a creation that did not come to its end, also when the
/// host is gone. The frontend first checks every path (NEWPROJ-087).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectCreationPlannedNotification {
    /// The request this notification belongs to.
    pub request_id: RequestId,
    /// The absolute paths of all files, the solution file among them.
    pub files: Vec<String>,
    /// The absolute paths of all folders, an outer one before what is in it.
    pub folders: Vec<String>,
}

#[cfg(test)]
#[path = "../tests/unit/project_creation_planned_notification.rs"]
mod tests;
