//! The [`ProjectsOfDocuments`] type.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    ptr,
    sync::{Arc, Weak},
};

use rustide_workspace::{EntryProject, SolutionTree};

/// The project that the entries of each open document name (DIAG-052).
///
/// Finding it asks every project of the solution, and a document with something wrong in it asks on each edit, so the answer is kept for as long as the
/// solution has the same tree.
#[derive(Debug, Default)]
pub(crate) struct ProjectsOfDocuments {
    /// What was found out for each document, by its file.
    found: HashMap<PathBuf, FoundProject>,
}

/// The project of a document in one tree of the solution.
#[derive(Debug)]
struct FoundProject {
    /// The tree. That it is kept, though not alive, means that no later tree has its address.
    tree: Weak<SolutionTree>,
    /// The project, or `None` when the document is in none or in several.
    project: Option<EntryProject>,
}

impl ProjectsOfDocuments {
    /// Returns the project of the document at `path` in `tree`, or `None` when it is in none or in several. It is looked up once for each tree.
    pub(crate) fn only_project_of(&mut self, path: &Path, tree: &Arc<SolutionTree>) -> Option<EntryProject> {
        if let Some(found) = self.found.get(path).filter(|found| ptr::eq(found.tree.as_ptr(), Arc::as_ptr(tree))) {
            return found.project.clone();
        }
        let project = look_up(path, tree);
        self.found.insert(path.to_path_buf(), FoundProject { tree: Arc::downgrade(tree), project: project.clone() });
        project
    }

    /// Forgets the document at `path`, which was closed.
    pub(crate) fn forget(&mut self, path: &Path) {
        self.found.remove(path);
    }
}

/// Returns the project of the file at `path` in `tree`, or `None` when it is in none or in several.
fn look_up(path: &Path, tree: &SolutionTree) -> Option<EntryProject> {
    let projects = tree.projects_of(path);
    let [project] = projects.as_slice() else { return None };
    let project_path = tree.node(*project)?.path()?;
    Some(EntryProject { path: project_path.clone(), name: project_path.file_stem()?.to_string_lossy().into_owned() })
}

#[cfg(test)]
#[path = "../tests/unit/projects_of_documents.rs"]
mod tests;
