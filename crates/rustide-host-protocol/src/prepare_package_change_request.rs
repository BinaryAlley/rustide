//! The [`PreparePackageChangeRequest`] type.

use std::num::NonZeroU32;

use crate::{PackageIdentity, RequestId};

/// Asks a host for packages to try out a change to the packages of a project (NUGET-053). Nothing is written into the project or the folder with its notes;
/// packages that are new are downloaded, as by a restore. The frontend writes the project file afterwards and restores with a [`crate::BuildSolutionRequest`].
///
/// The host says what NuGet says in [`crate::BuildOutputNotification`]s without a project number, at the pace of the [`crate::BuildOutputTakenNotification`]s,
/// and last answers with one [`crate::PreparePackageChangeResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparePackageChangeRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder whose configuration counts, as in [`crate::ListPackageSourcesRequest::folder`].
    pub folder: String,
    /// The absolute path of the project file.
    pub project_path: String,
    /// The absolute path of the folder with the notes of the last restore, as in [`crate::RestoreFiles::folder`].
    pub restore_folder: String,
    /// What to change, all of it or nothing: at least one change, at most [`crate::PackageMessageLimits::CHANGE_COUNT`], and each package once.
    pub changes: Vec<PackageChange>,
    /// How many batches of output the host may send ahead, as in [`crate::BuildSolutionRequest::maximum_pending_batch_count`].
    pub maximum_pending_batch_count: NonZeroU32,
    /// The absolute paths of the other projects whose versions are in the same central file, so that an update reaches them too (NUGET-069), at most
    /// [`crate::PackageMessageLimits::CENTRAL_PROJECT_COUNT`]. It is not written when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub central_project_paths: Vec<String>,
    /// The changes that the same change of the solution makes to other projects, which count as made when this one builds on them (NUGET-069), at most
    /// [`crate::PackageMessageLimits::CENTRAL_PROJECT_COUNT`] projects. It is not written when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_projects: Vec<OtherProjectChange>,
}

/// What the same change of the solution does to another project.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OtherProjectChange {
    /// The absolute path of its project file.
    pub project_path: String,
    /// What changes there, with the rules of [`PreparePackageChangeRequest::changes`].
    pub changes: Vec<PackageChange>,
}
/// What happens to one package of a project.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PackageChange {
    /// The project references it from now on. It may be there already as a transitive one.
    Install {
        /// The version.
        package: PackageIdentity,
    },
    /// The project references another version, a higher or a lower one.
    Update {
        /// The new version.
        package: PackageIdentity,
    },
    /// The project does not reference it any more.
    Uninstall {
        /// The name of the package.
        package_name: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/prepare_package_change_request.rs"]
mod tests;
