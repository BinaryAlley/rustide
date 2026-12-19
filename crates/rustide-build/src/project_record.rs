//! The [`ProjectRecord`] and [`ProjectResult`] types.

use std::{path::Path, time::Instant};

use rustide_host_protocol::{BuildProject, ProjectBuildOutcome};
use serde_json::{Value, json};

/// What is known of one project of a build.
#[derive(Debug)]
pub(crate) struct ProjectRecord {
    /// The project.
    pub(crate) project: BuildProject,
    /// What has become of it.
    pub(crate) result: ProjectResult,
    /// How many milliseconds it took, once it has ended.
    pub(crate) duration_milliseconds: Option<u64>,
    /// When it was first heard of.
    pub(crate) begun: Instant,
}

/// What has become of a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectResult {
    /// It is being built.
    Running,
    /// It was built.
    Succeeded,
    /// It could not be built.
    Failed,
    /// It needed no building.
    UpToDate,
    /// It was not built.
    Skipped,
}

impl ProjectRecord {
    /// Creates the record of `project`, which starts now.
    pub(crate) fn new(project: BuildProject) -> Self {
        Self { project, result: ProjectResult::Running, duration_milliseconds: None, begun: Instant::now() }
    }

    /// Ends the project with `result`, if it has not ended yet.
    pub(crate) fn end(&mut self, result: ProjectResult) {
        if self.result == ProjectResult::Running {
            self.duration_milliseconds = Some(self.running_milliseconds());
            self.result = result;
        }
    }

    /// Returns what automation shows of the project (BUILD-071).
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "number": self.project.number.get(),
            "name": project_name(&self.project.path),
            "path": self.project.path,
            "configuration": self.project.configuration,
            "platform": self.project.platform,
            "result": self.result.name(),
            "durationMilliseconds": self.duration_milliseconds.unwrap_or_else(|| self.running_milliseconds()),
        })
    }

    /// Returns how many milliseconds have passed since the project started.
    fn running_milliseconds(&self) -> u64 {
        u64::try_from(self.begun.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

impl ProjectResult {
    /// Returns what automation calls the result.
    const fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::UpToDate => "upToDate",
            Self::Skipped => "skipped",
        }
    }
}

impl From<&ProjectBuildOutcome> for ProjectResult {
    fn from(outcome: &ProjectBuildOutcome) -> Self {
        match outcome {
            ProjectBuildOutcome::Succeeded => Self::Succeeded,
            ProjectBuildOutcome::Failed => Self::Failed,
            ProjectBuildOutcome::UpToDate => Self::UpToDate,
            ProjectBuildOutcome::Skipped { .. } => Self::Skipped,
        }
    }
}

/// Returns the name of the project whose file is `path`: the file's name without its extension.
pub(crate) fn project_name(path: &str) -> String {
    Path::new(path).file_stem().map_or_else(|| path.to_owned(), |stem| stem.to_string_lossy().into_owned())
}
