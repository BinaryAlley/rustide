//! The [`BuildSolutionRequest`] type.

use std::num::NonZeroU32;

use crate::{BuildTask, RequestId, RestoreChoice};

/// Asks a host that was started to build (`Rustide.Host.dll build`) to build a solution, or some of its projects, with MSBuild. Such a host takes one request
/// and is ended by closing its input; a host that runs the language services builds nothing.
///
/// The host answers with a [`crate::BuildStartedNotification`] once it knows the projects, then with a [`crate::ProjectBuildStartedNotification`] and a
/// [`crate::ProjectBuildFinishedNotification`] for each project and a [`crate::BuildOutputNotification`] for each batch of output, in the order things
/// happened, and last with one [`crate::BuildSolutionResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildSolutionRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the solution file. MSBuild is located from its folder, so that a `global.json` there or above chooses the SDK.
    pub solution_path: String,
    /// The solution configuration to build, such as `Debug`, or `None` for the solution's default.
    pub configuration: Option<String>,
    /// The solution platform to build, such as `Any CPU`, or `None` for the solution's default.
    pub platform: Option<String>,
    /// How many projects may be built at the same time.
    pub maximum_parallel_project_count: NonZeroU32,
    /// How many batches of output the host may send before the frontend has said with a [`crate::BuildOutputTakenNotification`] that it took them.
    pub maximum_pending_batch_count: NonZeroU32,
    /// Whether packages are restored before the build.
    pub restore: RestoreChoice,
    /// What to do with the projects.
    pub task: BuildTask,
    /// The absolute paths of the project files that the task is for, at least one, or `None` for all projects that take part in the configuration. Those
    /// that a named project needs are built before it when the task builds. Nothing is said of the other projects of the solution (BUILD-015). With
    /// [`RestoreChoice::Only`] they are the projects whose packages are restored, with those of the projects that they need (NUGET-100).
    pub project_paths: Option<Vec<String>>,
    /// The absolute paths of the project files that the user has unloaded. Nothing is done with them and nothing is said of them; a project that needs one is
    /// built with what earlier builds left of it (SECTX-048).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unloaded_project_paths: Vec<String>,
}

#[cfg(test)]
#[path = "../tests/unit/build_solution_request.rs"]
mod tests;
