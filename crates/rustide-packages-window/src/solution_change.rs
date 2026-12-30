//! What the commands change in the window of the solution (NUGET-097): the changes of each checked project.

use std::collections::BTreeSet;

use rustide_commands::CommandArguments;
use rustide_host_protocol::{PackageChange, PackageIdentity, PackageMessageLimits};

use crate::{
    package_selection::PackageSelection,
    package_version_number::is_higher,
    packages_window::{NOTHING_SELECTED, PackagesWindow, check_version},
    planned_change::{ChangeKind, NOT_KNOWN, obstacle_text},
    planned_changes::is_same_name,
    solution_packages::{PackageUse, SolutionPackages},
};

/// What changes in one project: its place among the projects of [`SolutionPackages`], and the changes of its packages.
pub(crate) type ProjectChanges = (usize, Vec<PackageChange>);

/// What changes in the projects of [`SolutionPackages`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SolutionChanges {
    /// The selected package changes in these projects, which have the order of their places.
    Selected(Vec<ProjectChanges>),
    /// These packages are brought to their latest versions, which stand here, in each project that lags behind. There can be many in many projects, so which
    /// these are is found out when somebody asks.
    Updates(Vec<PackageIdentity>),
}

impl SolutionChanges {
    /// Returns what changes in the project at `place` among those of `packages`.
    pub(crate) fn of_project(&self, packages: &SolutionPackages, place: usize) -> Vec<PackageChange> {
        match self {
            Self::Selected(projects) => {
                let found = projects.binary_search_by_key(&place, |(project, _)| *project).ok().and_then(|found| projects.get(found));
                found.map_or_default(|(_, changes)| changes.clone())
            }
            Self::Updates(updates) => {
                let lagging =
                    updates.iter().filter(|latest| use_in(packages.uses_of(&latest.name), place).is_some_and(|used| is_lagging(used, &latest.version)));
                lagging.map(|latest| PackageChange::Update { package: latest.clone() }).collect()
            }
        }
    }
}

/// Returns what a command of `kind` with `arguments` changes in each project of the solution of `window`.
///
/// # Errors
///
/// Returns why nothing can be changed, as a sentence.
pub(crate) fn solution_changes(window: &PackagesWindow, kind: ChangeKind, arguments: &CommandArguments) -> Result<SolutionChanges, String> {
    let packages = window.solution_packages().ok_or(NOT_KNOWN)?;
    if kind == ChangeKind::UpdateChecked {
        return checked_updates(window, packages);
    }
    let selection = window.selection().ok_or(NOTHING_SELECTED)?;
    if arguments.get("package").is_some_and(|named| !is_same_name(named, &selection.name)) {
        return Err(format!("In the window of the solution only the selected package can be changed, which is {}.", selection.name));
    }
    if window.checked_projects().is_empty() {
        return Err("No project is checked.".to_owned());
    }
    match kind {
        ChangeKind::Uninstall => uninstalling(packages, selection, window.checked_projects()).map(SolutionChanges::Selected),
        ChangeKind::Install | ChangeKind::Update | ChangeKind::UpdateChecked => {
            let version = match arguments.get("version") {
                Some(version) => check_version(version).map(|()| version)?,
                None => selection.chosen_version.as_deref().ok_or_else(|| format!("No version of {} is chosen.", selection.name))?,
            };
            bringing(packages, selection, version, window.checked_projects()).map(SolutionChanges::Selected)
        }
    }
}

/// Returns the changes that bring `version` of the selected package to the projects `checked`.
///
/// # Errors
///
/// Returns that a project cannot change it, or that each has that version already.
fn bringing(packages: &SolutionPackages, selection: &PackageSelection, version: &str, checked: &BTreeSet<usize>) -> Result<Vec<ProjectChanges>, String> {
    let name = &selection.name;
    let uses = packages.uses_of(name);
    let mut changes = Vec::new();
    for place in checked {
        let package = PackageIdentity { name: name.clone(), version: version.to_owned() };
        match use_in(uses, *place).filter(|used| used.is_top_level) {
            Some(present) if present.has_version(version) => {}
            Some(present) => {
                check_changeable(packages, present, name)?;
                changes.push((*place, vec![PackageChange::Update { package }]));
            }
            None => changes.push((*place, vec![PackageChange::Install { package }])),
        }
    }
    if changes.is_empty() { Err(format!("Every checked project has {name} {version} already.")) } else { Ok(changes) }
}

