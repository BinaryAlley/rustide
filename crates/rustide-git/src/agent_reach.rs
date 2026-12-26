//! The [`AgentReach`] type.

use std::path::{Path, PathBuf};

use rustide_platform::PathDestination;
use rustide_user_interface::FileAccess;

/// What an AI agent may change in and beside a repository, for judging what a program does that Git runs there (GITBASE-101, GITBASE-103).
///
/// Everything in the work tree counts, also outside the agent's folders or closed to it, because an operation such as a checkout changes it. Git's own data
/// folder does not. The questions read the disk, so they belong on a background thread.
#[derive(Debug)]
pub(crate) struct AgentReach {
    /// The top folder of the repository as it is named.
    top_folder: PathBuf,
    /// Where that leads.
    followed_top_folder: PathBuf,
    /// What the agent may use beside the work tree.
    beside: Beside,
}

/// What an agent may use beside the work tree of a repository.
#[derive(Debug)]
enum Beside {
    /// The files of one agent, with its folders followed.
    Access(FileAccess),
    /// Everything in these followed folders, which some agent could use, except Git's own data folders, which are closed to all of them (GITBASE-098).
    Folders(Vec<PathBuf>),
    /// Nobody knows what, so everything but Git's own data folders.
    Everything,
}

impl AgentReach {
    /// Finds out what the agent that `access` belongs to may change in and beside the repository with the top folder `top_folder`. Returns `None` when nobody
    /// can say where that folder is. This reads the disk, so it belongs on a background thread.
    pub(crate) fn of(top_folder: &Path, access: &FileAccess) -> Option<Self> {
        Self::with(top_folder, Beside::Access(access.with_followed_folders()))
    }

    /// Finds out what agents could change in and beside the repository with the top folder `top_folder` that had the use of `folders`, or of everything when
    /// nobody knows which. Returns `None` when nobody can say where the repository is. This reads the disk, so it belongs on a background thread.
    pub(crate) fn of_folders(top_folder: &Path, folders: Option<Vec<PathBuf>>) -> Option<Self> {
        let follow = |folder: PathBuf| PathDestination::of(&folder).path().map_or(folder, Path::to_path_buf);
        Self::with(top_folder, folders.map_or(Beside::Everything, |known| Beside::Folders(known.into_iter().map(follow).collect())))
    }

    /// Returns the reach in the repository with the top folder `top_folder` and in what `beside` says, or `None` when nobody can say where that folder is.
    fn with(top_folder: &Path, beside: Beside) -> Option<Self> {
        let followed_top_folder = PathDestination::of(top_folder).path()?.to_path_buf();
        Some(Self { top_folder: top_folder.to_path_buf(), followed_top_folder, beside })
    }

    /// Returns the top folder of the repository, from where Git runs programs.
    pub(crate) fn top_folder(&self) -> &Path {
        &self.top_folder
    }

    /// Returns whether the agent may change what is or will be at `destination`, which was followed. It counts as if it could when nobody knows where that is.
    pub(crate) fn may_change(&self, destination: &PathDestination) -> bool {
        destination.path().is_none_or(|path| {
            let is_in_work_tree = destination.lies_in(&self.followed_top_folder) && !PathDestination::by_name(path).is_in_git_folder();
            is_in_work_tree || self.beside.holds(path, Some(destination))
        })
    }

    /// Returns whether the agent may change what `path` names: what it leads to, or a link on the way that lies among the agent's files, which it could make
    /// lead elsewhere.
    pub(crate) fn may_change_named(&self, path: &Path) -> bool {
        let named = PathDestination::by_name(path);
        let is_named_in_work_tree = named.lies_in(&self.top_folder) && !named.is_in_git_folder();
        is_named_in_work_tree || self.beside.holds(path, None) || self.may_change(&PathDestination::of(path))
    }
}

impl Beside {
    /// Returns whether the file at `path`, which leads to `destination` if that was looked up, is among these.
    fn holds(&self, path: &Path, destination: Option<&PathDestination>) -> bool {
        let named = PathDestination::by_name(path);
        let place = destination.unwrap_or(&named);
        match self {
            Self::Access(access) => access.check(path, destination).is_ok(),
            Self::Folders(folders) => !place.is_in_git_folder() && folders.iter().any(|folder| place.lies_in(folder)),
            Self::Everything => !place.is_in_git_folder(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/agent_reach.rs"]
mod tests;
