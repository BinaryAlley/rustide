//! The [`RestoredPackages`] type.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use rustide_host_protocol::RestoreFiles;
use rustide_user_interface::FileAccess;
use rustide_workspace::{ProjectState, SolutionSession};

use crate::last_restore::{LastRestore, content_mark, written_files};

/// What restores have left behind for the projects of a solution, as the language services see it. Two of these are the same when a restore between them
/// changed nothing, although NuGet may have written its files again (RESTORE-012).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RestoredPackages(HashMap<PathBuf, RestoredProject>);

/// What a restore has left behind for one project.
#[derive(Debug, PartialEq, Eq)]
struct RestoredProject {
    /// What stands in each file that the language services read, or `None` for one that is not there.
    contents: [Option<u64>; 3],
    /// Whether each package is complete in the package folder.
    are_packages_there: bool,
}

impl RestoredPackages {
    /// Looks at what there is for `projects`, each given as its file with what a restore reads and writes. It reads from the disk, so it must not run on the
    /// user interface thread.
    pub(crate) fn of(projects: &[(PathBuf, RestoreFiles)]) -> Self {
        let mut packages: HashMap<PathBuf, bool> = HashMap::new();
        let mut has_package = |path: PathBuf| *packages.entry(path).or_insert_with_key(|package| package.is_file());
        let look = |(project, files): &(PathBuf, RestoreFiles)| {
            let folder = Path::new(&files.folder);
            let restored = RestoredProject {
                contents: written_files(folder, project).map(|written| content_mark(&written)),
                are_packages_there: LastRestore::read(folder).is_some_and(|last| last.package_files.into_iter().all(&mut has_package)),
            };
            (project.clone(), restored)
        };
        Self(projects.iter().filter(|(_, files)| files.is_plausible()).map(look).collect())
    }

    /// Returns whether packages have come for one of `projects`, as they are now, that the language services do not know. What was there for each project
    /// before is compared. One that was not among them then, because it was read later, is compared with `load_start`, when the language services last began to
    /// load the solution (RESTORE-054). It reads from the disk, so it must not run on the user interface thread.
    pub(crate) fn has_changed(&self, projects: &[(PathBuf, RestoreFiles)], load_start: Option<SystemTime>) -> bool {
        let (known, new): (Vec<_>, Vec<_>) = projects.iter().cloned().partition(|(project, _)| self.0.contains_key(project));
        let is_changed = Self::of(&known).0.iter().any(|(project, restored)| self.0.get(project) != Some(restored));
        is_changed || load_start.is_some_and(|time| Self::have_come_since(&new, time))
    }

    /// Returns whether packages have come for one of `projects` since `time`: a file that the language services read was written, or a package. It asks the
    /// disk, so it must not run on the user interface thread.
    pub(crate) fn have_come_since(projects: &[(PathBuf, RestoreFiles)], time: SystemTime) -> bool {
        let packages = |(_, files): &(PathBuf, RestoreFiles)| LastRestore::read(Path::new(&files.folder)).map_or_default(|last| last.package_files);
        Self::were_written_since(projects, time)
            || projects.iter().filter(|(_, files)| files.is_plausible()).flat_map(packages).any(|package| was_written_since(&package, time))
    }

    /// Returns whether a file that the language services read was written for one of `projects` since `time`, as NuGet does only when something changed. It
    /// asks the disk, so it must not run on the user interface thread.
    pub(crate) fn were_written_since(projects: &[(PathBuf, RestoreFiles)], time: SystemTime) -> bool {
        let is_newer = |path: &PathBuf| was_written_since(path, time);
        projects.iter().filter(|(_, files)| files.is_plausible()).any(|(project, files)| written_files(Path::new(&files.folder), project).iter().any(is_newer))
    }
}

/// Returns whether the file at `path` was written since `time`.
fn was_written_since(path: &Path, time: SystemTime) -> bool {
    fs::metadata(path).and_then(|metadata| metadata.modified()).is_ok_and(|changed| changed >= time)
}

/// Returns the projects of `session` that nobody has read yet.
pub(crate) fn unread_projects(session: &SolutionSession) -> Vec<PathBuf> {
    session.solution().project_paths().into_iter().filter(|project| matches!(session.project_state(project), Some(ProjectState::Loading))).collect()
}

/// Returns the projects of `session` whose packages a restore brings, each as its file with what a restore reads and writes. One that could not be read, or
/// for which nothing is ever restored, is not among them.
pub(crate) fn projects_to_restore(session: &SolutionSession) -> Vec<(PathBuf, RestoreFiles)> {
    let files_of = |project: PathBuf| match session.project_state(&project)? {
        ProjectState::Loaded(loaded) => loaded.restore.clone().map(|files| (project, files)),
        ProjectState::Loading | ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded => None,
    };
    session.solution().project_paths().into_iter().filter_map(files_of).collect()
}

/// Returns the files of the projects of `session` with packages that somebody with `access` may use, or `None` when these are all of them (NUGET-100). One that
/// was changed since it was evaluated is among them, unlike for [`projects_to_restore`]. It asks the disk where they lead, so it must not run on the user
/// interface thread.
pub(crate) fn usable_projects(session: &SolutionSession, access: &FileAccess) -> Option<Vec<String>> {
    let has_packages = |path: &PathBuf| session.project_state(path).and_then(ProjectState::last_evaluated).is_some_and(|project| project.restore.is_some());
    let projects: Vec<PathBuf> = session.solution().project_paths().into_iter().filter(has_packages).collect();
    let followed = access.with_followed_folders();
    let usable: Vec<String> = projects.iter().filter(|path| followed.follow_in_folders(path).is_ok()).map(|path| path.to_string_lossy().into_owned()).collect();
    (usable.len() < projects.len()).then_some(usable)
}

#[cfg(test)]
#[path = "../tests/unit/restored_packages.rs"]
mod tests;
