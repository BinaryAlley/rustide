//! What the main window's button in the taskbar shows of a build (BUILD-055).

use std::time::Duration;

use rustide_user_interface::TaskbarProgress;

use crate::{build_state::BuildState, shown_build::ShownBuild};

/// How long a build of which nobody knows how much there is to do shows nothing: one that is over before that does not flicker in the taskbar.
const BAND_DELAY: Duration = Duration::from_secs(1);

/// Returns what the button shows of `build` at the same moment as the status bar shows it. `is_seen` says that the user works in Rustide, or that it has no
/// window, and so no button.
pub(crate) fn taskbar_progress(build: &ShownBuild, is_seen: bool) -> Option<TaskbarProgress> {
    let count = |number: u32| usize::try_from(number).unwrap_or(usize::MAX);
    let total = count(build.project_count);
    match build.state {
        BuildState::Waiting | BuildState::Running | BuildState::Cancelling if total > 0 => {
            Some(TaskbarProgress::Share { completed: count(build.projects.ended()), total, has_failed: build.projects.failed > 0 })
        }
        BuildState::Waiting | BuildState::Running | BuildState::Cancelling => (build.duration >= BAND_DELAY).then_some(TaskbarProgress::WithoutShare),
        // It may have failed before it was known how many projects there are.
        BuildState::Failed if !is_seen => Some(TaskbarProgress::Share { completed: total.max(1), total: total.max(1), has_failed: true }),
        BuildState::Failed | BuildState::Succeeded | BuildState::Cancelled | BuildState::NotStarted => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/build_taskbar.rs"]
mod tests;
