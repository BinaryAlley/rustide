//! The [`TestRunStartedNotification`] type.

use crate::RequestId;

/// Says that the tests of a [`crate::RunTestsRequest`] have been found and the run begins. The host sends it once, after the last
/// [`crate::TestsDiscoveredNotification`] and before the first result, also when no test will run.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestRunStartedNotification {
    /// The request this notification belongs to.
    pub request_id: RequestId,
    /// The number of tests that will run.
    pub test_count: u32,
}

#[cfg(test)]
#[path = "../tests/unit/test_run_started_notification.rs"]
mod tests;
