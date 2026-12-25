//! The [`ReferencesTakenNotification`] type.

use std::num::NonZeroU32;

use crate::RequestId;

/// Tells the host that the frontend has taken batches of a search for references, so that the host may send as many more (FINDREF-026).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReferencesTakenNotification {
    /// The [`crate::FindReferencesRequest`] the batches belong to.
    pub request_id: RequestId,
    /// How many [`crate::ReferencesFoundNotification`]s were taken since the last time the frontend said so.
    pub batch_count: NonZeroU32,
}

#[cfg(test)]
#[path = "../tests/unit/references_taken_notification.rs"]
mod tests;
