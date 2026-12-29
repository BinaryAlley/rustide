//! The [`CheckPackagesRequest`] type.

use std::num::NonZeroU32;

use crate::{PackageIdentity, RequestId};

/// Asks a host for packages what one source knows to be new about installed packages (NUGET-051). The host answers with one [`crate::CheckPackagesResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckPackagesRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder whose configuration counts, as in [`crate::ListPackageSourcesRequest::folder`].
    pub folder: String,
    /// The source to ask, as in [`crate::PackageSource::name`]. It is told the names of the packages that are mapped to it.
    pub source_name: String,
    /// The packages with their installed versions, at most [`crate::PackageMessageLimits::CHECKED_COUNT`].
    pub packages: Vec<PackageIdentity>,
    /// How long the source may take for all of them; at most [`crate::PackageMessageLimits::WAIT_MILLISECONDS`].
    pub maximum_wait_milliseconds: NonZeroU32,
}

#[cfg(test)]
#[path = "../tests/unit/check_packages_request.rs"]
mod tests;
