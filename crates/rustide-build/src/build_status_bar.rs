//! What the status bar shows of a build: the text with the command that a click on it runs, the progress bar and the cross that cancels (BUILD-053,
//! BUILD-054).

use std::time::Duration;

use rustide_commands::CommandId;
use rustide_user_interface::StatusBarItem;

use crate::{
    build_commands::CANCEL,
    build_state::BuildState,
    build_task_words::{task_name, task_progress, task_word},
    build_windows::{VIEW_ERROR_LIST, VIEW_OUTPUT},
    shown_build::ShownBuild,
};

/// The icon of the cross. The Cancel row of the Build menu has one that shows what is cancelled.
pub(crate) const CROSS_ICON: &str = "cancel-build-cross";

/// How long the progress bar stays when the window gets narrower: longer than what other features show all the time.
pub(crate) const PROGRESS_PRIORITY: u32 = 100;

/// How long the cross stays: longer than anything else, so that a build can always be cancelled there.
pub(crate) const CROSS_PRIORITY: u32 = 200;

/// Returns the text for `build`, or `None` when it did not start: then the status bar says why already (BUILD-021).
pub(crate) fn status_text(build: &ShownBuild) -> Option<String> {
    let name = task_name(build.task);
    let text = match build.state {
        BuildState::Waiting | BuildState::Running => running_text(build),
        BuildState::Cancelling => format!("Cancelling {}...", task_word(build.task)),
        BuildState::Succeeded => success_text(build),
        BuildState::Failed if build.error_count == 0 => format!("{name} failed"),
        BuildState::Failed => format!("{name} failed, {}", counted(build.error_count, "error")),
        BuildState::Cancelled => format!("{name} cancelled"),
        BuildState::NotStarted => return None,
    };
    Some(text)
}

/// Returns the command that shows more about a build in `state`: its errors when it failed, otherwise its output.
pub(crate) const fn status_command(state: BuildState) -> CommandId {
    match state {
        BuildState::Failed => VIEW_ERROR_LIST,
        BuildState::Waiting | BuildState::Running | BuildState::Cancelling | BuildState::Succeeded | BuildState::Cancelled | BuildState::NotStarted => {
            VIEW_OUTPUT
        }
    }
}

/// Returns the progress bar and the cross of `build`, or nothing when it has ended.
pub(crate) fn status_items(build: &ShownBuild) -> Vec<StatusBarItem> {
    if !build.state.is_running() {
        return Vec::new();
    }
    let count = |number: u32| usize::try_from(number).unwrap_or(usize::MAX);
    let progress = StatusBarItem::from_progress(count(build.projects.ended()), count(build.project_count));
    let cross = StatusBarItem::from_icon(CROSS_ICON).with_command(CANCEL).with_tooltip(|_| "Cancel Build (Ctrl+Break)".into());
    vec![progress.with_id("build.progress").with_priority(PROGRESS_PRIORITY), cross.with_priority(CROSS_PRIORITY)]
}

/// Returns the text for a running `build`: how far it is, once its first project has started. The name comes last, so that one of another length does not move
/// the numbers.
fn running_text(build: &ShownBuild) -> String {
    let Some(name) = &build.last_started_project else { return format!("{} started...", task_name(build.task)) };
    let current = build.projects.ended().saturating_add(1).min(build.project_count);
    format!("{} {current} of {} ({}): {name}", task_progress(build.task), build.project_count, running_time(build.duration))
}

/// Returns the text for a `build` that succeeded.
fn success_text(build: &ShownBuild) -> String {
    let (name, projects) = (task_name(build.task), build.projects);
    if build.warning_count > 0 {
        format!("{name} succeeded, {}", counted(build.warning_count, "warning"))
    } else if projects.succeeded > 0 || projects.failed > 0 {
        format!("{name} succeeded")
    } else if projects.up_to_date > 0 {
        format!("{name} succeeded, everything is up to date")
    } else {
        format!("{name} succeeded, there was nothing to {}", task_word(build.task))
    }
}

/// Returns `count` with `noun`, which gets an "s" unless there is one.
fn counted(count: u32, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// Returns `duration` as `0:41`, and from an hour on as `1:02:41`.
fn running_time(duration: Duration) -> String {
    let total = duration.as_secs();
    let (hours, minutes, seconds) = (total / 3_600, total / 60 % 60, total % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

#[cfg(test)]
#[path = "../tests/unit/build_status_bar.rs"]
mod tests;
