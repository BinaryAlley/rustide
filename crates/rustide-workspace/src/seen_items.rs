//! The [`SeenItems`] type.

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_platform::{PathSet, is_same_path, path_after_rename};

use crate::{FilePresence, FolderListing, LoadedProject, SolutionSession, loaded_project::FOLDER_ITEM, project_patterns::ProjectPatterns};

/// The files and empty folders to look at when other programs have changed something in the folders of projects (SETOOL-028).
///
/// The system reports a folder that was moved in or out as one path, and says nothing of what is in it. For a project each file counts, so here they are named.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SeenItems {
    /// The files, whether they are there or gone.
    pub files: Vec<PathBuf>,
    /// The folders that a project can show by themselves, whether they are there or gone.
    pub folders: Vec<PathBuf>,
}

/// A project that one of the paths lies in the folder of.
struct ConcernedProject<'session> {
    /// Its folder.
    folder: &'session Path,
    /// What was evaluated.
    project: &'session LoadedProject,
    /// What it takes by itself.
    patterns: ProjectPatterns,
}

impl SeenItems {
    /// Finds out what the changes at `paths`, all absolute, can mean for the projects of `session` that take files by patterns. A folder is read with
    /// everything below it when it is new to these projects, or the folder of one of them, but for what they leave out, such as the output of a build. A link
    /// is not followed. Of what is gone everything is named that a project had there. This reads the disk, so it belongs on a background thread, with a clone
    /// of the session.
    pub fn at(session: &SolutionSession, paths: &[PathBuf]) -> Self {
        let mut seen = Self::default();
        let (mut folders, mut gone) = (Vec::new(), PathSet::default());
        for path in paths {
            let metadata = fs::symlink_metadata(path);
            if metadata.as_ref().is_ok_and(fs::Metadata::is_dir) {
                folders.push(path.as_path());
                continue;
            }
            // Nobody can tell what is on a drive that is not there.
            if metadata.is_err() && FilePresence::of(path) == FilePresence::Gone {
                gone.extend([path.clone()]);
            }
            seen.files.push(path.clone());
        }
        if folders.is_empty() && gone.is_empty() {
            return seen;
        }
        let projects = ConcernedProject::all_around(session, paths);
        for folder in &folders {
            seen.read_folder(folder, &projects);
        }
        let is_own_folder = |project: &&ConcernedProject<'_>| folders.iter().any(|folder| is_same_path(folder, project.folder));
        let present: PathSet = if projects.iter().any(|project| is_own_folder(&project)) { seen.files.iter().cloned().collect() } else { PathSet::default() };
        for project in &projects {
            // Of a project whose whole folder was read, everything counts that was not found there.
            let is_all_read = is_own_folder(&project);
            for item in project.project.items.iter() {
                let path = Path::new(&item.path);
                let is_gone = !gone.is_empty() && path.ancestors().any(|above| gone.contains(above));
                if is_gone || (is_all_read && !present.contains(path) && path_after_rename(path, project.folder, project.folder).is_some()) {
                    let list = if item.item_type == FOLDER_ITEM { &mut seen.folders } else { &mut seen.files };
                    list.push(path.to_path_buf());
                }
            }
        }
        seen.files.sort_unstable();
        seen.files.dedup();
        seen
    }

    /// Adds what is in `folder` when one of `projects` takes files there and it is new to them or the folder of one.
    fn read_folder(&mut self, folder: &Path, projects: &[ConcernedProject<'_>]) {
        let takes_files_in = |path: &Path| projects.iter().any(|project| project.patterns.take_files_in(path));
        let is_known = |project: &ConcernedProject<'_>| !is_same_path(project.folder, folder) && project.has_file_below(folder);
        // The files that come into a known folder are reported by themselves, and the folder with each of them.
        if !takes_files_in(folder) || projects.iter().any(is_known) {
            return;
        }
        let mut waiting = vec![folder.to_path_buf()];
        while let Some(next) = waiting.pop() {
            let listing = FolderListing::read(&next);
            let is_empty = listing.files().is_empty() && listing.folders().is_empty();
            if is_empty && !projects.iter().any(|project| is_same_path(project.folder, &next)) {
                self.folders.push(next);
                continue;
            }
            self.files.extend(listing.files().iter().map(|name| next.join(name)));
            let below = listing.folders().iter().map(|listed| next.join(&listed.name));
            waiting.extend(below.filter(|path| takes_files_in(path) && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())));
        }
    }
}

impl<'session> ConcernedProject<'session> {
    /// Returns the projects of `session` that take files by patterns and in whose folder one of `paths` lies, or whose folder is one of them.
    fn all_around(session: &'session SolutionSession, paths: &[PathBuf]) -> Vec<Self> {
        let above: PathSet = paths.iter().flat_map(|path| path.ancestors()).map(Path::to_path_buf).collect();
        let projects = session.projects_in_order().into_iter().filter_map(|(path, project)| Some((path, path.parent()?, project?)));
        let concerned = projects.filter(|(_, folder, project)| !project.item_patterns.is_empty() && above.contains(folder));
        concerned.map(|(path, folder, project)| Self { folder, project, patterns: ProjectPatterns::of(path, project) }).collect()
    }

    /// Returns whether the project has a file in `folder` or below it.
    fn has_file_below(&self, folder: &Path) -> bool {
        self.project.items.iter().any(|item| item.item_type != FOLDER_ITEM && path_after_rename(Path::new(&item.path), folder, folder).is_some())
    }
}

#[cfg(test)]
#[path = "../tests/unit/seen_items.rs"]
mod tests;
