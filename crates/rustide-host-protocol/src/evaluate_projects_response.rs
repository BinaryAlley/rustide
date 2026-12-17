//! The [`EvaluateProjectsResponse`] type.

use crate::RequestId;

/// Ends an [`crate::EvaluateProjectsRequest`]: no notification for it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvaluateProjectsResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub completion: EvaluationCompletion,
}

/// How an [`crate::EvaluateProjectsRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum EvaluationCompletion {
    /// Every project was reported, evaluated or failed.
    Completed,
    /// The request was cancelled; projects not yet reported never will be.
    Cancelled,
    /// No project could be evaluated, for example because no matching .NET SDK was found.
    Failed {
        /// Why, in the words of the tool that failed, passed through unchanged.
        message: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/evaluate_projects_response.rs"]
mod tests;
