//! The [`ReadPackageIconRequest`] type.

use std::num::NonZeroU32;

use crate::{PackageIdentity, RequestId};

/// Asks a host for packages for the picture of a package (NUGET-052). The host answers with one [`crate::ReadPackageIconResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadPackageIconRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder whose configuration counts, as in [`crate::ListPackageSourcesRequest::folder`].
    pub folder: String,
    /// The source to ask when the package is not on this computer, as in [`crate::PackageSource::name`], or `None` to ask nobody.
    pub source_name: Option<String>,
    /// The version.
    pub package: PackageIdentity,
    /// How long the source may take; at most [`crate::PackageMessageLimits::WAIT_MILLISECONDS`].
    pub maximum_wait_milliseconds: NonZeroU32,
}

#[cfg(test)]
#[path = "../tests/unit/read_package_icon_request.rs"]
mod tests;
