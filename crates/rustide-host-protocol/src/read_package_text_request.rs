//! The [`ReadPackageTextRequest`] type.

use std::num::NonZeroU32;

use crate::{PackageIdentity, RequestId};

/// Asks a host for packages for a text that lies in a package (NUGET-052). The host answers with one [`crate::ReadPackageTextResponse`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadPackageTextRequest {
    /// Identifies this request.
    pub request_id: RequestId,
    /// The folder whose configuration counts, as in [`crate::ListPackageSourcesRequest::folder`].
    pub folder: String,
    /// The source to ask when the package is not on this computer, as in [`crate::PackageSource::name`], or `None` to ask nobody.
    pub source_name: Option<String>,
    /// The version.
    pub package: PackageIdentity,
    /// Which text.
    pub text: PackageText,
    /// How long the source may take; at most [`crate::PackageMessageLimits::WAIT_MILLISECONDS`].
    pub maximum_wait_milliseconds: NonZeroU32,
}

/// A text in a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageText {
    /// What the author tells about the package, in Markdown.
    Readme,
    /// The license, of a package with [`crate::PackageLicense::File`].
    License,
}

#[cfg(test)]
#[path = "../tests/unit/read_package_text_request.rs"]
mod tests;
