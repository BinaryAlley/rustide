//! The [`BuildStartedNotification`] type.

use crate::RequestId;

/// Reports that the host has read the solution and its projects and starts to build them. It is not sent when the solution cannot be read, or when the build is
/// cancelled before that.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildStartedNotification {
    /// The request the build belongs to.
    pub request_id: RequestId,
    /// The solution configuration that is built, such as `Debug`.
    pub configuration: String,
    /// The solution platform that is built, such as `Any CPU`.
    pub platform: String,
    /// The number of projects the build covers: those of the solution, whether they take part or not, and those outside it that others need.
    pub project_count: u32,
    /// When the build started, as local time in ISO 8601 with the offset from UTC, such as `2026-12-18T14:03:27+01:00`.
    pub started_at: String,
}

#[cfg(test)]
#[path = "../tests/unit/build_started_notification.rs"]
mod tests;
