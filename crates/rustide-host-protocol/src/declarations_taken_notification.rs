//! The [`DeclarationsTakenNotification`] type.

use std::num::NonZeroU32;

use crate::RequestId;

/// Tells the host that the frontend has taken batches of a list of declarations, so that the host may send as many more (GOTOALL-022).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeclarationsTakenNotification {
    /// The [`crate::ListDeclarationsRequest`] the batches belong to.
    pub request_id: RequestId,
    /// How many [`crate::DeclarationsFoundNotification`]s were taken since the last time the frontend said so.
    pub batch_count: NonZeroU32,
}

#[cfg(test)]
#[path = "../tests/unit/declarations_taken_notification.rs"]
mod tests;
