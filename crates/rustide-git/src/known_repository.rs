//! The [`KnownRepository`] type and the repositories Rustide has seen (GITBAR-013).

use std::{
    fs,
    path::{Path, PathBuf},
};

use rustide_platform::{is_same_path, normalize_lexically};

/// A repository that Rustide has seen, to switch to (GITBAR-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownRepository {
    /// The repository's name: the name of its top folder (GITBASE-001).
    pub(crate) name: String,
    /// The absolute path of its top folder.
    pub(crate) top_folder: PathBuf,
}

impl KnownRepository {
    /// Creates the repository whose top folder is `top_folder`.
    fn new(top_folder: PathBuf) -> Self {
        Self { name: repository_name(&top_folder), top_folder }
    }
}

/// The repositories Rustide knows about, and the repository of the open solution (GITBAR-013).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ScannedRepositories {
    /// The top folder of the open solution's own repository, when it is in one.
    pub(crate) solution_repository: Option<PathBuf>,
    /// The repositories Rustide knows about, the open solution's first and then those of the recent solutions, each once.
    pub(crate) repositories: Vec<KnownRepository>,
}

/// Returns the repositories Rustide knows about: that of the solution in `solution_folder`, when there is one, then those of `recent_solutions`, the last
/// opened first, and `chosen_repository` when it is still a repository. Repositories that no longer exist or are none are left out, and each repository is
/// listed once, however its path is spelled (GITBASE-001, GITBASE-098, GITBAR-013). It reads the disk, so it runs away from the user interface thread.
pub(crate) fn scan_known_repositories(solution_folder: Option<&Path>, recent_solutions: &[PathBuf], chosen_repository: Option<&Path>) -> ScannedRepositories {
    let solution_repository = solution_folder.and_then(repository_top_folder).map(|top| normalize_lexically(&top));
    let mut repositories: Vec<KnownRepository> = Vec::new();
    let mut add = |top_folder: PathBuf| {
        let top_folder = normalize_lexically(&top_folder);
        if !repositories.iter().any(|known| is_same_repository(&known.top_folder, &top_folder)) {
            repositories.push(KnownRepository::new(top_folder));
        }
    };
    if let Some(top) = &solution_repository {
        add(top.clone());
    }
    for solution in recent_solutions {
        if let Some(top) = solution.parent().and_then(repository_top_folder) {
            add(top);
        }
    }
    if let Some(chosen) = chosen_repository.filter(|top| top.is_dir() && has_git_entry(top)) {
        add(chosen.to_path_buf());
    }
    ScannedRepositories { solution_repository, repositories }
}

/// Returns the top folder of the repository that `folder` lies in, looking in `folder` and then in each folder above it (GITBASE-001), or `None` when
/// `folder` is gone or lies in none. A repository is a folder with a `.git` entry that Git can use: a file, as a linked worktree or a submodule has, or a
/// folder with something in it (GITBASE-098). It reads the disk.
pub(crate) fn repository_top_folder(folder: &Path) -> Option<PathBuf> {
    if !folder.is_dir() {
        return None;
    }
    folder.ancestors().find(|ancestor| has_git_entry(ancestor)).map(Path::to_path_buf)
}

/// Returns whether `folder` holds the `.git` entry of a repository (GITBASE-098).
fn has_git_entry(folder: &Path) -> bool {
    let entry = folder.join(".git");
    entry.is_file() || fs::read_dir(&entry).is_ok_and(|mut entries| entries.next().is_some())
}

/// Returns the repository's name: the name of its top folder, in one line (GITBASE-001).
fn repository_name(top_folder: &Path) -> String {
    top_folder.file_name().unwrap_or(top_folder.as_os_str()).to_string_lossy().replace(['\n', '\r'], " ")
}

/// Returns whether `first` and `second` name the same repository's top folder, where disks that ignore letter case count `Shop` and `shop` as one.
pub(crate) fn is_same_repository(first: &Path, second: &Path) -> bool {
    is_same_path(&normalize_lexically(first), &normalize_lexically(second))
}

#[cfg(test)]
#[path = "../tests/unit/known_repository.rs"]
mod tests;
