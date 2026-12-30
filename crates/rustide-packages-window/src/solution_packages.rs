//! The [`SolutionPackages`] type: the packages of all projects of the solution brought together (NUGET-094 to NUGET-096).

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_host_protocol::{InstalledPackageLevel, PackageObstacle};
use rustide_workspace::LoadedProject;

use crate::{
    installed_packages::{InstalledEntry, InstalledPackages},
    package_version_number::PackageVersionNumber,
};

/// A project of the solution whose packages are known.
#[derive(Debug, Clone)]
pub(crate) struct ProjectPackages {
    /// The project file.
    pub(crate) path: PathBuf,
    /// The name of the project.
    pub(crate) name: String,
    /// The project as it was when its packages were listed.
    pub(crate) evaluated: Arc<LoadedProject>,
    /// Its packages.
    pub(crate) packages: Arc<InstalledPackages>,
}

/// How one project has a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageUse {
    /// The place of the project among [`SolutionPackages::projects`].
    pub(crate) project: usize,
    /// What the project, or its central file, names: one version or a range. A transitive package has none.
    pub(crate) named_version: Option<String>,
    /// The version in use.
    pub(crate) installed_version: Option<String>,
    /// Whether the project names the package itself.
    pub(crate) is_top_level: bool,
    /// Whether what it names is a range of versions.
    pub(crate) is_range: bool,
    /// Why the project cannot change it, if it cannot.
    pub(crate) obstacle: Option<PackageObstacle>,
}

/// The packages of the solution. Bringing them together takes time that grows with the solution, so it is done in the background.
#[derive(Debug, Default)]
pub(crate) struct SolutionPackages {
    /// The projects, in the order of their names.
    projects: Vec<ProjectPackages>,
    /// Each package once.
    merged: Arc<InstalledPackages>,
    /// Which projects have each package, by its key, in the order of the projects.
    uses: HashMap<String, Vec<PackageUse>>,
    /// The places of the merged packages that have different versions in use.
    divided: Vec<usize>,
}

impl PackageUse {
    /// Returns whether a change to `version` leaves the project as it is.
    pub(crate) fn has_version(&self, version: &str) -> bool {
        !self.is_range && self.installed_version.as_deref().is_some_and(|installed| is_same_version(installed, version))
    }
}

impl SolutionPackages {
    /// Brings the packages of `projects` together.
    pub(crate) fn of(mut projects: Vec<ProjectPackages>) -> Self {
        projects.sort_by_cached_key(|project| (project.name.to_lowercase(), project.path.clone()));
        let mut entries: HashMap<&str, Vec<&InstalledEntry>> = HashMap::new();
        let mut uses: HashMap<String, Vec<PackageUse>> = HashMap::new();
        for (place, project) in projects.iter().enumerate() {
            let named: HashMap<String, &str> = project
                .evaluated
                .package_references
                .iter()
                .filter_map(|reference| Some((reference.name.to_lowercase(), reference.version.as_deref()?)))
                .collect();
            for entry in project.packages.entries() {
                entries.entry(&entry.key).or_default().push(entry);
                uses.entry(entry.key.clone()).or_default().push(use_of(place, entry, named.get(&entry.key).copied()));
            }
        }
        let mut merged: Vec<InstalledEntry> = entries.into_values().filter_map(|same| merged_entry(&same)).collect();
        merged.sort_by(|first, second| first.key.cmp(&second.key));
        let left_out_count = projects.iter().fold(0_u32, |count, project| count.saturating_add(project.packages.left_out_count()));
        let is_restored = projects.iter().all(|project| project.packages.is_restored());
        let merged = InstalledPackages::merged(merged, left_out_count, is_restored);
        let is_divided = |entry: &InstalledEntry| entry.is_top_level() && uses.get(&entry.key).is_some_and(|same| version_count(same) > 1);
        let divided = merged.entries().iter().enumerate().filter(|(_, entry)| is_divided(entry)).map(|(place, _)| place).collect();
        Self { projects, merged: Arc::new(merged), uses, divided }
    }

    /// Returns the projects, in the order of their names.
    pub(crate) fn projects(&self) -> &[ProjectPackages] {
        &self.projects
    }

    /// Returns the place of the project at `path`.
    pub(crate) fn place_of(&self, path: &Path) -> Option<usize> {
        self.projects.iter().position(|project| project.path == path)
    }

    /// Returns the packages, each once: in the highest version in use, and as a top-level one when a project names it itself.
    pub(crate) const fn merged(&self) -> &Arc<InstalledPackages> {
        &self.merged
    }

    /// Returns the places of the merged packages that have different versions in use (NUGET-095).
    pub(crate) fn divided(&self) -> &[usize] {
        &self.divided
    }

    /// Returns how the projects have the package `name`, for those that have it.
    pub(crate) fn uses_of(&self, name: &str) -> &[PackageUse] {
        self.uses.get(&name.to_lowercase()).map_or(&[], Vec::as_slice)
    }
}

/// Returns how the project at `place` has the package `entry`, for which its file names the version `named`.
fn use_of(place: usize, entry: &InstalledEntry, named: Option<&str>) -> PackageUse {
    let (named_version, is_range) = entry.named_version(named);
    PackageUse {
        project: place,
        named_version,
        installed_version: entry.package.version.clone(),
        is_top_level: entry.is_top_level(),
        is_range,
        obstacle: entry.obstacle(),
    }
}

/// Returns the one package for `same`, which are the same package in different projects.
fn merged_entry(same: &[&InstalledEntry]) -> Option<InstalledEntry> {
    let number = |entry: &&InstalledEntry| entry.package.version.as_deref().and_then(PackageVersionNumber::parse);
    let highest = *same.iter().max_by_key(|entry| number(entry))?;
    let top_level: Vec<&InstalledEntry> = same.iter().copied().filter(|entry| entry.is_top_level()).collect();
    let changeable: Vec<&InstalledEntry> = top_level.iter().copied().filter(|entry| entry.obstacle().is_none()).collect();
    let mut merged = highest.clone();
    merged.package.level = match top_level.first() {
        // What stands in the way of one project does not stand in the way of the others.
        Some(first) => InstalledPackageLevel::TopLevel { version_range: None, obstacle: first.obstacle().filter(|_| changeable.is_empty()) },
        None => InstalledPackageLevel::Transitive,
    };
    let compared = if changeable.is_empty() { &top_level } else { &changeable };
    let lowest = compared.iter().filter(|entry| number(entry).is_some()).min_by_key(|entry| number(entry));
    merged.oldest_version = lowest.and_then(|entry| entry.package.version.clone()).or(merged.oldest_version);
    Some(merged)
}

/// Returns how many different versions `uses` have in use.
pub(crate) fn version_count(uses: &[PackageUse]) -> usize {
    let mut numbers = BTreeSet::new();
    let mut others = BTreeSet::new();
    for version in uses.iter().filter_map(|used| used.installed_version.as_deref()) {
        match PackageVersionNumber::parse(version) {
            Some(number) => drop(numbers.insert(number)),
            None => drop(others.insert(version)),
        }
    }
    numbers.len().saturating_add(others.len())
}

/// Returns whether `first` and `second` are the same version, however they are written.
fn is_same_version(first: &str, second: &str) -> bool {
    match (PackageVersionNumber::parse(first), PackageVersionNumber::parse(second)) {
        (Some(first_number), Some(second_number)) => first_number == second_number,
        (None, _) | (_, None) => first == second,
    }
}

#[cfg(test)]
#[path = "../tests/unit/solution_packages.rs"]
mod tests;
