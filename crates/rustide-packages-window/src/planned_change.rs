//! The [`PlannedChange`] and [`ChangeKind`] types: what a command wants to change, checked against what the window knows (NUGET-090).

use std::{
    iter,
    num::NonZeroU32,
    path::{Path, PathBuf},
};

use rustide_commands::{CommandArguments, CommandOrigin, ReadingNeeds};
use rustide_host_protocol::{
    MessageToHost, OtherProjectChange, PackageChange, PackageChangeRefusal, PackageIdentity, PackageMessageLimits, PackageObstacle,
    PreparePackageChangeRequest, RequestId,
};
use rustide_workspace::PackageFileNote;

use crate::{
    central_versions::CentralVersions,
    installed_packages::{InstalledEntry, InstalledPackages},
    packages_permission::ASK_PACKAGE_SOURCES,
    packages_window::{NOT_LISTED, NOTHING_SELECTED, PackagesWindow, check_version},
};

/// How many batches of output the host may send ahead while it tries a change out, as for a build.
const MOST_PENDING_BATCHES: NonZeroU32 = NonZeroU32::MIN.saturating_add(15);

/// What is said while the installed packages are not known.
pub(crate) const NOT_KNOWN: &str = "The installed packages are not known yet.";

/// A change that is carried out in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlannedChange {
    /// The project file.
    pub(crate) project: PathBuf,
    /// The name of the project.
    pub(crate) project_name: String,
    /// The folder with the notes of its last restore.
    pub(crate) restore_folder: String,
    /// The central file with the versions, if the project follows one.
    pub(crate) central: Option<CentralVersions>,
    /// What changes, all of it or nothing.
    pub(crate) changes: Vec<PackageChange>,
    /// Who wants it.
    pub(crate) origin: CommandOrigin,
}

/// What the commands change (NUGET-071).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChangeKind {
    /// The selected package is installed in the chosen version.
    Install,
    /// The selected package gets the chosen version.
    Update,
    /// The selected package is not referenced any more.
    Uninstall,
    /// Every checked update is made.
    UpdateChecked,
}

impl PlannedChange {
    /// Returns the central file, if the change looks at it.
    pub(crate) fn central_file(&self) -> Option<&Path> {
        self.central.as_ref().filter(|central| central.is_concerned).map(|central| central.file.as_path())
    }

    /// Returns the files that the change looks at, and may write.
    pub(crate) fn files(&self) -> impl Iterator<Item = &Path> {
        iter::once(self.project.as_path()).chain(self.central_file())
    }

    /// Returns what an agent needs to read what the change does here: Ask Package Sources, because it can name what a person has found, and the use of the
    /// files (NUGET-100).
    pub(crate) fn reading_needs(&self) -> ReadingNeeds {
        ReadingNeeds::of_files(self.files().map(Path::to_path_buf)).and(Some(&ASK_PACKAGE_SOURCES))
    }

    /// Returns the projects whose packages change by what `notes` say: this one, and those that a changed central version reaches.
    pub(crate) fn changed_projects(&self, notes: &[PackageFileNote]) -> Vec<PathBuf> {
        let mut projects = vec![self.project.clone()];
        for note in notes {
            if let PackageFileNote::CentralVersionChanged { package, .. } = note
                && let Some(central) = &self.central
            {
                let reached: Vec<PathBuf> =
                    central.reached_by(package).filter(|path| projects.iter().all(|known| known != path)).map(Path::to_path_buf).collect();
                projects.extend(reached);
            }
        }
        projects
    }

    /// Returns the change with the versions that count in the end: one that stays in the central file takes the place of the one that was chosen.
    pub(crate) fn with_kept_versions(mut self, notes: &[PackageFileNote]) -> Self {
        for note in notes {
            let PackageFileNote::CentralVersionKept { package: name, version, .. } = note else { continue };
            for change in &mut self.changes {
                if let PackageChange::Install { package } = change
                    && package.name == *name
                {
                    package.version.clone_from(version);
                }
            }
        }
        self
    }

