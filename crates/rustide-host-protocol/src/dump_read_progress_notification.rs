//! The [`DumpReadProgressNotification`] type.

use crate::RequestId;

/// Tells how far a host is with a [`crate::ReadDumpRequest`] (MEMPROF-113).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DumpReadProgressNotification {
    /// The request.
    pub request_id: RequestId,
    /// How many objects were read so far.
    pub object_count: u64,
}

#[cfg(test)]
#[path = "../tests/unit/dump_read_progress_notification.rs"]
mod tests;
