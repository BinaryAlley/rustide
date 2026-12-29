//! The [`ListPackageFilesResponse`] type.

use crate::{PackageFailure, RequestId};

/// Ends a [`crate::ListPackageFilesRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListPackageFilesResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ListPackageFilesOutcome,
}

/// How a [`crate::ListPackageFilesRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ListPackageFilesOutcome {
    /// The files are known.
    Listed {
        /// The files, the one with the highest priority first, at most [`crate::PackageMessageLimits::CONFIGURATION_FILE_COUNT`].
        files: Vec<PackageFile>,
    },
    /// The frontend cancelled the request.
    Cancelled,
    /// The files could not be listed.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

/// A NuGet configuration file that counts.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageFile {
    /// Its absolute path.
    pub path: String,
    /// Whether it is one of those for the whole computer, which NuGet does not write.
    pub is_machine_wide: bool,
}

#[cfg(test)]
#[path = "../tests/unit/list_package_files_response.rs"]
mod tests;
