//! What Rustide says itself about a restore of the packages, in the output and in the status bar (RESTORE-010, RESTORE-011, RESTORE-014).

use crate::{build_state::BuildState, ended_build::EndedBuild, failed_project::FailedProject};

/// What the status bar says while the packages are restored, also when a build waits for that (RESTORE-020).
pub(crate) const RESTORING: &str = "Restoring packages...";

/// What the status bar says when packages are missing and may not be restored (RESTORE-030).
pub(crate) const SWITCHED_OFF: &str = "Packages are missing, and restoring them is switched off in Tools > Options.";

/// Returns the line of the output that says that the packages of the solution `solution_name` are being restored.
pub(crate) fn restore_started(solution_name: &str) -> String {
    format!("Restoring the packages of {solution_name}")
}

/// Returns the line of the output that says how a restore ended.
pub(crate) fn restore_ended(ended: &EndedBuild) -> String {
    let what = match ended.state {
        BuildState::Succeeded => "finished in",
        BuildState::Cancelled => "cancelled after",
        BuildState::Failed | BuildState::NotStarted | BuildState::Waiting | BuildState::Running | BuildState::Cancelling => "failed after",
    };
    format!("=== Restore {what} {:.1} seconds ===", ended.duration.as_secs_f64())
}

/// Returns what the status bar says when the packages of `failed` could not be restored. When it is not known which projects those are, it names none.
pub(crate) fn failure_text(failed: &[FailedProject]) -> String {
    match failed {
        [] => "The packages could not be restored.".to_owned(),
        [project] => format!("The packages of {} could not be restored.", project.name()),
        several => format!("The packages of {} projects could not be restored.", several.len()),
    }
}

#[cfg(test)]
#[path = "../tests/unit/restore_lines.rs"]
mod tests;