/// Returns the changes that take the selected package out of the projects `checked`, as far as they name it.
///
/// # Errors
///
/// Returns that a project cannot change it, or that none names it.
fn uninstalling(packages: &SolutionPackages, selection: &PackageSelection, checked: &BTreeSet<usize>) -> Result<Vec<ProjectChanges>, String> {
    let name = &selection.name;
    let mut changes = Vec::new();
    for used in packages.uses_of(name).iter().filter(|used| used.is_top_level && checked.contains(&used.project)) {
        check_changeable(packages, used, name)?;
        changes.push((used.project, vec![PackageChange::Uninstall { package_name: name.clone() }]));
    }
    if changes.is_empty() { Err(format!("No checked project names {name} itself.")) } else { Ok(changes) }
}

/// Returns the updates that are checked in `window`, for the projects that lag behind.
///
/// # Errors
///
/// Returns that there are none, or too many.
fn checked_updates(window: &PackagesWindow, packages: &SolutionPackages) -> Result<SolutionChanges, String> {
    if window.checked().is_empty() {
        return Err("No update is checked.".to_owned());
    }
    if window.checked().len() > PackageMessageLimits::CHANGE_COUNT {
        return Err(format!("At most {} packages can be updated at once.", PackageMessageLimits::CHANGE_COUNT));
    }
    let should_include_prerelease = window.includes_prerelease();
    let update_of = |key: &String| {
        let version = window.news().get(key)?.latest(should_include_prerelease)?.to_owned();
        let name = packages.merged().find(key)?.package.name.clone();
        Some(PackageIdentity { name, version })
    };
    let updates: Vec<PackageIdentity> = window.checked().iter().filter_map(update_of).collect();
    // The first project that is found is enough. Which others there are is found out in the background.
    let is_needed = updates.iter().any(|latest| packages.uses_of(&latest.name).iter().any(|used| is_lagging(used, &latest.version)));
    if is_needed { Ok(SolutionChanges::Updates(updates)) } else { Err("No project can update the checked packages.".to_owned()) }
}

/// Returns the uses of the package `key` by projects that name it themselves, can change it and have a lower version than the latest one.
pub(crate) fn lagging_uses<'packages>(
    window: &PackagesWindow,
    packages: &'packages SolutionPackages,
    key: &str,
) -> impl Iterator<Item = &'packages PackageUse> {
    let latest = window.news().get(key).and_then(|news| news.latest(window.includes_prerelease())).map(str::to_owned);
    packages.uses_of(key).iter().filter(move |used| latest.as_deref().is_some_and(|version| is_lagging(used, version)))
}

/// Returns whether the project of `used` names the package itself, can change it and has a lower version than `latest`.
fn is_lagging(used: &PackageUse, latest: &str) -> bool {
    used.is_top_level && used.obstacle.is_none() && used.installed_version.as_deref().is_some_and(|installed| is_higher(latest, installed))
}

/// Returns the use by the project at `place` among `uses`, which have the order of the projects.
pub(crate) fn use_in(uses: &[PackageUse], place: usize) -> Option<&PackageUse> {
    uses.binary_search_by_key(&place, |used| used.project).ok().and_then(|found| uses.get(found))
}

/// Checks that the project of `used` can change the package `name`.
///
/// # Errors
///
/// Returns why not, with the name of the project.
fn check_changeable(packages: &SolutionPackages, used: &PackageUse, name: &str) -> Result<(), String> {
    let Some(obstacle) = used.obstacle else { return Ok(()) };
    let project = packages.projects().get(used.project).map_or_default(|project| project.name.as_str());
    Err(format!("{project}: {}", obstacle_text(name, obstacle)))
}
