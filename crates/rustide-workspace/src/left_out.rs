//! The [`StayingOut`] and [`LeftOut`] types.

use std::path::{Path, PathBuf};

use rustide_platform::{PathMap, PathSet, is_same_path, path_after_rename};
use rustide_text::EncodingDetection;

use crate::{
    ItemPlanError, LoadedProject, ProjectFileChange, SolutionSession, Transfer, project_membership::with_exclusions, project_patterns::ProjectPatterns,
};

/// The new paths of files and folders that no project includes although they lie in the folder of one. They stay outside under these paths too, whatever a
/// pattern would take (FILEOP-223).
#[derive(Debug, Default)]
pub(crate) struct StayingOut {
    /// The files, except those in [`Self::folders`].
    files: Vec<PathBuf>,
    /// The folders of which a project includes nothing.
    folders: Vec<PathBuf>,
    /// The paths of both.
    paths: PathSet,
}

impl StayingOut {
    /// Returns what stays outside of `renames`, each with the path that it has and the one that it gets: files, or one folder when `is_folder`.
    pub(crate) fn of_renames(session: &SolutionSession, renames: &[(PathBuf, PathBuf)], is_folder: bool) -> Self {
        let mut left_out = LeftOut::of(session);
        let mut staying = Self::default();
        for (old, new) in renames {
            if is_folder && left_out.has_folder(old) {
                staying.add_folder(new);
            } else if !is_folder && left_out.has_file(old) {
                staying.add_file(new);
            }
        }
        staying
    }

    /// Returns what stays outside of the files that `transfer` brings to another place. What was chosen without a row in the tree comes from another program,
    /// and becomes part of the project as any other file on the disk.
    pub(crate) fn of_transfer(session: &SolutionSession, transfer: &Transfer) -> Self {
        let mut staying = Self::default();
        if transfer.takes_in_left_out {
            return staying;
        }
        let mut left_out = LeftOut::of(session);
        let chosen: PathSet = transfer.chosen.iter().cloned().collect();
        for (old, new) in transfer.moved.iter().chain(&transfer.copied) {
            if is_same_path(old, new) || !left_out.has_file(old) {
                continue;
            }
            // How many folders lie between the file and what was chosen, that itself included.
            let depth = old.ancestors().position(|above| chosen.contains(above));
            if depth.and_then(|depth| old.ancestors().nth(depth)).is_some_and(|item| left_out.has_no_row(item, old)) {
                continue;
            }
            // One entry for the outermost folder says as much as one for each file in it.
            let folders = old.ancestors().enumerate().skip(1).take(depth.unwrap_or_default());
            let outermost = folders.filter(|(_, folder)| left_out.has_folder(folder)).last().and_then(|(above, _)| new.ancestors().nth(above));
            match outermost.filter(|folder| !left_out.is_folder_of_project(folder)) {
                Some(folder) => staying.add_folder(folder),
                None => staying.add_file(new),
            }
        }
        staying
    }

    /// Returns whether the file at `path`, its new one, stays outside.
    pub(crate) fn has(&self, path: &Path) -> bool {
        path.ancestors().any(|above| self.paths.contains(above))
    }

    /// Returns `changes`, what is written into project files, with the entries that keep all of this out of the projects of `session` whose patterns would
    /// take it, in the order of the paths of the project files. This reads these.
    ///
    /// # Errors
    ///
    /// Returns that a project file cannot be read, or that a name cannot be written into it (FILEOP-097).
    pub(crate) fn keep_out(
        &self,
        session: &SolutionSession,
        mut changes: Vec<ProjectFileChange>,
        detection: EncodingDetection,
    ) -> Result<Vec<ProjectFileChange>, ItemPlanError> {
        if self.paths.is_empty() {
            return Ok(changes);
        }
        for (project_path, _) in session.projects_in_order() {
            let known = changes.iter().position(|change| is_same_path(change.path(), project_path));
            let so_far = known.and_then(|index| changes.get(index));
            let Some(change) = with_exclusions(session, (project_path, so_far), (&self.files, &self.folders), detection)? else { continue };
            match known.and_then(|index| changes.get_mut(index)) {
                Some(before) => *before = change,
                None => changes.push(change),
            }
        }
        changes.sort_unstable_by(|first, second| first.path().cmp(second.path()));
        Ok(changes)
    }

    /// Adds the file whose new path is `path`.
    fn add_file(&mut self, path: &Path) {
        self.files.push(path.to_path_buf());
        self.paths.extend([path.to_path_buf()]);
    }

