//! The [`MessageFromHost`] type.

use crate::{EvaluateProjectsResponse, HostReadyNotification, ProjectEvaluatedNotification};

/// Any message the host sends to the frontend.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "body", rename_all = "camelCase", deny_unknown_fields)]
pub enum MessageFromHost {
    /// See [`HostReadyNotification`].
    HostReadyNotification(HostReadyNotification),
    /// See [`ProjectEvaluatedNotification`].
    ProjectEvaluatedNotification(ProjectEvaluatedNotification),
    /// See [`EvaluateProjectsResponse`].
    EvaluateProjectsResponse(EvaluateProjectsResponse),
}

#[cfg(test)]
#[path = "../tests/unit/message_from_host.rs"]
mod tests;
