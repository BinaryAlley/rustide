//! The [`ListInstalledPackagesRequest`] type.

use crate::RequestId;

/// Asks a host for packages which packages a project has (NUGET-050). The host reads what the last restore wrote and the packages on this computer; it
/// evaluates no project and asks no source. It answers with one [`crate::ListInstalledPackagesResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListInstalledPackagesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder whose configuration counts, as in [`crate::ListPackageSourcesRequest::folder`].
    pub folder: String,
    /// The absolute path of the project file. Notes about another project count as none.
    pub project_path: String,
    /// The absolute path of the folder with the notes of the last restore, as in [`crate::RestoreFiles::folder`].
    pub restore_folder: String,
}

#[cfg(test)]
#[path = "../tests/unit/list_installed_packages_request.rs"]
mod tests;
