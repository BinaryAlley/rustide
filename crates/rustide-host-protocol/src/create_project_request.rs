//! The [`CreateProjectRequest`] type.

use crate::RequestId;

/// Asks a host that was started for projects (`Rustide.Host.dll projects`) to create one project, with a new solution or without one (NEWPROJ-083 in
/// specs/shell/new-project.md). Such a host takes one request and is ended by closing its input.
///
/// The host answers with one [`crate::ProjectCreationPlannedNotification`] before it writes anything, unless it refuses, and last with one
/// [`crate::CreateProjectResponse`]. The .NET SDK is the one that `project_folder` chooses.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateProjectRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder for what is remembered about the kinds, as in [`crate::ListProjectKindsRequest::cache_folder`].
    pub cache_folder: String,
    /// The folder of the kinds the user installed, as in [`crate::ListProjectKindsRequest::user_settings_folder`].
    pub user_settings_folder: Option<String>,
    /// The kind, as in [`crate::OfferedProjectKind::group`].
    pub group: String,
    /// The language of the kind, as in [`crate::OfferedProjectKind::language`].
    pub language: Option<String>,
    /// The value of the framework; the newest edition that offers it is used. `None` takes the newest edition with its own default.
    pub framework: Option<String>,
    /// The name of the project.
    pub project_name: String,
    /// The absolute path of the folder for the files of the project. It need not exist.
    pub project_folder: String,
    /// The chosen options, each at most once. The others have the defaults of the kind.
    pub options: Vec<ChosenProjectOption>,
    /// The solution to make, or `None` to make none.
    pub solution: Option<NewSolution>,
}

/// The value that a [`CreateProjectRequest`] gives to an option.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChosenProjectOption {
    /// The name of the option, as in [`crate::ProjectKindOption::name`].
    pub name: String,
    /// The value: that of a choice, `true` or `false`, a text, or a number as text.
    pub value: String,
}

/// The empty solution that a [`CreateProjectRequest`] has made. The frontend adds the projects to it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSolution {
    /// The name of the solution. The SDK decides the extension of its file.
    pub name: String,
    /// The absolute path of the folder for the solution file. It need not exist and can be that of the project.
    pub folder: String,
}

#[cfg(test)]
#[path = "../tests/unit/create_project_request.rs"]
mod tests;
