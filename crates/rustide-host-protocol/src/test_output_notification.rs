//! The [`TestOutputNotification`] type.

use crate::RequestId;

/// Carries what finding and running tests say, for the output named "Tests". Texts of the test platform and of the test frameworks are passed through
/// unchanged and can hold line breaks and control characters.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestOutputNotification {
    /// The request this notification belongs to.
    pub request_id: RequestId,
    /// The texts, in the order they were said.
    pub outputs: Vec<TestOutput>,
}

/// One text that finding or running tests said.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestOutput {
    /// How serious the text is.
    pub severity: TestOutputSeverity,
    /// The text.
    pub text: String,
}

/// How serious a [`TestOutput`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TestOutputSeverity {
    /// Something that happened.
    Information,
    /// Something that may be wrong.
    Warning,
    /// Something that went wrong.
    Error,
}

#[cfg(test)]
#[path = "../tests/unit/test_output_notification.rs"]
mod tests;
