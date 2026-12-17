//! The [`CancelRequestNotification`] type.

use crate::RequestId;

/// Tells the host that the frontend no longer needs the results of a request. The host stops as soon as it can and
/// answers the request as cancelled.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CancelRequestNotification {
    /// The request to cancel.
    pub request_id: RequestId,
}

#[cfg(test)]
#[path = "../tests/unit/cancel_request_notification.rs"]
mod tests;
