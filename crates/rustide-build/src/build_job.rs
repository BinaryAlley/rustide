//! The [`BuildJob`] type.

use std::path::{Path, PathBuf};

use rustide_host_protocol::BuildTask;
use rustide_platform::PathSet;

/// What a build is asked to do, and with which projects.
#[derive(Debug, Clone, Default)]
pub(crate) struct BuildJob {
    /// What is done with the projects.
    task: BuildTask,
    /// The project files that were asked for, or `None` for the whole solution.
    project_paths: Option<Vec<PathBuf>>,
    /// The same, to find one among many.
    chosen: PathSet,
}

impl BuildJob {
    /// Creates the job that does `task` with all projects that take part in the configuration.
    pub(crate) fn of_solution(task: BuildTask) -> Self {
        Self { task, ..Self::default() }
    }

    /// Creates the job that does `task` with the projects at `project_paths`. Those that they need are built where it builds (BUILD-015).
    pub(crate) fn of_projects(task: BuildTask, project_paths: Vec<PathBuf>) -> Self {
        let chosen = project_paths.iter().cloned().collect();
        Self { task, project_paths: Some(project_paths), chosen }
    }

    /// Returns what is done with the projects that were asked for.
    pub(crate) const fn task(&self) -> BuildTask {
        self.task
    }

    /// Returns the project files that were asked for, or `None` for the whole solution.
    pub(crate) fn project_paths(&self) -> Option<&[PathBuf]> {
        self.project_paths.as_deref()
    }

    /// Returns what is done with the project at `project`: one that is there only because another one needs it is just built.
    pub(crate) fn task_for(&self, project: &Path) -> BuildTask {
        if self.project_paths.is_none() || self.chosen.contains(project) { self.task } else { BuildTask::Build }
    }
}

#[cfg(test)]
#[path = "../tests/unit/build_job.rs"]
mod tests;
