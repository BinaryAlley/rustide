//! The [`WaitingAccess`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Subscription};
use parking_lot::Mutex;
use rustide_commands::AgentPermission;
use rustide_platform::is_same_path;

use crate::{AgentFolders, AgentPermissions, ClosedFolders, DELETE_FILES, FileAccess, SettingsRegistry, file_access::OUTSIDE_REFUSAL};

/// What the one who has started something may do with files as long as it goes on, for a background thread that has to ask at its very end: right before a new
/// file is put in place (FILECMD-052). [`FileAccess`] says what held when the work began. This says what holds now, although only the user interface thread
/// knows that MCP or a permission was switched off, that another solution is open, or that a folder was closed to agents.
///
/// Whoever writes a file under a new name calls [`WaitingAccess::follow`] on the user interface thread, lets the value go along to the background thread, and
/// keeps what else it returns until that has ended. Work that needs permissions from its beginning to its end calls [`WaitingAccess::follow_with`]. People and
/// Rustide itself are never refused anything here.
#[derive(Debug, Clone)]
pub struct WaitingAccess {
    /// What holds now.
    current: Arc<Mutex<CurrentAccess>>,
}

/// What somebody may do at one moment.
#[derive(Debug, Clone)]
struct CurrentAccess {
    /// Which files they may use.
    files: FileAccess,
    /// Why nothing may go on, if so.
    going_on: Result<(), String>,
    /// Why no file may be replaced, if so.
    replacing: Result<(), String>,
}

impl CurrentAccess {
    /// Returns what the one may do now who had the access `files` when the work began, which needs `needs`.
    fn now(files: &FileAccess, needs: &[&'static AgentPermission], app: &App) -> Self {
        if files.is_unrestricted() {
            return Self { files: files.clone(), going_on: Ok(()), replacing: Ok(()) };
        }
        let [going_on, replacing] = [needs, &[&DELETE_FILES]].map(|needed| AgentPermissions::check_waiting(app, needed));
        Self { files: files.renewed(app), going_on, replacing }
    }
}

impl WaitingAccess {
    /// Returns what the one may do on whose behalf something happens right now, which follows every change for as long as the returned subscriptions are kept.
    pub fn follow(app: &mut App) -> (Self, Vec<Subscription>) {
        Self::follow_with(app, &[])
    }

    /// Does what [`Self::follow`] does for work that an agent may do only while all of `needs` are on: once one of them is off, nothing may be written any more
    /// (MCPOPTIONS-041).
    pub fn follow_with(app: &mut App, needs: &'static [&'static AgentPermission]) -> (Self, Vec<Subscription>) {
        let files = FileAccess::now(app);
        let current = Arc::new(Mutex::new(CurrentAccess::now(&files, needs, app)));
        let access = Self { current: Arc::clone(&current) };
        if files.is_unrestricted() {
            return (access, Vec::new());
        }
        let renew = move |changed_app: &mut App| {
            let now = CurrentAccess::now(&files, needs, changed_app);
            *current.lock() = now;
        };
        let subscriptions = vec![
            app.observe_global::<SettingsRegistry>(renew.clone()),
            app.observe_global::<AgentPermissions>(renew.clone()),
            app.observe_global::<AgentFolders>(renew.clone()),
            app.observe_global::<ClosedFolders>(renew),
        ];
        (access, subscriptions)
    }

    /// Returns which files may be used now.
    pub fn files(&self) -> FileAccess {
        self.current.lock().files.clone()
    }

    /// Returns where to write the file at `path`, as [`FileAccess::place_to_write`] does, when the work may still go on. This reads the disk when there is
    /// something to check, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the file may not be written, as the sentence that the agent gets. When MCP itself is off it names no permission (MCPOPTIONS-043), and else
    /// the one that the work needs and that is off.
    pub fn place_to_write(&self, path: &Path) -> Result<PathBuf, String> {
        let current = self.current.lock().clone();
        current.going_on?;
        current.files.place_to_write(path)
    }

    /// Checks right before a file is put at `place`, which [`Self::place_to_write`] has returned, that this may still be done, and that nobody has made the
    /// place lead elsewhere meanwhile. `is_replacing` says whether that needs Delete Files, because a file is there that is replaced, or because something is
    /// taken out of the file that only this permission lets an agent take away. This reads the disk when there is something to check, so it belongs on a
    /// background thread.
    ///
    /// # Errors
    ///
    /// Returns why the file may not be written, as the sentence that the agent gets.
    pub fn check_place(&self, place: &Path, is_replacing: bool) -> Result<(), String> {
        let current = self.current.lock().clone();
        if current.files.is_unrestricted() {
            return Ok(());
        }
        current.going_on?;
        if is_replacing {
            current.replacing?;
        }
        let leads_to = current.files.follow(place)?;
        let is_unchanged = leads_to.path().is_some_and(|path| is_same_path(path, place));
        if is_unchanged { Ok(()) } else { Err(OUTSIDE_REFUSAL.to_owned()) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/waiting_access.rs"]
mod tests;
