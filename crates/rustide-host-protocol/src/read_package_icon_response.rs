//! The [`ReadPackageIconResponse`] type.

use crate::{PackageFailure, RequestId};

/// Ends a [`crate::ReadPackageIconRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadPackageIconResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ReadPackageIconOutcome,
}

/// How a [`crate::ReadPackageIconRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ReadPackageIconOutcome {
    /// The picture is there.
    Read {
        /// What the first bytes say that it is.
        format: PackageIconFormat,
        /// The file in Base64 with the usual letters and `=` at the end, at most [`crate::PackageMessageLimits::ICON_BYTES`] before that. The host does not
        /// draw it, so it may be damaged.
        content: String,
    },
    /// The package has no picture, or one of another format or that is too large, or nobody has the package.
    Missing,
    /// The frontend cancelled the request.
    Cancelled,
    /// The picture could not be read.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

/// The format of a package's picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageIconFormat {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
}

#[cfg(test)]
#[path = "../tests/unit/read_package_icon_response.rs"]
mod tests;
