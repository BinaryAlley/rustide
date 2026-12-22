//! The [`DiscoverTestsResponse`] type.

use crate::RequestId;

/// Ends a [`crate::DiscoverTestsRequest`]: nothing about it follows, and no process it started runs any more.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscoverTestsResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: TestRequestOutcome,
    /// How many test projects were looked at.
    pub test_project_count: u32,
    /// The test projects among them that have no built files, so that their tests could not be found.
    pub not_built_project_paths: Vec<String>,
    /// How long it took.
    pub duration_milliseconds: u64,
}

/// How a request to find or to run tests ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TestRequestOutcome {
    /// Everything that was asked for was done.
    Completed,
    /// The frontend cancelled the request before everything was done.
    Cancelled,
    /// The tests could not be looked for or run at all; an output of the severity error says why.
    Failed,
}

#[cfg(test)]
#[path = "../tests/unit/discover_tests_response.rs"]
mod tests;
