//! The [`CheckPackagesResponse`] type.

use crate::{PackageDeprecation, PackageFailure, PackageIdentity, PackageVulnerability, RequestId};

/// Ends a [`crate::CheckPackagesRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckPackagesResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: CheckPackagesOutcome,
}

/// How a [`crate::CheckPackagesRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum CheckPackagesOutcome {
    /// At least one package could be asked about, or there was none to ask about.
    Checked {
        /// One entry for each package of the request, in its order.
        packages: Vec<CheckedPackage>,
    },
    /// The frontend cancelled the request.
    Cancelled,
    /// Nothing could be asked.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

/// What a source said about an installed package.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckedPackage {
    /// The package, as in the request.
    pub package: PackageIdentity,
    /// What is known about it.
    pub result: PackageCheckResult,
}

/// What is known about a [`CheckedPackage`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PackageCheckResult {
    /// The source has the package.
    Known {
        /// The highest version that is a release and not hidden, or `None` when there is none.
        latest_stable_version: Option<String>,
        /// The highest version of all that is not hidden, or `None` when there is none.
        latest_version: Option<String>,
        /// What the author says about the installed version, if it is deprecated.
        deprecation: Option<PackageDeprecation>,
        /// The known weaknesses of the installed version, at most [`crate::PackageMessageLimits::WARNING_COUNT`].
        vulnerabilities: Vec<PackageVulnerability>,
    },
    /// The source has no package of this name.
    Unknown,
    /// The source could not be asked about this package.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

#[cfg(test)]
#[path = "../tests/unit/check_packages_response.rs"]
mod tests;
