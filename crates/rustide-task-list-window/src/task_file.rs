//! The [`TaskFile`] type: a file whose comments are looked through, with what the list says of it.

use std::{
    borrow::Borrow,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_platform::{normalize_lexically, part_key};

/// What tells a file apart from every other one, however its path is written: with other separators, with parts that lead up and down again, and with
/// other capitals where disks take those for the same.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct FileKey(Arc<str>);

/// A project that files with tasks belong to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TaskProject {
    /// Its name.
    pub(crate) name: String,
    /// Its name in small letters, by which the projects are ordered (TASKLIST-030).
    pub(crate) sort_name: String,
    /// Its project file.
    pub(crate) key: FileKey,
}

/// A file whose comments are looked through.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TaskFile {
    /// Its path, as the solution or the document writes it.
    pub(crate) path: PathBuf,
    /// What tells it apart from every other file.
    pub(crate) key: FileKey,
    /// Its name without its folder.
    pub(crate) name: String,
    /// Its folder, in full.
    pub(crate) folder: String,
    /// Its path in small letters, by which the files of a project are ordered (TASKLIST-030).
    pub(crate) sort_path: String,
    /// The first project by name that it belongs to, or `None` when it belongs to none (TASKLIST-012).
    pub(crate) project: Option<Arc<TaskProject>>,
}

impl FileKey {
    /// Returns the key of the file at `path`. It asks the disk nothing, so two links to one file have two keys.
    pub(crate) fn of(path: &Path) -> Self {
        let parts: Vec<String> = normalize_lexically(path).components().map(part_key).collect();
        Self(parts.join("/").into())
    }

    /// Returns the key as a path, for what is kept by path. It names no file.
    pub(crate) fn as_path(&self) -> &Path {
        Path::new(&*self.0)
    }
}

impl Borrow<str> for FileKey {
    /// Returns the text of the key, by which what is kept by key is found again from [`FileKey::as_path`].
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl TaskProject {
    /// Creates the project `name` whose project file is at `path`.
    pub(crate) fn new(name: &str, path: &Path) -> Self {
        Self { name: name.to_owned(), sort_name: name.to_lowercase(), key: FileKey::of(path) }
    }
}

impl TaskFile {
    /// Creates the file at `path`, which belongs to `project`.
    pub(crate) fn new(path: &Path, project: Option<Arc<TaskProject>>) -> Self {
        let whole = path.display().to_string();
        Self {
            key: FileKey::of(path),
            name: path.file_name().map_or_else(|| whole.clone(), |name| name.to_string_lossy().into_owned()),
            folder: path.parent().map_or_else(String::new, |folder| folder.display().to_string()),
            sort_path: whole.to_lowercase(),
            path: path.to_path_buf(),
            project,
        }
    }

    /// Returns the name of the file's project, or the empty text when it has none.
    pub(crate) fn project_name(&self) -> &str {
        self.project.as_ref().map_or("", |project| project.name.as_str())
    }

    /// Returns what the files are ordered by (TASKLIST-030): those of a project before those of none, then by the name of the project and by the path, both
    /// without regard to capitals. Two projects of one name are told apart by their files.
    pub(crate) fn order(&self) -> (bool, &str, Option<&FileKey>, &str, &FileKey) {
        let project = self.project.as_deref();
        (project.is_none(), project.map_or("", |known| known.sort_name.as_str()), project.map(|known| &known.key), &self.sort_path, &self.key)
    }
}

#[cfg(test)]
#[path = "../tests/unit/task_file.rs"]
mod tests;
