//! The [`ListProjectKindsRequest`] type.

use crate::RequestId;

/// Asks a host that was started for projects (`Rustide.Host.dll projects`) which kinds of projects there are (NEWPROJ-081 in specs/shell/new-project.md). Such
/// a host takes one request and is ended by closing its input; a host that was started in another way does not answer.
///
/// The host answers with one [`crate::ListProjectKindsResponse`]. It writes nothing outside `cache_folder` and runs neither a program nor code of a kind.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListProjectKindsRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The absolute path of the folder that chooses the .NET SDK. It need not exist; those above it count then.
    pub folder: String,
    /// The absolute path of a folder of Rustide's for what is remembered about the kinds. It is made when it is missing and may be deleted at any time.
    pub cache_folder: String,
    /// The absolute path of the folder in which `dotnet new` keeps which kinds the user installed, or `None` to leave those out. It is only read.
    pub user_settings_folder: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/list_project_kinds_request.rs"]
mod tests;
