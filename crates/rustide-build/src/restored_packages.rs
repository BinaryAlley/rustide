//! The [`RestoredPackages`] type.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use rustide_host_protocol::RestoreFiles;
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

    /// Returns whether a file that the language services read was written for one of `projects` since `time`, as NuGet does only when something changed. It
    /// asks the disk, so it must not run on the user interface thread.
    pub(crate) fn were_written_since(projects: &[(PathBuf, RestoreFiles)], time: SystemTime) -> bool {
        let is_newer = |path: &PathBuf| fs::metadata(path).and_then(|metadata| metadata.modified()).is_ok_and(|changed| changed >= time);
        projects.iter().filter(|(_, files)| files.is_plausible()).any(|(project, files)| written_files(Path::new(&files.folder), project).iter().any(is_newer))
    }
}

/// Returns the projects of `session` whose packages a restore brings, each as its file with what a restore reads and writes. One that could not be read, or
/// for which nothing is ever restored, is not among them.
pub(crate) fn projects_to_restore(session: &SolutionSession) -> Vec<(PathBuf, RestoreFiles)> {
    let files_of = |project: PathBuf| match session.project_state(&project)? {
        ProjectState::Loaded(loaded) => loaded.restore.clone().map(|files| (project, files)),
        ProjectState::Loading | ProjectState::Failed { .. } => None,
    };
    session.solution().project_paths().into_iter().filter_map(files_of).collect()
}

#[cfg(test)]
#[path = "../tests/unit/restored_packages.rs"]
mod tests;
