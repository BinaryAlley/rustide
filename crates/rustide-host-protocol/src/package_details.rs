//! The [`PackageDetails`] type.

use crate::{PackageDeprecation, PackageIdentity, PackageLicense, PackageOwner, PackageVulnerability};

/// Everything the details show about a version of a package (NUGET-020, NUGET-026). What nobody says is `None`; a package on this computer knows neither
/// its owners nor its downloads, for example.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageDetails {
    /// The version, spelled as the package spells it.
    pub package: PackageIdentity,
    /// The author's description.
    pub description: Option<String>,
    /// The authors, as the package names them. Anybody can write anything there.
    pub authors: Option<String>,
    /// Who the package belongs to at the source, at most [`crate::PackageMessageLimits::OWNER_COUNT`].
    pub owners: Vec<PackageOwner>,
    /// Whether the source has reserved the name for its owner.
    pub is_name_reserved: bool,
    /// The license.
    pub license: Option<PackageLicense>,
    /// Whether the license has to be accepted before the package is installed (NUGET-033).
    pub must_accept_license: bool,
    /// How often it was downloaded.
    pub download_count: Option<u64>,
    /// The day on which it was published, in universal time, such as `2026-12-29`.
    pub published_date: Option<String>,
    /// The address of the project's page, which the author chose.
    pub project_address: Option<String>,
    /// The address of the package's page at the source.
    pub source_page_address: Option<String>,
    /// The address at which the package can be reported.
    pub report_address: Option<String>,
    /// What the author says about it, if it is deprecated.
    pub deprecation: Option<PackageDeprecation>,
    /// Its known weaknesses, at most [`crate::PackageMessageLimits::WARNING_COUNT`].
    pub vulnerabilities: Vec<PackageVulnerability>,
    /// The packages it needs, for each framework that it names, at most [`crate::PackageMessageLimits::FRAMEWORK_COUNT`] groups.
    pub dependency_groups: Vec<PackageDependencyGroup>,
    /// How many dependencies are missing, because they are past a limit.
    pub left_out_dependency_count: u32,
}

/// What a package needs for one framework.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageDependencyGroup {
    /// The framework, such as `net8.0` or `.NETStandard2.0`, or `None` when the group is for any.
    pub framework: Option<String>,
    /// The packages, at most [`crate::PackageMessageLimits::DEPENDENCY_COUNT`] in all groups together. None when it needs none.
    pub dependencies: Vec<PackageDependency>,
}

/// A package that another one needs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageDependency {
    /// The name.
    pub name: String,
    /// The versions that will do, such as `[6.0.0, )`, or `None` for any.
    pub version_range: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/package_details.rs"]
mod tests;
