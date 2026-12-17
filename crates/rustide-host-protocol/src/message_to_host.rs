//! The [`MessageToHost`] type.

use crate::{CancelRequestNotification, EvaluateProjectsRequest};

/// Any message the frontend sends to the host.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "body", rename_all = "camelCase", deny_unknown_fields)]
pub enum MessageToHost {
    /// See [`EvaluateProjectsRequest`].
    EvaluateProjectsRequest(EvaluateProjectsRequest),
    /// See [`CancelRequestNotification`].
    CancelRequestNotification(CancelRequestNotification),
}

#[cfg(test)]
#[path = "../tests/unit/message_to_host.rs"]
mod tests;
