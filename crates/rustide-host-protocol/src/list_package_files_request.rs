//! The [`ListPackageFilesRequest`] type.

use crate::RequestId;

/// Asks a host that was started for packages (`Rustide.Host.dll packages`) which NuGet configuration files count (OPTNUGET-012 in
/// specs/options/pages/nuget-package-manager.md). NuGet itself finds them, so nobody else has to know where they lie.
///
/// The host answers with one [`crate::ListPackageFilesResponse`]. It asks no source, and tells nothing of what the files say, because they can hold passwords.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListPackageFilesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder whose configuration counts, as in [`crate::ListPackageSourcesRequest::folder`], or `None` for the files of the user and of the computer
    /// alone.
    #[serde(deserialize_with = "Option::deserialize")]
    pub folder: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/list_package_files_request.rs"]
mod tests;
