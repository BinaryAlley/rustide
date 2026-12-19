//! The [`RepositorySnapshot`] type.

use std::path::{Component, Path, PathBuf};

use crate::{ChangedFile, OngoingOperation, RepositoryPath};

/// Everything the Git parts show about a repository, as it was at one moment (GITBASE-010). It never changes; the next read makes a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositorySnapshot {
    /// The folder that holds the repository's files. It is written as the path of the solution's folder is, so that both can be compared.
    pub top_folder: PathBuf,
    /// The folders with the repository's own data, which change with a commit, a checkout or a fetch. A linked worktree has two, and they can lie outside of
    /// the top folder (GITBASE-002). One can also lie inside the top folder or inside another of these.
    pub data_folders: Vec<PathBuf>,
    /// The branch that is checked out, or `None` when a commit is checked out instead.
    pub branch: Option<String>,
    /// The whole id of the commit that is checked out, or `None` while there is no commit yet.
    pub commit: Option<String>,
    /// The branch on the server that the current one follows.
    pub followed_branch: Option<FollowedBranch>,
    /// How far the branch and the server are apart, or `None` in a repository without remotes (GITCHANGES-022).
    pub commit_counts: Option<CommitCounts>,
    /// The merge or the like that is in progress.
    pub ongoing_operation: Option<OngoingOperation>,
    /// The changed files, sorted by the bytes of their paths and then by section.
    pub files: Vec<ChangedFile>,
    /// Folders that hold nothing but ignored files, such as build output: a change in them changes nothing here. There are at most
    /// [`RepositorySnapshot::MAXIMUM_IGNORED_FOLDERS`]; those beyond are left out, which only costs reads (GITBASE-013).
    pub ignored_folders: Vec<RepositoryPath>,
}

impl RepositorySnapshot {
    /// The most ignored folders a snapshot holds.
    pub const MAXIMUM_IGNORED_FOLDERS: usize = 1_000;

    /// Returns whether `path`, an absolute one, is an ignored folder or lies in one, so that a change there changes nothing here.
    pub(crate) fn is_ignored(&self, path: &Path) -> bool {
        if self.ignored_folders.is_empty() {
            return false;
        }
        let Some(path_inside) = path.strip_prefix(&self.top_folder).ok().and_then(to_repository_path) else { return false };
        // The operating system reports a folder itself when something in it has changed. A file that took its place need not be ignored.
        self.ignored_folders.iter().any(|folder| path_inside.is_inside(folder) || (path_inside == *folder && path.is_dir()))
    }
}

/// The branch on the server that a branch follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedBranch {
    /// Its name with the remote's, such as `origin/main`.
    pub name: String,
    /// Whether it was deleted on the server. The commits are then counted as for a branch that follows none.
    pub is_gone: bool,
}

/// How many commits only one side has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitCounts {
    /// The commits the server does not have yet. For a branch that follows none, the commits that are on no server branch.
    pub outgoing: u64,
    /// The commits that were fetched and are not in the branch yet.
    pub incoming: u64,
}

/// Returns the path in the repository for `path`, which is relative to the top folder, or `None` when it leads elsewhere.
fn to_repository_path(path: &Path) -> Option<RepositoryPath> {
    let names: Option<Vec<&[u8]>> = path
        .components()
        .map(|component| match component {
            Component::Normal(name) => Some(name.as_encoded_bytes()),
            Component::Prefix(_) | Component::RootDir | Component::CurDir | Component::ParentDir => None,
        })
        .collect();
    names.map(|names| RepositoryPath::from_bytes(names.join(&b'/')))
}

#[cfg(test)]
#[path = "../tests/unit/repository_snapshot.rs"]
mod tests;
