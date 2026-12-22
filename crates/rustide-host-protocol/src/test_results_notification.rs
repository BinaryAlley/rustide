//! The [`TestResultsNotification`] type.

use crate::RequestId;

/// Reports progress of a run of tests, in batches. Unless the run is cancelled, every test that was to run gets exactly one result before the
/// [`crate::RunTestsResponse`]. A notification holds at most 1,000 results and is sent at the latest 100 ms after its first result arrived.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestResultsNotification {
    /// The request this notification belongs to.
    pub request_id: RequestId,
    /// The tests that began to run since the notification before, by their identifiers ([`crate::DiscoveredTest::identifier`]).
    pub started_test_identifiers: Vec<String>,
    /// The tests that ended since the notification before.
    pub results: Vec<TestResult>,
}

/// How one test of a run ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestResult {
    /// The test, by its identifier ([`crate::DiscoveredTest::identifier`]).
    pub test_identifier: String,
    /// How it ended.
    pub outcome: TestOutcome,
    /// How long it ran, 0 when that is not known.
    pub duration_microseconds: u64,
    /// The message of a failed test or the reason of a skipped one, unchanged.
    pub message: Option<String>,
    /// The stack trace of a failed test, unchanged.
    pub stack_trace: Option<String>,
    /// What the test wrote, unchanged.
    pub standard_output: Option<String>,
    /// Whether the host cut one of the three texts because it was longer than 262,144 characters.
    pub is_text_cut: bool,
}

/// How a test ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TestOutcome {
    /// It ran and passed.
    Passed,
    /// It ran and failed.
    Failed,
    /// The test framework left it out.
    Skipped,
    /// Its test process ended, or was ended, before the test had finished.
    ProcessEnded,
}

#[cfg(test)]
#[path = "../tests/unit/test_results_notification.rs"]
mod tests;
