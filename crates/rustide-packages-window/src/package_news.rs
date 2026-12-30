//! The [`PackageNews`] type.

use rustide_host_protocol::{PackageDeprecation, PackageVulnerability};

use crate::package_version_number::is_higher;

/// What the sources know that is new about an installed package (NUGET-051).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct PackageNews {
    /// The highest version that is a release.
    pub(crate) latest_stable_version: Option<String>,
    /// The highest version of all.
    pub(crate) latest_version: Option<String>,
    /// What the author says about the installed version, if it is deprecated.
    pub(crate) deprecation: Option<PackageDeprecation>,
    /// The known weaknesses of the installed version.
    pub(crate) vulnerabilities: Vec<PackageVulnerability>,
}

impl PackageNews {
    /// Adds what another source knows: the higher versions count, and every warning.
    pub(crate) fn merge(&mut self, other: Self) {
        take_higher(&mut self.latest_stable_version, other.latest_stable_version);
        take_higher(&mut self.latest_version, other.latest_version);
        if self.deprecation.is_none() {
            self.deprecation = other.deprecation;
        }
        for vulnerability in other.vulnerabilities {
            if !self.vulnerabilities.contains(&vulnerability) {
                self.vulnerabilities.push(vulnerability);
            }
        }
    }

    /// Returns the version to which a package with the version `installed` can be updated, or `None` when it is up to date. A version before a release counts
    /// only when `should_include_prerelease` says so.
    pub(crate) fn update_of(&self, installed: &str, should_include_prerelease: bool) -> Option<&str> {
        self.latest(should_include_prerelease).filter(|version| is_higher(version, installed))
    }

    /// Returns the latest version, or the latest one that is a release unless `should_include_prerelease` says so.
    pub(crate) fn latest(&self, should_include_prerelease: bool) -> Option<&str> {
        if should_include_prerelease { self.latest_version.as_deref() } else { self.latest_stable_version.as_deref() }
    }

    /// Returns whether the user should be warned about the installed version.
    pub(crate) const fn has_warning(&self) -> bool {
        self.deprecation.is_some() || !self.vulnerabilities.is_empty()
    }
}

/// Puts `other` in the place of `version` when it is higher, or when there is none.
fn take_higher(version: &mut Option<String>, other: Option<String>) {
    if let Some(other) = other
        && version.as_ref().is_none_or(|present| is_higher(&other, present))
    {
        *version = Some(other);
    }
}

#[cfg(test)]
#[path = "../tests/unit/package_news.rs"]
mod tests;
