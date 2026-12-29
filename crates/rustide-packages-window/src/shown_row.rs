//! The [`ShownRow`] type: what a row of the list says about its package.

use rustide_host_protocol::{PackageDeprecation, PackageObstacle, PackageOwner, VulnerabilitySeverity};

use crate::{
    installed_packages::{InstalledEntry, InstalledPackages},
    package_news::PackageNews,
    package_search::MergedPackage,
    package_version_number::is_higher,
    packages_window::PackagesWindow,
};

/// What can be done with the package of a row (NUGET-086).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowChange {
    /// It can be installed.
    Install,
    /// It can be uninstalled, and updated when there is an update.
    UninstallOrUpdate,
    /// It can only be uninstalled.
    Uninstall,
    /// Nothing.
    None,
}

/// What a row says about its package (NUGET-010 to NUGET-015).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownRow<'window> {
    /// The name.
    pub(crate) name: &'window str,
    /// The version in the first line: the installed one, or the one that was found.
    pub(crate) version: &'window str,
    /// The version to which the package can be updated.
    pub(crate) update: Option<&'window str>,
    /// Whether the project has the package.
    pub(crate) is_installed: bool,
    /// Who wrote it.
    pub(crate) authors: Option<&'window str>,
    /// Who it belongs to at the source.
    pub(crate) owners: &'window [PackageOwner],
    /// What it does.
    pub(crate) description: Option<&'window str>,
    /// How often it was downloaded.
    pub(crate) download_count: Option<u64>,
    /// Whether the source has reserved the name for its owner.
    pub(crate) is_name_reserved: bool,
    /// What the author says about the installed version.
    pub(crate) deprecation: Option<&'window PackageDeprecation>,
    /// How bad the worst known weakness of the installed version is.
    pub(crate) worst_weakness: Option<VulnerabilitySeverity>,
    /// Why not everything can be done with it.
    pub(crate) obstacle: Option<PackageObstacle>,
    /// What can be done with it.
    pub(crate) change: RowChange,
}

impl<'window> ShownRow<'window> {
    /// Returns what the row of the result `found` says in `window`.
    pub(crate) fn found(found: &'window MergedPackage, window: &'window PackagesWindow) -> Self {
        let package = &found.package;
        let entry = installed_list(window).and_then(|installed| installed.find(&package.name)).filter(|entry| entry.is_top_level());
        let installed_version = entry.and_then(|entry| entry.package.version.as_deref());
        let update = installed_version.filter(|version| is_higher(&package.version, version)).map(|_| package.version.as_str());
        Self {
            name: &package.name,
            version: installed_version.unwrap_or(&package.version),
            update,
            is_installed: entry.is_some(),
            authors: package.authors.as_deref(),
            owners: &package.owners,
            description: package.description.as_deref(),
            download_count: package.download_count,
            is_name_reserved: package.is_name_reserved,
            deprecation: None,
            worst_weakness: None,
            obstacle: entry.and_then(InstalledEntry::obstacle),
            change: entry.map_or(RowChange::Install, change_of),
        }
    }

    /// Returns what the row of the installed package `entry` says in `window`.
    pub(crate) fn installed(entry: &'window InstalledEntry, window: &'window PackagesWindow) -> Self {
        let news = window.news().get(&entry.key);
        Self {
            name: &entry.package.name,
            version: entry.package.version.as_deref().unwrap_or_default(),
            update: InstalledPackages::update_of(entry, window.news(), window.includes_prerelease()),
            is_installed: entry.is_top_level(),
            authors: entry.package.authors.as_deref(),
            owners: &[],
            description: entry.package.description.as_deref(),
            download_count: None,
            is_name_reserved: false,
            deprecation: news.and_then(|known| known.deprecation.as_ref()),
            worst_weakness: news.and_then(worst_weakness),
            obstacle: entry.obstacle(),
            change: change_of(entry),
        }
    }
}

/// Returns the installed packages of `window`, if they are known.
pub(crate) fn installed_list(window: &PackagesWindow) -> Option<&InstalledPackages> {
    window.installed()?.as_ref().ok().map(AsRef::as_ref)
}

/// Returns what can be done with the package `entry` that the project has (NUGET-086).
pub(crate) const fn change_of(entry: &InstalledEntry) -> RowChange {
    match (entry.is_top_level(), entry.obstacle()) {
        (false, _) => RowChange::Install,
        (true, None) => RowChange::UninstallOrUpdate,
        (true, Some(PackageObstacle::VersionRange)) => RowChange::Uninstall,
        (true, Some(PackageObstacle::FromSdk | PackageObstacle::CentralVersions | PackageObstacle::SomeFrameworks)) => RowChange::None,
    }
}

/// Returns why not everything can be done with a package, as a sentence for the user (NUGET-036, NUGET-086).
pub(crate) const fn obstacle_text(obstacle: PackageObstacle) -> &'static str {
    match obstacle {
        PackageObstacle::FromSdk => "The .NET SDK brings this package, so it cannot be changed here.",
        PackageObstacle::CentralVersions => "Its version stands in a file for the whole solution, so it cannot be changed here.",
        PackageObstacle::VersionRange => "The project asks for a range of versions, so the package can be uninstalled, but not updated here.",
        PackageObstacle::SomeFrameworks => "Only some of the project's frameworks use this package, so it cannot be changed here.",
    }
}

/// Returns what the row or the details say about known weaknesses.
pub(crate) const fn weakness_text(severity: VulnerabilitySeverity) -> &'static str {
    match severity {
        VulnerabilitySeverity::Unknown => "This version has a known vulnerability.",
        VulnerabilitySeverity::Low => "This version has a known vulnerability of low severity.",
        VulnerabilitySeverity::Moderate => "This version has a known vulnerability of moderate severity.",
        VulnerabilitySeverity::High => "This version has a known vulnerability of high severity.",
        VulnerabilitySeverity::Critical => "This version has a critical known vulnerability.",
    }
}

/// Returns how bad the worst known weakness is, if there is any.
fn worst_weakness(news: &PackageNews) -> Option<VulnerabilitySeverity> {
    news.vulnerabilities.iter().map(|vulnerability| vulnerability.severity).max_by_key(|severity| rank(*severity))
}

/// Returns a number that is the higher the worse `severity` is.
const fn rank(severity: VulnerabilitySeverity) -> u8 {
    match severity {
        VulnerabilitySeverity::Unknown => 0,
        VulnerabilitySeverity::Low => 1,
        VulnerabilitySeverity::Moderate => 2,
        VulnerabilitySeverity::High => 3,
        VulnerabilitySeverity::Critical => 4,
    }
}
