//! The [`FileAccess`] type.

use std::{path::Path, sync::Arc};

use gpui::App;
use rustide_commands::CommandOrigin;
use rustide_platform::PathDestination;

use crate::{ClosedFolder, ClosedFolders, CommandDispatcher};

/// What an agent is told that tries to use Git's own data folder (GITBASE-098).
pub const GIT_FOLDER_REFUSAL: &str = "This did not run. AI agents cannot use Git's own data folder.";

/// What an agent is told about a path that leads nobody knows where: that could be a closed folder.
const UNKNOWN_PLACE_REFUSAL: &str = "This did not run. Rustide cannot find out where this path leads, so AI agents cannot use it.";

/// Which files somebody may open, change and save: the one place that decides it (MCPOPTIONS-055). People and Rustide itself may use every file; an agent may
/// not use what is in a closed folder ([`ClosedFolders`]) or in one named `.git`.
///
/// Whoever is about to use a file takes the value with [`FileAccess::now`] on the user interface thread, while the command runs that wants it, and asks there
/// with [`FileAccess::check`], which costs a person's edit no more than a comparison. The disk can know better, since a link with an ordinary name can lead to
/// a closed folder. So the value can go along to the background thread that reads or writes the file, and [`FileAccess::follow`] or
/// [`FileAccess::check_on_disk`] asks again there, right before.
///
/// What is done later belongs to whoever started it: a task either takes this value along, or keeps [`CommandDispatcher::origin`] and goes on with
/// [`CommandDispatcher::run_for`]. Otherwise it would count as done by Rustide, which may do everything.
#[derive(Debug, Clone)]
pub struct FileAccess {
    /// The folders that are closed, or `None` for somebody who may use every file.
    closed_folders: Option<Arc<[ClosedFolder]>>,
}

impl FileAccess {
    /// Returns what the one may do on whose behalf something happens right now.
    pub fn now(app: &App) -> Self {
        let closed_folders = match CommandDispatcher::origin(app) {
            CommandOrigin::Agent(_) => Some(ClosedFolders::all(app)),
            CommandOrigin::User | CommandOrigin::Rustide => None,
        };
        Self { closed_folders }
    }

    /// Returns whether every file may be used, so that nothing has to be checked.
    pub const fn is_unrestricted(&self) -> bool {
        self.closed_folders.is_none()
    }

    /// Checks whether the file at `path` may be used, without asking the disk. `destination` is where the path was found to lead before, if somebody looked.
    ///
    /// # Errors
    ///
    /// Returns why it may not, as the sentence that the agent gets.
    pub fn check(&self, path: &Path, destination: Option<&PathDestination>) -> Result<(), String> {
        let Some(closed_folders) = &self.closed_folders else { return Ok(()) };
        check_destination(&PathDestination::by_name(path), closed_folders)?;
        destination.map_or(Ok(()), |followed| check_destination(followed, closed_folders))
    }

    /// Finds out where `path` leads, for everybody, and checks whether the file there may be used. Whoever opens a file keeps the result, so that
    /// [`FileAccess::check`] can decide later about others who want to change it. This reads the disk, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the file may not be used, as the sentence that the agent gets.
    pub fn follow(&self, path: &Path) -> Result<PathDestination, String> {
        let destination = PathDestination::of(path);
        // Links can have changed since the folders were closed.
        self.with_followed_folders().check(path, Some(&destination))?;
        Ok(destination)
    }

    /// Returns the same access with the closed folders also where their names lead now. Whoever asks for many files at once, as a search does, follows the
    /// folders once with this and each file with [`PathDestination::of`], and lets [`FileAccess::check`] decide. This reads the disk, so it belongs on a
    /// background thread.
    #[must_use]
    pub fn with_followed_folders(&self) -> Self {
        Self { closed_folders: self.closed_folders.as_ref().map(|folders| folders.iter().cloned().map(ClosedFolder::follow).collect()) }
    }

    /// Checks whether the file that `path` leads to now may be used. This reads the disk when there is something to check, so it belongs on a background
    /// thread.
    ///
    /// # Errors
    ///
    /// Returns why it may not, as the sentence that the agent gets.
    pub fn check_on_disk(&self, path: &Path) -> Result<(), String> {
        if self.is_unrestricted() { Ok(()) } else { self.follow(path).map(drop) }
    }
}

/// Checks that an agent may use `destination` while `closed_folders` are closed.
fn check_destination(destination: &PathDestination, closed_folders: &[ClosedFolder]) -> Result<(), String> {
    let refusal = if destination.is_in_git_folder() {
        Some(GIT_FOLDER_REFUSAL)
    } else if destination.path().is_none() {
        Some(UNKNOWN_PLACE_REFUSAL)
    } else {
        closed_folders.iter().find(|folder| folder.contains(destination)).map(ClosedFolder::refusal)
    };
    refusal.map_or(Ok(()), |sentence| Err(sentence.to_owned()))
}

#[cfg(test)]
#[path = "../tests/unit/file_access.rs"]
mod tests;
