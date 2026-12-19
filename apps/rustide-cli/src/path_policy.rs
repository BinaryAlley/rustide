//! The [`PathPolicy`] type.

use std::path::{Path, PathBuf};

use rustide_platform::PathDestination;
#[cfg(test)]
use rustide_platform::normalize_lexically;

/// Decides which paths an agent may pass to a command: absolute paths inside the folders the server was given or
/// inside the open solution's folder (AGENTS.md rule 63), but none in Git's own data folder (GITBASE-098).
///
/// Paths are compared by where they lead ([`PathDestination`]), so a path cannot escape a folder through `..`, a link or a different spelling of the folder's
/// name. A path that cannot be followed to its end is refused.
///
/// The answer holds for the moment it is given. Whoever can change links at the same time can make the path lead elsewhere before the command runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PathPolicy {
    /// The folders, besides the open solution's folder, whose contents agents may access.
    allowed_folders: Vec<PathBuf>,
}

impl PathPolicy {
    /// Creates a policy that allows paths inside `allowed_folders` and, when a solution is open, its folder.
    pub(crate) fn new(allowed_folders: &[PathBuf]) -> Self {
        Self { allowed_folders: allowed_folders.to_vec() }
    }

    /// Returns whether `path` is absolute and lies inside one of the allowed folders or inside `solution_folder`, and not in Git's data folder.
    /// A path equal to one of those folders counts as inside it.
    pub(crate) fn allows(&self, path: &Path, solution_folder: Option<&Path>) -> bool {
        if !path.is_absolute() {
            return false;
        }
        let Some(resolved_path) = ordinary_destination(path) else { return false };
        let mut folders = self.allowed_folders.iter().map(PathBuf::as_path).chain(solution_folder);
        folders.any(|folder| ordinary_destination(folder).is_some_and(|resolved_folder| resolved_path.starts_with(resolved_folder)))
    }

    /// Returns whether `path` is refused because it leads to Git's data folder, which no folder that agents may use changes.
    pub(crate) fn is_in_git_folder(path: &Path) -> bool {
        path.is_absolute() && PathDestination::of(path).is_in_git_folder()
    }
}

/// Returns where `path` leads, or `None` when that is Git's data folder or nobody can say.
fn ordinary_destination(path: &Path) -> Option<PathBuf> {
    let destination = PathDestination::of(path);
    destination.path().filter(|_| !destination.is_in_git_folder()).map(Path::to_path_buf)
}

#[cfg(test)]
#[path = "../tests/unit/path_policy.rs"]
mod tests;
