//! The [`TestsCollectedNotification`] type.

use crate::{RequestId, TestOutput};

/// Says what a [`crate::TestCollector`] left when the tests of a project had run for one target framework. It is sent before the [`crate::RunTestsResponse`],
/// and not for a project whose tests were cancelled.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestsCollectedNotification {
    /// The request this notification belongs to.
    pub request_id: RequestId,
    /// The name of the collector.
    pub collector_name: String,
    /// The absolute path of the project file.
    pub project_path: String,
    /// The target framework, such as `net10.0`.
    pub target_framework: String,
    /// The absolute paths of the files that it left, all in its [`crate::TestCollector::files_folder`].
    pub file_paths: Vec<String>,
    /// What it said, and what the host says about it. None of it is in a [`crate::TestOutputNotification`].
    pub messages: Vec<TestOutput>,
}

#[cfg(test)]
#[path = "../tests/unit/tests_collected_notification.rs"]
mod tests;
