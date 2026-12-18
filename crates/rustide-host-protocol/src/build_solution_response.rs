//! The [`BuildSolutionResponse`] type.

use crate::RequestId;

/// Ends a [`crate::BuildSolutionRequest`]: nothing about the build follows, and no program it started runs any more.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildSolutionResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the build ended.
    pub outcome: BuildOutcome,
    /// The number of projects that were built.
    pub succeeded_count: u32,
    /// The number of projects that could not be built.
    pub failed_count: u32,
    /// The number of projects that needed no building.
    pub up_to_date_count: u32,
    /// The number of projects that were not built: they do not take part, need one that failed, or had not ended when the build was cancelled.
    pub skipped_count: u32,
    /// The number of errors the host sent.
    pub error_count: u32,
    /// The number of warnings the host sent.
    pub warning_count: u32,
    /// How long the build took, restoring packages included.
    pub duration_milliseconds: u64,
}

/// How a build ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuildOutcome {
    /// Nothing failed.
    Succeeded,
    /// A project failed, or the build as a whole.
    Failed,
    /// The frontend cancelled the request before everything had ended.
    Cancelled,
}

#[cfg(test)]
#[path = "../tests/unit/build_solution_response.rs"]
mod tests;
