//! The [`CreationGround`] type.

use std::{
    fs::{self, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use rustide_host_protocol::ProjectCreationPlannedNotification;
use rustide_platform::{PathDestination, PathSet, is_same_path};
use rustide_user_interface::FileAccess;

use crate::wanted_creation::{SolutionPlace, WantedCreation};

/// What stood where a project is created, as it was right before a host was asked to create it, so that nothing of it is ever taken away (NEWPROJ-095). Its
/// functions ask the disk, so they belong on a background thread.
#[derive(Debug, Clone)]
pub(crate) struct CreationGround {
    /// The folder of the project, and where that led.
    project: (PathBuf, PathDestination),
    /// The folder of the new solution, and where that led, if there is one.
    solution: Option<(PathBuf, PathDestination)>,
    /// What was there: the folders on the way to both, and what was directly in these two.
    there: PathSet,
}

impl CreationGround {
    /// Checks that `wanted` can be created as the disk is now, for the one who has `access` (NEWPROJ-094).
    ///
    /// # Errors
    ///
    /// Returns what is in the way. An agent that may not use a place is told only that.
    pub(crate) fn check(wanted: &WantedCreation, access: &FileAccess) -> Result<(), String> {
        wanted.check_on_disk(access)?;
        check_free(&wanted.project_folder)?;
        if let Some(file) = wanted.possible_solution_files().iter().find(|file| is_there(file)) {
            return Err(format!("{} is there already.", file.display()));
        }
        match &wanted.solution {
            SolutionPlace::New { .. } => Ok(()),
            SolutionPlace::Open { file, .. } => check_writable(file),
        }
    }

    /// Checks what [`Self::check`] does, and notes what is there now.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::check`] returns, or that a folder cannot be read.
    pub(crate) fn note(wanted: &WantedCreation, access: &FileAccess) -> Result<Self, String> {
        let noted = |folder: &Path| (folder.to_path_buf(), PathDestination::of(folder));
        // Where the places lead is noted before they are checked: when a link is put in the way after that, the place is another one later.
        let project = noted(&wanted.project_folder);
        let solution = match &wanted.solution {
            SolutionPlace::New { folder, .. } => Some(noted(folder)),
            SolutionPlace::Open { .. } => None,
        };
        Self::check(wanted, access)?;
        let mut there = PathSet::default();
        for (folder, _) in [&project].into_iter().chain(&solution) {
            there.extend(folder.ancestors().filter(|ancestor| is_there(ancestor)).map(Path::to_path_buf));
            there.extend(entries_of(folder)?);
        }
        Ok(Self { project, solution, there })
    }

    /// Returns the first place of `plan` where something was before, if there is one.
    pub(crate) fn taken_place<'plan>(&self, plan: &'plan ProjectCreationPlannedNotification) -> Option<&'plan str> {
        plan.files.iter().chain(&plan.folders).map(String::as_str).find(|place| self.was_there(Path::new(place)))
    }

    /// Returns whether something was at `path` before, as far as it can be in a plan.
    pub(crate) fn was_there(&self, path: &Path) -> bool {
        self.there.contains(path)
    }

    /// Returns whether both folders lead where they did.
    pub(crate) fn is_unmoved(&self) -> bool {
        [&self.project].into_iter().chain(&self.solution).all(|(folder, before)| {
            let now = PathDestination::of(folder);
            now.path().zip(before.path()).is_some_and(|(now, before)| is_same_path(now, before))
        })
    }

    /// Returns whether the one who has `access` may still use both folders.
    pub(crate) fn is_usable(&self, access: &FileAccess) -> bool {
        [&self.project].into_iter().chain(&self.solution).all(|(folder, _)| access.check(folder, None).is_ok() && access.check_on_disk(folder).is_ok())
    }

    /// Returns where the folder at `path`, which is on the way to one of the two folders, one of them or inside of one, leads when no link is on the
    /// way that was not there before. It is `None` when it is no such folder, or leads elsewhere.
    pub(crate) fn place_of(&self, path: &Path) -> Option<PathBuf> {
        let expected = [&self.project].into_iter().chain(&self.solution).find_map(|(folder, before)| {
            let before = before.path()?;
            if let Ok(inside) = path.strip_prefix(folder) {
                return Some(if inside.as_os_str().is_empty() { before.to_path_buf() } else { before.join(inside) });
            }
            let depth = folder.strip_prefix(path).ok()?.components().count();
            before.ancestors().nth(depth).map(Path::to_path_buf)
        })?;
        let now = PathDestination::of(path);
        now.path().is_some_and(|place| is_same_path(place, &expected)).then_some(expected)
    }
}

/// Returns whether anything is at `path`, also when it is a link that leads nowhere, or when nobody can say.
pub(crate) fn is_there(path: &Path) -> bool {
    !matches!(fs::symlink_metadata(path), Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory))
}

/// Checks that a project can be put into `folder`: it is not there or is empty, and nothing else stands on the way to it (NEWPROJ-029).
///
/// # Errors
///
/// Returns what is in the way.
fn check_free(folder: &Path) -> Result<(), String> {
    let Some(nearest) = folder.ancestors().find(|ancestor| is_there(ancestor)) else {
        return Err(format!("{} cannot be created, because its drive or its share is not there.", folder.display()));
    };
    let is_folder = fs::metadata(nearest).map_err(|error| unreadable(nearest, &error))?.is_dir();
    if !is_folder {
        return Err(format!("{} is no folder, so nothing can be created there.", nearest.display()));
    }
    if nearest == folder && !entries_of(folder)?.is_empty() {
        return Err(format!("The folder {} is there already and is not empty.", folder.display()));
    }
    Ok(())
}

/// Checks that the solution file at `path` can be written. Nothing is written.
///
/// # Errors
///
/// Returns why it cannot.
fn check_writable(path: &Path) -> Result<(), String> {
    let is_protected = fs::metadata(path).is_ok_and(|metadata| metadata.permissions().readonly());
    let opened = if is_protected { Err(io::ErrorKind::PermissionDenied.into()) } else { OpenOptions::new().append(true).open(path).map(drop) };
    opened.map_err(|error: io::Error| format!("{} cannot be changed, so no project can be added to it: {error}", path.display()))
}

/// Returns the paths of what is directly in `folder`, or nothing when it is not there.
///
/// # Errors
///
/// Returns that it cannot be read.
fn entries_of(folder: &Path) -> Result<Vec<PathBuf>, String> {
    match fs::read_dir(folder) {
        Ok(entries) => entries.map(|entry| entry.map(|found| found.path())).collect::<io::Result<_>>().map_err(|error| unreadable(folder, &error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(unreadable(folder, &error)),
    }
}

/// Returns the sentence that nobody can say what is at `path`, because of `error`.
fn unreadable(path: &Path, error: &io::Error) -> String {
    format!("{} cannot be read: {error}", path.display())
}

#[cfg(test)]
#[path = "../tests/unit/creation_ground.rs"]
mod tests;
