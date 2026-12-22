//! The [`RunTestsResponse`] type.

use crate::{RequestId, TestRequestOutcome};

/// Ends a [`crate::RunTestsRequest`]: nothing about it follows, and no process it started runs any more.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunTestsResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: TestRequestOutcome,
    /// The number of chosen identifiers that named no test any more.
    pub missing_test_count: u32,
    /// The chosen test projects that have no built files, so that their tests could not be run.
    pub not_built_project_paths: Vec<String>,
    /// How long it took.
    pub duration_milliseconds: u64,
}

#[cfg(test)]
#[path = "../tests/unit/run_tests_response.rs"]
mod tests;
