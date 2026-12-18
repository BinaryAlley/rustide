//! The [`SolutionEntry`] type.

use std::path::PathBuf;

/// One entry of a solution file: a solution folder, a project, or a file kept in a solution folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolutionEntry {
    /// A solution folder and what it holds.
    Folder {
        /// The folder's name.
        name: String,
        /// The folders, projects and files inside it.
        entries: Vec<Self>,
    },
    /// A project.
    Project {
        /// The project's name, as the solution gives it or, failing that, the project file's name without extension.
        name: String,
        /// The absolute path of the project file.
        path: PathBuf,
    },
    /// A file kept in a solution folder.
    File {
        /// The absolute path of the file.
        path: PathBuf,
    },
}

impl SolutionEntry {
    /// Adds `entry` to `entries`, inside the solution folder at `folder_path` (folder names from the top), creating the
    /// folders that do not exist yet. An empty `folder_path` adds it at the top.
    pub(crate) fn insert(entries: &mut Vec<Self>, folder_path: &[String], entry: Self) {
        let Some((first, rest)) = folder_path.split_first() else {
            entries.push(entry);
            return;
        };
        let position = entries.iter().position(|existing| matches!(existing, Self::Folder { name, .. } if name == first));
        let index = position.unwrap_or_else(|| {
            entries.push(Self::Folder { name: first.clone(), entries: Vec::new() });
            entries.len().saturating_sub(1)
        });
        if let Some(Self::Folder { entries: folder_entries, .. }) = entries.get_mut(index) {
            Self::insert(folder_entries, rest, entry);
        }
    }

    /// Adds the absolute paths of every project file and every file in `entries`, at any depth, to `file_paths`.
    pub(crate) fn collect_file_paths(entries: &[Self], file_paths: &mut Vec<PathBuf>) {
        for entry in entries {
            match entry {
                Self::Folder { entries: folder_entries, .. } => Self::collect_file_paths(folder_entries, file_paths),
                Self::Project { path, .. } | Self::File { path } => file_paths.push(path.clone()),
            }
        }
    }

    /// Adds the absolute paths of every project in `entries`, at any depth, to `project_paths`.
    pub(crate) fn collect_project_paths(entries: &[Self], project_paths: &mut Vec<PathBuf>) {
        for entry in entries {
            match entry {
                Self::Folder { entries: folder_entries, .. } => Self::collect_project_paths(folder_entries, project_paths),
                Self::Project { path, .. } => project_paths.push(path.clone()),
                Self::File { .. } => {}
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/solution_entry.rs"]
mod tests;
