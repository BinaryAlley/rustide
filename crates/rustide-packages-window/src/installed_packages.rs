//! The [`InstalledPackages`] type.

use std::collections::HashMap;

use rustide_host_protocol::{InstalledPackage, InstalledPackageLevel, PackageIdentity, PackageObstacle, PackageReference};
use rustide_workspace::PackageReferences;

use crate::{package_news::PackageNews, package_version_number::PackageVersionNumber};

/// A package of the project, or of the projects of the solution together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstalledEntry {
    /// The name in lowercase: two names that differ only in the case of their letters are the same.
    pub(crate) key: String,
    /// The package.
    pub(crate) package: InstalledPackage,
    /// The version from which an update leads away: the one in use, or in the solution the lowest one that a project can change (NUGET-094).
    pub(crate) oldest_version: Option<String>,
}

impl InstalledEntry {
    /// Returns whether the project file names the package.
    pub(crate) const fn is_top_level(&self) -> bool {
        matches!(self.package.level, InstalledPackageLevel::TopLevel { .. })
    }

    /// Returns why the package is no simple case, if it is none (NUGET-057).
    pub(crate) const fn obstacle(&self) -> Option<PackageObstacle> {
        match self.package.level {
            InstalledPackageLevel::TopLevel { obstacle, .. } => obstacle,
            InstalledPackageLevel::Transitive => None,
        }
    }

    /// Returns the range of versions that the project names for the package, or `None` when it names one version or the package comes with others (NUGET-022).
    /// It is as `references`, those of the evaluated project, have it. One in a central file is as NuGet writes it, because evaluating does not tell it.
    pub(crate) fn range(&self, references: &[PackageReference]) -> Option<String> {
        let InstalledPackageLevel::TopLevel { version_range, obstacle: None } = &self.package.level else { return None };
        let reference = references.iter().find(|reference| reference.name.to_lowercase() == self.key);
        let named = reference.and_then(|named| named.version.as_deref()).or_else(|| version_range.as_deref().map(without_open_end))?;
        (!named.is_empty() && !PackageReferences::is_plain_version(named)).then(|| named.to_owned())
    }

    /// Returns the version that the project or its central file names, and whether that is a range. `named` is what the project file itself has. A package that
    /// comes with others is named by nobody.
    pub(crate) fn named_version(&self, named: Option<&str>) -> (Option<String>, bool) {
        let InstalledPackageLevel::TopLevel { version_range, .. } = &self.package.level else { return (None, false) };
        let text = named.or_else(|| version_range.as_deref().map(without_open_end)).or(self.package.version.as_deref());
        (text.map(str::to_owned), text.is_some_and(|version| !version.is_empty() && !PackageReferences::is_plain_version(version)))
    }

    /// Returns the package with its version, or `None` when it has no plain one, as before the first restore of a range.
    pub(crate) fn identity(&self) -> Option<PackageIdentity> {
        let version = self.package.version.clone().filter(|version| PackageVersionNumber::parse(version).is_some())?;
        Some(PackageIdentity { name: self.package.name.clone(), version })
    }
}

/// The packages of a project (NUGET-012, NUGET-050).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct InstalledPackages {
    /// The packages: the top-level ones, then the transitive ones.
    entries: Vec<InstalledEntry>,
    /// Where each stands, by its key.
    places: HashMap<String, usize>,
    /// How many of them are top-level ones.
    top_level_count: usize,
    /// How many were too many to be told.
    left_out_count: u32,
    /// Whether this is from the notes of a restore. Otherwise it is what the project names.
    is_restored: bool,
}

impl InstalledPackages {
    /// Creates the list from the notes of the last restore.
    pub(crate) fn restored(packages: Vec<InstalledPackage>, left_out_count: u32) -> Self {
        Self { left_out_count, is_restored: true, ..Self::of(packages) }
    }

    /// Creates the list from the `references` of a project that was never restored, all as top-level packages (NUGET-050).
    pub(crate) fn named(references: &[PackageReference]) -> Self {
        let package = |reference: &PackageReference| {
            let level = InstalledPackageLevel::TopLevel { version_range: reference.version.clone(), obstacle: None };
            InstalledPackage {
                name: reference.name.clone(),
                version: reference.version.clone(),
                level,
                frameworks: Vec::new(),
                description: None,
                authors: None,
            }
        };
        Self::of(references.iter().map(package).collect())
    }

    /// Creates the list of the packages of all projects together from `entries`, which has each once.
    pub(crate) fn merged(entries: Vec<InstalledEntry>, left_out_count: u32, is_restored: bool) -> Self {
        Self { left_out_count, is_restored, ..Self::of_entries(entries) }
    }

    /// Creates the list with `packages`, each once.
    fn of(packages: Vec<InstalledPackage>) -> Self {
        let entry = |package: InstalledPackage| InstalledEntry { key: package.name.to_lowercase(), oldest_version: package.version.clone(), package };
        Self::of_entries(packages.into_iter().map(entry).collect())
    }

    /// Creates the list with `entries`, each once.
    fn of_entries(entries: Vec<InstalledEntry>) -> Self {
        let (mut listed, transitive): (Vec<_>, Vec<_>) = entries.into_iter().partition(InstalledEntry::is_top_level);
        listed.extend(transitive);
        let mut places = HashMap::with_capacity(listed.len());
        listed.retain(|entry| {
            let place = places.len();
            let is_new = !places.contains_key(&entry.key);
            if is_new {
                places.insert(entry.key.clone(), place);
            }
            is_new
        });
        let top_level_count = listed.iter().take_while(|entry| entry.is_top_level()).count();
        Self { entries: listed, places, top_level_count, left_out_count: 0, is_restored: false }
    }

    /// Returns the packages: the top-level ones, then the transitive ones.
    pub(crate) fn entries(&self) -> &[InstalledEntry] {
        &self.entries
    }

    /// Returns the package that is called `name`, in whatever case.
    pub(crate) fn find(&self, name: &str) -> Option<&InstalledEntry> {
        self.places.get(&name.to_lowercase()).and_then(|place| self.entries.get(*place))
    }

    /// Returns how many packages are top-level ones.
    pub(crate) const fn top_level_count(&self) -> usize {
        self.top_level_count
    }

    /// Returns how many packages come with others.
    pub(crate) const fn transitive_count(&self) -> usize {
        self.entries.len().saturating_sub(self.top_level_count)
    }

    /// Returns how many packages were too many to be told.
    pub(crate) const fn left_out_count(&self) -> u32 {
        self.left_out_count
    }

    /// Returns whether this is from the notes of a restore.
    pub(crate) const fn is_restored(&self) -> bool {
        self.is_restored
    }

    /// Returns the version to which the package `entry` can be updated by `news`, or `None` when it is up to date, comes with another package or with the SDK
    /// (NUGET-036).
    pub(crate) fn update_of<'news>(entry: &InstalledEntry, news: &'news HashMap<String, PackageNews>, should_include_prerelease: bool) -> Option<&'news str> {
        if !entry.is_top_level() || entry.obstacle() == Some(PackageObstacle::FromSdk) {
            return None;
        }
        news.get(&entry.key)?.update_of(entry.oldest_version.as_deref()?, should_include_prerelease)
    }
}

/// Returns the version of `range` when that is NuGet's way of writing a single one, such as `[1.0.0, )` for `1.0.0`; otherwise `range` itself.
fn without_open_end(range: &str) -> &str {
    range.strip_prefix('[').and_then(|rest| rest.strip_suffix(", )")).unwrap_or(range)
}

#[cfg(test)]
#[path = "../tests/unit/installed_packages.rs"]
mod tests;
