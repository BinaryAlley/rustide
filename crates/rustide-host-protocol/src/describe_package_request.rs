//! The [`DescribePackageRequest`] type.

use std::num::NonZeroU32;

use crate::{PackageIdentity, RequestId};

/// Asks a host for packages for the details of a version (NUGET-026). The host answers with one [`crate::DescribePackageResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescribePackageRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder whose configuration counts, as in [`crate::ListPackageSourcesRequest::folder`].
    pub folder: String,
    /// The source to ask, as in [`crate::PackageSource::name`], or `None` to read only the package on this computer and ask nobody.
    pub source_name: Option<String>,
    /// The version.
    pub package: PackageIdentity,
    /// How long the source may take; at most [`crate::PackageMessageLimits::WAIT_MILLISECONDS`].
    pub maximum_wait_milliseconds: NonZeroU32,
}

#[cfg(test)]
#[path = "../tests/unit/describe_package_request.rs"]
mod tests;
