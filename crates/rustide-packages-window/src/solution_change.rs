//! What the commands change in the window of the solution (NUGET-097): the changes of each checked project.

use std::collections::BTreeSet;

use rustide_commands::CommandArguments;
use rustide_host_protocol::{PackageChange, PackageIdentity, PackageMessageLimits};

use crate::{
    package_selection::PackageSelection,
    packages_window::{NOTHING_SELECTED, PackagesWindow, check_version},
    planned_change::{ChangeKind, NOT_KNOWN, obstacle_text},
    planned_changes::is_same_name,
    solution_packages::{PackageUse, SolutionPackages},
};

/// What changes in one project: its place among the projects of [`SolutionPackages`], and the changes of its packages.
pub(crate) type ProjectChanges = (usize, Vec<PackageChange>);

/// Returns what a command of `kind` with `arguments` changes in each project of the solution of `window`.
///
/// # Errors
///
/// Returns why nothing can be changed, as a sentence.
pub(crate) fn solution_changes(window: &PackagesWindow, kind: ChangeKind, arguments: &CommandArguments) -> Result<Vec<ProjectChanges>, String> {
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
        ChangeKind::Uninstall => uninstalling(packages, selection, window.checked_projects()),
        ChangeKind::Install | ChangeKind::Update | ChangeKind::UpdateChecked => {
            let version = match arguments.get("version") {
                Some(version) => check_version(version).map(|()| version)?,
                None => selection.chosen_version.as_deref().ok_or_else(|| format!("No version of {} is chosen.", selection.name))?,
            };
            bringing(packages, selection, version, window.checked_projects())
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
            Some(used) if used.has_version(version) => {}
            Some(used) => {
                check_changeable(packages, used, name)?;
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

/// Returns the updates that are checked in `window`, for each project that lags behind.
///
/// # Errors
///
/// Returns that there are none, or too many.
fn checked_updates(window: &PackagesWindow, packages: &SolutionPackages) -> Result<Vec<ProjectChanges>, String> {
    if window.checked().is_empty() {
        return Err("No update is checked.".to_owned());
    }
    if window.checked().len() > PackageMessageLimits::CHANGE_COUNT {
        return Err(format!("At most {} packages can be updated at once.", PackageMessageLimits::CHANGE_COUNT));
    }
    let mut by_project: Vec<ProjectChanges> = (0..packages.projects().len()).map(|place| (place, Vec::new())).collect();
    for entry in packages.merged().entries().iter().filter(|entry| window.checked().contains(&entry.key)) {
        for (used, version) in lagging_uses(window, packages, &entry.key) {
            if let Some((_, changes)) = by_project.get_mut(used.project) {
                let package = PackageIdentity { name: entry.package.name.clone(), version: version.to_owned() };
                changes.push(PackageChange::Update { package });
            }
        }
    }
    by_project.retain(|(_, changes)| !changes.is_empty());
    if by_project.is_empty() { Err("No project can update the checked packages.".to_owned()) } else { Ok(by_project) }
}

/// Returns the uses of the package `key` by projects that name it themselves, can change it and have a lower version than the latest one, with that one.
pub(crate) fn lagging_uses<'window>(
    window: &'window PackagesWindow,
    packages: &'window SolutionPackages,
    key: &str,
) -> impl Iterator<Item = (&'window PackageUse, &'window str)> {
    let news = window.news().get(key);
    let should_include_prerelease = window.includes_prerelease();
    packages.uses_of(key).iter().filter(|used| used.is_top_level && used.obstacle.is_none()).filter_map(move |used| {
        let version = news?.update_of(used.installed_version.as_deref()?, should_include_prerelease)?;
        Some((used, version))
    })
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
