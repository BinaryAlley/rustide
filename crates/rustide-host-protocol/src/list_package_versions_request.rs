//! The [`ListPackageVersionsRequest`] type.

use std::num::NonZeroU32;

use crate::RequestId;

/// Asks a host for packages which versions of a package one source has (NUGET-022). The host answers with one [`crate::ListPackageVersionsResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListPackageVersionsRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder whose configuration counts, as in [`crate::ListPackageSourcesRequest::folder`].
    pub folder: String,
    /// The source to ask, as in [`crate::PackageSource::name`].
    pub source_name: String,
    /// The name of the package.
    pub package_name: String,
    /// Whether versions before a release count.
    pub should_include_prerelease: bool,
    /// How long the source may take; at most [`crate::PackageMessageLimits::WAIT_MILLISECONDS`].
    pub maximum_wait_milliseconds: NonZeroU32,
}

#[cfg(test)]
#[path = "../tests/unit/list_package_versions_request.rs"]
mod tests;
