//! The [`BuildOutputTakenNotification`] type.

use std::num::NonZeroU32;

use crate::RequestId;

/// Tells the host that the frontend has taken batches of a build's output, so that the host may send as many more.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildOutputTakenNotification {
    /// The [`crate::BuildSolutionRequest`] the output belongs to.
    pub request_id: RequestId,
    /// How many [`crate::BuildOutputNotification`]s were taken since the last time the frontend said so.
    pub batch_count: NonZeroU32,
}

#[cfg(test)]
#[path = "../tests/unit/build_output_taken_notification.rs"]
mod tests;
