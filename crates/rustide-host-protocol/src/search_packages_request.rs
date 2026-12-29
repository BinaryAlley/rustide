//! The [`SearchPackagesRequest`] type.

use std::num::NonZeroU32;

use crate::RequestId;

/// Asks a host for packages to look for packages in one source (NUGET-047, NUGET-063). The host answers with one [`crate::SearchPackagesResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchPackagesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder whose configuration counts, as in [`crate::ListPackageSourcesRequest::folder`].
    pub folder: String,
    /// The source to ask, as in [`crate::PackageSource::name`].
    pub source_name: String,
    /// What to look for, as the user typed it. It is sent to the source. An empty text finds the most used packages.
    pub text: String,
    /// Whether versions before a release count.
    pub should_include_prerelease: bool,
    /// How many results to leave out, because they are known already; at most [`crate::PackageMessageLimits::SKIPPED_RESULT_COUNT`].
    pub skipped_count: u32,
    /// How many results to name, at most [`crate::PackageMessageLimits::RESULT_COUNT`].
    pub maximum_count: NonZeroU32,
    /// How long the source may take, with all attempts; at most [`crate::PackageMessageLimits::WAIT_MILLISECONDS`].
    pub maximum_wait_milliseconds: NonZeroU32,
}

#[cfg(test)]
#[path = "../tests/unit/search_packages_request.rs"]
mod tests;
