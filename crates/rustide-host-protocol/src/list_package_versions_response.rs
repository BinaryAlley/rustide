//! The [`ListPackageVersionsResponse`] type.

use crate::{PackageFailure, RequestId};

/// Ends a [`crate::ListPackageVersionsRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListPackageVersionsResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ListPackageVersionsOutcome,
}

/// How a [`crate::ListPackageVersionsRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ListPackageVersionsOutcome {
    /// The source has the package.
    Listed {
        /// The versions that are not hidden, the highest first, at most [`crate::PackageMessageLimits::VERSION_COUNT`].
        versions: Vec<PackageVersion>,
        /// How many versions are missing, because they are past a limit.
        left_out_count: u32,
    },
    /// The source has no package of this name.
    NotFound,
    /// The frontend cancelled the request.
    Cancelled,
    /// The versions could not be listed.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

/// A version of a package at a source.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageVersion {
    /// The version.
    pub version: String,
    /// Whether it is one before a release.
    pub is_prerelease: bool,
}

#[cfg(test)]
#[path = "../tests/unit/list_package_versions_response.rs"]
mod tests;
