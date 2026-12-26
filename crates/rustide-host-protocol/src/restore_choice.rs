//! The [`RestoreChoice`] type.

/// Whether a build restores the packages of its projects, and whether it builds them then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RestoreChoice {
    /// The packages of all projects are restored first (BUILD-023).
    Run,
    /// The projects are built with the packages that are there.
    LeaveOut,
    /// The packages of all projects are restored, and then nothing is built (RESTORE-001). The host sends a [`crate::BuildStartedNotification`], the output
    /// and the [`crate::BuildSolutionResponse`] of a build, which counts no projects. The process works with a lower priority until it ends.
    Only,
}

#[cfg(test)]
#[path = "../tests/unit/restore_choice.rs"]
mod tests;
