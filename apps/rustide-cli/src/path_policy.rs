//! The [`PathPolicy`] type.

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

/// Decides which paths an agent may pass to a command: absolute paths inside the folders the server was given or
/// inside the open solution's folder (AGENTS.md rule 63).
///
/// Paths are compared after resolving them as the operating system would: the longest part of a path that exists
/// on disk is canonicalized, which follows symbolic links and, on file systems that ignore case, takes the case
/// stored on disk, and `.` and `..` in the rest are removed lexically. A path cannot escape a folder through `..`,
/// a link or a different spelling of the folder's name.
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

    /// Returns whether `path` is absolute and lies inside one of the allowed folders or inside `solution_folder`.
    /// A path equal to one of those folders counts as inside it.
    pub(crate) fn allows(&self, path: &Path, solution_folder: Option<&Path>) -> bool {
        if !path.is_absolute() {
            return false;
        }
        let resolved_path = resolve(path);
        self.allowed_folders.iter().map(PathBuf::as_path).chain(solution_folder).any(|folder| resolved_path.starts_with(resolve(folder)))
    }
}

/// Returns `path` as the operating system would resolve it: its longest existing ancestor canonicalized, followed by
/// the rest of it with `.` and `..` removed. A path none of whose ancestors exists has `.` and `..` removed
/// lexically.
fn resolve(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        if let Ok(canonical_ancestor) = fs::canonicalize(ancestor)
            && let Ok(rest) = path.strip_prefix(ancestor)
        {
            return normalize_lexically(&canonical_ancestor.join(rest));
        }
    }
    normalize_lexically(path)
}

/// Returns `path` with `.` segments removed and each `..` segment removed together with the segment before it,
/// without looking at the disk. A `..` at the root stays at the root.
fn normalize_lexically(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => normalized.push(component),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
        }
    }
    normalized
}

#[cfg(test)]
#[path = "../tests/unit/path_policy.rs"]
mod tests;