    /// Returns the message that lets the host try the change out for the solution in `folder`, where the same change does `other_projects` too.
    pub(crate) fn to_message(&self, request_id: RequestId, folder: String, other_projects: Vec<OtherProjectChange>) -> MessageToHost {
        let followers = self.central.iter().flat_map(|central| central.followers.iter()).filter(|other| other.project != self.project);
        let central_project_paths =
            followers.take(PackageMessageLimits::CENTRAL_PROJECT_COUNT).map(|other| other.project.to_string_lossy().into_owned()).collect();
        MessageToHost::PreparePackageChangeRequest(PreparePackageChangeRequest {
            request_id,
            folder,
            project_path: self.project.to_string_lossy().into_owned(),
            restore_folder: self.restore_folder.clone(),
            changes: self.changes.clone(),
            central_project_paths,
            other_projects,
            maximum_pending_batch_count: MOST_PENDING_BATCHES,
        })
    }

    /// Returns whether it installs something, whose name a person can have found at a source.
    pub(crate) fn is_installing(&self) -> bool {
        self.changes.iter().any(|change| matches!(change, PackageChange::Install { .. }))
    }

    /// Returns what is said when it begins.
    pub(crate) fn beginning(&self) -> String {
        let project = &self.project_name;
        match self.changes.as_slice() {
            [PackageChange::Install { package }] => format!("Installing {} {} in {project}...", package.name, package.version),
            [PackageChange::Update { package }] => format!("Updating {} to {} in {project}...", package.name, package.version),
            [PackageChange::Uninstall { package_name }] => format!("Uninstalling {package_name} from {project}..."),
            several => format!("Updating {} packages in {project}...", several.len()),
        }
    }

    /// Returns what is said when it has succeeded.
    pub(crate) fn success(&self) -> String {
        let project = &self.project_name;
        match self.changes.as_slice() {
            [PackageChange::Install { package }] => format!("{} {} was installed in {project}.", package.name, package.version),
            [PackageChange::Update { package }] => format!("{} was changed to {} in {project}.", package.name, package.version),
            [PackageChange::Uninstall { package_name }] => format!("{package_name} was uninstalled from {project}."),
            several => format!("{} packages were updated in {project}.", several.len()),
        }
    }

    /// Returns what is said when it was not made.
    pub(crate) fn failure(&self) -> String {
        let project = &self.project_name;
        match self.changes.as_slice() {
            [PackageChange::Install { package }] => format!("{} {} was not installed in {project}.", package.name, package.version),
            [PackageChange::Update { package }] => format!("{} was not changed to {} in {project}.", package.name, package.version),
            [PackageChange::Uninstall { package_name }] => format!("{package_name} was not uninstalled from {project}."),
            several => format!("{} packages were not updated in {project}.", several.len()),
        }
    }
}

