//! The [`SolutionLimit`] type.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use rustide_platform::{PathDestination, is_on_another_computer};

use crate::file_to_search::ON_ANOTHER_COMPUTER;

/// The reason for a file that the agent may not use (FINDFILES-064).
const OUTSIDE: &str = "It is outside the folders that the AI agent may use.";

/// Keeps an agent's search in the folder of the open solution (FINDFILES-064).
///
/// `FileAccess` knows which folders are closed to agents, but not yet which ones belong to the connection of an agent (MCPOPTIONS-059). Once it does, it
/// decides this too, and this type goes.
#[derive(Debug)]
pub(crate) struct SolutionLimit {
    /// The folder of the open solution.
    folder: Option<PathBuf>,
    /// Where it leads, from the moment on when the search went to the background.
    followed_folder: OnceLock<Option<PathBuf>>,
}

impl SolutionLimit {
    /// Creates the limit while the solution in `folder` is open. Without one everything is outside.
    pub(crate) const fn new(folder: Option<PathBuf>) -> Self {
        Self { folder, followed_folder: OnceLock::new() }
    }

    /// Finds out where the folder leads. Call it off the user interface thread.
    pub(crate) fn prepare(&self) {
        self.followed_folder();
    }

    /// Checks that `path` does not name another computer than the solution's, from its text alone, so that nothing is asked of that computer.
    ///
    /// # Errors
    ///
    /// Returns the reason why the path is closed.
    pub(crate) fn check_name(&self, path: &Path) -> Result<(), String> {
        match &self.folder {
            None => Err(OUTSIDE.to_owned()),
            Some(folder) if is_on_another_computer(path, folder) => Err(ON_ANOTHER_COMPUTER.to_owned()),
            Some(_) => Ok(()),
        }
    }

    /// Checks that `destination`, which was followed, lies in the folder. It asks nothing of the disk, and before [`Self::prepare`] was called everything is
    /// outside.
    ///
    /// # Errors
    ///
    /// Returns the reason why the file is closed.
    pub(crate) fn check(&self, destination: &PathDestination) -> Result<(), String> {
        let folder = self.followed_folder.get().and_then(Option::as_deref);
        let is_inside = destination.path().zip(folder).is_some_and(|(path, allowed)| path.starts_with(allowed));
        if is_inside { Ok(()) } else { Err(OUTSIDE.to_owned()) }
    }

    /// Returns where the folder leads.
    fn followed_folder(&self) -> Option<&Path> {
        self.followed_folder.get_or_init(|| PathDestination::of(self.folder.as_deref()?).path().map(Path::to_path_buf)).as_deref()
    }
}
