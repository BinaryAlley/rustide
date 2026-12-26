//! The [`ReferenceChange`] and [`ReferenceWork`] types.

use std::{
    iter,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rustide_platform::PathDestination;
use rustide_user_interface::{FileAccess, OUTSIDE_PROJECT, WaitingAccess, WorkInProgress};
use rustide_workspace::{DependentProjects, ProjectReferences, SolutionSaves, SolutionSession, TextFile};

use crate::item_creation::{CreationEnd, CreationFailure};

/// What an agent reads in the place of a reason that names a project which it may not use (REFS-052, REFS-056).
pub(crate) const NOT_CHANGED: &str = "The references could not be changed.";

/// Which references of a project are to be added and removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReferenceChange {
    /// The project file that changes.
    pub(crate) project: PathBuf,
    /// The project files that it references afterwards too.
    pub(crate) added: Vec<PathBuf>,
    /// Those that it references no more.
    pub(crate) removed: Vec<PathBuf>,
    /// Whether the dialog wants it, which then hears how it went.
    pub(crate) is_from_dialog: bool,
}

impl ReferenceChange {
    /// Returns how many references it is about.
    pub(crate) const fn count(&self) -> usize {
        self.added.len().saturating_add(self.removed.len())
    }

    /// Returns the name of the project file.
    pub(crate) fn file_name(&self) -> String {
        file_name(&self.project)
    }

    /// Returns the project files that `message`, which says to whoever has `access` why the change was not made, names. Those are looked for in the change and
    /// among the projects of `session` that they may use: of another one they were told no name (REFS-056).
    pub(crate) fn files_named_in(&self, message: &str, session: Option<&SolutionSession>, access: &FileAccess) -> Vec<PathBuf> {
        let own = iter::once(&self.project).chain(&self.added).chain(&self.removed).filter(|path| message.contains(&project_name(path))).cloned();
        own.chain(projects_named_in(message, session, access)).collect()
    }
}

/// Returns the project files of `session` whose names are in `message`, which was told to whoever has `access`. Of those that they may not use they were
/// told no name, so these are left out.
pub(crate) fn projects_named_in(message: &str, session: Option<&SolutionSession>, access: &FileAccess) -> Vec<PathBuf> {
    let projects = session.map_or_default(|open| open.solution().project_paths()).into_iter();
    projects.filter(|path| access.check(path, None).is_ok() && message.contains(&project_name(path))).collect()
}

/// The changing of the references in a project file, away from the user interface thread (REFS-013).
#[derive(Debug)]
pub(crate) struct ReferenceWork {
    /// What changes.
    pub(crate) change: ReferenceChange,
    /// The solution as it is now, which says who depends on whom.
    pub(crate) session: SolutionSession,
    /// Which files the one may use on whose behalf this happens.
    pub(crate) access: FileAccess,
    /// What they may still do at the moment when the file is written (REFS-055).
    pub(crate) waiting: WaitingAccess,
    /// How files are written.
    pub(crate) saves: SolutionSaves,
    /// Set when the user stops the operation.
    pub(crate) stop: Arc<AtomicBool>,
    /// Knows while the file may be written, so that the way out of Rustide can wait for it.
    pub(crate) under_way: WorkInProgress,
}

impl ReferenceWork {
    /// Changes the project file, and returns how that ended. The file is written in one piece or not at all. This waits for the disk, so it runs in the
    /// background.
    pub(crate) fn run(&self) -> CreationEnd {
        // It begins before the first look at `stop`: whoever sets that and then waits misses nothing.
        let _under_way = self.under_way.begin();
        match self.write() {
            Ok(true) => CreationEnd::Succeeded,
            Ok(false) => CreationEnd::Stopped,
            Err(failure) => CreationEnd::Failed(failure),
        }
    }

    /// Does what [`Self::run`] says, and returns whether it was not stopped before.
    fn write(&self) -> Result<bool, CreationFailure> {
        let refused = |message: String| CreationFailure { item: self.change.file_name(), reason: message.clone(), message };
        let unusable = |reason: String| {
            let reason = reason.trim_end_matches('.').to_owned();
            CreationFailure { item: self.change.file_name(), message: format!("{} could not be changed: {reason}.", self.change.file_name()), reason }
        };
        // What was checked is what is written: a link cannot lead elsewhere meanwhile (FILEOP-212).
        let place = self.access.place_to_write(&self.change.project).map_err(refused)?;
        self.check_added()?;
        let file = TextFile::read_as(&place, self.saves.detection()).map_err(|error| unusable(error.reason()))?;
        let changed = ProjectReferences::parse(&self.change.project, &file.text)
            .and_then(|references| references.with_change(&self.change.added, &self.change.removed))
            .map_err(|error| refused(error.to_string()))?;
        // The user can have switched MCP or Delete Files off since the command ran, which taking a reference away needs.
        let is_allowed = if self.change.removed.is_empty() { Ok(()) } else { self.waiting.check_place(&place, true) };
        // An agent may not use the folder of a solution any more that was closed meanwhile. That is a stop and no failure (REFS-057).
        if self.stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        is_allowed.map_err(refused)?;
        self.saves.replace_text(&place, &file.text, &changed).map_err(|error| unusable(error.reason()))?;
        Ok(true)
    }

    /// Checks that each project that is added may be used (REFS-052), is there, and closes no circle (REFS-009).
    fn check_added(&self) -> Result<(), CreationFailure> {
        if self.change.added.is_empty() {
            return Ok(());
        }
        let access = self.access.with_followed_folders();
        let dependent = DependentProjects::find(&self.session, &self.change.project);
        for project in &self.change.added {
            let refused = |message: String| CreationFailure { item: project_name(project), reason: message.clone(), message };
            if !access.is_unrestricted() {
                access.check(project, Some(&PathDestination::of(project))).map_err(refused)?;
            }
            if !project.is_file() {
                return Err(refused(format!("{} cannot be added, because its file is missing.", project_name(project))));
            }
            if let Some(way) = dependent.way_from(project) {
                return Err(refused(circle_text(&way, |path| self.access.check(path, None).is_ok())));
            }
        }
        Ok(())
    }
}

/// Returns the name of the project file at `path`, with its ending.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Returns the name of the project file at `path`, as the tree shows a reference to it.
pub(crate) fn project_name(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Returns why the first project of `way` cannot be referenced by the last one: it depends on it through those between them (REFS-009). A project is named only
/// when `may_be_named` says so (REFS-052).
pub(crate) fn circle_text(way: &[PathBuf], may_be_named: impl Fn(&Path) -> bool) -> String {
    let name = |path: &PathBuf| if may_be_named(path) { project_name(path) } else { OUTSIDE_PROJECT.to_owned() };
    let names: Vec<String> = way.iter().map(name).collect();
    let [first, between @ .., last] = names.as_slice() else { return String::new() };
    match between {
        [] => format!("{first} cannot be added, because it references {last} itself."),
        [only] => format!("{first} cannot be added, because it depends on {last} through {only}."),
        [others @ .., end] => format!("{first} cannot be added, because it depends on {last} through {} and {end}.", others.join(", ")),
    }
}

#[cfg(test)]
#[path = "../tests/unit/reference_change.rs"]
mod tests;
