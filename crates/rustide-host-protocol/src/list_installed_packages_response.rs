//! The [`ListInstalledPackagesResponse`] type.

use crate::{PackageFailure, PackageObstacle, RequestId};

/// Ends a [`crate::ListInstalledPackagesRequest`]: nothing about it follows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListInstalledPackagesResponse {
    /// The request this response ends.
    pub request_id: RequestId,
    /// How the request ended.
    pub outcome: ListInstalledPackagesOutcome,
}

/// How a [`crate::ListInstalledPackagesRequest`] ended.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ListInstalledPackagesOutcome {
    /// The packages are known.
    Listed {
        /// The project's target frameworks, such as `net11.0`, at most [`crate::PackageMessageLimits::FRAMEWORK_COUNT`].
        frameworks: Vec<String>,
        /// The packages in the order of their names, at most [`crate::PackageMessageLimits::INSTALLED_COUNT`]. A package that frameworks have in different
        /// versions is there once for each version.
        packages: Vec<InstalledPackage>,
        /// How many packages are missing, because they are past a limit.
        left_out_count: u32,
    },
    /// Nothing was ever restored for the project, or its notes cannot be read.
    NotRestored,
    /// The frontend cancelled the request.
    Cancelled,
    /// The packages could not be listed.
    Failed {
        /// Why.
        failure: PackageFailure,
    },
}

/// A package that a project has.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstalledPackage {
    /// The name.
    pub name: String,
    /// The version that the last restore chose, or `None` when it found none.
    pub version: Option<String>,
    /// How the project came to it.
    pub level: InstalledPackageLevel,
    /// The target frameworks that have it, at most [`crate::PackageMessageLimits::FRAMEWORK_COUNT`]. There is at least one.
    pub frameworks: Vec<String>,
    /// The beginning of the author's description, or `None` when the package is not on this computer.
    pub description: Option<String>,
    /// The authors, as the package names them.
    pub authors: Option<String>,
}

/// How a project came to an [`InstalledPackage`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum InstalledPackageLevel {
    /// The project references it.
    TopLevel {
        /// The versions that the project asks for, as NuGet writes them, such as `[13.0.1, )` for the plain version `13.0.1`, or `None` when it names none.
        version_range: Option<String>,
        /// Why not everything can be done with it, or `None` for a simple case.
        obstacle: Option<PackageObstacle>,
    },
    /// It came with another package or project.
    Transitive,
}

#[cfg(test)]
#[path = "../tests/unit/list_installed_packages_response.rs"]
mod tests;
