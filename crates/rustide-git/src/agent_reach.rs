//! The [`AgentReach`] type.

use std::path::{Path, PathBuf};

use rustide_platform::PathDestination;
use rustide_user_interface::FileAccess;

/// What an AI agent may change in and beside a repository, for judging what a program does that Git runs there (GITBASE-101).
///
/// Everything in the work tree counts, also outside the agent's folders or closed to it, because an operation such as a checkout changes it. Git's own data
/// folder does not. The questions read the disk, so they belong on a background thread.
#[derive(Debug)]
pub(crate) struct AgentReach {
    /// The top folder of the repository as it is named.
    top_folder: PathBuf,
    /// Where that leads.
    followed_top_folder: PathBuf,
    /// Which files the agent may use, with its folders followed.
    access: FileAccess,
}

impl AgentReach {
    /// Finds out what the agent that `access` belongs to may change in and beside the repository with the top folder `top_folder`. Returns `None` when nobody
    /// can say where that folder is. This reads the disk, so it belongs on a background thread.
    pub(crate) fn of(top_folder: &Path, access: &FileAccess) -> Option<Self> {
        let followed_top_folder = PathDestination::of(top_folder).path()?.to_path_buf();
        Some(Self { top_folder: top_folder.to_path_buf(), followed_top_folder, access: access.with_followed_folders() })
    }

    /// Returns the top folder of the repository, from where Git runs programs.
    pub(crate) fn top_folder(&self) -> &Path {
        &self.top_folder
    }

    /// Returns whether the agent may change what is or will be at `destination`, which was followed. It counts as if it could when nobody knows where that is.
    pub(crate) fn may_change(&self, destination: &PathDestination) -> bool {
        destination.path().is_none_or(|path| {
            let is_in_work_tree = destination.lies_in(&self.followed_top_folder) && !PathDestination::by_name(path).is_in_git_folder();
            is_in_work_tree || self.access.check(path, Some(destination)).is_ok()
        })
    }

    /// Returns whether the agent may change what `path` names: what it leads to, or a link on the way that lies among the agent's files, which it could make
    /// lead elsewhere.
    pub(crate) fn may_change_named(&self, path: &Path) -> bool {
        let named = PathDestination::by_name(path);
        let is_named_in_work_tree = named.lies_in(&self.top_folder) && !named.is_in_git_folder();
        is_named_in_work_tree || self.access.check(path, None).is_ok() || self.may_change(&PathDestination::of(path))
    }
}

#[cfg(test)]
#[path = "../tests/unit/agent_reach.rs"]
mod tests;
