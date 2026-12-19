//! The [`SearchAccess`] type.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use rustide_platform::PathDestination;
use rustide_user_interface::FileAccess;

use crate::solution_limit::SolutionLimit;

/// Which files a search may read for whoever started it (FINDFILES-064).
///
/// [`FileAccess`] decides that, as for everything else in Rustide. The search is stricter with agents for as long as that does not know the folders of an
/// agent's connection: [`SolutionLimit`]. People may read everything.
#[derive(Debug)]
pub(crate) struct SearchAccess {
    /// What whoever started the search may use.
    files: FileAccess,
    /// The same, with the closed folders where their names led when the search went to the background. Following them again for every file would take most of
    /// the search's time.
    followed_files: OnceLock<FileAccess>,
    /// What limits agents beside that.
    limit: SolutionLimit,
}

impl SearchAccess {
    /// Creates the access of somebody who may use `files`, while the solution in `solution_folder` is open.
    pub(crate) const fn new(files: FileAccess, solution_folder: Option<PathBuf>) -> Self {
        Self { files, followed_files: OnceLock::new(), limit: SolutionLimit::new(solution_folder) }
    }

    /// Looks up what the other questions need to know. Call it off the user interface thread.
    pub(crate) fn prepare(&self) {
        self.limit.prepare();
        self.followed_files();
    }

    /// Checks whether the files in `folder` may be listed, without asking the disk.
    ///
    /// # Errors
    ///
    /// Returns why not, in a sentence.
    pub(crate) fn check_folder(&self, folder: &Path) -> Result<(), String> {
        if self.files.is_unrestricted() {
            return Ok(());
        }
        self.limit.check_name(folder)?;
        self.files.check(folder, None)
    }

    /// Returns where `path` leads when the file there may be read, or `None` for people, who may read it wherever that is. Call it off the user interface
    /// thread, before anything else is done with the file.
    ///
    /// For an agent the order is what makes it safe: whether the path names another computer is told from its text, since asking there would tell that computer
    /// about it. Then links are followed, and only where they lead counts. What is read has to be that place, so that a link changed
    /// meanwhile leads nowhere else.
    ///
    /// # Errors
    ///
    /// Returns why the file may not be read, in a sentence.
    pub(crate) fn follow(&self, path: &Path) -> Result<Option<PathDestination>, String> {
        if self.files.is_unrestricted() {
            return Ok(None);
        }
        self.limit.check_name(path)?;
        let destination = PathDestination::of(path);
        self.followed_files().check(path, Some(&destination))?;
        self.limit.check(&destination)?;
        Ok(Some(destination))
    }

    /// Checks whether somebody who may use `files` may open the file at `path`, in which this search found something and which leads to `destination`. Nothing
    /// is asked of the disk, so a file that is asked about before [`Self::prepare`] was called is closed to agents.
    ///
    /// # Errors
    ///
    /// Returns why not, as the sentence that the agent gets.
    pub(crate) fn check_for(&self, files: &FileAccess, path: &Path, destination: &PathDestination) -> Result<(), String> {
        files.check(path, Some(destination))?;
        if files.is_unrestricted() || self.limit.check(destination).is_ok() {
            return Ok(());
        }
        Err("This did not run. The result is in a file outside the folders that AI agents may use.".to_owned())
    }

    /// Returns what whoever started the search may use, with the closed folders followed.
    fn followed_files(&self) -> &FileAccess {
        self.followed_files.get_or_init(|| self.files.with_followed_folders())
    }
}

#[cfg(test)]
#[path = "../tests/unit/search_access.rs"]
mod tests;