    /// Adds the folder whose new path is `path`, unless it is known.
    fn add_folder(&mut self, path: &Path) {
        if !self.paths.contains(path) {
            self.folders.push(path.to_path_buf());
            self.paths.extend([path.to_path_buf()]);
        }
    }
}

/// Tells which files and folders no project includes although they lie in the folder of one, as after Exclude From Project (FILEOP-220).
struct LeftOut<'session> {
    /// The solution.
    session: &'session SolutionSession,
    /// The projects, each with its file. One that was never evaluated leaves nobody knows what out.
    projects: Vec<(&'session Path, Option<&'session LoadedProject>)>,
    /// The patterns of the projects that were asked for, by their files.
    patterns: PathMap<ProjectPatterns>,
    /// Whether the folders that were asked for are left out.
    folders: PathMap<bool>,
    /// Whether a project has the folders that were asked for, or something in them.
    folders_of_projects: PathMap<bool>,
}

impl<'session> LeftOut<'session> {
    /// Creates what tells it for the projects of `session`.
    fn of(session: &'session SolutionSession) -> Self {
        let projects = session.projects_in_order();
        Self { session, projects, patterns: PathMap::default(), folders: PathMap::default(), folders_of_projects: PathMap::default() }
    }

    /// Returns whether the file at `path` is left out: no project has it, and the one whose folder it lies in would not take it by a pattern either. A file
    /// that it would take is one that Rustide has not heard of yet.
    fn has_file(&mut self, path: &Path) -> bool {
        let Some((project_path, project)) = self.project_around(path) else { return false };
        let is_included = self.projects.iter().any(|(_, known)| known.is_some_and(|evaluated| evaluated.items.contains(path)));
        !is_included && self.patterns_of(project_path, project).is_some_and(|patterns| patterns.item_type_of(path).is_none())
    }

    /// Returns whether the folder at `path` is left out: the project whose folder it lies in has neither it nor anything in it, and takes nothing there.
    fn has_folder(&mut self, path: &Path) -> bool {
        if let Some(known) = self.folders.get(path) {
            return *known;
        }
        let around = self.project_around(path).filter(|(_, project)| !has_at_or_below(project, path));
        let is_left_out =
            around.is_some_and(|(project_path, project)| self.patterns_of(project_path, project).is_some_and(|patterns| !patterns.take_files_in(path)));
        self.folders.insert(path, is_left_out);
        is_left_out
    }

    /// Returns whether `item`, which was chosen and is the left out file at `file` or a folder with it, has no row in the tree: it is left out itself, and its
    /// project does not show all files.
    fn has_no_row(&mut self, item: &Path, file: &Path) -> bool {
        let is_shown = self.project_around(file).is_some_and(|(project_path, _)| self.session.shown_disk().is_shown_for(project_path));
        !is_shown && (is_same_path(item, file) || self.has_folder(item))
    }

    /// Returns whether a project has the folder at `path`, or something in it, so that an entry for the whole folder would say too much.
    fn is_folder_of_project(&mut self, path: &Path) -> bool {
        if let Some(known) = self.folders_of_projects.get(path) {
            return *known;
        }
        let is_known = self.projects.iter().any(|(_, project)| project.is_some_and(|evaluated| has_at_or_below(evaluated, path)));
        self.folders_of_projects.insert(path, is_known);
        is_known
    }

    /// Returns the project in whose folder `path` lies, the innermost one when there are several, or `None` when nobody knows what that includes.
    fn project_around(&self, path: &Path) -> Option<(&'session Path, &'session LoadedProject)> {
        let is_around = |(project_path, _): &&(&'session Path, Option<&'session LoadedProject>)| {
            project_path.parent().is_some_and(|folder| !is_same_path(folder, path) && path_after_rename(path, folder, folder).is_some())
        };
        let innermost = self.projects.iter().filter(is_around).max_by_key(|(project_path, _)| project_path.components().count());
        innermost.and_then(|(project_path, project)| Some((*project_path, (*project)?)))
    }

    /// Returns the patterns of `project`, whose file is at `project_path`.
    fn patterns_of(&mut self, project_path: &Path, project: &LoadedProject) -> Option<&ProjectPatterns> {
        if !self.patterns.contains(project_path) {
            self.patterns.insert(project_path, ProjectPatterns::of(project_path, project));
        }
        self.patterns.get(project_path)
    }
}

/// Returns whether `project` has the folder at `path` or something in it.
fn has_at_or_below(project: &LoadedProject, path: &Path) -> bool {
    project.items.iter().any(|item| path_after_rename(Path::new(&item.path), path, path).is_some())
}

#[cfg(test)]
#[path = "../tests/unit/left_out.rs"]
mod tests;
