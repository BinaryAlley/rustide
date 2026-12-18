//! The [`BuildOutputNotification`] type.

use crate::{ProjectNumber, RequestId};

/// A batch of what a build says, in order. The host sends at most [`crate::BuildSolutionRequest::maximum_pending_batch_count`] batches ahead of the
/// [`crate::BuildOutputTakenNotification`]s, so the frontend sets the pace.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildOutputNotification {
    /// The request the output belongs to.
    pub request_id: RequestId,
    /// How many outputs without a diagnostic the host left out since the batch before this one, directly before or among `outputs`, because they came faster
    /// than the frontend took them.
    pub omitted_output_count: u64,
    /// The outputs. The list is empty when there is nothing to say but how many were left out.
    pub outputs: Vec<BuildOutput>,
}

/// Something a build says: a line of a tool, or an error, a warning or a message.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildOutput {
    /// The project it belongs to, or `None` when it belongs to the whole build, such as what restoring packages says.
    pub project_number: Option<ProjectNumber>,
    /// The text to show. MSBuild's and the tools' own words are passed through unchanged, and can hold line breaks and control characters.
    pub text: String,
    /// The same as data, when it is an error, a warning or a message.
    pub diagnostic: Option<BuildDiagnostic>,
}

/// An error, a warning or a message as MSBuild reported it. What MSBuild did not say is `None`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildDiagnostic {
    /// How bad it is.
    pub severity: BuildSeverity,
    /// The code, such as `CS0103`.
    pub code: Option<String>,
    /// The text, without the place, the severity and the code.
    pub text: String,
    /// The task that reported it, such as `Csc`.
    pub tool: Option<String>,
    /// The absolute path of the file it is about.
    pub file: Option<String>,
    /// The first line, counted from 1.
    pub line: Option<u32>,
    /// The first column, in UTF-16 units counted from 1.
    pub column: Option<u32>,
    /// The last line, counted from 1.
    pub end_line: Option<u32>,
    /// The column behind the last character, in UTF-16 units counted from 1.
    pub end_column: Option<u32>,
    /// The target framework the project was being built for, such as `net11.0`.
    pub target_framework: Option<String>,
    /// The address of its documentation, as the tool gave it. Any package can choose it, so it may be anything.
    pub help_address: Option<String>,
}

/// How bad a [`BuildDiagnostic`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuildSeverity {
    /// Something is wrong, and the project fails.
    Error,
    /// Something may be wrong.
    Warning,
    /// Something worth knowing: a message of high importance that has a code.
    Message,
}

#[cfg(test)]
#[path = "../tests/unit/build_output_notification.rs"]
mod tests;