impl ChangeKind {
    /// Returns what a command of this kind changes in the project of `window`: the package and the version that `arguments` name, or the selected package and
    /// the version chosen for it (NUGET-071).
    ///
    /// # Errors
    ///
    /// Returns why nothing can be changed, as a sentence.
    pub(crate) fn changes_in(self, window: &PackagesWindow, arguments: &CommandArguments) -> Result<Vec<PackageChange>, String> {
        let installed = window.installed().and_then(|known| known.as_ref().ok()).ok_or(NOT_KNOWN)?;
        if self == Self::UpdateChecked {
            return checked_updates(window, installed);
        }
        let selection = window.selection();
        let name = match arguments.get("package") {
            Some(named) => window.listed_name(named).ok_or(NOT_LISTED)?.to_owned(),
            None => selection.ok_or(NOTHING_SELECTED)?.name.clone(),
        };
        let entry = installed.find(&name).filter(|entry| entry.is_top_level());
        let chosen = || {
            if let Some(version) = arguments.get("version") {
                check_version(version).map(|()| version.to_owned())
            } else {
                let selected = selection.filter(|selected| selected.name == name && !selected.is_range_chosen);
                selected.and_then(|selected| selected.chosen_version.clone()).ok_or_else(|| format!("No version of {name} is chosen."))
            }
        };
        let change = match (self, entry) {
            (Self::Install, Some(_)) => return Err(format!("The project references {name} already. Updating it changes its version.")),
            (Self::Install, None) => PackageChange::Install { package: PackageIdentity { version: chosen()?, name } },
            (Self::Update | Self::Uninstall | Self::UpdateChecked, None) => return Err(format!("The project file does not reference {name}.")),
            (Self::Update | Self::UpdateChecked, Some(found)) => {
                check_obstacle(found)?;
                let version = chosen()?;
                // In place of a range the version in use is a change too.
                if found.package.version.as_ref() == Some(&version) && window.range_of(found).is_none() {
                    return Err(format!("{name} has the version {version} already."));
                }
                PackageChange::Update { package: PackageIdentity { name: found.package.name.clone(), version } }
            }
            (Self::Uninstall, Some(found)) => {
                check_obstacle(found)?;
                PackageChange::Uninstall { package_name: found.package.name.clone() }
            }
        };
        Ok(vec![change])
    }
}

/// Returns the updates that are checked in `window`, among the `installed` packages.
///
/// # Errors
///
/// Returns that there are none or too many, or that one cannot be updated.
fn checked_updates(window: &PackagesWindow, installed: &InstalledPackages) -> Result<Vec<PackageChange>, String> {
    let checked = installed.entries().iter().filter(|entry| window.checked().contains(&entry.key));
    let mut changes = Vec::new();
    for entry in checked {
        check_obstacle(entry)?;
        if let Some(version) = InstalledPackages::update_of(entry, window.news(), window.includes_prerelease()) {
            changes.push(PackageChange::Update { package: PackageIdentity { name: entry.package.name.clone(), version: version.to_owned() } });
        }
    }
    if changes.is_empty() {
        return Err("No update is checked.".to_owned());
    }
    if changes.len() > PackageMessageLimits::CHANGE_COUNT {
        return Err(format!("At most {} packages can be updated at once.", PackageMessageLimits::CHANGE_COUNT));
    }
    Ok(changes)
}

/// Checks that nothing stands in the way of changing `entry` (NUGET-057).
///
/// # Errors
///
/// Returns what does.
fn check_obstacle(entry: &InstalledEntry) -> Result<(), String> {
    entry.obstacle().map_or(Ok(()), |obstacle| Err(obstacle_text(&entry.package.name, obstacle)))
}

/// Returns why the host did not try a change out, as a sentence.
pub(crate) fn refusal_text(refusal: &PackageChangeRefusal) -> String {
    match refusal {
        PackageChangeRefusal::NotRestored => "The packages of the project have not been restored.".to_owned(),
        PackageChangeRefusal::NotSupported => {
            "The project keeps its packages in another way than as package references in the project file, which Rustide does not change yet.".to_owned()
        }
        PackageChangeRefusal::Obstacle { package_name, obstacle } => obstacle_text(package_name, *obstacle),
        PackageChangeRefusal::NotInstalled { package_name } => format!("The project file does not reference {package_name}."),
        PackageChangeRefusal::AlreadyInstalled { package_name } => format!("The project references {package_name} already."),
    }
}

/// Returns why the reference to the package `name` cannot be changed, as a sentence (NUGET-036, NUGET-057).
pub(crate) fn obstacle_text(name: &str, obstacle: PackageObstacle) -> String {
    match obstacle {
        PackageObstacle::FromSdk => format!("The .NET SDK brings {name} along, so the project cannot change or remove it."),
        PackageObstacle::SomeFrameworks => {
            format!("Only some of the target frameworks reference {name}, or in different versions. Rustide does not change such a reference yet.")
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/planned_change.rs"]
mod tests;
