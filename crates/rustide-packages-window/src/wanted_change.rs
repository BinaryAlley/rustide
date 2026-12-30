//! The [`WantedChange`] and [`PlanRefusal`] types: what a command changes, before it is worked out for each project (NUGET-098, NUGET-102).

use std::{
    path::{Path, PathBuf},
    slice,
    sync::Arc,
};

use gpui::App;
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_host_protocol::{PackageChange, RestoreFiles};
use rustide_platform::PathMap;
use rustide_user_interface::FileAccess;
use rustide_workspace::{LoadedProject, ProjectState, SolutionSession};

use crate::{
    central_versions::{CentralVersions, concerned_file},
    packages_service::NOT_OPEN,
    packages_window::PackagesWindow,
    planned_change::{ChangeKind, NOT_KNOWN, PlannedChange},
    planned_changes::{PlannedChanges, gone_text},
    project_file_writer::UnsavedFiles,
    solution_change::{SolutionChanges, solution_changes},
    solution_packages::SolutionPackages,
};

/// Why the packages of a project cannot be changed.
const NOTHING_RESTORED: &str = "The project has no package references that Rustide can restore.";

/// What a command changes, by what its window knew when the command ran. Taking that takes little time. What it means for each project is worked out by
/// [`Self::planned`], which takes time that grows with the solution.
#[derive(Debug, Clone)]
pub(crate) enum WantedChange {
    /// In the project of the window.
    Project {
        /// The project file.
        project: PathBuf,
        /// The name of the project.
        name: String,
        /// What changes.
        changes: Vec<PackageChange>,
    },
    /// In projects of the solution.
    Solution {
        /// The packages of the solution as the window showed them.
        packages: Arc<SolutionPackages>,
        /// What changes.
        changes: SolutionChanges,
    },
}

/// Why a change cannot be worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlanRefusal {
    /// The project that stands in the way.
    pub(crate) project: PathBuf,
    /// Why, as a sentence.
    pub(crate) reason: String,
}

impl WantedChange {
    /// Returns what a command of `kind` with `arguments` changes in `window`.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be changed, as a sentence.
    pub(crate) fn of(window: &PackagesWindow, kind: ChangeKind, arguments: &CommandArguments) -> Result<Self, String> {
        if window.is_solution() {
            let changes = solution_changes(window, kind, arguments)?;
            return Ok(Self::Solution { packages: window.shared_solution_packages().cloned().ok_or(NOT_KNOWN)?, changes });
        }
        let changes = kind.changes_in(window, arguments)?;
        Ok(Self::Project { project: window.project().ok_or(NOT_OPEN)?.to_path_buf(), name: window.project_name().unwrap_or_default(), changes })
    }

    /// Checks what can keep the change from beginning: a project that cannot be restored, and a file that whoever is behind this now may not use or that has
    /// unsaved changes in an editor (NUGET-090, NUGET-100). What changes is looked up only for a project with such an obstacle, so this is quick for many.
    ///
    /// # Errors
    ///
    /// Returns the first obstacle, as a sentence.
    pub(crate) fn check(&self, session: &SolutionSession, app: &App) -> Result<(), String> {
        let (access, unsaved) = (FileAccess::now(app), UnsavedFiles::now(app));
        let has_free_files = access.is_unrestricted() && unsaved.is_empty();
        let refusal_of = |file: &Path| access.check(file, None).and_then(|()| unsaved.check(file)).err();
        let mut central_refusals: PathMap<Option<String>> = PathMap::default();
        for (place, project, name) in self.projects() {
            let evaluated = restored(session, project);
            let refusal = if has_free_files { None } else { refusal_of(project) };
            let refusal = refusal.or_else(|| evaluated.is_none().then(|| self.refusal_without_restore(session, project, name)));
            if let Some(reason) = refusal
                && !self.changes_of(place).is_empty()
            {
                return Err(reason);
            }
            let central = evaluated.and_then(|(_, restore)| restore.central_versions_file.as_deref()).map(Path::new);
            if let Some(file) = central.filter(|_| !has_free_files) {
                if !central_refusals.contains(file) {
                    central_refusals.insert(file, refusal_of(file));
                }
                if let Some(Some(reason)) = central_refusals.get(file)
                    && let Some((loaded, _)) = evaluated
                    && concerned_file(loaded, &self.changes_of(place)).is_some()
                {
                    return Err(reason.clone());
                }
            }
        }
        Ok(())
    }

