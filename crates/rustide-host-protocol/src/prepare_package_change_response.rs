//! The [`PreparePackageChangeResponse`] type.

use crate::{PackageFailure, PackageIdentity, PackageLicense, PackageObstacle, RequestId};

/// Ends a [`crate::PreparePackageChangeRequest`]: nothing about it follows, and no program that it started runs any more.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparePackageChangeResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: PreparePackageChangeOutcome,
}

/// How a [`crate::PreparePackageChangeRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PreparePackageChangeOutcome {
    /// The change fits, and the packages are on this computer.
    Prepared {
        /// What changes for the project, the transitive packages included, at most [`crate::PackageMessageLimits::INSTALLED_COUNT`].
        effects: Vec<PackageEffect>,
        /// The packages that come new or in another version and want their license accepted (NUGET-033), at most as many.
        licenses: Vec<PackageLicenseDemand>,
        /// The packages to uninstall that others still need, so that they stay as transitive ones (NUGET-035).
        still_needed: Vec<StillNeededPackage>,
    },
    /// Nothing was tried out (NUGET-064).
    Refused {
        /// Why.
        reason: PackageChangeRefusal,
    },
    /// The frontend cancelled the request. Packages may have been downloaded.
    Cancelled,
    /// The change does not fit, or could not be tried out. The errors are in the output too.
    Failed {
        /// Why. What does not fit is a [`PackageFailure::Failed`] with NuGet's first error.
        failure: PackageFailure,
    },
}

/// What a change does to one package of the project.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageEffect {
    /// The name.
    pub name: String,
    /// The version before, or `None` when the package comes new.
    pub version_before: Option<String>,
    /// The version afterwards, or `None` when the package goes. At least one of the two is there.
    pub version_after: Option<String>,
    /// The target frameworks for which this happens, at most [`crate::PackageMessageLimits::FRAMEWORK_COUNT`]. There is at least one.
    pub frameworks: Vec<String>,
}

/// A package that wants its license accepted before it is installed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageLicenseDemand {
    /// The version.
    pub package: PackageIdentity,
    /// The authors, as the package names them.
    pub authors: Option<String>,
    /// The license, or `None` when the package demands that one is accepted and names none.
    pub license: Option<PackageLicense>,
}

/// A package that a change uninstalls and that others still need.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StillNeededPackage {
    /// The name.
    pub name: String,
    /// The names of the packages and projects that need it, at most [`crate::PackageMessageLimits::OWNER_COUNT`]. There is at least one.
    pub needed_by: Vec<String>,
}

/// Why a host refused to try a change out.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PackageChangeRefusal {
    /// The packages of the project were never restored, or the notes about it cannot be read.
    NotRestored,
    /// The project has no package references, such as one with a `packages.config`.
    NotSupported,
    /// A package is no simple case (NUGET-057).
    Obstacle {
        /// The name of the package.
        package_name: String,
        /// Why.
        obstacle: PackageObstacle,
    },
    /// A package to update or uninstall is no top-level package.
    NotInstalled {
        /// The name of the package.
        package_name: String,
    },
    /// A package to install is a top-level package already.
    AlreadyInstalled {
        /// The name of the package.
        package_name: String,
    },
}

#[cfg(test)]
#[path = "../tests/unit/prepare_package_change_response.rs"]
mod tests;
