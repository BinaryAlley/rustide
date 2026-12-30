//! The words for what a build does, in the output, the status bar, the menu and the states (BUILD-045, BUILD-053, BUILD-070).

use rustide_host_protocol::BuildTask;

/// Returns the name of `task`, as in "Build finished".
pub(crate) const fn task_name(task: BuildTask) -> &'static str {
    match task {
        BuildTask::Build => "Build",
        BuildTask::Rebuild => "Rebuild",
        BuildTask::Clean => "Clean",
        BuildTask::Pack => "Pack",
    }
}

/// Returns the name of `task` inside a sentence, as in "Cancelling build...", which is also its name in the states.
pub(crate) const fn task_word(task: BuildTask) -> &'static str {
    match task {
        BuildTask::Build => "build",
        BuildTask::Rebuild => "rebuild",
        BuildTask::Clean => "clean",
        BuildTask::Pack => "pack",
    }
}

/// Returns what is said of `task` while it goes on, as in "Building solution Shop".
pub(crate) const fn task_progress(task: BuildTask) -> &'static str {
    match task {
        BuildTask::Build => "Building",
        BuildTask::Rebuild => "Rebuilding",
        BuildTask::Clean => "Cleaning",
        BuildTask::Pack => "Packing",
    }
}