    /// Works out what the change does in each project of the solution as `session` has it, for `origin`. The time this takes grows with the solution, so it
    /// belongs in the background. `is_usable` says which projects `origin` may use: another one that follows the same central file is neither named nor counted
    /// (NUGET-100).
    ///
    /// # Errors
    ///
    /// Returns that a project is not in the solution any more, or cannot be restored.
    pub(crate) fn planned(&self, session: SolutionSession, origin: CommandOrigin, is_usable: &impl Fn(&Path) -> bool) -> Result<PlannedChanges, PlanRefusal> {
        let mut changing = Vec::new();
        for (place, project, name) in self.projects() {
            let changes = self.changes_of(place);
            if changes.is_empty() {
                continue;
            }
            let (evaluated, restore) = restored(&session, project)
                .ok_or_else(|| PlanRefusal { project: project.to_path_buf(), reason: self.refusal_without_restore(&session, project, name) })?;
            changing.push((project, name, changes, evaluated, restore));
        }
        // Whoever changes one project alone is not told that it follows its own central file.
        let centrals = if let [(project, _, changes, evaluated, _)] = changing.as_slice() {
            vec![CentralVersions::of(&session, is_usable, project, evaluated, changes)]
        } else {
            let concerned: Vec<_> = changing.iter().map(|(_, _, changes, evaluated, _)| (*evaluated, changes.as_slice())).collect();
            CentralVersions::of_all(&session, is_usable, &concerned)
        };
        let part = |((project, name, changes, _, restore), central): ((&Path, &str, Vec<PackageChange>, &LoadedProject, &RestoreFiles), _)| PlannedChange {
            project: project.to_path_buf(),
            project_name: name.to_owned(),
            restore_folder: restore.folder.clone(),
            central,
            changes,
            origin,
        };
        let mut parts: Vec<PlannedChange> = changing.into_iter().zip(centrals).map(part).collect();
        Ok(match parts.pop() {
            Some(only) if parts.is_empty() => PlannedChanges::of_project(only),
            last => {
                parts.extend(last);
                PlannedChanges::of_solution(parts, session, origin)
            }
        })
    }

    /// Returns the projects among which some change, each with its place, its file and its name.
    fn projects(&self) -> Vec<(usize, &Path, &str)> {
        match self {
            Self::Project { project, name, .. } => slice::from_ref(project).iter().map(|path| (0, path.as_path(), name.as_str())).collect(),
            Self::Solution { packages, .. } => {
                packages.projects().iter().enumerate().map(|(place, project)| (place, project.path.as_path(), project.name.as_str())).collect()
            }
        }
    }

    /// Returns what changes in the project at `place`.
    fn changes_of(&self, place: usize) -> Vec<PackageChange> {
        match self {
            Self::Project { changes, .. } => changes.clone(),
            Self::Solution { packages, changes } => changes.of_project(packages, place),
        }
    }

    /// Returns why the packages of `project` with `name` cannot be changed when `session` does not know how it is restored.
    fn refusal_without_restore(&self, session: &SolutionSession, project: &Path, name: &str) -> String {
        if session.project_state(project).is_none() {
            return gone_text(name);
        }
        match self {
            Self::Project { .. } => NOTHING_RESTORED.to_owned(),
            Self::Solution { .. } => format!("{name}: {NOTHING_RESTORED}"),
        }
    }
}

/// Returns the project at `project` as it was evaluated last, with what a restore of it reads and writes, if it can be restored.
fn restored<'session>(session: &'session SolutionSession, project: &Path) -> Option<(&'session LoadedProject, &'session RestoreFiles)> {
    let evaluated = session.project_state(project).and_then(ProjectState::last_evaluated)?;
    Some((evaluated.as_ref(), evaluated.restore.as_ref()?))
}

#[cfg(test)]
#[path = "../tests/unit/wanted_change.rs"]
mod tests;
